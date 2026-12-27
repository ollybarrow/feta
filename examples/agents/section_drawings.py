"""Refit a selected vane set or visor from cross-section drawings over compact MCP."""

import argparse
from hashlib import sha256
import json
from pathlib import Path

import calibrate
from extend_part import bind_viewer
from fit_keyholes import server
import intake
import section_survey as survey
from stereo_survey import initialize
from surface import connect, pretty, record_calls

TOOL = "fit_surface_sections"
BRIEFS = {
    "caldera": ("Round the shoulders on this vane and the other seven to match the section "
                "drawings. Keep the lamps, grille and all other parts fixed."),
    "display": ("Give this visor the curled lip in the section drawings. "
                "Leave the display, case and mounting posts fixed."),
}


def discover(call, control):
    tool = "fit_surface" if control else TOOL
    query = "fit surface to grid" if control else "section drawings"
    ranked = call("discover_tools", dict(query=query, limit=4))["ranked"]
    fields = call("discover_tools", dict(name=tool))["tool"]["inputSchema"]["properties"]
    recipe = call("discover_tools", dict(name="model_recipe"))["tool"]["inputSchema"]
    ops = recipe["properties"]["steps"]["items"]["properties"]["op"]["enum"]
    required = {"grid"} if control else {"sections", "trace"}
    if tool not in ranked or tool not in ops or not required <= fields.keys():
        raise ValueError("Missing surface generator or inputs")
    return ranked, tool


def plan(request, tool, images, samples):
    steps = []
    for name in request["targets"]:
        sections = [survey.drawing(name, i, images) for i in range(survey.SECTIONS)]
        # Keep the measured face outwards as the vane span reverses on the left.
        args = dict(name=name, unit="mm", tolerance=.3, flip=name.endswith(" R"))
        if tool == TOOL:
            args.update(trace="upper", sections=sections)
        else:
            args["grid"] = [survey.sample(section, samples) for section in sections]
        steps.append(dict(op=tool, args=args, replace=True))
    return dict(steps=steps, lockParts=request["lockParts"])


def install(call, request, recipe, samples):
    rev = request["revision"]
    job = dict(ifRevision=rev, steps=[dict(op="model_recipe", args=recipe)])
    preview = call("transaction", dict(job, dryRun=True))
    if (not preview["pass"] or preview["committed"]
            or sorted(preview["changedParts"]) != sorted(request["targets"])):
        raise ValueError("Preview changed the wrong parts")
    steps = preview["recipes"][0]["steps"]
    for name, step in zip(request["targets"], steps, strict=True):
        report = step["measurements"]
        if (step["generated"] != name or not step["replaced"] or step["bakedParts"]
                or not report["native"]["pass"] or not report["packed"]["pass"]):
            raise ValueError("Expected a checked editable replacement")
        if samples:
            if report["sampleCount"] != survey.SECTIONS * samples:
                raise ValueError("Wrong station count for control")
        elif report["sectionTrace"]["observations"] != survey.COLUMNS * survey.SECTIONS:
            raise ValueError("Missing columns from the drawings")
    result = call("transaction", job)
    if (not result["committed"] or result["revision"] != rev+1
            or result["changedParts"] != preview["changedParts"]
            or result["recipes"] != preview["recipes"]):
        raise ValueError("Committed a different proposal")
    return result["revision"], steps


def run(send, case, output, samples):
    control = bool(samples)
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
    recipe = plan(request, tool, images, samples)
    final, steps = install(call, request, recipe, samples)
    after = calibrate.export(call, final)
    drift = calibrate.locked_parts(call, before, after, locks)
    checks = survey.witnesses(names)
    initial = intake.score(call, before["glb"], checks, True)
    fitted = intake.score(call, after["glb"], checks, True)
    if initial["pass"] or (not control and not fitted["pass"]):
        raise ValueError(f"Unexpected held-out surface result: {initial}, {fitted}")
    files = {"seed.glb": before["glb"], "seed.json": before["json"],
             "request.json": request, "recipe.json": recipe, "checks.json": dict(checks=checks),
             "model.glb": after["glb"], "scene.json": after["json"]}
    if seed_recipe:
        files["seed-recipe.json"] = seed_recipe
    if case == "caldera":
        reference = call("load", dict(scene=survey.ideal(), ifRevision=final))
        files["ideal.glb"] = call("export", dict(format="glb", ifRevision=reference["revision"]))
    summary = dict(control=control, recipeSteps=len(steps), imageCount=survey.SECTIONS*len(names),
                   clientPoints=samples*survey.SECTIONS*len(names),
                   nativePoints=0 if control else survey.SECTIONS*survey.COLUMNS*len(names),
                   lockedParts=len(locks), lockedDriftMm=drift,
                   heldOutCount=fitted["pointCount"], seedPeakMm=initial["maxErrorMm"],
                   heldOutPeakMm=fitted["maxErrorMm"], outsideTolerance=fitted["outsideTolerance"],
                   passCheck=fitted["pass"], totalToolCalls=len(calls))
    files["report.json"] = dict(summary, steps=steps, calls=calls, discovery=ranked,
                                initial=initial, fitted=fitted)
    for name, data in files.items():
        (output / name).write_bytes(data if isinstance(data, bytes) else pretty(data).encode())
    return summary


def main():
    parser = argparse.ArgumentParser(description=__doc__, allow_abbrev=False)
    parser.add_argument("feta")
    controls = parser.add_mutually_exclusive_group()
    controls.add_argument("--control", dest="samples", action="store_const", const=5,
                          help="Supply five upper-edge points per drawing to fit_surface")
    controls.add_argument("--dense-control", dest="samples", action="store_const", const=21,
                          help="Supply 21 upper-edge points per drawing to fit_surface")
    parser.set_defaults(samples=0)
    parser.add_argument("--case", choices=["caldera", "display", "both"], default="both")
    parser.add_argument("-o", "--output", type=Path, required=True)
    args = parser.parse_args()
    try:
        args.output.mkdir(parents=True)
        cases = ("caldera", "display") if args.case == "both" else (args.case,)
        results = {}
        for case in cases:
            with server(args.feta) as child:
                results[case] = run(connect(child), case, args.output / case, args.samples)
        print(pretty(results), end="")
    except (RuntimeError, OSError, ValueError, TypeError, KeyError, IndexError) as error:
        parser.error(str(error))


if __name__ == "__main__":
    main()
