"""Replay a reviewed joinery request on two assemblies and their revised layouts."""

import argparse
from hashlib import sha256
from pathlib import Path
import subprocess

import calibrate
import dado_cases
from extend_part import bind_viewer
from span_gap import minimum
from surface import connect, measure_parts, pretty, record_calls


TOOL = "scene_fit_dados"


def bind(call, case):
    revision = call("load", dict(scene=case.scene, ifRevision=0))["revision"]
    before = calibrate.export(call, revision)
    fixed = [p["name"] for p in case.scene["parts"] if p["name"] not in case.targets]
    # Explicitly authorize both panels in this headless brief. A single-part
    # viewer request would lock the other one.
    selection = dict(
        scene=case.scene["name"], part=case.targets[0], instruction=case.instruction,
        targets=case.targets, lockParts=fixed, pointM=case.point, pointSource="pickedSurface")
    request = bind_viewer(call, selection, revision)
    return before, request


def plan(call, request, case, original, control, replay):
    fixed = [p["name"] for p in case.scene["parts"] if p["name"] not in case.targets]
    if (request["part"] != case.targets[0] or request["targets"] != case.targets
            or request["lockParts"] != fixed
            or request["instruction"] != case.instruction
            or request["sourceSha256"] != sha256(original).hexdigest()):
        raise ValueError("Expected the reviewed request, part and assembly")
    ranked = call("discover_tools", dict(query="dado joints", limit=4))["ranked"]
    op = "extrude_profile" if control else TOOL
    fields = call("discover_tools", dict(name=op))["tool"]["inputSchema"]["properties"]
    steps = case.profiles
    if not control:
        if TOOL not in ranked:
            raise ValueError("Could not discover through dados")
        args = dict(parts=request["targets"], fromParts=case.inserts, clearanceMm=0.2, minWebMm=4)
        steps = [dict(op=TOOL, args=args)]
    if not all(step["args"].keys() <= fields.keys() for step in steps):
        raise ValueError(f"Missing {op} fields")
    recipe = dict(lockParts=request["lockParts"], steps=steps)
    if replay is not None and recipe != replay:
        raise ValueError("Moved inserts must reuse the original recipe")
    return ranked, replay if replay is not None else recipe


def cut(call, case, rev, recipe):
    job = dict(steps=[dict(op="model_recipe", args=recipe)], ifRevision=rev)
    preview = call("transaction", dict(job, dryRun=True))
    if (not preview["pass"] or preview["committed"]
            or sorted(preview["changedParts"]) != sorted(case.targets)):
        raise ValueError("Unexpected preview scope")
    result = call("transaction", job)
    if (not result["committed"] or result["revision"] != rev + 1
            or result["changedParts"] != preview["changedParts"]
            or result["recipes"] != preview["recipes"]):
        raise ValueError("Commit differs from the preview")
    panels = call("inspect_geometry", dict(parts=case.targets, ifRevision=rev + 1))["parts"]
    if (sorted(p["part"] for p in panels) != sorted(case.targets)
            or any(not p["watertight"] or p["volumeM3"] <= 0 or p["topology"]["components"] != 1
                   for p in panels)):
        raise ValueError("Each revised panel must be a single closed solid")
    return calibrate.export(call, rev + 1), result["recipes"][0]["steps"], panels


def inspect(call, case, glb, rev, steps, control):
    pairs = [(t, s) for t in case.targets for s in case.inserts]
    gaps = [dict(part=t, fromPart=s, mm=minimum(call, dict(a=t, b=s, ifRevision=rev), glb)[0])
            for t, s in pairs]
    if not control:
        step, = steps
        cuts = step["dados"]
        if step["bakedParts"] or sorted((c["part"], c["fromPart"]) for c in cuts) != sorted(pairs):
            raise ValueError("Expected one editable cut per joint")
        if (any(c["remainingMm"] < 4 or not 0.2 <= c["nativeGapMm"] <= 0.25
                or not 0.2 <= c["packedGapMm"] <= 0.25 for c in cuts)
                or any(not 0.2 <= g["mm"] <= 0.25 for g in gaps)):
            raise ValueError("Unexpected gap or remaining stock")
    delivered = measure_parts(call, glb, case.checks, grouped=True)
    removal = call("plan_disassembly", dict(case.rules(), ifRevision=rev))
    if removal["pass"]:
        order = [s["part"] for s in removal["steps"]]
        slides = [s["part"] for s in removal["steps"] if s["direction"] == "+z"]
        if any(s not in slides or order.index(s) >= order.index(t) for t, s in pairs):
            raise ValueError("An insert cannot slide forward before its panels")
    return gaps, delivered, removal


