"""Independent checks for the Feta 3MFs in the display and rack plate replay."""

from io import BytesIO
import math
import xml.etree.ElementTree as ET
from zipfile import ZipFile

import keyhole_cases as cases

EPS = 0.0001  # mm, for the two float32 transforms


def meshes(data, plate=False):
    with ZipFile(BytesIO(data)) as archive:
        root = ET.fromstring(archive.read("3D/3dmodel.model"))
    if root.get("unit") != "millimeter":
        raise ValueError("Expected millimetres")
    objects = root.findall("{*}resources/{*}object")
    items = root.findall("{*}build/{*}item")
    if plate and (any("transform" in item.attrib for item in items)
                  or sorted(item.get("objectid") for item in items) != sorted(o.get("id") for o in objects)):
        raise ValueError("Expected a direct build item per placed object")
    result = {}
    for node in objects:
        if not plate and node.find("{*}components") is not None:
            continue
        name = node.get("name")
        if not name or name in result or node.get("type") != "model":
            raise ValueError("Expected distinct, solid objects")
        points = [tuple(float(p.attrib[k]) for k in "xyz")
                  for p in node.findall("{*}mesh/{*}vertices/{*}vertex")]
        faces = [tuple(int(t.attrib[k]) for k in ("v1", "v2", "v3"))
                 for t in node.findall("{*}mesh/{*}triangles/{*}triangle")]
        if (not points or not all(math.isfinite(v) for p in points for v in p)
                or {i for face in faces for i in face} != set(range(len(points)))):
            raise ValueError("Missing or invalid plate vertices")
        result[name] = points, faces
    return result


def recover(placed, original, spec):
    """Undo the fixture's quarter turn and face choice, then recover translation."""
    up, turn = spec["up"], spec["turn_deg"]
    if up not in ("+z", "-z") or turn not in (0, 90):
        raise ValueError("Expected flat panels and upright pegs or posts")

    def restore(x, y, z):
        if turn:
            x, y = y, -x
        return (x, y, z) if up == "+z" else (x, -y, -z)

    actual = [restore(*p) for p in placed]
    expected = [(x, z, -y) for x, y, z in original]
    translation = [min(u) - min(v) for u, v in zip(zip(*expected), zip(*actual), strict=True)]
    restored = [tuple(x + dx for x, dx in zip(p, translation)) for p in actual]
    error = max(math.dist(a, b) for a, b in zip(restored, expected, strict=True))
    if error > EPS:
        raise ValueError("A placed mesh changed size or shape")
    return restored, error


def slot_errors(points, faces, drawing, drop):
    # Vertical side walls project to line segments. Probe both slot outlines
    # on the delivered 3MF independently of the cut polygons and fit report.
    def distance(x, y, a, b):
        u, v = b[0] - a[0], b[1] - a[1]
        t = ((x-a[0])*u + (y-a[1])*v) / (u*u + v*v)
        t = min(1, max(0, t))
        return math.hypot(x-a[0]-t*u, y-a[1]-t*v)

    edges = []
    for face in faces:
        xy = {points[i][:2] for i in face}
        if len(xy) == 2 and min(points[i][2] for i in face) < 1.5 < max(points[i][2] for i in face):
            edges.append(tuple(xy))
    probes = cases.witnesses(drawing, drop, 0, 0)[0]["points"][:160]
    return [min(distance(x, y, *edge) for edge in edges) for x, y, _ in probes]


def verify(plates, args, reference, drawing, drop):
    source = meshes(reference)
    width, depth, height = args["bedMm"]
    margin = args["marginMm"]
    seen = set()
    errors, slots, gaps, heights = [], [], [], []
    for report, data in plates:
        occupied = []
        on_bed = meshes(data, plate=True)
        for spec in report["placements"]:
            name, = spec["parts"]
            if name in seen or name not in args["parts"]:
                raise ValueError(f"Unexpected or repeated part {name}")
            seen.add(name)
            points, faces = on_bed.pop(name)
            lo = tuple(map(min, zip(*points)))
            hi = tuple(map(max, zip(*points)))
            limits = spec["bounds_mm"]
            if (math.dist(lo, limits["min"]) > EPS or math.dist(hi, limits["max"]) > EPS
                    or min(lo[0], lo[1], width-hi[0], depth-hi[1]) < margin-EPS
                    or abs(lo[2]) > EPS or hi[2] > height+EPS):
                raise ValueError(f"Out of bounds or unexpected placement of {name}")
            heights.append(hi[2])
            for low, high in occupied:
                gaps.append(max(max(low[i]-hi[i], lo[i]-high[i]) for i in (0, 1)))
            occupied.append((lo, hi))
            original, triangles = source[name]
            if triangles != faces:
                raise ValueError(f"Changed triangles on {name}")
            restored, error = recover(points, original, spec)
            errors.append(error)
            if name == "Back":
                slots = slot_errors(restored, faces, drawing, drop)
        if on_bed or not occupied:
            raise ValueError("Unlisted object or empty plate")
    if (seen != set(args["parts"]) or min(gaps) < args["gapMm"]-EPS or len(slots) != 160
            or max(slots) > .05 or len(plates) != (3 if drawing == cases.DISPLAY else 2)):
        raise ValueError("Plate coverage, spacing or slot verification failed")
    return dict(plates=len(plates), printedParts=len(seen), minGapMm=min(gaps),
                maxHeightMm=max(heights), maxVertexErrorMm=max(errors),
                slotSamples=len(slots), peakSlotErrorMm=max(slots))
