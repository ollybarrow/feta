"""Fit, revise and audit an eccentric gear and rocker over headless MCP."""

import argparse
import base64
from hashlib import sha256
import json
import math
from pathlib import Path
import subprocess

import calibrate
from extend_part import bind_viewer
from fit_linkage import client
from geared_rocker_cases import frame, TOOL
from linkage_cases import lengths
from span_gap import minimum
from surface import measure_parts, pretty, record_calls


def plan(call, before, request, drawing, swing, revise, control):
    # Replay the mapping from the two known briefs to agent decisions.
    brief = drawing.brief(swing, revise, control)
    if (any(request[k] != v for k, v in brief.items())
            or request["sourceSha256"] != sha256(before["json"]).hexdigest()):
        raise ValueError("Expected a reviewed pick on the original scene")
    ranked = call("discover_tools", dict(query="geared rocker", limit=5))["ranked"]
    if not control and TOOL not in ranked:
        raise ValueError(f"Could not discover {TOOL}")
    dims = lengths(math.hypot(*drawing.span), swing)
    steps = drawing.steps(dims, swing, revise, control)
    for step in steps:
        tool = call("discover_tools", dict(name=step["op"]))["tool"]
        if not step["args"].keys() <= tool["inputSchema"]["properties"].keys():
            raise ValueError(f"Missing {step['op']} fields")
    return ranked, dims, dict(steps=steps, lockParts=request["lockParts"])


def apply(call, recipe, request):
    rev = request["revision"]
    targets = request["targets"]
    job = dict(steps=[dict(op="model_recipe", args=recipe)], ifRevision=rev)
    preview = call("transaction", dict(job, dryRun=True))
    if not preview["pass"] or preview["committed"] or sorted(preview["changedParts"]) != sorted(targets):
        raise ValueError(f"Unexpected preview scope {preview['changedParts']}")
    result = call("transaction", job)
    if (not result["committed"] or result["revision"] != rev+1 or preview["recipes"] != result["recipes"]
            or result["changedParts"] != preview["changedParts"]):
        raise ValueError("Commit differs from preview")
    solids = call("inspect_geometry", dict(parts=targets, ifRevision=rev+1))["parts"]
    if (sorted(p["part"] for p in solids) != sorted(targets)
            or any(not p["watertight"] or p["volumeM3"] <= 0 or p["topology"]["components"] != 1
                   for p in solids)):
        raise ValueError("Expected one closed solid per changed part")
    return calibrate.export(call, rev+1), result["recipes"][0]["steps"], solids


def simulate(call, revision, motion, swing, teeth):
    clip, meta = call("simulate_motion", dict(plan=motion, includeModel=True, ifRevision=revision))
    report = meta["report"]
    attempt, = report["attempts"]
    joints = {j["joint"]: j["span"] for j in attempt["joints"]}
    # Slow the same motion 4x to probe between authored keys without changing drives.
    slow = dict(motion, duration=motion["duration"]*4, joints=[
        dict(j, keys=[[4*t, a] for t, a in j["keys"]]) if "keys" in j else j for j in motion["joints"]])
    study = call("simulate_motion", dict(plan=slow, includeModel=False, ifRevision=revision))["report"]
    dense, = study["attempts"]
    check, = [c for c in dense["checks"] if c["kind"] == "attachment"]
    if (not report["pass"] or report["repaired"] or meta["revision"] != revision or attempt["samples"] < 241
            or not study["pass"] or study["repaired"] or dense["samples"] < 961
            or not math.isclose(joints["driver"], 360*teeth[1]/teeth[0])
            or not math.isclose(joints["crank"], 360) or abs(joints["rocker"] - swing) > 0.05
            or not 0 <= check["distance"] <= 0.00005):
        raise ValueError("Cycle misses the drive ratio, swing or closure")
    return clip, report, dense, joints, 1000 * check["distance"]


def verify(call, drawing, dims, model, clip, control):
    checks = []
    for time, witnesses in drawing.drawings(dims):
        if time:
            model, _ = call("pose", dict(glbBase64=base64.b64encode(clip).decode(), time=time))
        measured = measure_parts(call, model, witnesses, grouped=True)
        for row in measured:
            # The control wheel has no eccentric hole for its moving stud.
            expected = 16 if control and row["name"] == "Follower" else 0
            delivered = row["delivered"]
            if (delivered["outsideTolerance"] != expected or
                    (expected and not 16 <= delivered["worst"]["index"] < 32)):
                raise ValueError(f"Unexpected {row['name']} wall geometry at {time:g} s")
        checks.extend(measured)
    return checks


