"""Replay the agent's mounting decision on two LED cases and an upright bracket via MCP."""

import argparse
from hashlib import sha256
import json
import math
from pathlib import Path
import subprocess

import calibrate
import display_case
import fastener_cases as cases
from extend_part import bind_viewer
from intake import bounds
from surface import connect, measure_parts, pretty, read_object, record_calls


TOOL = "scene_fit_fasteners"


def plan(call, request, original, drawing, control, saved, refit):
    source = json.loads(original)
    fixed = [p["name"] for p in source["parts"]]
    if refit:
        targets = [drawing.panels[0], *drawing.hardware[::2]]
        fixed = [n for n in fixed if n not in targets]
    brief = drawing.pick(source["name"], fixed, refit)
    if (any(request[k] != v for k, v in brief.items())
            or request["sourceSha256"] != sha256(original).hexdigest()):
        raise ValueError("Expected the reviewed selection on this exact revision")
    ranked = call("discover_tools", dict(query="fit bolts", limit=4))["ranked"]
    if control:
        steps = cases.control(drawing)
    else:
        if TOOL not in ranked:
            raise ValueError(f"Could not discover {TOOL}")
        args = dict(parts=[request["part"], drawing.panels[1]], prefix="M4", diameterMm=4,
                    headDiameterMm=7, headHeightMm=4, nutAcrossFlatsMm=7, nutHeightMm=3.2,
                    stockLengthsMm=[20, 25, 30, 35, 40], minProtrusionMm=2, minClearanceMm=0.15)
        steps = [dict(op=TOOL, args=args)]
        if refit:
            args["replace"] = True
            steps.insert(0, dict(op="scene_extend", args=dict(parts=[request["part"]], byMm=3)))
    for op in sorted({step["op"] for step in steps}):
        fields = call("discover_tools", dict(name=op))["tool"]["inputSchema"]["properties"]
        if any(not s["args"].keys() <= fields.keys() for s in steps if s["op"] == op):
            raise ValueError(f"Missing {op} input fields")
    recipe = dict(lockParts=request["lockParts"], steps=steps)
    if saved is not None:
        replay = read_object(saved)
        if recipe != replay:
            raise ValueError("Saved fit recipe no longer matches the requested parts or stock")
        return ranked, replay
    return ranked, recipe


def verify_fit(fit, d):
    if (fit["count"] != len(d.centers) or not math.isclose(fit["gripMm"], d.grip)
            or fit["lengthMm"] != d.length or fit["minClearanceMm"] < 0.15
            or not math.isclose(fit["protrusionMm"], d.length - d.grip - 3.2)):
        raise ValueError("Unexpected fit or stock choice")
    for i, (joint, uv) in enumerate(zip(fit["joints"], d.centers, strict=True)):
        seat = [x / 1000 for x in d.point(uv)]
        if ([joint["bolt"], joint["nut"]] != d.hardware[i * 2:i * 2 + 2]
                or math.dist(joint["seatM"], seat) > 1e-8 or joint["axis"] != d.axis):
            raise ValueError("Unexpected fastener assignment")


def apply(call, recipe, revision, d, control, targets):
    job = dict(steps=[dict(op="model_recipe", args=recipe)], ifRevision=revision)
    preview = call("transaction", dict(job, dryRun=True))
    steps = preview["recipes"][0]["steps"]
    if (not preview["pass"] or preview["committed"] or any(s["bakedParts"] for s in steps)
            or sorted(preview["changedParts"]) != sorted(targets)):
        raise ValueError("Unexpected scope or lost editability")
    if not control:
        verify_fit(steps[-1]["fasteners"], d)
    result = call("transaction", job)
    if (not result["committed"] or result["revision"] != revision + 1
            or result["changedParts"] != preview["changedParts"]
            or result["recipes"] != preview["recipes"]):
        raise ValueError("Commit differs from preview")
    geometry = call("inspect_geometry", dict(parts=d.hardware, ifRevision=revision + 1))["parts"]
    if (sorted(p["part"] for p in geometry) != sorted(d.hardware)
            or any(not p["watertight"] or p["volumeM3"] <= 0 or p["topology"]["components"] != 1
                   for p in geometry)):
        raise ValueError("Expected closed, single-solid hardware")
    return calibrate.export(call, revision + 1), steps, geometry


def protrusions(call, glb, d):
    extents = bounds(call, glb, d.hardware)
    end, axis, sign = ("max", "y", 1) if d.vertical else ("min", "z", -1)
    values = []
    for bolt, nut in zip(d.hardware[::2], d.hardware[1::2], strict=True):
        extra = sign * 1000 * (extents[bolt, end, axis] - extents[nut, end, axis])
        if extra < 2 or abs(extra - (d.length - d.grip - 3.2)) > 0.05:
            raise ValueError("Export missed the protrusion requirement")
        values.append(extra)
    return values


