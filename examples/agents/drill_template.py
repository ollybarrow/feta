"""Replay two selected-part requests from blank panels to verified GLBs and paper."""

import argparse
import base64
import json
import math
from pathlib import Path
import subprocess

from calibrate import locked_parts
from display_case import POSTS, design, rect
from extend_part import bind_viewer
from surface import connect, measure_parts, pretty, read_object, record_calls
from transfer_holes import transfer


def display(call):
    scene = call("model_recipe", design())["scene"]
    scene["name"] = "Beacon display"
    for part in scene["parts"]:
        shape = part["shape"]
        if part["name"] in POSTS:
            shape["origin"][0] += math.copysign(0.004, shape["origin"][0])
        elif part["name"] == "Back":
            for hole in shape["holes"]:
                hole["center"][0] += math.copysign(0.004, hole["center"][0])
        elif part["name"] == "Bezel":
            # Shift the sketch frame without moving the stock or display opening.
            shape["holes"] = [c for c in shape["holes"] if c["type"] != "circle"]
            shape["origin"][0] = 0.007
            for contour in [shape["profile"], *shape["holes"]]:
                contour["center"][0] = -0.007
    intent = ("Match this bezel to all four posts with 0.2 mm extra radius. "
              "Give me a full-size drilling template and keep everything else fixed.")
    drawing = dict(sizeMm=[160, 82], zMm=[21, 23.5], diameterMm=4.8,
                   centersMm=[[-61, -30], [61, -30], [61, 30], [-61, 30]])
    return scene, "Bezel", list(POSTS), [0.023, 0.031, 0.0235], intent, drawing


def rail(call):
    def plate(name, x, z, depth, profile, centers):
        holes = [dict(type="circle", radius_mm=3, center_mm=c) for c in centers]
        args = dict(name=name, origin_mm=[x, 0, z], distance_mm=depth, profile=profile, holes=holes)
        return dict(op="extrude_profile", args=args)

    steps = [
        plate("Backing", 0, -5, 5, rect(440, 80, 6), []),
        plate("Left rail", -110, 0, 8, rect(206, 68, 5), [[-84, -24], [-22, 19]]),
        plate("Right rail", 110, 8, -8, rect(206, 68, 5), [[-98, -13], [76, 22]]),
    ]
    scene = call("model_recipe", dict(steps=steps))["scene"]
    scene["name"] = "Offset rail"
    intent = ("Match this backing to both rails with 0.2 mm extra radius. "
              "Keep both rails fixed and give me a full-size drilling template on A4.")
    drawing = dict(sizeMm=[440, 80], zMm=[-5, 0], diameterMm=6.4,
                   centersMm=[[-194, -24], [-132, 19], [12, -13], [186, 22]])
    return scene, "Backing", ["Left rail", "Right rail"], [0, 0, 0], intent, drawing


def paper(server, name, args):
    # Keep both the file resource and its measurement metadata on this connection.
    params = dict(name=name, arguments=args)
    rpc = dict(jsonrpc="2.0", id="paper", method="tools/call", params=params)
    print(json.dumps(rpc), file=server.stdin, flush=True)
    reply = json.loads(server.stdout.readline())
    if reply.get("id") != "paper" or "error" in reply or reply["result"].get("isError"):
        raise RuntimeError(reply)
    result = reply["result"]
    meta = result["structuredContent"]
    resource = result["content"][0]["resource"]
    pdf = base64.b64decode(resource["blob"], validate=True)
    if (resource["mimeType"] != "application/pdf" or not pdf.startswith(b"%PDF-")
            or len(pdf) != meta["bytes"]):
        raise ValueError("Invalid or incomplete PDF")
    return pdf, meta


def verify_model(call, glb, target, drawing):
    # Independent drawing dimensions, sampled on each actual GLB bore wall.
    bottom, top = drawing["zMm"]
    radius = drawing["diameterMm"] / 2
    angles = [math.tau * (i + 0.5)/96 for i in range(96)]
    points = [[x + radius*math.cos(a), y + radius*math.sin(a), bottom + f*(top-bottom)]
              for x, y in drawing["centersMm"] for f in (0.1, 0.5, 0.9) for a in angles]
    check = dict(name=target, unit="mm", tolerance=0.05, points=points)
    row, = measure_parts(call, glb, [check], grouped=True)
    if not row["pass"]:
        raise ValueError("Reopened GLB misses the drawing")
    return row


