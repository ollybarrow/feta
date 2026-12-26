"""Refit installed hardware on a selected display and bracket through compact MCP."""

import argparse
from hashlib import sha256
import json
import math
from pathlib import Path

import calibrate
import flush_cases as cases
from extend_part import bind_viewer
from fit_keyholes import server
from surface import connect, measure_parts, pretty, read_object, record_calls

TOOL = "scene_fit_fasteners"
RECESS = dict(minFloorMm=1.2, setbackMm=.25, clearanceMm=.2)


def install(call, d):
    scene = cases.stock(call, d)
    rev = call("load", dict(scene=scene, ifRevision=0))["revision"]
    args = dict(parts=list(d.stock.panels), prefix="M4", diameterMm=4,
                headDiameterMm=7, headHeightMm=4, nutAcrossFlatsMm=7, nutHeightMm=3.2,
                stockLengthsMm=[8, 10, 12, 16, 20, 25, 30, 35, 40],
                minProtrusionMm=1, minClearanceMm=.15)
    job = dict(steps=[dict(op=TOOL, args=args)], lockParts=[p["name"] for p in scene["parts"]])
    result = calibrate.apply(call, job, rev)
    if sorted(result["changedParts"]) != sorted(d.stock.hardware):
        raise ValueError("Unexpected surface hardware setup")
    return result["revision"], args


def plan(call, before, d, pick, rev, args, control):
    brief = d.pick(json.loads(before["json"]))
    request = bind_viewer(call, read_object(pick) if pick else brief, rev)
    if (any(request[k] != v for k, v in brief.items() if k != "pointM")
            or request["sourceSha256"] != sha256(before["json"]).hexdigest()):
        raise ValueError("Expected the reviewed brief and selection on the installed assembly")
    ranked = call("discover_tools", dict(query="flush fasteners", limit=5))["ranked"]
    schema = call("discover_tools", dict(name=TOOL))["tool"]["inputSchema"]["properties"]
    edit = dict(args, replace=True, parts=[request["part"], d.stock.panels[1]])
    if not control:
        edit["recess"] = RECESS
    if TOOL not in ranked or not edit.keys() <= schema.keys():
        raise ValueError("Missing fastener tool or required fields")
    recipe = dict(lockParts=request["lockParts"], steps=[dict(op=TOOL, args=edit)])
    return request, ranked, recipe


def check_fit(d, fit):
    recess = fit["recess"]
    grip = d.span-d.head_depth-d.nut_depth
    values = [(fit["gripMm"], grip), (fit["protrusionMm"], d.length-grip-3.2),
              (recess["headDepthMm"], d.head_depth), (recess["nutDepthMm"], d.nut_depth),
              (recess["headFloorMm"], 6-d.head_depth), (recess["nutFloorMm"], 7-d.nut_depth),
              (recess["headSetbackMm"], d.head_depth-4),
              (recess["tipSetbackMm"], d.span-d.head_depth-d.length)]
    if (fit["count"] != len(d.stock.centers) or fit["lengthMm"] != d.length
            or fit["minClearanceMm"] < .15 or recess["minClearanceMm"] < RECESS["clearanceMm"]
            or any(not math.isclose(a, b, abs_tol=.005) for a, b in values)):
        raise ValueError("Unexpected seats, stock length or clearance")


def apply(call, d, request, recipe, control):
    rev = request["revision"]
    if control:
        # Repeat the original surface fit on the installed parts, without machining either panel.
        proposal = call("model_recipe", dict(recipe, ifRevision=rev))
        if proposal["steps"][0]["fasteners"]["lengthMm"] != d.original_length:
            raise ValueError("Unexpected surface fit")
        return rev, proposal["steps"][0]
    job = dict(steps=[dict(op="model_recipe", args=recipe)], ifRevision=rev)
    preview = call("transaction", dict(job, dryRun=True))
    step, = preview["recipes"][0]["steps"]
    if (not preview["pass"] or preview["committed"] or sorted(preview["changedParts"]) != sorted(d.targets)
            or sorted(step["bakedParts"]) != sorted(d.stock.panels)):
        raise ValueError("Only the two panels and their hardware may change")
    check_fit(d, step["fasteners"])
    result = call("transaction", job)
    if (not result["committed"] or result["revision"] != rev+1
            or result["changedParts"] != preview["changedParts"]
            or result["recipes"] != preview["recipes"]):
        raise ValueError("Committed fit differs from preview")
    return result["revision"], step


