"""Deliver the revised wood panels by thickness and remeasure their DXF contours."""

from collections import defaultdict
import math

from cut_sheet import layout
from surface import pretty


def paths(dxf):
    # This exporter emits one closed exterior per board in placement order.
    loops = []
    lines = iter(dxf.decode("ascii").splitlines())
    active = False
    for code, value in zip(lines, lines, strict=True):
        if code.strip() == "0":
            active = value == "LWPOLYLINE"
            if active:
                loops.append([])
        elif active and code.strip() == "70" and value != "1":
            raise ValueError("Open DXF outline")
        elif active and code.strip() in ("10", "20"):
            loops[-1].append(float(value))
    return [list(zip(p[::2], p[1::2], strict=True)) for p in loops]


def check(loop, placement, size, samples):
    """Match the blank edges and project the independent GLB drawing onto the sheet."""
    u, v = ["xyz".index(k) for k in placement["plane"]]
    width, height = size[u], size[v]
    x, y = placement["originMm"]
    if (placement["rotationDeg"] or placement["holes"] or not loop
            or math.dist(placement["sizeMm"], [width, height]) > .005):
        raise ValueError("Incorrect stock or grain direction")
    corners = [(x, y), (x+width, y), (x+width, y+height), (x, y+height)]
    errors = [min(math.dist(c, q) for q in loop) for c in corners]
    edges = list(zip(loop, loop[1:] + loop[:1]))
    ox, oy = placement["sourceMinMm"]
    for p in samples:
        a, b = x+p[u]-ox, y+p[v]-oy
        # All cut paths in these drawings are orthogonal.
        errors.append(min(math.hypot(max(min(l, r)-a, a-max(l, r), 0),
                                     max(min(t, d)-b, b-max(t, d), 0))
                          for (l, t), (r, d) in edges))
    if any(l != r and t != d for (l, t), (r, d) in edges) or max(errors) > .005:
        raise ValueError("DXF edge misses the revised drawing")
    return max(errors)


def deliver(server, case, rev, output):
    folder = output/"sheets"
    folder.mkdir()
    stock = defaultdict(dict)
    for part in case.scene["parts"]:
        size = part["shape"]["size"]
        stock[min(size)][part["name"]] = size
    checks = {c["name"]: c["points"] for c in case.drawings(True, False)[1]}
    reports = {}
    for thickness, boards in sorted(stock.items()):
        bed = [610, 610]
        if case.upright:
            bed = [2440, 1220] if thickness == 18 else [1500, 800]
        args = dict(parts=list(boards), sheetMm=bed, marginMm=5, gapMm=3, allowRotate=False, ifRevision=rev)
        data, meta = layout(server, args)
        if (meta["revision"] != rev or meta["kerfCompensated"] or meta["sheetMm"] != bed
                or abs(meta["thicknessMm"]-thickness) > .005 or meta["maxErrorMm"] > .05
                or sorted(p["part"] for p in meta["placements"]) != sorted(boards)):
            raise ValueError("Unexpected cutting layout")
        errors = {}
        for loop, placement in zip(paths(data), meta["placements"], strict=True):
            name = placement["part"]
            errors[name] = check(loop, placement, boards[name], checks.get(name, []))
        file = f"{thickness:g}mm.dxf"
        (folder/file).write_bytes(data)
        reports[file] = dict(layout=meta, drawingErrorMm=errors)
    (folder/"manifest.json").write_text(pretty(reports), encoding="utf-8")
    print(pretty(dict(sheets=len(reports), sheetCalls=len(reports),
                      drawingErrorMm=max(max(p["drawingErrorMm"].values()) for p in reports.values()))))
