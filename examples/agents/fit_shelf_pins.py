"""Replay a picked shelf installation and elevation change over headless MCP."""

import argparse
from hashlib import sha256
import json
import math
from pathlib import Path
import subprocess

import calibrate
import shelf_pin_cases as cases
from extend_part import bind_viewer
from intake import bounds
from surface import connect, measure_parts, pretty, record_calls

TOOL = "scene_fit_shelf_pins"


def plan(call, before, request, d, control, adjustment):
    move = adjustment is not None
    brief = d.pick(move)
    if (any(request[key] != value for key, value in brief.items())
            or sha256(before["json"]).hexdigest() != request["sourceSha256"]):
        raise ValueError("Unexpected instruction, selection or original stock")
    query = "move parts" if move else "shelf pins"
    ranked = call("discover_tools", dict(query=query, limit=5))["ranked"]
    if move:
        if "scene_translate" not in ranked:
            raise ValueError("Could not discover the shelf move")
        expected = dict(parts=request["targets"], offset=[0, 0.032, 0])
        if adjustment != dict(op="scene_translate", args=expected):
            raise ValueError("Unexpected shelf, pins or target elevation in the proposed move")
        steps = [adjustment]
    elif control:
        steps = cases.control(d)
    else:
        if TOOL not in ranked:
            raise ValueError("Could not discover shelf pin fitting")
        args = dict(parts=[request["part"], d.panels[1]], fromParts=d.shelves, prefix="Peg",
                    pinDiameterMm=5, clearanceMm=0.1, depthMm=10, projectionMm=10, insetMm=37,
                    offsetsMm=[-32, 0, 32], minWebMm=3)
        steps = [dict(op=TOOL, args=args)]
    for op in sorted({s["op"] for s in steps}):
        fields = call("discover_tools", dict(name=op))["tool"]["inputSchema"]["properties"]
        if any(not s["args"].keys() <= fields.keys() for s in steps if s["op"] == op):
            raise ValueError(f"Missing {op} fields")
    return dict(steps=steps, lockParts=request["lockParts"]), ranked


def adjustment_for(d, steps, control):
    move = d.pick(True)
    if control:
        return dict(op="scene_translate", args=dict(parts=move["targets"], offset=[0, 0.032, 0]))
    step, = steps
    if sorted(step["bakedParts"]) != sorted(d.panels):
        raise ValueError("Expected only the drilled sides to become meshes")
    fit = step["shelfPins"]
    remaining = list(fit["bores"])
    for panel, side, row, shelf, level, pin in d.seats():
        for dy in (-32, 0, 32):
            mouth = d.xyz(side * d.inside, level + dy, row)
            floor = d.xyz(side * (d.inside + 10), level + dy, row)
            hole, = [b for b in remaining if b["panel"] == panel and b["shelf"] == shelf
                     and b["offsetMm"] == dy and math.dist(b["centerMm"], mouth) < 0.001]
            if hole["pin"] != (None if dy else pin) or math.dist(hole["floorMm"], floor) > 0.001:
                raise ValueError("Mismatched drill floor or pin")
            if not dy and not all(0.1 <= hole[k] <= 0.15 for k in ("gapMm", "packedGapMm")):
                raise ValueError("Insufficient or excessive pin clearance")
            remaining.remove(hole)
    if abs(fit["boreDiameterMm"] - 5.2) > 0.01 or abs(fit["pinLengthMm"] - 20) > 0.001:
        raise ValueError("Unexpected specified hole diameter or pin length")
    if remaining:
        raise ValueError("Unexpected spare holes")
    change, = [a["step"] for a in fit["adjustments"]
               if a["shelf"] == move["part"] and a["offsetMm"] == 32]
    return change


def apply(call, recipe, request):
    revision = request["revision"]
    job = dict(ifRevision=revision, steps=[dict(op="model_recipe", args=recipe)])
    preview = call("transaction", dict(job, dryRun=True))
    if (preview["committed"] or not preview["pass"]
            or sorted(preview["changedParts"]) != sorted(request["targets"])):
        raise ValueError("Unexpected preview or scope")
    result = call("transaction", job)
    if (not result["committed"] or result["revision"] != revision + 1
            or preview["recipes"] != result["recipes"]
            or preview["changedParts"] != result["changedParts"]):
        raise ValueError("Applied changes differ from preview")
    solids = call("inspect_geometry", dict(parts=request["targets"], ifRevision=revision + 1))["parts"]
    if (sorted(s["part"] for s in solids) != sorted(request["targets"])
            or any(not s["watertight"] or s["topology"]["components"] != 1
                   or s["volumeM3"] <= 0 for s in solids)):
        raise ValueError("Expected one closed solid per selected part")
    return calibrate.export(call, revision + 1), result["recipes"][0]["steps"]


