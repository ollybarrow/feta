"""Install and revise two interlocking grids through headless compact MCP."""

import argparse
from hashlib import sha256
import json
from pathlib import Path

import calibrate
import cross_lap_cases as cases
import cross_lap_sheets
from extend_part import bind_viewer
from fit_keyholes import server
from span_gap import minimum
from surface import connect, measure_parts, pretty, record_calls

TOOL = "scene_fit_cross_laps"


def plan(call, case, request, before, revise, control, redraw):
    if (request["sourceSha256"] != sha256(before["json"]).hexdigest()
            or any(request[k] != v for k, v in case.request(revise).items())):
        raise ValueError("Expected the reviewed selection, locks and brief")
    ranked = call("discover_tools", dict(query="cross lap", limit=4))["ranked"]
    op = "extrude_profile" if control else TOOL
    fields = call("discover_tools", dict(name=op))["tool"]["inputSchema"]["properties"]
    steps = redraw
    if not control:
        if TOOL not in ranked:
            raise ValueError("Cannot discover the cross-lap tool")
        args = dict(parts=[r[0] for r in case.rows], fromParts=[c[0] for c in case.columns],
                    clearanceMm=.2, minWebMm=8)
        if revise:
            args["move"] = dict(part=request["part"], byMm=32)
        steps = [dict(op=op, args=args)]
    if not all(step["args"].keys() <= fields.keys() for step in steps):
        raise ValueError(f"Missing {op} fields")
    guard = dict(id="crossings", tool="detect_interference", args=dict(parts=case.panels))
    return ranked, dict(steps=steps, lockParts=request["lockParts"], checks=[guard])


def crossings(call, case, rev, recipe, revise):
    # A simple translation leaves the original slots behind. Measure the
    # rejected proposal in the same session without applying or undoing it.
    if revise:
        move = dict(op="scene_translate", args=dict(parts=[case.moving], offset=[.032, 0, 0]))
        rejected = call("model_recipe", dict(steps=[move], ifRevision=rev, checks=recipe["checks"]))
        if rejected["pass"]:
            raise ValueError("Expected clashes with the old slots")
        hits = rejected["checks"][0]["result"]
    else:
        hits = call("detect_interference", dict(parts=case.panels, ifRevision=rev))
    wanted = {frozenset((r, c)) for r, *_ in case.rows for c, *_ in case.columns
              if not revise or c == case.moving}
    actual = {frozenset((h["a"], h["b"])) for h in hits["hits"]}
    if actual != wanted or hits["surfaceOnly"] or hits["count"] != len(wanted):
        raise ValueError("Unexpected crossings in the stock or translated layout")
    return hits


def install(call, request, recipe):
    rev = request["revision"]
    job = dict(steps=[dict(op="model_recipe", args=recipe)], ifRevision=rev)
    preview = call("transaction", dict(job, dryRun=True))
    if (not preview["pass"] or preview["committed"]
            or sorted(preview["changedParts"]) != sorted(request["targets"])):
        raise ValueError("Unexpected preview scope or collisions")
    result = call("transaction", job)
    if (not result["committed"] or result["revision"] != rev+1
            or result["changedParts"] != preview["changedParts"]
            or result["recipes"] != preview["recipes"]):
        raise ValueError("Commit differs from preview")
    return result["revision"], result["recipes"][0]["steps"]


def removal(call, case, rev):
    direction = "+z" if case.upright else "+y"
    anchor = "Back" if case.upright else "Floor"
    inserts = [c[0] for c in case.columns]
    other = [p["name"] for p in case.scene["parts"] if p["name"] not in [anchor, *inserts]]
    rules = dict(anchor=anchor, directions={n: [direction] for n in inserts},
                 before=[[n, m] for n in inserts for m in other])
    plan = call("plan_disassembly", dict(rules, ifRevision=rev))
    first = plan["steps"][:len(inserts)]
    if (not plan["pass"] or sorted(s["part"] for s in first) != sorted(inserts)
            or any(s["direction"] != direction for s in first)):
        raise ValueError("Dividers should slide out before the other parts")
    return rules, plan


