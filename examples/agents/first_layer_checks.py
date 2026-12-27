"""Check plate geometry and first-layer sections from the exported 3MF indices."""

from bisect import bisect_left
import math

from plate_checks import meshes
from thicken_checks import cross, difference, objects, topology

EPS = 0.0002  # mm, allowing both 3MF float32 round trips on these assemblies.


def dot(a, b):
    return math.fsum(x*y for x, y in zip(a, b, strict=True))


def canonical(face):
    a, b, c = face
    return min((a, b, c), (b, c, a), (c, a, b))


def compare(points, faces, source, layer):
    original, triangles = source
    rotation, shift = layer["rotation"], layer["translation_mm"]
    a, b, c = rotation
    if (not all(math.isfinite(v) for p in [*rotation, shift] for v in p)
            or any(abs(dot(p, p) - 1) > 1e-8 for p in rotation)
            or math.dist(cross(a, b), c) > 1e-8 or abs(dot(a, b)) > 1e-8):
        raise ValueError("Expected a proper rigid rotation and translation")
    # Recover Feta XYZ from the assembly's Z-up 3MF. Match by position,
    # allowing renumbered vertices and cyclic reordering of triangle corners.
    expected = sorted((tuple(dot(row, (x, z, -y)) + t for row, t in zip(rotation, shift, strict=True)), i)
                      for i, (x, y, z) in enumerate(original))
    xs = [p[0] for p, i in expected]
    match, errors = [], []
    for point in points:
        lo = bisect_left(xs, point[0]-EPS)
        hi = bisect_left(xs, point[0]+EPS)
        hits = [(math.dist(p, point), i) for p, i in expected[lo:hi] if math.dist(p, point) < EPS]
        if len(hits) != 1:
            raise ValueError("Ambiguous or changed 3MF vertex")
        error, index = hits[0]
        match.append(index)
        errors.append(error)
    if (sorted(match) != list(range(len(original)))
            or sorted(canonical(map(match.__getitem__, f)) for f in faces)
            != sorted(map(canonical, triangles))):
        raise ValueError("Unexpected vertex count, winding or triangles")
    return max(errors)


def det(p, q):
    return p[0]*q[1] - p[1]*q[0]


def half(points):
    result = []
    for p in points:
        while len(result) >= 2 and det(difference(result[-1], result[-2]), difference(p, result[-1])) <= 0:
            result.pop()
        result.append(p)
    return result[:-1]


def section(points, faces, z):
    """Intersect at the first slice centre, keeping the signed area of each loop."""
    origin = points[0]
    volume, moment_x, moment_y, area, contour = [], [], [], [], []
    for indices in faces:
        a, b, c = (points[i] for i in indices)
        u, v, w = (difference(p, origin) for p in (a, b, c))
        weight = dot(u, cross(v, w))
        volume.append(weight)
        moment_x.append(weight*(u[0]+v[0]+w[0]))
        moment_y.append(weight*(u[1]+v[1]+w[1]))
        cut = {}
        for p, q in [(a, b), (b, c), (c, a)]:
            if (p[2] < z) != (q[2] < z):
                t = (z-p[2])/(q[2]-p[2])
                cut[p[2] < z] = tuple(p[i]+t*(q[i]-p[i]) for i in (0, 1))
        if cut:
            contour.extend(cut.values())
            area.append(det(cut[True], cut[False]))
    centre = tuple(origin[i]+math.fsum(m)/(4*math.fsum(volume))
                   for i, m in enumerate((moment_x, moment_y)))
    vertices = sorted(set(contour))
    hull = half(vertices) + half(reversed(vertices))
    if len(hull) < 3:
        raise ValueError("Empty or collapsed first layer")
    margin = min(det(difference(q, p), difference(centre, p))/math.dist(p, q)
                 for p, q in zip(hull, hull[1:]+hull[:1]))
    return abs(math.fsum(area))/2, margin


def verify(plates, args, reference):
    source = {n: (p, f) for n, p, f in objects(reference, args["parts"], "model")}
    width, depth, height = args["bedMm"]
    limits = args["firstLayer"]
    areas, margins, gaps, errors, heights = [], [], [], [], []
    total_faces = overhangs = 0
    for report, data in plates:
        on_bed = meshes(data, plate=True)
        occupied = []
        for spec in report["placements"]:
            name, = spec["parts"]
            points, faces = on_bed.pop(name)
            topology(points, faces, True)
            layer = spec["first_layer"]
            errors.append(compare(points, faces, source.pop(name), layer))
            total_faces += len(faces)
            lo = tuple(map(min, zip(*points)))
            hi = tuple(map(max, zip(*points)))
            limits_xyz = spec["bounds_mm"]
            if (math.dist(lo, limits_xyz["min"]) > EPS or math.dist(hi, limits_xyz["max"]) > EPS
                    or math.dist(difference(hi, lo), spec["size_mm"]) > EPS
                    or min(lo[0], lo[1], width-hi[0], depth-hi[1]) < args["marginMm"]-EPS
                    or abs(lo[2]) > EPS or hi[2] > height+EPS):
                raise ValueError(f"Invalid build volume or margin on {name}")
            for low, high in occupied:
                gaps.append(max(max(low[i]-hi[i], lo[i]-high[i]) for i in (0, 1)))
            occupied.append((lo, hi))
            heights.append(hi[2])
            area, margin = section(points, faces, limits["heightMm"]/2)
            if (area < limits["minAreaMm2"] or margin < limits["minMarginMm"]
                    or layer["height_mm"] != limits["heightMm"]
                    or not math.isclose(area, layer["area_mm2"], rel_tol=1e-4, abs_tol=.01)
                    or not math.isclose(margin, layer["margin_mm"], abs_tol=.001)):
                raise ValueError(f"Unexpected section for {name}, {area} mm² and {margin} mm")
            areas.append(area)
            margins.append(margin)
        if on_bed or not occupied:
            raise ValueError("Unlisted object or empty plate")
        overhangs += sum(row["overhang_faces"] for row in report["checks"]["parts"])
    if source or any(gap < args["gapMm"]-EPS for gap in gaps):
        raise ValueError("Missing panel or insufficient space between parts")
    return dict(plates=len(plates), placedParts=len(errors), verifiedTriangles=total_faces,
                maxVertexErrorMm=max(errors), minGapMm=min(gaps, default=None),
                minAreaMm2=min(areas), minMarginMm=min(margins), maxHeightMm=max(heights),
                overhangFaces=overhangs)