def elevation(call, before, after, request):
    # A fresh audit of both GLBs checks all six extrema of the five moved parts.
    names = request["targets"] + request["lockParts"]
    a, b = (bounds(call, model["glb"], names) for model in (before, after))
    error = max(abs(1000 * (b[k] - a[k]) - (32 if k[2] == "y" else 0))
                for k in a if k[0] in request["targets"])
    if error > 0.001:
        raise ValueError("GLB missed the requested shelf and pin displacement")
    return error


def run(send, d, output, revision, control, adjustment=None):
    move = adjustment is not None
    call, calls = record_calls(send)
    before = calibrate.export(call, revision)
    request = bind_viewer(call, d.pick(move), revision)
    recipe, ranked = plan(call, before, request, d, control, adjustment)
    after, steps = apply(call, recipe, request)
    drift = calibrate.locked_parts(call, before, after, request["lockParts"])
    displacement_error = elevation(call, before, after, request) if move else None
    walls, floors = cases.witnesses(d, move)
    inspected = measure_parts(call, after["glb"], walls, grouped=True)
    depths = measure_parts(call, after["glb"], floors, grouped=True)
    misses = sum(row["delivered"]["outsideTolerance"] for row in depths)
    count = sum(row["pointCount"] for row in depths)
    if any(not row["pass"] for row in inspected) or misses != (count if control else 0):
        raise ValueError("Unexpected bore, support or shelf geometry in the GLB")
    change = None if move else adjustment_for(d, steps, control)
    output.mkdir()
    summary = dict(recipeSteps=len(steps), recipeBytes=len(json.dumps(recipe, separators=(",", ":")).encode()),
                   callsAfterLoad=len(calls), lockedParts=len(request["lockParts"]), lockedDriftMm=drift,
                   peakDisplacementErrorMm=displacement_error, floorSamples=count, missingFloors=misses,
                   surfaceSamples=sum(row["pointCount"] for row in inspected),
                   peakSurfaceErrorMm=max(row["delivered"]["maxErrorMm"] for row in inspected))
    summary["peakFloorErrorMm"] = max(row["delivered"]["maxErrorMm"] for row in depths)
    if not (control or move):
        fitted = [b for b in steps[0]["shelfPins"]["bores"] if b["pin"] is not None]
        summary["minPackedGapMm"] = min(b["packedGapMm"] for b in fitted)
    report = dict(summary, calls=calls, control=control, discovery=ranked,
                  steps=steps, surfaces=inspected, floors=depths)
    files = {"request.json": request, "seed.json": before["json"], "recipe.json": recipe,
             "scene.json": after["json"], "model.glb": after["glb"], "report.json": report}
    for name, value in files.items():
        (output / name).write_bytes(value if isinstance(value, bytes) else pretty(value).encode())
    print(pretty({output.name: summary}), end="", flush=True)
    return revision + 1, change


def main():
    parser = argparse.ArgumentParser(description=__doc__, allow_abbrev=False)
    parser.add_argument("feta", help="Feta executable")
    parser.add_argument("--control", action="store_true", help="Use through holes and explicit pin placements")
    parser.add_argument("-o", "--output", required=True, type=Path)
    opts = parser.parse_args()
    try:
        opts.output.mkdir(parents=True)
        for name, drawing in [("bookcase", cases.cabinet()), ("stand", cases.stand())]:
            with subprocess.Popen([opts.feta, "mcp", "--compact"], stdin=subprocess.PIPE,
                                  stdout=subprocess.PIPE, encoding="utf-8") as server:
                call = connect(server)
                rev = call("load", dict(scene=drawing.scene, ifRevision=0))["revision"]
                rev, move = run(call, drawing, opts.output / name, rev, opts.control)
                run(call, drawing, opts.output / (name + "-raised"), rev, opts.control, move)
    except (OSError, RuntimeError, ValueError, TypeError, KeyError, IndexError) as error:
        parser.error(str(error))


if __name__ == "__main__":
    main()
