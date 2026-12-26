"""Replay a picked service-hatch request and check the delivered hardware and extraction."""

import argparse
import base64
from hashlib import sha256
import math
from pathlib import Path
import subprocess

import calibrate
from extend_part import bind_viewer
from fit_linkage import client
import hatch_cases as cases
from intake import bounds
from surface import pretty, read_object, record_calls


TOOL = "scene_fit_hatch"
BOLTS = [f"Hatch {i} Bolt" for i in range(1, 5)]
NUTS = [f"Hatch {i} Nut" for i in range(1, 5)]


def apply(call, plan, rev, case, control):
    targets = [case.panel] if control else [case.panel, "Hatch", *BOLTS, *NUTS]
    steps = plan["steps"] if control else [dict(op="model_recipe", args=plan)]
    job = dict(steps=steps, ifRevision=rev)
    preview = call("transaction", dict(job, dryRun=True))
    if (not preview["pass"] or preview["committed"]
            or sorted(preview["changedParts"]) != sorted(targets)):
        raise ValueError(f"Unexpected preview scope {preview['changedParts']}")
    result = call("transaction", job)
    if (not result["committed"] or result["revision"] != rev+1
            or result["changedParts"] != preview["changedParts"]
            or result.get("recipes") != preview.get("recipes")):
        raise ValueError("Hatch commit differs from preview")
    geometry = call("inspect_geometry", dict(parts=targets, ifRevision=rev+1))["parts"]
    if (sorted(p["part"] for p in geometry) != sorted(targets)
            or any(not p["watertight"] or p["volumeM3"] <= 0
                   or p["topology"]["components"] != 1 for p in geometry)):
        raise ValueError("Expected closed individual solids")
    return None if control else result["recipes"][0]["steps"][0]["hatch"]


def fit(call, case, request, ranked, saved):
    fields = call("discover_tools", dict(name=TOOL))["tool"]["inputSchema"]["properties"]
    args = dict(parts=[request["part"]], fromParts=case.devices, cover="Hatch", clearanceMm=1,
                flangeMm=10, thicknessMm=2, stockLengthsMm=[8, 10, 12, 16])
    if TOOL not in ranked or not args.keys() <= fields.keys():
        raise ValueError("Missing hatch tool or schema")
    recipe = dict(steps=[dict(op=TOOL, args=args)], lockParts=sorted(request["lockParts"]))
    if saved is not None and saved != recipe:
        raise ValueError("Revised display must accept the same recipe")
    return saved or recipe


def simulate(call, case, rev, report, reference):
    u, v, s, t = case.assembly
    hardware = report["fasteners"]
    if (report["panel"] != case.panel or report["cover"] != "Hatch"
            or report["fromParts"] != case.devices
            or math.dist(report["openingSizeMm"], [v-u+2.04, t-s+2.04]) > .005
            or math.dist(report["coverSizeMm"], [v-u+22.04, t-s+22.04]) > .005
            or not all(1 <= report[k] <= 1.05 for k in ("nativeGapMm", "packedGapMm"))
            or hardware["count"] != 4 or hardware["lengthMm"] != 10):
        raise ValueError("Unexpected hatch fit or hardware")
    motion = report["motion"]
    clip, meta = call("simulate_motion", dict(plan=motion, includeModel=True, ifRevision=rev))
    if not meta["report"]["pass"] or meta["report"]["repaired"] or meta["revision"] != rev:
        raise ValueError("Extraction check failed")
    names = {k[0] for k in reference}
    moving = {"Hatch", *BOLTS, *case.devices}
    axis, sign = ("x", 1) if case.side else ("z", -1)
    inner, end = ("min", .003) if case.side else ("max", 0)
    extra = [sign*(reference[n, inner, axis]-reference[b, inner, axis])*1000
             for b, n in zip(BOLTS, NUTS)]
    if any(abs(length-2.6) > .01 for length in extra):
        raise ValueError("The 10 mm stock must project 2.6 mm beyond each nut")
    for time in (0, 1.5, motion["duration"]):
        glb, _ = call("pose", dict(glbBase64=base64.b64encode(clip).decode(), time=time))
        pose = bounds(call, glb, names)
        shift = {n: sign*(pose[n, inner, axis]-reference[n, inner, axis]) for n in moving}
        if time and shift["Hatch"] < .01:
            raise ValueError("Expected the lid to lift before extraction")
        if time == 1.5 and abs(shift[case.devices[0]]) > .00001:
            raise ValueError("Module moved before the lid was clear")
        for key, value in reference.items():
            name, _, direction = key
            offset = 0
            if time and name in moving and direction == axis:
                group = case.devices[0] if name in case.devices else "Hatch"
                offset = sign*shift[group]
            if abs(pose[key]-value-offset) > .00001:
                raise ValueError(f"Unexpected movement for {key}")
    distance = min(sign*(pose[n, inner, axis]-end)*1000 for n in moving)
    if distance < 9.99:
        raise ValueError("Module or hatch remains in the enclosure")
    return clip, meta["report"], distance


