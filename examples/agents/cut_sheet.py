"""Replay two selected-part edits and recover their sheet layouts over compact MCP."""

import argparse
import base64
import json
import math
from pathlib import Path
import subprocess

from calibrate import locked_parts
from drill_template import verify_model
from extend_part import bind_viewer
from sheet_cases import display, rail
from surface import connect, pretty, record_calls
from transfer_holes import transfer


SHEET = "panel_cut_sheet"
GRID = "laser_cut_plan"


def grid(call, job, rev):
    # The uniform grid takes a single rectangular design. Give it every compatible
    # drawing separately, with zero kerf so the comparison uses nominal dimensions.
    plans = {}
    for name, (_, w, h, _, holes) in job["panels"].items():
        if holes is None:
            continue
        args = dict(lengthMm=w, widthMm=h, copies=1, holesMm=holes,
                    sheetLengthMm=job["sheet"][0], sheetWidthMm=job["sheet"][1],
                    kerfMm=0, gapMm=3, marginMm=5, speedMmS=25, pierceS=0.4, ifRevision=rev)
        reply = call(GRID, args)
        if not reply["pass"] or reply["pierces"] != 1 + len(holes):
            raise ValueError(f"Grid failed for {name}")
        plans[name] = dict(arguments=args, result=reply)
    return plans


def layout(server, args):
    params = dict(name=SHEET, arguments=args)
    rpc = dict(jsonrpc="2.0", id="sheet", method="tools/call", params=params)
    print(json.dumps(rpc), file=server.stdin, flush=True)
    reply = json.loads(server.stdout.readline())
    if reply.get("id") != "sheet" or "error" in reply or reply["result"].get("isError"):
        raise RuntimeError(reply)
    result = reply["result"]
    meta = result["structuredContent"]
    resource = result["content"][0]["resource"]
    dxf = base64.b64decode(resource["blob"], validate=True)
    if (resource["mimeType"] != "image/vnd.dxf" or len(dxf) != meta["bytes"]
            or dxf.splitlines().count(b"LWPOLYLINE") != meta["contourCount"]):
        raise ValueError("Incomplete DXF")
    return dxf, meta


def check_bores(dxf, meta, job):
    # Trace the revised panel's actual DXF cuts against independent drawing centres.
    p = next(item for item in meta["placements"] if item["part"] == job["target"])
    _, width, height, _, _ = job["panels"][p["part"]]
    ox, oy = p["originMm"]
    radius = job["drawing"]["diameterMm"] / 2
    lines = iter(dxf.decode("ascii").splitlines())
    paths = []
    active = False
    for code, value in zip(lines, lines, strict=True):
        if code.strip() == "0":
            active = value.strip() == "LWPOLYLINE"
            if active:
                paths.append([])
        elif active and code.strip() in ("10", "20"):
            paths[-1].append(float(value))
    rings = []
    for path in paths:
        points = list(zip(path[::2], path[1::2], strict=True))
        if len(points) < 3:
            raise ValueError("Invalid DXF contour")
        mids = [((a+c)/2, (b+d)/2) for (a, b), (c, d) in zip(points, points[1:] + points[:1])]
        rings.append(points + mids)
    peak = 0
    for x, y in job["drawing"]["centersMm"]:
        u, v = x + width/2, y + height/2
        if p["rotationDeg"] == 90:
            u, v = height - v, u
        center = [ox+u, oy+v]
        error = min(max(abs(math.dist(pt, center) - radius) for pt in ring) for ring in rings)
        if not error <= 0.05:
            raise ValueError("A cut misses the mounting pattern")
        peak = max(peak, error)
    return peak


def check_sheet(meta, job, rev):
    width, height = job["sheet"]
    expected = job["panels"]
    contours = sum(1 + row[3] for row in expected.values())
    if (meta["revision"] != rev or meta["sheetMm"] != job["sheet"]
            or not abs(meta["thicknessMm"] - job["thickness"]) < 0.01
            or meta["contourCount"] != contours or not 0 <= meta["maxErrorMm"] <= 0.05
            or sorted(p["part"] for p in meta["placements"]) != sorted(expected)):
        raise ValueError("Sheet disagrees with the revision or drawing")
    rectangles = []
    for p in meta["placements"]:
        plane, w, h, n, _ = expected[p["part"]]
        if p["rotationDeg"] == 90:
            w, h = h, w
        elif p["rotationDeg"] != 0:
            raise ValueError("Unexpected panel rotation")
        if p["plane"] != plane or p["holes"] != n or not math.dist(p["sizeMm"], [w, h]) < 0.01:
            raise ValueError(f"Wrong panel geometry for {p['part']}")
        x, y = p["originMm"]
        w, h = p["sizeMm"]
        if min(x, y, width-x-w, height-y-h) < 5 - 1e-6:
            raise ValueError("Margin too narrow")
        for left, bottom, right, top in rectangles:
            if max(x-right, y-top, left-x-w, bottom-y-h) < 3 - 1e-6:
                raise ValueError("Gap too narrow")
        rectangles.append((x, y, x+w, y+h))


