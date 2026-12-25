"""Replay a push-toy linkage, a selected rocker revision and an inclined winch via MCP."""

import argparse
import base64
from hashlib import sha256
import json
import math
from pathlib import Path
import subprocess

import calibrate
import linkage_cases as cases
from extend_part import bind_viewer
from gear_cases import FIXED, PINS, layout
from linkage_cases import LINKS
from span_gap import minimum
from surface import connect, measure_parts, pretty, record_calls

TOOL = "scene_fit_linkage"


def client(server):
    send = connect(server)

    def call(tool, args):
        if tool not in ("simulate_motion", "pose") or args.get("includeModel") is False:
            return send(tool, args)
        # Keep the embedded GLB as well as its report.
        rpc = dict(jsonrpc="2.0", id="clip", method="tools/call", params=dict(name=tool, arguments=args))
        print(json.dumps(rpc, allow_nan=False), file=server.stdin, flush=True)
        reply = json.loads(server.stdout.readline())
        if reply.get("id") != "clip" or "error" in reply or reply["result"].get("isError"):
            raise RuntimeError(reply)
        result = reply["result"]
        data = result["structuredContent"]
        resource = result["content"][0]["resource"]
        glb = base64.b64decode(resource["blob"], validate=True)
        if resource["mimeType"] != "model/gltf-binary" or len(glb) != data["bytes"]:
            raise ValueError("Incomplete GLB")
        return glb, data

    return call


def plan(call, request, before, brief, centers, swing, control):
    # The mapping from these known instructions to design parameters is replayed.
    if (any(request[k] != v for k, v in brief.items())
            or request["sourceSha256"] != sha256(before["json"]).hexdigest()):
        raise ValueError("Expected the original pick and scene")
    ranked = call("discover_tools", dict(query="linkage", limit=4))["ranked"]
    op = "extrude_profile" if control else TOOL
    fields = call("discover_tools", dict(name=op))["tool"]["inputSchema"]["properties"]
    replace = request["part"] == LINKS[1]
    d = math.dist(*centers)
    dims = cases.lengths(d, swing)
    if control:
        steps, cycle = cases.control(call, centers, dims, replace, request["revision"])
    else:
        if TOOL not in ranked:
            raise ValueError("Cannot discover linkage tool")
        args = dict(parts=PINS, names=request["targets"], swingDeg=swing, rockerMm=d/2, couplerMm=d,
                    widthMm=10, thicknessMm=3, studRadiusMm=2, boreClearanceMm=0.2, axialGapMm=0.5,
                    replace=replace)
        steps = [dict(op=TOOL, args=args)]
        cycle = None
    if not all(s["args"].keys() <= fields.keys() for s in steps):
        raise ValueError(f"Unexpected {op} arguments")
    return ranked, dims, dict(steps=steps, lockParts=request["lockParts"]), cycle


def apply(call, recipe, rev):
    job = dict(steps=[dict(op="model_recipe", args=recipe)], ifRevision=rev)
    preview = call("transaction", dict(job, dryRun=True))
    if not preview["pass"] or preview["committed"] or sorted(preview["changedParts"]) != sorted(LINKS):
        raise ValueError("Preview affects unexpected parts")
    result = call("transaction", job)
    if (not result["committed"] or result["revision"] != rev+1 or preview["recipes"] != result["recipes"]
            or result["changedParts"] != preview["changedParts"]):
        raise ValueError("Commit differs from preview")
    solids = call("inspect_geometry", dict(parts=LINKS, ifRevision=rev+1))["parts"]
    if (sorted(p["part"] for p in solids) != sorted(LINKS) or
            any(not p["watertight"] or p["volumeM3"] <= 0 or p["topology"]["components"] != 1 for p in solids)):
        raise ValueError("Expected five single closed solids")
    return calibrate.export(call, rev+1), result["recipes"][0]["steps"], solids


def verify(call, revision, motion, static, drawings, swing):
    clip, meta = call("simulate_motion", dict(plan=motion, includeModel=True, ifRevision=revision))
    report = meta["report"]
    attempt, = report["attempts"]
    joints = {j["joint"]: j["span"] for j in attempt["joints"]}
    # Slow down 4x to sample between authored frame keys. Re-evaluate the
    # returned plan without changing its check limits or hinge interpolation.
    slow = dict(motion, duration=8, joints=[dict(j, keys=[[4*t, a] for t, a in j["keys"]])
                                           for j in motion["joints"]])
    study = call("simulate_motion", dict(plan=slow, includeModel=False, ifRevision=revision))["report"]
    dense, = study["attempts"]
    check, = [c for c in dense["checks"] if c["kind"] == "attachment"]
    if (not report["pass"] or report["repaired"] or meta["revision"] != revision or attempt["samples"] < 241
            or not study["pass"] or study["repaired"] or dense["samples"] < 961
            or not math.isclose(joints["crank"], 360) or abs(joints["rocker"] - swing) > 0.05
            or not 0 <= check["distance"] <= 0.00005):
        raise ValueError("Cycle misses the requested swing or closure")
    measured = []
    for t, centers in drawings:
        model = static
        if t:
            model, _ = call("pose", dict(glbBase64=base64.b64encode(clip).decode(), time=t))
        samples = measure_parts(call, model, cases.walls(centers), grouped=True)
        if not all(r["pass"] for r in samples):
            raise ValueError(f"Unexpected bore or stud at {t:g} s")
        measured.extend(samples)
    return clip, report, measured, joints["rocker"], dense, 1000 * check["distance"]


