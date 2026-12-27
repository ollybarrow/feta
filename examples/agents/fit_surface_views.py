"""Replay two pointed surface revisions from calibrated PNG dot surveys over compact MCP."""

import argparse
from hashlib import sha256
import json
from pathlib import Path

import calibrate
from extend_part import bind_viewer
from fit_keyholes import server
import intake
import intake_twist
import stereo_control
import stereo_survey as survey
from surface import connect, pretty, record_calls

TOOL = "fit_surface_views"


def discover(call, control, marker_order=None):
    ranked = call("discover_tools", dict(query="calibrated stereo", limit=4))["ranked"]
    tool = "fit_surface" if control else TOOL
    if not control and tool not in ranked:
        raise ValueError("Cannot discover calibrated surface fitting")
    fields = call("discover_tools", dict(name=tool))["tool"]["inputSchema"]["properties"]
    schema = call("discover_tools", dict(name="model_recipe"))["tool"]["inputSchema"]
    ops = schema["properties"]["steps"]["items"]["properties"]["op"]["enum"]
    required = {"name", "unit", "tolerance", "flip", "grid" if control else "views"}
    if tool not in ops or not required <= fields.keys():
        raise ValueError("Missing generator or surface input fields")
    if marker_order:
        markers = fields["views"]["items"]["properties"]["markers"]
        if marker_order not in markers["properties"]["order"]["enum"]:
            raise ValueError(f"Missing {marker_order} marker support")
    return ranked, tool


def plan(tool, before, request, selection, images, capture=survey.survey):
    if (request["sourceSha256"] != sha256(before["json"]).hexdigest()
            or any(request[k] != v for k, v in selection.items())):
        raise ValueError("Different selection, brief, locks or source model")
    steps = []
    for name in request["targets"]:
        views = capture(name, images)
        # Screen-right increases X, down decreases Y. Keep the outer face towards +Z.
        args = dict(name=name, unit="mm", tolerance=.3, flip=True)
        if tool == TOOL:
            args["views"] = views
        else:
            args["grid"] = stereo_control.triangulate(views)
        steps.append(dict(op=tool, args=args, replace=True))
    return dict(steps=steps, lockParts=request["lockParts"])


def install(call, request, recipe, control, views=2, check=None):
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
                or report["sampleCount"] != 25 or report["checkpointCount"]
                or not report["native"]["pass"] or not report["packed"]["pass"]):
            raise ValueError("Expected a checked editable replacement")
        if not control:
            fit = report["triangulation"]
            if (fit["views"] != views or fit["points"] != 25 or fit["minAngleDeg"] < 20
                    or fit["maxReprojectionPx"] > .75):
                raise ValueError("Unexpected survey quality")
            if check:
                check(fit)
    result = call("transaction", job)
    if (not result["committed"] or result["revision"] != rev+1
            or result["changedParts"] != preview["changedParts"]
            or result["recipes"] != preview["recipes"]):
        raise ValueError("Committed a different proposal")
    return result["revision"], steps


def run(send, case, output, control, *, instruction=None, capture=survey.survey,
        marker_order=None, views=2, check=None, reject=None):
    images = output / "images"
    images.mkdir(parents=True)
    call, calls = record_calls(send)
    ranked, tool = discover(call, control, marker_order)
    rev, names, pick, intent, seed_recipe = survey.initialize(call, case)
    before = calibrate.export(call, rev)
    scene = json.loads(before["json"])
    locks = [p["name"] for p in scene["parts"] if p["name"] not in names]
    selection = dict(scene=scene["name"], instruction=instruction or intent, targets=names, part=names[0],
                     pointM=[x/1000 for x in pick], pointSource="pickedSurface", lockParts=locks)
    request = bind_viewer(call, selection, rev)
    recipe = plan(tool, before, request, selection, images, capture)
    if reject:
        return reject(call, calls, ranked, output, before, request, recipe)
    final, steps = install(call, request, recipe, control, views, check)
    after = calibrate.export(call, final)
    drift = calibrate.locked_parts(call, before, after, locks)
    checks = survey.witnesses(names)
    initial = intake.score(call, before["glb"], checks, True)
    fitted = intake.score(call, after["glb"], checks, True)
    if initial["pass"] or not fitted["pass"]:
        raise ValueError(f"Unexpected held-out surface result: {initial}, {fitted}")
    summary = dict(control=control, recipeSteps=len(steps), imageCount=views*len(names),
                   clientTriangulations=25*len(names) if control else 0,
                   nativeTriangulations=0 if control else 25*len(names),
                   lockedParts=len(locks), lockedDriftMm=drift,
                   heldOutCount=fitted["pointCount"], seedPeakMm=initial["maxErrorMm"],
                   heldOutPeakMm=fitted["maxErrorMm"])
    files = {"seed.glb": before["glb"], "seed.json": before["json"],
             "request.json": request, "recipe.json": recipe, "checks.json": dict(checks=checks),
             "model.glb": after["glb"], "scene.json": after["json"]}
    if seed_recipe:
        files["seed-recipe.json"] = seed_recipe
    if not control:
        fits = [step["measurements"]["triangulation"] for step in steps]
        summary.update(minAngleDeg=min(t["minAngleDeg"] for t in fits),
                       maxReprojectionPx=max(t["maxReprojectionPx"] for t in fits))
    if case == "caldera":
        truth = intake_twist.ideal(survey.PROFILE)
        reference = call("load", dict(scene=truth, ifRevision=final))
        files["ideal.glb"] = call("export", dict(format="glb", ifRevision=reference["revision"]))
    summary["totalToolCalls"] = len(calls)
    files["report.json"] = dict(summary, steps=steps, calls=calls, discovery=ranked,
                                initial=initial, fitted=fitted)
    for name, data in files.items():
        (output / name).write_bytes(data if isinstance(data, bytes) else pretty(data).encode())
    return summary


def main(runner=run, description=__doc__, control_help="Triangulate each PNG pair on the client"):
    parser = argparse.ArgumentParser(description=description, allow_abbrev=False)
    parser.add_argument("feta")
    parser.add_argument("--control", action="store_true", help=control_help)
    parser.add_argument("--case", choices=["caldera", "display", "both"], default="both")
    parser.add_argument("-o", "--output", type=Path, required=True)
    args = parser.parse_args()
    try:
        args.output.mkdir(parents=True)
        cases = ("caldera", "display") if args.case == "both" else (args.case,)
        results = {}
        for case in cases:
            with server(args.feta) as child:
                results[case] = runner(connect(child), case, args.output / case, args.control)
        print(pretty(results), end="")
    except (RuntimeError, OSError, ValueError, TypeError, KeyError, IndexError) as error:
        parser.error(str(error))


if __name__ == "__main__":
    main()