def run(send, d, output, control, pick=None):
    call, calls = record_calls(send)
    rev, args = install(call, d)
    before = calibrate.export(call, rev)
    request, ranked, recipe = plan(call, before, d, pick, rev, args, control)
    final, step = apply(call, d, request, recipe, control)
    solids = call("inspect_geometry", dict(parts=d.targets, ifRevision=final))["parts"]
    if (sorted(p["part"] for p in solids) != sorted(d.targets)
            or any(not p["watertight"] or p["volumeM3"] <= 0 or p["topology"]["components"] != 1
                   for p in solids)):
        raise ValueError("Expected one closed solid per panel and fastener")
    after = calibrate.export(call, final)
    names = [p["name"] for p in json.loads(after["json"])["parts"]]
    if names != [p["name"] for p in json.loads(before["json"])["parts"]] or control and before != after:
        raise ValueError("Assembly membership or control geometry changed")
    drift = calibrate.locked_parts(call, before, after, request["lockParts"])
    projections = d.measure(call, after["glb"], names, control)
    maximum = {key: max(r[key] for r in projections) for key in ("headMm", "nutMm", "tipMm")}
    checks = d.checks()
    walls = measure_parts(call, after["glb"], checks, grouped=True)
    misses = sum(row["delivered"]["outsideTolerance"] for row in walls)
    if control:
        if not misses or abs(maximum["headMm"]-4) > .005 or abs(maximum["tipMm"]-d.original_length+d.span) > .005:
            raise ValueError("The standard hardware fit changed, revisit the control")
    elif misses or max(maximum.values()) > -RECESS["setbackMm"]+.005:
        raise ValueError("The delivered GLB missed the recessed drawing or setback")
    summary = dict(lengthMm=step["fasteners"]["lengthMm"], worstProjectionMm=maximum,
                   lockedParts=len(request["lockParts"]), lockedDriftMm=drift, totalToolCalls=len(calls),
                   samples=sum(w["pointCount"] for w in walls), outsideTolerance=misses,
                   peakErrorMm=max(w["delivered"]["maxErrorMm"] for w in walls))
    report = dict(summary, control=control, discovery=ranked, calls=calls, step=step,
                  projections=projections, geometry=solids, walls=walls)
    files = {"seed.json": before["json"], "seed.glb": before["glb"], "request.json": request,
             "scene.json": after["json"], "model.glb": after["glb"], "recipe.json": recipe,
             "checks.json": dict(checks=checks), "report.json": report}
    output.mkdir()
    for name, value in files.items():
        (output / name).write_bytes(value if isinstance(value, bytes) else pretty(value).encode())
    print(pretty({output.name: summary}), end="", flush=True)


def main():
    parser = argparse.ArgumentParser(description=__doc__, allow_abbrev=False)
    parser.add_argument("feta")
    parser.add_argument("-o", "--output", required=True, type=Path)
    parser.add_argument("--control", action="store_true", help="Measure the standard surface fit")
    parser.add_argument("--display-pick", type=Path, help="Fresh selection on the installed display")
    args = parser.parse_args()
    try:
        args.output.mkdir(parents=True)
        with server(args.feta) as child:
            run(connect(child), cases.DISPLAY, args.output/"display", args.control, args.display_pick)
        with server(args.feta) as child:
            run(connect(child), cases.BRACKET, args.output/"bracket", args.control)
    except (KeyError, RuntimeError, OSError, ValueError, TypeError, IndexError) as error:
        parser.error(str(error))


if __name__ == "__main__":
    main()