def run(send, output, drawing, rev, swing, revise, control):
    call, calls = record_calls(send)
    before = calibrate.export(call, rev)
    request = bind_viewer(call, drawing.brief(swing, revise, control), rev)
    ranked, dims, recipe = plan(call, before, request, drawing, swing, revise, control)
    after, steps, solids = apply(call, recipe, request)
    drift = calibrate.locked_parts(call, before, after, request["lockParts"])
    gap = minimum(call, dict(a="Follower", b="Crank stud", ifRevision=rev+1), after["glb"])[0]
    if control:
        motion = drawing.control_motion(steps)
        overlap = minimum(call, dict(a="Follower", b="Crank", ifRevision=rev+1), after["glb"])[0]
        if max(overlap, gap) > 1e-6:
            raise ValueError("Expected the original crank and stud to intersect the wheel")
    else:
        fit = steps[0]["gearedRocker"]
        if (steps[0]["bakedParts"] or not 0.2 <= gap <= 0.25 or fit["gears"]["packedGapMm"] < 0.05
                or any(not math.isclose(fit[k], v, abs_tol=1e-6) for k, v in dict(dims, swingDeg=swing).items())):
            raise ValueError("Unexpected crank radius, clearance or mesh")
        motion = fit["motion"]
    clip, report, dense, joints, miss = simulate(call, rev+1, motion, swing, drawing.teeth)
    walls = verify(call, drawing, dims, after["glb"], clip, control)
    if not control and miss > fit["maxClosureMm"] + 1e-8:
        raise ValueError("Rod closure error above reported bound")
    summary = dict(recipeSteps=len(steps), callsAfterLoad=len(calls), crankMm=dims["crankMm"],
                   lockedDriftMm=drift, studGapMm=gap, driverTurns=joints["driver"]/360,
                   swingDeg=joints["rocker"], sampledMissMm=miss, slowSamples=dense["samples"],
                   wallSamples=sum(r["pointCount"] for r in walls),
                   misses=sum(r["delivered"]["outsideTolerance"] for r in walls),
                   peakWallErrorMm=max(r["delivered"]["maxErrorMm"] for r in walls))
    if control:
        summary["crankToWheelGapMm"] = overlap
    details = dict(summary, control=control, discovery=ranked, steps=steps, geometry=solids,
                   calls=calls, motion=report, slow=dense, walls=walls)
    output.mkdir()
    files = {"seed.json": before["json"], "request.json": request, "recipe.json": recipe,
             "scene.json": after["json"], "model.glb": after["glb"], "motion.json": motion,
             "cycle.glb": clip, "report.json": details}
    for name, data in files.items():
        (output / name).write_bytes(data if isinstance(data, bytes) else pretty(data).encode())
    print(pretty({output.name: summary}), end="", flush=True)


def main():
    parser = argparse.ArgumentParser(description=__doc__, allow_abbrev=False)
    parser.add_argument("feta", help="Feta executable")
    parser.add_argument("--control", action="store_true", help="Show interference with separate gears and linkage")
    parser.add_argument("-o", "--output", type=Path, required=True)
    args = parser.parse_args()
    try:
        args.output.mkdir(parents=True)
        for pump, designs in [(False, [("toy", 45), ("revised", 60)]), (True, [("pump", 45)])]:
            with subprocess.Popen([args.feta, "mcp", "--compact"], encoding="utf-8",
                                  stdin=subprocess.PIPE, stdout=subprocess.PIPE) as server:
                send = client(server)
                drawing = frame(pump)
                rev = send("load", dict(scene=drawing.scene, ifRevision=0))["revision"]
                for i, (name, swing) in enumerate(designs):
                    run(send, args.output / name, drawing, rev+i, swing, bool(i), args.control)
    except (OSError, ValueError, RuntimeError, TypeError, KeyError, IndexError) as error:
        parser.error(str(error))


if __name__ == "__main__":
    main()