def run(send, name, output, control, saved, pick):
    call, calls = record_calls(send)
    ranked = call("discover_tools", dict(query="access hatch", limit=5))["ranked"]
    case = cases.sensor() if name == "sensor" else cases.display(call, name == "revised")
    rev = call("load", dict(scene=case.scene, ifRevision=0))["revision"]
    before = calibrate.export(call, rev)
    brief = case.brief()
    request = bind_viewer(call, read_object(pick) if pick else brief, rev)
    if (any(request[k] != v for k, v in brief.items() if k != "pointM")
            or request["sourceSha256"] != sha256(before["json"]).hexdigest()):
        raise ValueError("Expected the reviewed selection, request and source")
    plan = cases.control(case, before) if control else fit(call, case, request, ranked, saved)
    # Check the standalone MCP proposal once before replaying the recipe.
    proposal = None
    if not control and name == "display":
        proposal = call(TOOL, dict(plan["steps"][0]["args"], ifRevision=rev))
    hatch = apply(call, plan, request["revision"], case, control)
    if proposal is not None and proposal["hatch"] != hatch:
        raise ValueError("Standalone and recipe hatch reports differ")
    after = calibrate.export(call, rev+1)
    drift = calibrate.locked_parts(call, before, after, request["lockParts"])
    checks, walls, margin, reference = cases.verify(call, case, before, after, not control)
    summary = dict(panel=case.panel, drawingMarginMm=margin, lockedParts=len(request["lockParts"]),
                   lockedDriftMm=drift, surfaceSamples=sum(w["pointCount"] for w in walls),
                   peakMm=max(w["delivered"]["maxErrorMm"] for w in walls))
    files = {"seed.json": before["json"], "seed.glb": before["glb"], "request.json": request,
             "scene.json": after["json"], "model.glb": after["glb"], "checks.json": dict(checks=checks),
             "control.json" if control else "recipe.json": plan}
    if not control:
        clip, simulation, distance = simulate(call, case, rev+1, hatch, reference)
        files.update({"motion.glb": clip, "simulation.json": simulation, "motion.json": hatch["motion"]})
        summary.update(packedGapMm=hatch["packedGapMm"], finalClearMm=distance)
    summary["totalToolCalls"] = len(calls)
    files["report.json"] = dict(summary, control=control, discovery=ranked, calls=calls,
                                hatch=hatch, walls=walls)
    output.mkdir()
    for filename, data in files.items():
        with (output / filename).open("xb") as stream:
            stream.write(data if isinstance(data, bytes) else pretty(data).encode())
    return summary, plan


def main():
    parser = argparse.ArgumentParser(description=__doc__, allow_abbrev=False)
    parser.add_argument("feta", help="Feta executable")
    parser.add_argument("--control", action="store_true", help="Open around the board alone")
    parser.add_argument("--display-pick", type=Path, help="Fresh Build station pick on the display")
    parser.add_argument("-o", "--output", type=Path, required=True)
    args = parser.parse_args()
    try:
        args.output.mkdir(parents=True)
        saved = None
        for name in ("display", "revised", "sensor"):
            pick = args.display_pick if name == "display" else None
            replay = saved if name == "revised" else None
            with subprocess.Popen([args.feta, "mcp", "--compact"], encoding="utf-8",
                                  stdin=subprocess.PIPE, stdout=subprocess.PIPE) as server:
                summary, plan = run(client(server), name, args.output / name, args.control, replay, pick)
            print(pretty({name: summary}), end="", flush=True)
            if name == "display" and not args.control:
                saved = plan
    except (OSError, RuntimeError, ValueError, KeyError, TypeError, IndexError) as error:
        parser.error(str(error))


if __name__ == "__main__":
    main()
