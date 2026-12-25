"""Fit, revise and replay a spur pair on two fixed frames via compact MCP."""

import argparse
from hashlib import sha256
import json
import math
from pathlib import Path
import subprocess

import calibrate
import gear_cases as cases
from extend_part import bind_viewer
from gear_cases import FIXED, GEARS, PINS
from span_gap import minimum
from surface import connect, measure_parts, pretty, record_calls


TOOL = "scene_fit_gears"


def plan(call, request, before, brief, centers, teeth, replace, control):
    if (any(request[k] != v for k, v in brief.items())
            or request["sourceSha256"] != sha256(before["json"]).hexdigest()):
        raise ValueError("Expected a reviewed pick on the same scene")
    ranked = call("discover_tools", dict(query="gear pair", limit=4))["ranked"]
    op = "extrude_profile" if control else TOOL
    fields = call("discover_tools", dict(name=op))["tool"]["inputSchema"]["properties"]
    if control:
        steps = cases.control(call, centers, teeth, replace)
    else:
        if TOOL not in ranked:
            raise ValueError(f"Could not discover {TOOL}")
        args = dict(names=request["targets"], parts=[request["part"], PINS[1]], driverTeeth=teeth[0],
                    drivenTeeth=teeth[1], faceWidthMm=6, boreClearanceMm=0.2, backlashMm=0.2, replace=replace)
        steps = [dict(op=TOOL, args=args)]
    if not all(step["args"].keys() <= fields.keys() for step in steps):
        raise ValueError(f"Missing {op} input fields")
    return ranked, dict(lockParts=request["lockParts"], steps=steps)


def apply(call, recipe, revision):
    job = dict(steps=[dict(op="model_recipe", args=recipe)], ifRevision=revision)
    preview = call("transaction", dict(job, dryRun=True))
    if (not preview["pass"] or preview["committed"]
            or sorted(preview["changedParts"]) != sorted(GEARS)):
        raise ValueError("Preview changed unexpected parts")
    actual = call("transaction", job)
    if (not actual["committed"] or actual["revision"] != revision + 1
            or actual["changedParts"] != preview["changedParts"]
            or actual["recipes"] != preview["recipes"]):
        raise ValueError("Commit differs from preview")
    geometry = call("inspect_geometry", dict(parts=GEARS, ifRevision=revision + 1))["parts"]
    if (sorted(g["part"] for g in geometry) != sorted(GEARS)
            or any(not g["watertight"] or g["volumeM3"] <= 0 or g["topology"]["components"] != 1
                   for g in geometry)):
        raise ValueError("Expected two single closed solids")
    return calibrate.export(call, revision + 1), actual["recipes"][0]["steps"], geometry


def review(feta, output, motion, expected, control):
    driver, follower = motion["joints"]
    for joint, reference in zip(motion["joints"], expected["joints"], strict=True):
        if (joint["axis"] != reference["axis"] or joint["parts"] not in (
                reference["parts"], ["part:" + reference["parts"][0]])
                or math.dist(joint["pivot"], reference["pivot"]) > 1e-8):
            raise ValueError("Motion axes or assignment differ from the frame drawing")
    if (len(driver["keys"]) != 2 or driver["keys"][0] != [0, 0]
            or math.dist(driver["keys"][1], expected["joints"][0]["keys"][1]) > 1e-8
            or not math.isclose(follower["drive"]["ratio"], expected["joints"][1]["drive"]["ratio"])
            or driver["id"] != follower["drive"]["joint"]):
        raise ValueError("Unexpected pitch or coupling")
    subprocess.run([feta, "review-motion", output / "model.glb", output / "motion.json",
                    "-o", output / "review"], check=True, stdout=subprocess.DEVNULL)
    report = json.loads((output / "review/report.json").read_bytes())
    track, = report["tracks"]
    samples = track["samples"]
    if (len(samples) != 17 or report["times"] != [i / 16 for i in range(17)]
            or not math.isclose(track["min"], 0.00005)
            or any({s["a"], s["b"]} != set(GEARS) or not math.isfinite(s["distance"]) for s in samples)):
        raise ValueError("Expected 17 measured gear clearances at 0.05 mm")
    passed = sum(s["distance"] >= 0.00005 for s in samples)
    if not control and (not report["clearancePass"] or passed != len(samples)):
        raise ValueError("Exported pair misses the running clearance")
    return passed, 1000 * min(s["distance"] for s in samples)