def run(server, job, output, control):
    call, calls = record_calls(connect(server))
    scene = call("model_recipe", dict(steps=job["steps"]))["scene"]
    scene["name"] = job["name"]
    rev = call("load", dict(scene=scene, ifRevision=0))["revision"]
    seed = call("export", dict(format="glb", ifRevision=rev))
    target = job["target"]
    fixed = [p["name"] for p in scene["parts"] if p["name"] != target]
    pick = dict(scene=scene["name"], part=target, instruction=job["intent"],
                pointM=[0, 0, 0], pointSource="pickedSurface", lockParts=fixed)
    request = bind_viewer(call, pick, rev)
    files, summary, original = transfer(call, request, job["sources"], 0.2)
    if summary["holeCount"] != 4:
        raise ValueError("Expected four new holes")
    drift = locked_parts(call, dict(json=original, glb=seed),
                         dict(json=files["scene.json"], glb=files["model.glb"]), fixed)
    measured = verify_model(call, files["model.glb"], target, job["drawing"])
    rev = summary["revision"]
    ranked = call("discover_tools", dict(query="cut sheet", limit=5))["ranked"]
    tool = GRID if control else SHEET
    schema = call("discover_tools", dict(name=tool))["tool"]["inputSchema"]
    stats = dict(summary, tool=tool, lockedDriftMm=drift, requestedPanels=len(job["panels"]),
                 drawingPeakMm=measured["delivered"]["maxErrorMm"])
    stats["transferCalls"] = stats.pop("calls")
    if control:
        if "holesMm" not in schema["properties"]:
            raise ValueError("Expected the grid planner")
        plans = grid(call, job, rev)
        files["grid.json"] = pretty(plans).encode()
        stats.update(plannedPanels=len(plans), mixedSheets=0)
    else:
        args = dict(parts=list(job["panels"]), sheetMm=job["sheet"],
                    marginMm=5, gapMm=3, allowRotate=True, ifRevision=rev)
        if ranked[:1] != [SHEET] or not args.keys() <= schema["properties"].keys():
            raise ValueError(f"Missing sheet tool or arguments, found {ranked}")
        calls.append(SHEET)
        dxf, meta = layout(server, args)
        check_sheet(meta, job, rev)
        files.update({"sheet.json": pretty(meta).encode(), "sheet.dxf": dxf})
        stats.update(plannedPanels=len(meta["placements"]), mixedSheets=1,
                     dxfBorePeakMm=check_bores(dxf, meta, job),
                     contours=meta["contourCount"], sheetPeakMm=meta["maxErrorMm"])
    if call("export", dict(format="glb", ifRevision=rev)) != files["model.glb"]:
        raise ValueError("Layout changed the exported assembly")
    stats.update(layoutCalls=calls.count(tool), totalCalls=len(calls))
    comparison = dict(stats, ranked=ranked, toolCalls=calls, measurement=measured)
    files.update({"before.json": original, "before.glb": seed,
                  "comparison.json": pretty(comparison).encode()})
    output.mkdir()
    for name, data in files.items():
        (output / name).write_bytes(data)
    return stats


def main():
    parser = argparse.ArgumentParser(description=__doc__, allow_abbrev=False)
    parser.add_argument("feta", help="Feta executable")
    parser.add_argument("--control", action="store_true", help="Run the uniform grid planner")
    parser.add_argument("-o", "--output", type=Path, required=True, help="New output directory")
    args = parser.parse_args()
    results = {}
    try:
        args.output.mkdir(parents=True)
        for name, make in (("display", display), ("rail", rail)):
            with subprocess.Popen([args.feta, "mcp", "--compact"], encoding="utf-8",
                                  stdin=subprocess.PIPE, stdout=subprocess.PIPE) as server:
                results[name] = run(server, make(), args.output / name, args.control)
        print(pretty(results), end="")
    except (KeyError, OSError, RuntimeError, ValueError, TypeError, IndexError) as error:
        parser.error(str(error))


if __name__ == "__main__":
    main()
