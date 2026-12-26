"""Vent a picked cover around fixed parts, replay after a cable reroute and check the GLBs."""

import argparse
from hashlib import sha256
from pathlib import Path
import subprocess

import calibrate
from extend_part import bind_viewer
from surface import connect, pretty, read_object, record_calls
import vent_cases


TOOL = "scene_fit_vents"


def bind(call, case, pick):
    rev = call("load", dict(scene=case.scene, ifRevision=0))["revision"]
    before = calibrate.export(call, rev)
    fixed = [p["name"] for p in case.scene["parts"] if p["name"] != case.panel]
    selection = read_object(pick) if pick else dict(
        scene=case.scene["name"], part=case.panel, instruction=case.instruction, lockParts=fixed,
        pointSource="pickedSurface", pointM=[0, 0, 0])
    request = bind_viewer(call, selection, rev)
    if (request["instruction"] != case.instruction or request["part"] != case.panel
            or sorted(request["lockParts"]) != sorted(fixed)
            or request["sourceSha256"] != sha256(before["json"]).hexdigest()):
        raise ValueError("Expected the reviewed request, part and assembly")
    return before, request


def inspect(call, panel, rev):
    row, = call("inspect_geometry", dict(parts=[panel], ifRevision=rev))["parts"]
    if not row["watertight"] or not row["volumeM3"] or row["topology"]["components"] != 1:
        raise ValueError("Expected one closed panel")
    return row


def cut(call, case, rev, plan, control):
    steps = plan["steps"] if control else [dict(op="model_recipe", args=plan)]
    job = dict(steps=steps, ifRevision=rev)
    preview = call("transaction", dict(job, dryRun=True))
    if not preview["pass"] or preview["committed"] or preview["changedParts"] != [case.panel]:
        raise ValueError("Unexpected vent preview")
    result = call("transaction", job)
    if (not result["committed"] or result["revision"] != rev + 1
            or result["changedParts"] != [case.panel]
            or result.get("recipes") != preview.get("recipes")):
        raise ValueError("Commit differs from the preview")
    return None if control else result["recipes"][0]["steps"][0]["vents"]


def run(send, name, control, pick, replay, output):
    call, calls = record_calls(send)
    ranked = call("discover_tools", dict(query="fit vents", limit=5))["ranked"]
    case = vent_cases.speaker() if name == "speaker" else vent_cases.display(call, name == "revised")
    before, request = bind(call, case, pick)
    rev = request["revision"]
    original = inspect(call, case.panel, rev)
    args = dict(parts=[request["part"]], avoidParts=case.avoid,
                minOpenAreaMm2=2200, slotWidthMm=3, minWebMm=2)
    if control:
        plan = vent_cases.uniform_rows(call, before, case)
    else:
        fields = call("discover_tools", dict(name=TOOL))["tool"]["inputSchema"]["properties"]
        if TOOL not in ranked or not args.keys() <= fields.keys():
            raise ValueError("Missing vent tool or schema")
        plan = dict(lockParts=sorted(request["lockParts"]), steps=[dict(op=TOOL, args=args)])
        if replay is not None:
            if replay != plan:
                raise ValueError("Cable reroute should accept the unchanged recipe")
            plan = replay
        proposal = call(TOOL, dict(args, ifRevision=rev))
    vents = cut(call, case, rev, plan, control)
    after = calibrate.export(call, rev + 1)
    geometry = inspect(call, case.panel, rev + 1)
    drift = calibrate.locked_parts(call, before, after, request["lockParts"])
    count, blocked, checks, walls = vent_cases.verify(call, case, before, after, control)
    # All three panels are 3 mm thick. A through cut removes this much solid.
    gross = (original["volumeM3"] - geometry["volumeM3"]) * 1e9 / 3
    clear = gross - blocked
    if control:
        if not clear < args["minOpenAreaMm2"] < gross:
            raise ValueError("Expected nominal area to pass but clear area to fail")
    elif (vents != proposal["vents"] or vents["part"] != case.panel or vents["slotCount"] != count
          or vents["avoidParts"] != case.avoid or vents["packedWebLowerBoundMm"] < args["minWebMm"]
          or vents["packedOpenAreaMm2"] < args["minOpenAreaMm2"]
          or clear < args["minOpenAreaMm2"] or abs(vents["packedOpenAreaMm2"] - gross) > .05):
        raise ValueError("Insufficient area or inconsistent vent report")
    summary = dict(panel=case.panel, slotCount=count, minOpenAreaMm2=args["minOpenAreaMm2"],
                   grossAreaMm2=gross, clearAreaMm2=clear, blockedAreaMm2=blocked,
                   lockedParts=len(request["lockParts"]), lockedDriftMm=drift,
                   wallSamples=len(checks["points"]), peakMm=walls["delivered"]["maxErrorMm"],
                   totalToolCalls=len(calls))
    report = dict(summary, control=control, discovery=ranked, geometry=geometry,
                  vents=vents, walls=walls, calls=calls)
    files = {"seed.json": before["json"], "seed.glb": before["glb"], "request.json": request,
             "scene.json": after["json"], "model.glb": after["glb"], "report.json": report,
             "checks.json": dict(checks=[checks]), "control.json" if control else "recipe.json": plan}
    output.mkdir()
    for filename, data in files.items():
        with (output / filename).open("xb") as stream:
            stream.write(data if isinstance(data, bytes) else pretty(data).encode())
    return summary, plan


def main():
    parser = argparse.ArgumentParser(description=__doc__, allow_abbrev=False)
    parser.add_argument("feta", help="Feta executable")
    parser.add_argument("--control", action="store_true", help="Copy uniform profile_vent rows")
    parser.add_argument("--display-pick", type=Path, help="Fresh Build station pick on the meter seed")
    parser.add_argument("-o", "--output", type=Path, required=True)
    args = parser.parse_args()
    try:
        args.output.mkdir(parents=True)
        saved = None
        for name in ("display", "revised", "speaker"):
            pick = args.display_pick if name == "display" else None
            replay = saved if name == "revised" else None
            with subprocess.Popen([args.feta, "mcp", "--compact"], encoding="utf-8",
                                  stdin=subprocess.PIPE, stdout=subprocess.PIPE) as server:
                summary, plan = run(connect(server), name, args.control, pick, replay, args.output / name)
            print(pretty({name: summary}), end="", flush=True)
            if name == "display" and not args.control:
                saved = plan
    except (OSError, RuntimeError, ValueError, KeyError, TypeError, IndexError) as error:
        parser.error(str(error))


if __name__ == "__main__":
    main()