def inspect(call, case, rev, steps, control, after, checks):
    panels = call("inspect_geometry", dict(parts=case.panels, ifRevision=rev))["parts"]
    if (sorted(p["part"] for p in panels) != sorted(case.panels)
            or any(not p["watertight"] or p["volumeM3"] <= 0 or p["topology"]["components"] != 1
                   for p in panels)):
        raise ValueError("Each interlocking panel must be one closed solid")
    pairs = [(r, c) for r, *_ in case.rows for c, *_ in case.columns]
    gaps = [dict(a=r, b=c, mm=minimum(call, dict(a=r, b=c, ifRevision=rev), after["glb"])[0])
            for r, c in pairs]
    if any(not .2 <= g["mm"] <= .25 for g in gaps):
        raise ValueError("Unexpected minimum gap in the reopened GLB")
    if not control:
        step, = steps
        cuts = step["crossLaps"]
        expected = sorted(pairs + [(c, r) for r, c in pairs])
        if (step["bakedParts"] or sorted((c["part"], c["fromPart"]) for c in cuts) != expected
                or any(c["remainingMm"] < 8 or not .2 <= c["nativeGapMm"] <= .25
                       or not .2 <= c["packedGapMm"] <= .25 for c in cuts)):
            raise ValueError("Expected two checked, editable slots per joint")
    walls = measure_parts(call, after["glb"], checks, grouped=True)
    if not all(w["pass"] for w in walls):
        raise ValueError("Reopened GLB differs from the drawing")
    return gaps, panels, walls


def run(send, case, output, rev, revise, control):
    call, calls = record_calls(send)
    before = calibrate.export(call, rev)
    request = bind_viewer(call, case.request(revise), rev)
    redraw, checks = case.drawings(revise, control)
    ranked, recipe = plan(call, case, request, before, revise, control, redraw)
    hits = crossings(call, case, rev, recipe, revise)
    final, steps = install(call, request, recipe)
    after = calibrate.export(call, final)
    drift = calibrate.locked_parts(call, before, after, request["lockParts"])
    gaps, panels, walls = inspect(call, case, final, steps, control, after, checks)
    rules, order = removal(call, case, final)
    summary = dict(recipeSteps=len(steps), stepBytes=len(json.dumps(recipe["steps"], separators=(",", ":")).encode()),
                   initialClashes=hits["count"], minGapMm=min(g["mm"] for g in gaps),
                   maxGapMm=max(g["mm"] for g in gaps), verifiedJoints=len(gaps),
                   pointCount=sum(w["pointCount"] for w in walls), removalPassed=order["pass"],
                   peakErrorMm=max(w["delivered"]["maxErrorMm"] for w in walls),
                   lockedParts=len(request["lockParts"]), lockedDriftMm=drift, totalToolCalls=len(calls))
    report = dict(summary, steps=steps, calls=calls, discovery=ranked, control=control, geometry=panels,
                  beforeCut=hits, gaps=gaps, delivered=walls, removal=order)
    files = {"seed.json": before["json"], "seed.glb": before["glb"], "request.json": request,
             "scene.json": after["json"], "model.glb": after["glb"], "recipe.json": recipe,
             "report.json": report, "checks.json": dict(checks=checks), "rules.json": rules}
    for name, data in files.items():
        with (output/name).open("xb") as stream:
            stream.write(data if isinstance(data, bytes) else pretty(data).encode())
    print(pretty({str(output): summary}), end="", flush=True)
    return final


def main():
    parser = argparse.ArgumentParser(description=__doc__, allow_abbrev=False)
    parser.add_argument("feta")
    parser.add_argument("--control", action="store_true", help="Replace each affected polygon from the drawing")
    parser.add_argument("-o", "--output", type=Path, required=True)
    args = parser.parse_args()
    try:
        args.output.mkdir(parents=True)
        for make in (cases.bookcase, cases.drawer):
            case = make()
            output = args.output/make.__name__
            (output/"initial").mkdir(parents=True)
            with server(args.feta) as child:
                call = connect(child)
                rev = call("load", dict(scene=case.scene, ifRevision=0))["revision"]
                rev = run(call, case, output/"initial", rev, False, args.control)
                rev = run(call, case, output, rev, True, args.control)
                cross_lap_sheets.deliver(child, case, rev, output)
    except (KeyError, RuntimeError, OSError, ValueError, TypeError, IndexError) as error:
        parser.error(str(error))


if __name__ == "__main__":
    main()