def run(send, case, control, replay, output):
    call, calls = record_calls(send)
    before, request = bind(call, case)
    rev = request["revision"]
    ranked, recipe = plan(call, request, case, before["json"], control, replay)
    seed = measure_parts(call, before["glb"], case.checks, grouped=True)
    if any(row["pass"] for row in seed) or call("plan_disassembly", dict(case.rules(), ifRevision=rev))["pass"]:
        raise ValueError("Expected uncut stock to block the inserts")
    after, steps, panels = cut(call, case, rev, recipe)
    drift = calibrate.locked_parts(call, before, after, request["lockParts"])
    gaps, delivered, removal = inspect(call, case, after["glb"], rev + 1, steps, control)
    stale = control and replay is not None
    misses = sum(row["delivered"]["outsideTolerance"] for row in delivered)
    bad_gaps = sum(abs(g["mm"] - 0.2) > 0.05 for g in gaps)
    if bool(misses) != stale or removal["pass"] == stale or bad_gaps != (2 if stale else 0):
        raise ValueError("Unexpected drawing, gap or disassembly result")
    summary = dict(recipeSteps=len(steps), lockedParts=len(request["lockParts"]), lockedDriftMm=drift,
                   pointCount=sum(r["pointCount"] for r in delivered), outsideTolerance=misses,
                   maxErrorMm=max(r["delivered"]["maxErrorMm"] for r in delivered),
                   gapsMm=[g["mm"] for g in gaps], removalPassed=removal["pass"], totalToolCalls=len(calls))
    report = dict(summary, control=control, discovery=ranked, seed=seed, steps=steps, geometry=panels,
                  delivered=delivered, gaps=gaps, removal=removal, calls=calls)
    files = {"seed.json": before["json"], "seed.glb": before["glb"], "request.json": request,
             "model.glb": after["glb"], "scene.json": after["json"], "recipe.json": recipe,
             "report.json": report, "checks.json": dict(checks=case.checks), "rules.json": case.rules()}
    if not control:
        files["dry-fit.md"] = dado_cases.guide(case.scene, steps[0]["dados"], removal).encode()
    output.mkdir()
    for name, data in files.items():
        with (output / name).open("xb") as stream:
            stream.write(data if isinstance(data, bytes) else pretty(data).encode())
    return summary, recipe


def main():
    parser = argparse.ArgumentParser(description=__doc__, allow_abbrev=False)
    parser.add_argument("feta", help="Feta executable")
    baseline = parser.add_mutually_exclusive_group()
    baseline.add_argument("--redraw", action="store_true", help="Redraw both profiles to match each new layout")
    baseline.add_argument("--control", action="store_true", help="Replay the original literal profiles")
    parser.add_argument("--case", choices=["bookcase", "dividers", "both"], default="both")
    parser.add_argument("-o", "--output", type=Path, required=True)
    args = parser.parse_args()
    try:
        args.output.mkdir(parents=True)
        for build, shifted in ((dado_cases.bookcase, "raised"), (dado_cases.dividers, "shifted")):
            if args.case not in ("both", build.__name__):
                continue
            recipe = None
            for name in (build.__name__, shifted):
                case = build(name == shifted, args.redraw)
                with subprocess.Popen([args.feta, "mcp", "--compact"], encoding="utf-8",
                                      stdin=subprocess.PIPE, stdout=subprocess.PIPE) as server:
                    summary, recipe = run(connect(server), case, args.control or args.redraw,
                                          None if args.redraw else recipe, args.output / name)
                print(pretty({name: summary}), end="", flush=True)
    except (OSError, RuntimeError, ValueError, KeyError, TypeError, IndexError) as error:
        parser.error(str(error))


if __name__ == "__main__":
    main()