def verify_layout(meta, target, rev, drawing):
    w, h = drawing["sizeMm"]
    z = sum(drawing["zMm"]) / 2
    if (meta["part"] != target or meta["revision"] != rev or meta["scale"] != 1
            or sorted(meta["pageSizeMm"]) != [210, 297]
            or not math.dist(meta["panelSizeMm"], [w, h]) <= 0.01
            or len(meta["tiles"]) != (2 if w > 297 else 1)):
        raise ValueError("Unexpected template, revision or tiling")
    holes = sorted(meta["holes"], key=lambda hole: [round(v, 6) for v in hole["centerM"]])
    for (x, y), hole in zip(sorted(drawing["centersMm"]), holes, strict=True):
        if (not math.dist(hole["sheetMm"], [x + w/2, y + h/2]) <= 0.01
                or not math.dist(hole["centerM"], [x/1000, y/1000, z/1000]) <= 1e-5
                or not abs(hole["diameterMm"] - drawing["diameterMm"]) <= 0.01):
            raise ValueError("Template disagrees with the drawing")
        u, v = hole["sheetMm"]
        width, height = meta["pageSizeMm"]
        if not any(5 < u + dx < width - 5 and 5 < v + dy < height - 5
                   for dx, dy in (tile["offsetMm"] for tile in meta["tiles"])):
            raise ValueError("Uncovered drilling mark")


def run(server, make, output, control, pick_path):
    call, calls = record_calls(connect(server))
    scene, target, sources, point, intent, drawing = make(call)
    rev = call("load", dict(scene=scene, ifRevision=0))["revision"]
    seed = call("export", dict(format="glb", ifRevision=rev))
    fixed = [part["name"] for part in scene["parts"] if part["name"] != target]
    pick = dict(scene=scene["name"], part=target, instruction=intent, pointM=point,
                pointSource="pickedSurface", lockParts=fixed)
    if pick_path:
        pick = read_object(pick_path)
        if pick["part"] != target or pick["instruction"] != intent:
            raise ValueError("Unexpected benchmark request")
    request = bind_viewer(call, pick, rev)
    files, summary, original = transfer(call, request, sources, 0.2)
    if summary["holeCount"] != len(drawing["centersMm"]):
        raise ValueError("Unexpected hole count")
    drift = locked_parts(call, dict(json=original, glb=seed),
                         dict(json=files["scene.json"], glb=files["model.glb"]), fixed)
    model = verify_model(call, files["model.glb"], target, drawing)
    rev = summary["revision"]
    ranked = call("discover_tools", dict(query="drill template", limit=5))["ranked"]
    if control:
        tool = "section_view"
        args = dict(parts=[target], view="front", sectionMm=sum(drawing["zMm"])/2,
                    format="pdf", ifRevision=rev)
    else:
        tool = "drill_template"
        args = dict(part=target, paper="A4", ifRevision=rev)
        if ranked[:1] != [tool]:
            raise ValueError(f"Unexpected discovery ranking {ranked}")
    schema = call("discover_tools", dict(name=tool))["tool"]["inputSchema"]
    if not args.keys() <= schema["properties"].keys():
        raise ValueError(f"Incomplete {tool} schema")
    calls.append(tool)
    pdf, meta = paper(server, tool, args)
    comparison = dict(ranked=ranked, toolCalls=calls, arguments=args, measurement=model)
    if not control:
        verify_layout(meta, target, rev, drawing)
        row, = measure_parts(call, files["model.glb"], [meta["check"]], grouped=True)
        if not row["pass"] or row["name"] != target:
            raise ValueError("Reopened GLB misses the template")
        comparison["templateMeasurement"] = row
    result = dict(summary, tool=tool, totalCalls=len(calls), lockedDriftMm=drift,
                  drawingPeakMm=model["delivered"]["maxErrorMm"],
                  pages=1 if control else len(meta["tiles"]))
    files.update({"template.pdf": pdf, "seed.json": original, "seed.glb": seed})
    comparison.update(result)
    output.mkdir()
    for name, data in files.items():
        (output / name).write_bytes(data)
    reports = dict(metadata=meta, drawing=drawing, comparison=comparison, pick=pick)
    for name, data in reports.items():
        (output / f"{name}.json").write_text(pretty(data), encoding="utf-8")
    print(pretty(result), end="")


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("feta", help="Feta executable")
    parser.add_argument("--control", action="store_true", help="Use the fitted section PDF")
    parser.add_argument("--display-pick", type=Path, help="Fresh viewer request on the display seed")
    parser.add_argument("-o", "--output", required=True, type=Path, help="New output directory")
    args = parser.parse_args()
    try:
        args.output.mkdir(parents=True, exist_ok=False)
        for name, make, pick in [("display", display, args.display_pick), ("rail", rail, None)]:
            with subprocess.Popen([args.feta, "mcp", "--compact"], encoding="utf-8",
                                  stdin=subprocess.PIPE, stdout=subprocess.PIPE) as server:
                run(server, make, args.output / name, args.control, pick)
    except (OSError, RuntimeError, KeyError, ValueError) as error:
        parser.error(str(error))


if __name__ == "__main__":
    main()
