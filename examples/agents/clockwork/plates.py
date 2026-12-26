"""Pack flat-oriented parts on 220 mm beds and verify the exported STL solids."""

import csv
import json
from math import isclose
import re

import trimesh

BED, MARGIN, GAP = 220, 6, 5
SPAN = BED - 2*MARGIN
# Reserve a little extra clearance for the single-precision coordinates in STL.
PITCH = GAP + 0.01


def subtract(free, used):
    """All maximal empty rectangles after occupying one padded footprint."""
    l, b, r, t = used
    pieces = set()
    for x, y, right, top in free:
        if x >= r or right <= l or y >= t or top <= b:
            pieces.add((x, y, right, top))
            continue
        if x < l:
            pieces.add((x, y, l, top))
        if y < b:
            pieces.add((x, y, right, b))
        if r < right:
            pieces.add((r, y, right, top))
        if t < top:
            pieces.add((x, t, right, top))
    return [(x, y, u, v) for x, y, u, v in sorted(pieces)
            if not any(i <= x and j <= y and u <= k and v <= h and (x, y, u, v) != (i, j, k, h)
                       for i, j, k, h in pieces)]


def layout(sizes, order):
    pages = []
    for name in sorted(sizes, key=lambda n: order(*sizes[n]), reverse=True):
        w, h = sizes[name]
        for free, packed in pages:
            choices = []
            for x, y, right, top in free:
                for turn, (dx, dy) in enumerate(((w, h), (h, w))):
                    a, b = right-x-dx-PITCH, top-y-dy-PITCH
                    if min(a, b) >= -1e-8:
                        choices.append((min(a, b), max(a, b), y, x, turn, dx, dy))
            if choices:
                _, _, y, x, turn, w, h = min(choices)
                break
        else:
            free, packed = [(0, 0, SPAN+PITCH, SPAN+PITCH)], []
            pages.append((free, packed))
            x = y = turn = 0
        free[:] = subtract(free, (x, y, x+w+PITCH, y+h+PITCH))
        packed.append((name, x, y, turn, w, h))
    return [parts for _, parts in pages]


def save(path, solids):
    """Reopen the actual file and check scale, closure, quantity and bed contact."""
    merged = trimesh.util.concatenate(solids)
    merged.export(path)
    delivered = trimesh.load_mesh(path)
    if not delivered.is_volume or delivered.body_count != len(solids):
        raise ValueError(f"Invalid solid count or winding in {path.name}")
    if not isclose(delivered.volume, merged.volume, rel_tol=5e-5, abs_tol=.002):
        raise ValueError(f"Volume changed in {path.name}")
    if abs(delivered.bounds - merged.bounds).max() > .0001 or abs(delivered.bounds[0, 2]) > .0001:
        raise ValueError(f"Incorrect bounds in {path.name}")


def arrange(page, records, meshes, path):
    dx = (BED - max(x+w for _, x, _, _, w, _ in page))/2
    dy = (BED - max(y+h for _, _, y, _, _, h in page))/2
    solids, parts = [], []
    for name, x, y, turn, _, _ in page:
        mesh = meshes[name].copy()
        if turn:
            mesh.apply_transform([[0, -1, 0, 0], [1, 0, 0, 0], [0, 0, 1, 0], [0, 0, 0, 1]])
        origin = [x+dx, y+dy, 0]
        mesh.apply_translation(origin-mesh.bounds[0])
        lo, hi = mesh.bounds[:, :2]
        if min(lo) < MARGIN-1e-7 or max(hi) > BED-MARGIN+1e-7:
            raise ValueError(f"{name} outside printable area")
        for other in solids:
            a, b = other.bounds[:, :2]
            if max(max(a-hi), max(lo-b)) < GAP:
                raise ValueError(f"Insufficient room for {name}")
        solids.append(mesh)
        parts.append(dict(records[name], originMm=[round(v, 4) for v in origin], rotationDeg=90*turn))
    save(path, solids)
    return dict(file=f"plates/{path.name}", parts=parts)


def pack(items, out):
    """Use one instance of every named print and leave purchased hardware off the beds."""
    sizes, meshes, records = {}, {}, {}
    for item in items:
        if item.get("stock"):
            continue
        name = item["name"]
        mesh = item["mesh"].copy()
        if name in meshes or not mesh.is_volume or mesh.body_count != 1:
            raise ValueError(f"Expected one uniquely named solid for {name}")
        if max(mesh.extents[:2]) > SPAN+1e-8:
            raise ValueError(f"{name} exceeds the {SPAN} mm printable square")
        mesh.apply_translation(-mesh.bounds[0])
        meshes[name] = mesh
        sizes[name] = tuple(map(float, mesh.extents[:2]))
        label = re.sub(r"[^a-z0-9]+", "-", name.lower()).strip("-")
        records[name] = dict(name=name, file=f"parts/{len(meshes):02}-{label}.stl",
                             color=item["color"], sizeMm=mesh.extents.round(4).tolist())
    if not meshes:
        raise ValueError("No printable parts")
    orders = [lambda x, y: x*y, lambda x, y: (max(x, y), min(x, y)), lambda x, y: x+y]
    pages = min((layout(sizes, order) for order in orders), key=len)
    (out/"parts").mkdir()
    (out/"plates").mkdir()
    for name, mesh in meshes.items():
        save(out/records[name]["file"], [mesh])
    plates = [arrange(page, records, meshes, out/"plates"/f"{i:02}.stl")
              for i, page in enumerate(pages, 1)]
    manifest = dict(bedMm=[BED, BED], gapMm=GAP, marginMm=MARGIN, plates=plates)
    (out/"manifest.json").write_text(json.dumps(manifest, indent=2)+"\n", encoding="utf-8")
    with (out/"parts.csv").open("x", newline="", encoding="utf-8") as stream:
        writer = csv.writer(stream)
        writer.writerow(["Plate", "Name", "Part file", "Color", "X mm", "Y mm", "Z mm"])
        for plate in plates:
            for piece in plate["parts"]:
                writer.writerow([plate["file"], piece["name"], piece["file"],
                                 piece["color"], *piece["sizeMm"]])
    return manifest
