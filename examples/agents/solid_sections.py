"""Revise finished solids from both edges of filled section drawings over compact MCP."""

import argparse
from hashlib import sha256
import json
from pathlib import Path

import calibrate
from extend_part import bind_viewer
from fit_keyholes import server
import intake
import solid_survey as survey
from stereo_survey import initialize
from surface import connect, pretty, record_calls

TOOL = "fit_solid_sections"
BRIEFS = {
    "caldera": ("Make this vane and the other seven solid. Match both faces of the sections, "
                "10 mm deep at the edges and 22 to 55.05 mm at mid-height. "
                "Keep the lamps, grille and all other parts fixed."),
    "display": ("Match both faces of this visor to the drawings. Taper from 5 mm at the bezel "
                "to 2 mm at the lip. Leave the display, case and mounting posts fixed."),
}


def discover(call, control):
    tool = "fit_surface_sections" if control else TOOL
    query = "section drawings" if control else "solid sections"
    ranked = call("discover_tools", dict(query=query, limit=4))["ranked"]
    fields = call("discover_tools", dict(name=tool))["tool"]["inputSchema"]["properties"]
    recipe = call("discover_tools", dict(name="model_recipe"))["tool"]["inputSchema"]
    ops = recipe["properties"]["steps"]["items"]["properties"]["op"]["enum"]
    required = {"sections", "trace" if control else "minWallMm"}
    if tool not in ranked or tool not in ops or not required <= fields.keys():
        raise ValueError("Missing section generator or inputs")
    if control and "scene_thicken" not in ops:
        raise ValueError("Missing offset wall support")
    return ranked, tool


def plan(request, tool, images, visor):
    steps = []
    for name in request["targets"]:
        sections = [survey.drawing(name, i, images) for i in range(survey.STATIONS)]
        args = dict(name=name, unit="mm", tolerance=.3, sections=sections)
        if tool == TOOL:
            args["minWallMm"] = .8
        else:
            args.update(trace="lower" if visor else "upper", flip=name.endswith(" R"))
        steps.append(dict(op=tool, args=args, replace=True))
    if tool != TOOL:
        # Normal offset on a tight vane crown is limited by its ~1.47 mm
        # radius. For the visor use a compromise between the two ends.
        wall = dict(parts=request["targets"], thicknessMm=3.2 if visor else 1.2,
                    minWallMm=.8, reverse=visor)
        steps.append(dict(op="scene_thicken", args=wall))
    return dict(steps=steps, lockParts=request["lockParts"])


def verify_solid(report):
    for mesh in (report["native"], report["packed"]):
        if (not mesh["watertight"] or not mesh["orientationOk"]
                or not mesh["opposingHits"] or mesh["minWallMm"] < .8):
            raise ValueError("Unverified solid in preview")


def install(call, request, recipe, control):
    rev, names = request["revision"], request["targets"]
    job = dict(ifRevision=rev, steps=[dict(op="model_recipe", args=recipe)])
    preview = call("transaction", dict(job, dryRun=True))
    if (not preview["pass"] or preview["committed"]
            or sorted(preview["changedParts"]) != sorted(names)):
        raise ValueError("Preview changed the wrong parts")
    steps = preview["recipes"][0]["steps"]
    observed = 0
    for name, step in zip(names, steps[:len(names)], strict=True):
        report = step["measurements"]
        if (step["generated"] != name or not step["replaced"] or step["bakedParts"]
                or not report["native"]["pass"] or not report["packed"]["pass"]):
            raise ValueError("Expected a checked editable replacement")
        traced = report["sectionTrace"]["observations"]
        if traced != survey.COLUMNS * survey.STATIONS * (1 if control else 2):
            raise ValueError("Wrong number of edge measurements")
        if not control:
            verify_solid(report)
        observed += traced
    if control:
        panels = steps[-1]["panels"]
        if steps[-1]["bakedParts"] or sorted(p["name"] for p in panels) != sorted(names):
            raise ValueError("Expected one editable offset per part")
        for panel in panels:
            verify_solid(panel)
    result = call("transaction", job)
    if (not result["committed"] or result["revision"] != rev+1
            or result["changedParts"] != preview["changedParts"]
            or result["recipes"] != preview["recipes"]):
        raise ValueError("Committed a different proposal")
    return result["revision"], steps, observed