def run(send, output, revision, d, control, saved=None, refit=False):
    call, calls = record_calls(send)
    before = calibrate.export(call, revision)
    source = json.loads(before["json"])
    picked = cases.CASE if refit else d
    targets = [d.panels[0], *d.hardware[::2]] if refit else d.hardware
    fixed = [p["name"] for p in source["parts"] if p["name"] not in targets]
    request = bind_viewer(call, picked.pick(source["name"], fixed, refit), revision)
    ranked, recipe = plan(call, request, before["json"], picked, control, saved, refit)
    after, steps, solids = apply(call, recipe, request["revision"], d, control, targets)
    drift = calibrate.locked_parts(call, before, after, fixed)
    checks = cases.drawing(d)
    walls = measure_parts(call, after["glb"], checks, grouped=True)
    extra = protrusions(call, after["glb"], d)
    if any(not w["pass"] for w in walls):
        raise ValueError("Export missed the panel, seat, shaft, head, tip or nut drawing")
    output.mkdir()
    files = {"seed.json": before["json"], "seed.glb": before["glb"], "request.json": request,
             "scene.json": after["json"], "model.glb": after["glb"], "recipe.json": recipe,
             "checks.json": dict(checks=checks)}
    for name, data in files.items():
        (output / name).write_bytes(data if isinstance(data, bytes) else pretty(data).encode())
    summary = dict(recipeSteps=len(steps), recipeBytes=len(json.dumps(recipe, separators=(",", ":")).encode()),
                   callsAfterLoad=len(calls), lockedParts=len(fixed), lockedDriftMm=drift,
                   lengthMm=d.length, packedProtrusionsMm=extra, replayed=saved is not None,
                   surfaceSamples=sum(w["pointCount"] for w in walls),
                   peakErrorMm=max(w["delivered"]["maxErrorMm"] for w in walls))
    report = dict(summary, control=control, discovery=ranked, steps=steps, geometry=solids, walls=walls, calls=calls)
    (output / "report.json").write_text(pretty(report), encoding="utf-8")
    print(pretty({output.name: summary}), end="", flush=True)
    return revision + 1, fixed


def unchanged_control(feta, root):
    # Separate trial. Replay the original literal geometry against the thicker bezel.
    # Even a successful transaction can leave a head buried inside a panel.
    output = root / "revised"
    with subprocess.Popen([feta, "mcp", "--compact"], encoding="utf8",
                          stdin=subprocess.PIPE, stdout=subprocess.PIPE) as server:
        call, calls = record_calls(connect(server))
        source = read_object(output / "seed.json")
        rev = call("load", dict(scene=source, ifRevision=0))["revision"]
        replay = calibrate.apply(call, read_object(root / "case/recipe.json"), rev)
        glb = call("export", dict(format="glb", ifRevision=replay["revision"]))
        rows = measure_parts(call, glb, cases.drawing(cases.REVISED), grouped=True)
        summary = dict(surfaceSamples=sum(w["pointCount"] for w in rows),
                       misses=sum(w["delivered"]["outsideTolerance"] for w in rows),
                       peakErrorMm=max(w["delivered"]["maxErrorMm"] for w in rows),
                       failedParts=[w["name"] for w in rows if not w["pass"]])
        (output / "replay.json").write_text(pretty(dict(summary, walls=rows, calls=calls)), encoding="utf-8")
        print(pretty({"unchangedControl": summary}), end="", flush=True)


def main():
    parser = argparse.ArgumentParser(description=__doc__, allow_abbrev=False)
    parser.add_argument("feta", help="Feta executable")
    parser.add_argument("--control", action="store_true", help="Recalculate each geometry step on the client")
    parser.add_argument("-o", "--output", required=True, type=Path)
    args = parser.parse_args()
    try:
        root = args.output
        root.mkdir(parents=True)
        with subprocess.Popen([args.feta, "mcp", "--compact"], encoding="utf8",
                              stdin=subprocess.PIPE, stdout=subprocess.PIPE) as server:
            send = connect(server)
            rev = calibrate.apply(send, display_case.design(), 0)["revision"]
            rev, fixed = run(send, root / "case", rev, cases.CASE, args.control)
            # Return to unbolted stock, approve a thicker bezel, then refit from that snapshot.
            rev = send("undo", dict(ifRevision=rev))["revision"]
            change = dict(op="scene_extend", args=dict(parts=["Bezel"], byMm=3))
            update = dict(steps=[change], lockParts=[p for p in fixed if p != "Bezel"])
            rev = calibrate.apply(send, update, rev)["revision"]
            saved = None if args.control else root / "case/recipe.json"
            rev, _ = run(send, root / "revised", rev, cases.REVISED, args.control, saved)
            rev = send("load", dict(scene=cases.bracket(), ifRevision=rev))["revision"]
            rev, _ = run(send, root / "bracket", rev, cases.BRACKET, args.control)
            if not args.control:
                scene = read_object(root / "case/scene.json")
                rev = send("load", dict(scene=scene, ifRevision=rev))["revision"]
                run(send, root / "refit", rev, cases.REVISED, False, refit=True)
                if (root / "refit/model.glb").read_bytes() != (root / "revised/model.glb").read_bytes():
                    raise ValueError("Refitting installed hardware differs from a fresh fit")
        if args.control:
            unchanged_control(args.feta, root)
    except (OSError, RuntimeError, ValueError, KeyError, TypeError, IndexError) as error:
        parser.error(str(error))


if __name__ == "__main__":
    main()
