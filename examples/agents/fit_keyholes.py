"""Headless wall-mount replay on a display, a selected revision and a key rack."""

import argparse
import base64
from hashlib import sha256
import json
import math
from pathlib import Path
import subprocess

import calibrate
import intake
import keyhole_cases as cases
from extend_part import bind_viewer
from fit_linkage import client
from surface import measure_parts, pretty, record_calls

TOOL = "scene_fit_keyholes"


def server(feta):
    return subprocess.Popen([feta, "mcp", "--compact"], encoding="utf-8",
                            stdin=subprocess.PIPE, stdout=subprocess.PIPE)


def nominal(feta, before, drawing, args):
    # Measure the uncorrected profile in a separate session. Relax only this
    # diagnostic's check threshold to keep the sub-clearance result visible.
    with server(feta) as child:
        call = client(child)
        rev = call("load", dict(scene=json.loads(before["json"]), ifRevision=0))["revision"]
        step, plan = cases.control(call, drawing, args, 0)
        applied = calibrate.apply(call, dict(steps=[step]), rev)
        plan["checks"][0]["min"] = .00001
        result = call("simulate_motion", dict(plan=plan, ifRevision=applied["revision"], includeModel=False))
        return minimum(result["report"])


def minimum(report):
    attempt, = report["attempts"]
    check, = [c for c in attempt["checks"] if c["kind"] == "clearance"]
    if (not report["pass"] or report["repaired"] or attempt["samples"] < 17
            or not check["pass"] or check["nearest"]["b"] not in cases.ANCHORS):
        raise ValueError("Expected a checked mounting path")
    return check["nearest"]["distance"] * 1000


def fit_report(data, drawing, drop):
    if data["panel"] != "Back" or data["dropMm"] != drop or data["clearanceMm"] != cases.GAP:
        raise ValueError("Unexpected fit")
    for name, (x, y, r, w), slot in zip(cases.ANCHORS, drawing, data["slots"], strict=True):
        if (slot["screw"] != name or not math.isclose(slot["headDiameterMm"], 2*r)
                or not math.isclose(slot["shankDiameterMm"], 2*w)
                or not math.isclose(slot["underHeadGapMm"], .5, abs_tol=.001)
                or math.dist(slot["seatM"], [x/1000, y/1000, .0015]) > 1e-6
                or math.dist(slot["entryM"], [x/1000, (y-drop)/1000, .0015]) > 1e-6):
            raise ValueError("Slot does not match the mounting drawing")
        for surface in [slot["native"], slot["packed"]]:
            if (surface["overlapMm"] < cases.OVERLAP or
                    any(not cases.GAP <= surface[k] <= cases.GAP+.05 for k in ("headGapMm", "shankGapMm"))):
                raise ValueError("Insufficient retaining lip or incorrect clearance")
    return data["motion"]


def apply(call, recipe, rev):
    job = dict(steps=[dict(op="model_recipe", args=recipe)], ifRevision=rev)
    preview = call("transaction", dict(job, dryRun=True))
    if not preview["pass"] or preview["committed"] or preview["changedParts"] != ["Back"]:
        raise ValueError("Unexpected preview")
    result = call("transaction", job)
    if (not result["committed"] or result["revision"] != rev+1 or result["changedParts"] != ["Back"]
            or result["recipes"] != preview["recipes"]):
        raise ValueError("Commit differs from preview")
    panel, = call("inspect_geometry", dict(parts=["Back"], ifRevision=rev+1))["parts"]
    if not panel["watertight"] or panel["topology"]["components"] != 1 or panel["volumeM3"] <= 0:
        raise ValueError("Expected a single solid")
    return calibrate.export(call, rev+1), result["recipes"][0]["steps"][0], panel


def verify_bores(before, after, previous):
    def holes(snapshot):
        panel, = [p for p in json.loads(snapshot["json"])["parts"] if p["name"] == "Back"]
        return panel["shape"].get("holes", [])

    old, new = holes(before), holes(after)
    stock = old[:-len(cases.ANCHORS)] if previous else old
    if len(new) != len(stock) + len(cases.ANCHORS) or new[:len(stock)] != stock:
        raise ValueError("Expected one slot per screw and unchanged existing bores")