def run(send, output, scene, centers, rev, swing, control):
    call, calls = record_calls(send)
    before = calibrate.export(call, rev)
    existing = {p["name"] for p in json.loads(before["json"])["parts"]}
    if existing not in (set(FIXED), set(FIXED + LINKS)):
        raise ValueError("Expected a pinned frame or its fitted linkage")
    brief = cases.intent(scene, swing, LINKS[1] in existing)
    request = bind_viewer(call, brief, rev)
    ranked, dims, recipe, motion = plan(call, request, before, brief, centers, swing, control)
    after, steps, solids = apply(call, recipe, request["revision"])
    drift = calibrate.locked_parts(call, before, after, FIXED)
    gaps = [minimum(call, dict(a=LINKS[i], b=part, ifRevision=rev+1), after["glb"])[0]
            for i, part in enumerate(PINS)]
    if any(not 0.2 <= gap <= 0.25 for gap in gaps):
        raise ValueError("Pivot bore clearance outside tolerance")
    if not control:
        link = steps[0]["linkage"]
        if (steps[0]["bakedParts"] or not 0 <= link["maxClosureMm"] <= 0.05
                or any(not math.isclose(link[k], v, abs_tol=1e-6) for k, v in dict(dims, swingDeg=swing).items())):
            raise ValueError("Linkage report disagrees with the frame drawing")
        motion = link["motion"]
    drawings = list(cases.drawings(centers, dims))
    clip, checks, walls, span, dense, miss = verify(call, rev+1, motion, after["glb"], drawings, swing)
    if not control and miss > link["maxClosureMm"] + 1e-8:
        raise ValueError("Measured interpolation miss exceeds the reported bound")
    summary = dict(recipeSteps=len(steps), callsAfterLoad=len(calls), crankMm=dims["crankMm"],
                   lockedDriftMm=drift, pivotGapsMm=gaps, swingDeg=span, sampledMissMm=miss,
                   slowSamples=dense["samples"], wallSamples=sum(r["pointCount"] for r in walls),
                   peakWallErrorMm=max(r["delivered"]["maxErrorMm"] for r in walls))
    if control:
        # Separate diagnostic. Keep one key every 15 degrees, measuring the error
        # at 120 Hz under a relaxed limit so the failed fit remains inspectable.
        coarse = dict(motion, joints=[dict(j, keys=j["keys"][::10]) for j in motion["joints"]],
                      checks=[dict(motion["checks"][0], max=0.001)])
        study = send("simulate_motion", dict(plan=coarse, includeModel=False, ifRevision=rev+1))
        summary["coarseMissMm"] = 1000 * study["report"]["attempts"][0]["checks"][0]["distance"]
    report = dict(summary, control=control, discovery=ranked, steps=steps, geometry=solids,
                  calls=calls, motion=checks, slow=dense, walls=walls)
    output.mkdir()
    files = {"seed.json": before["json"], "seed.glb": before["glb"], "request.json": request,
             "recipe.json": recipe, "scene.json": after["json"], "model.glb": after["glb"],
             "motion.json": motion, "cycle.glb": clip, "report.json": report}
    for name, data in files.items():
        (output / name).write_bytes(data if isinstance(data, bytes) else pretty(data).encode())
    print(pretty({output.name: summary}), end="", flush=True)


def main():
    parser = argparse.ArgumentParser(description=__doc__, allow_abbrev=False)
    parser.add_argument("feta", help="Feta executable")
    parser.add_argument("--control", action="store_true", help="Assemble scalar four-bar poses on the client")
    parser.add_argument("-o", "--output", type=Path, required=True)
    args = parser.parse_args()
    try:
        args.output.mkdir(parents=True)
        toy = [("toy", 45), ("revised", 60)]
        for winch, designs in [(False, toy), (True, [("winch", 50)])]:
            with subprocess.Popen([args.feta, "mcp", "--compact"], encoding="utf-8",
                                  stdin=subprocess.PIPE, stdout=subprocess.PIPE) as server:
                send = client(server)
                scene = cases.seed(winch)
                rev = send("load", dict(scene=scene, ifRevision=0))["revision"]
                for name, swing in designs:
                    run(send, args.output / name, scene, layout(winch), rev, swing, args.control)
                    rev += 1
    except (OSError, ValueError, RuntimeError, TypeError, KeyError, IndexError) as error:
        parser.error(str(error))


if __name__ == "__main__":
    main()