def run(send, case, output, control):
    images = output / "images"
    images.mkdir(parents=True)
    call, calls = record_calls(send)
    ranked, tool = discover(call, control)
    rev, names, pick, _, seed_recipe = initialize(call, case)
    before = calibrate.export(call, rev)
    scene = json.loads(before["json"])
    locks = [p["name"] for p in scene["parts"] if p["name"] not in names]
    selection = dict(scene=scene["name"], instruction=BRIEFS[case], targets=names, part=names[0],
                     pointM=[x/1000 for x in pick], pointSource="pickedSurface", lockParts=locks)
    request = bind_viewer(call, selection, rev)
    if (request["sourceSha256"] != sha256(before["json"]).hexdigest()
            or any(request[k] != v for k, v in selection.items())):
        raise ValueError("Different selection, brief, locks or source model")
    recipe = plan(request, tool, images, case == "display")
    final, steps, observed = install(call, request, recipe, control)
    after = calibrate.export(call, final)
    drift = calibrate.locked_parts(call, before, after, locks)
    expected = "spline_panel" if control else "section_loft"
    shapes = {p["name"]: p["shape"]["type"] for p in json.loads(after["json"])["parts"]}
    if any(shapes[name] != expected for name in names):
        raise ValueError("Expected editable solids in the exported scene")
    checks = {side: survey.witnesses(names, i) for i, side in enumerate(("reference", "opposite"))}
    scores = {side: intake.score(call, after["glb"], points, True) for side, points in checks.items()}
    passed = all(score["pass"] for score in scores.values())
    if not control and not passed:
        raise ValueError(f"Unexpected held-out solid result: {scores}")
    files = {"seed.glb": before["glb"], "seed.json": before["json"],
             "request.json": request, "recipe.json": recipe, "checks.json": checks,
             "model.glb": after["glb"], "scene.json": after["json"]}
    if seed_recipe:
        files["seed-recipe.json"] = seed_recipe
    if case == "caldera":
        reference = call("load", dict(scene=survey.ideal(), ifRevision=final))
        files["ideal.glb"] = call("export", dict(format="glb", ifRevision=reference["revision"]))
    summary = dict(control=control, recipeSteps=len(steps), imageCount=survey.STATIONS*len(names),
                   nativePoints=observed, lockedParts=len(locks), lockedDriftMm=drift,
                   heldOutCount=sum(r["pointCount"] for r in scores.values()),
                   referencePeakMm=scores["reference"]["maxErrorMm"],
                   oppositePeakMm=scores["opposite"]["maxErrorMm"],
                   outsideTolerance=sum(r["outsideTolerance"] for r in scores.values()),
                   passCheck=passed, totalToolCalls=len(calls))
    files["report.json"] = dict(summary, steps=steps, calls=calls, discovery=ranked, scores=scores)
    for name, data in files.items():
        (output / name).write_bytes(data if isinstance(data, bytes) else pretty(data).encode())
    return summary


def main():
    parser = argparse.ArgumentParser(description=__doc__, allow_abbrev=False)
    parser.add_argument("feta")
    parser.add_argument("--control", action="store_true", help="Fit one face and offset it")
    parser.add_argument("--case", choices=["caldera", "display", "both"], default="both")
    parser.add_argument("-o", "--output", type=Path, required=True)
    args = parser.parse_args()
    try:
        args.output.mkdir(parents=True)
        cases = ("caldera", "display") if args.case == "both" else (args.case,)
        results = {}
        for case in cases:
            with server(args.feta) as child:
                results[case] = run(connect(child), case, args.output / case, args.control)
        print(pretty(results), end="")
    except (RuntimeError, OSError, ValueError, TypeError, KeyError, IndexError) as error:
        parser.error(str(error))


if __name__ == "__main__":
    main()