def verify(call, revision, plan, after, drawing, drop):
    clip, meta = call("simulate_motion", dict(plan=plan, ifRevision=revision, includeModel=True))
    gap = minimum(meta["report"])
    if not cases.GAP <= gap <= cases.GAP + .05 or meta["revision"] != revision:
        raise ValueError("Unexpected motion clearance or revision")
    names = [p["name"] for p in json.loads(after["json"])["parts"]]
    reference = intake.bounds(call, after["glb"], names)
    checks = []
    for time, dy, dz in [(None, 0, 0), (0, drop, 10), (1, drop, 0), (2, 0, 0)]:
        model = after["glb"]
        if time is not None:
            model, _ = call("pose", dict(glbBase64=base64.b64encode(clip).decode(), time=time))
            pose = intake.bounds(call, model, names)
            for key, value in reference.items():
                part, _, axis = key
                offset = 0 if part in cases.ANCHORS else dict(x=0, y=dy, z=dz)[axis]
                if abs((pose[key]-value)*1000 - offset) > .01:
                    raise ValueError(f"Unexpected motion for {part} at {time} s")
        targets = cases.witnesses(drawing, drop, dy, dz)
        checks.extend(measure_parts(call, model, targets, grouped=True))
    if not all(item["pass"] for item in checks):
        raise ValueError("Packed walls disagree with the drawing")
    return clip, meta["report"], checks, gap


def run(send, options, scene, drawing, name, rev, drop, previous):
    call, calls = record_calls(send)
    before = calibrate.export(call, rev)
    brief = cases.intent(scene, drop, previous)
    request = bind_viewer(call, brief, rev)
    # Replay the agent's interpretation of these specific instructions.
    if (any(request[k] != v for k, v in brief.items())
            or request["sourceSha256"] != sha256(before["json"]).hexdigest()):
        raise ValueError("Instruction, selection or source changed")
    config = cases.settings(request, drop, previous)
    discovery = call("discover_tools", dict(query="keyhole", limit=5))["ranked"]
    if options.control:
        step, motion = cases.control(call, drawing, config, .01)
    else:
        if TOOL not in discovery:
            raise ValueError("Cannot discover keyhole fit")
        step = dict(op=TOOL, args=config)
    schema = call("discover_tools", dict(name=step["op"]))["tool"]["inputSchema"]
    if not step["args"].keys() <= schema["properties"].keys():
        raise ValueError("Missing arguments in schema")
    recipe = dict(steps=[step], lockParts=request["lockParts"])
    after, info, panel = apply(call, recipe, request["revision"])
    verify_bores(before, after, previous)
    drift = calibrate.locked_parts(call, before, after, recipe["lockParts"])
    if not options.control:
        motion = fit_report(info["keyholes"], drawing, drop)
    clip, report, checks, gap = verify(call, rev+1, motion, after, drawing, drop)
    points = step["args"].get("holes", [])
    summary = dict(callsAfterLoad=len(calls), recipeBytes=len(json.dumps(recipe, separators=(",", ":")).encode()),
                   suppliedVertices=sum(len(h.get("points_mm", [])) for h in points),
                   dropMm=drop, minMotionGapMm=gap, lockedParts=len(recipe["lockParts"]), lockedDriftMm=drift,
                   wallSamples=sum(c["pointCount"] for c in checks),
                   peakWallErrorMm=max(c["delivered"]["maxErrorMm"] for c in checks))
    if options.control:
        summary["nominalMotionGapMm"] = nominal(options.feta, before, drawing, config)
    output = options.output / name
    output.mkdir()
    review = dict(summary, calls=calls, discovery=discovery, step=info, panel=panel, motion=report, walls=checks)
    files = {"seed.json": before["json"], "seed.glb": before["glb"], "request.json": request,
             "recipe.json": recipe, "scene.json": after["json"], "model.glb": after["glb"],
             "motion.json": motion, "cycle.glb": clip, "report.json": review}
    for file, data in files.items():
        (output / file).write_bytes(data if isinstance(data, bytes) else pretty(data).encode())
    print(pretty({name: summary}), end="", flush=True)


def main():
    parser = argparse.ArgumentParser(description=__doc__, allow_abbrev=False)
    parser.add_argument("feta", help="Feta executable")
    parser.add_argument("--control", action="store_true", help="Rebuild the panel using stock profile sketches")
    parser.add_argument("-o", "--output", type=Path, required=True)
    options = parser.parse_args()
    try:
        options.output.mkdir(parents=True)
        for drawing, tasks in [(cases.DISPLAY, [("display", 14), ("revised", 20)]), (cases.RACK, [("rack", 16)])]:
            with server(options.feta) as child:
                call = client(child)
                scene = cases.seed(call, drawing)
                rev = call("load", dict(scene=scene, ifRevision=0))["revision"]
                previous = None
                for name, drop in tasks:
                    run(call, options, scene, drawing, name, rev, drop, previous)
                    previous = drop
                    rev += 1
    except (OSError, ValueError, RuntimeError, TypeError, KeyError, IndexError) as error:
        parser.error(str(error))


if __name__ == "__main__":
    main()