def run(send, feta, output, scene, revision, teeth, centers, control):
    call, calls = record_calls(send)
    before = calibrate.export(call, revision)
    existing = {part["name"] for part in json.loads(before["json"])["parts"]}
    replace = set(GEARS) <= existing
    if existing != set(FIXED + (GEARS if replace else [])):
        raise ValueError("Expected the pinned base or its fitted pair")
    brief = cases.intent(scene, teeth, replace)
    request = bind_viewer(call, brief, revision)
    ranked, recipe = plan(call, request, before, brief, centers, teeth, replace, control)
    after, steps, solids = apply(call, recipe, request["revision"])
    drift = calibrate.locked_parts(call, before, after, FIXED)
    bores = [minimum(call, dict(a=g, b=p, ifRevision=revision + 1), after["glb"])[0]
             for g, p in zip(GEARS, PINS)]
    drawing = cases.drawing(centers, teeth)
    walls = measure_parts(call, after["glb"], drawing, grouped=True)
    if any(not 0.2 <= gap <= 0.25 for gap in bores) or not all(r["pass"] for r in walls):
        raise ValueError("Unexpected bore fit, tip or root in the delivered GLB")
    expected = cases.cycle(centers, teeth)
    motion = expected if control else steps[0]["gears"]["motion"]
    output.mkdir()
    files = {"seed.json": before["json"], "seed.glb": before["glb"], "request.json": request,
             "scene.json": after["json"], "model.glb": after["glb"], "motion.json": motion,
             "recipe.json": recipe, "checks.json": dict(checks=drawing)}
    for name, data in files.items():
        (output / name).write_bytes(data if isinstance(data, bytes) else pretty(data).encode())
    passed, gap = review(feta, output, motion, expected, control)
    if not control:
        pair = steps[0]["gears"]
        if (steps[0]["bakedParts"] or [w["teeth"] for w in pair["wheels"]] != list(teeth)
                or pair["sampleCount"] != 17 or pair["nativeGapMm"] < 0.05
                or not math.isclose(pair["packedGapMm"], gap, abs_tol=1e-5)):
            raise ValueError("Unexpected gear report or exported gap")
    summary = dict(recipeSteps=len(steps), recipeBytes=len(json.dumps(recipe, separators=(",", ":")).encode()),
                   callsAfterLoad=len(calls), lockedDriftMm=drift, boreGapsMm=bores,
                   wallSamples=sum(r["pointCount"] for r in walls),
                   peakErrorMm=max(r["delivered"]["maxErrorMm"] for r in walls),
                   passedPoses=passed, minimumGapMm=gap)
    report = dict(summary, control=control, discovery=ranked, steps=steps, geometry=solids, walls=walls, calls=calls)
    (output / "report.json").write_text(pretty(report), encoding="utf-8")
    print(pretty({output.name: summary}), end="", flush=True)


def main():
    parser = argparse.ArgumentParser(description=__doc__, allow_abbrev=False)
    parser.add_argument("feta", help="Feta executable")
    parser.add_argument("--control", action="store_true", help="Phase two stock profiles on the client")
    parser.add_argument("-o", "--output", type=Path, required=True)
    args = parser.parse_args()
    try:
        args.output.mkdir(parents=True)
        toy = [("toy", (20, 40)), ("revised", (24, 36))]
        for winch, designs in [(False, toy), (True, [("winch", (20, 30))])]:
            with subprocess.Popen([args.feta, "mcp", "--compact"], encoding="utf-8",
                                  stdin=subprocess.PIPE, stdout=subprocess.PIPE) as server:
                send = connect(server)
                scene = cases.seed(winch)
                rev = send("load", dict(scene=scene, ifRevision=0))["revision"]
                for name, teeth in designs:
                    run(send, args.feta, args.output / name, scene, rev, teeth, cases.layout(winch), args.control)
                    rev += 1
    except (OSError, RuntimeError, ValueError, KeyError, TypeError, IndexError, subprocess.CalledProcessError) as error:
        parser.error(str(error))


if __name__ == "__main__":
    main()
