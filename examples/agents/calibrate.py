"""Recover one unknown assembly dimension from sparse observations over MCP."""

import argparse
import json
from pathlib import Path
import subprocess

import calibration_control
import display_case
import intake
from fascia import vanes
from surface import connect, discover_surfaces, measure_parts, pretty, record_calls


def discover(call, baseline):
    query = "fit recipe parameter to surface samples"
    ranked = call("discover_tools", dict(query=query, limit=4))["ranked"]
    tool = call("discover_tools", dict(name="model_recipe"))["tool"]
    fields = tool["inputSchema"]["properties"].get("fit", {}).get("properties", {})
    required = {"parameter", "min", "max", "targets", "verify"}
    if "model_recipe" not in ranked or (not baseline and not required <= fields.keys()):
        raise ValueError("This example needs model_recipe with surface fitting")
    return dict(model_recipe=ranked, verify_surfaces=discover_surfaces(call))


def apply(call, plan, revision):
    step = dict(op="model_recipe", args=plan)
    result = call("transaction", dict(steps=[step], ifRevision=revision))
    if not result["committed"] or result["revision"] != revision + 1:
        raise ValueError(f"Recipe did not commit one revision: {result}")
    return result


def caldera(call):
    source = vanes.seed()
    revision = call("load", dict(scene=source))["revision"]
    plan = vanes.recipe(source, vanes.DEFAULT_NOSE)
    # Generate the observations independently of the fit_surface recipe's
    # calibrated 5 by 5 grid. The closer-spaced checks avoid both sets.
    truth = 7.35
    targets = [dict(name=name, unit="mm", tolerance=0.1, points=[
        vanes.position(name, s, t, truth) for s in (0.2, 0.5, 0.8) for t in (0.25, 0.5, 0.75)
    ]) for name in vanes.VANES]
    plan["fit"] = dict(parameter="noseMm", min=2, max=11, targets=targets,
                       verify=[vanes.checkpoints(name, truth) for name in vanes.VANES])
    return revision, plan, truth, vanes.VANES


def display(call):
    revision = apply(call, display_case.design(), 0)["revision"]
    plan = display_case.design(160)
    truth = 187.4
    sides = [-truth / 2, truth / 2]
    targets = [dict(name="Bezel", unit="mm", tolerance=0.03,
                    points=[[x, 0, 22.25] for x in sides])]
    verify = display_case.checkpoints(truth)
    # Keep all bore checks but move the two edge checks off the fitted line.
    bezel = next(row for row in verify if row["name"] == "Bezel")
    bezel["points"][-2:] = [[x, 12, 22.25] for x in sides]
    plan["fit"] = dict(parameter="width", min=150, max=210, targets=targets, verify=verify)
    return revision, plan, truth, display_case.SHELL + display_case.BARS


def export(call, revision):
    return {fmt: call("export", dict(format=fmt, ifRevision=revision)) for fmt in ("glb", "json")}


def locked_parts(call, before, after, names):
    def definitions(scene):
        return {p["name"]: p for p in json.loads(scene)["parts"] if p["name"] in names}

    fixed = definitions(before["json"])
    if set(fixed) != set(names) or fixed != definitions(after["json"]):
        raise ValueError("An approved part definition changed")
    # The audit groups by initial. Validate every returned name, including a
    # changed neighbour such as Bezel alongside Back, then compare only locks.
    initials = {name[0] for name in fixed}
    group = [p["name"] for p in json.loads(before["json"])["parts"] if p["name"][0] in initials]
    original = intake.bounds(call, before["glb"], group)
    revised = intake.bounds(call, after["glb"], group)
    drift = max(abs(revised[k] - value) * 1000 for k, value in original.items() if k[0] in fixed)
    if drift:
        raise ValueError(f"Locked GLB bounds moved by {drift} mm")
    return drift


def run(request, case, output, baseline):
    call, calls = record_calls(request)
    discovery = discover(call, baseline)
    revision, plan, truth, expected = case(call)
    before = export(call, revision)
    if baseline:
        current, changed, fit = calibration_control.search(call, apply, plan, revision)
    else:
        result = apply(call, plan, revision)
        current, changed = result["revision"], result["changedParts"]
        recipe = result["recipes"][0]
        fit = recipe["fit"]
        if fit["value"] != recipe["parameters"][plan["fit"]["parameter"]]:
            raise ValueError("Inconsistent resolved parameter")
    if sorted(changed) != sorted(expected):
        raise ValueError(f"Unexpected changed parts: {changed}")
    parameter, value = plan["fit"]["parameter"], fit["value"]
    if not fit["targets"]["pass"] or not fit["verify"]["pass"]:
        raise ValueError("Missing or inconsistent fit evidence")

    after = export(call, current)
    drift = locked_parts(call, before, after, plan["lockParts"])
    checks = plan["fit"]["verify"]
    reports = measure_parts(call, after["glb"], checks, grouped=True)
    for row, measured in zip(reports, fit["verify"]["parts"], strict=True):
        if (not row["pass"] or row["name"] != measured["name"]
                or row["delivered"] != measured["packed"]):
            raise ValueError(f"Delivered geometry failed verification on {row['name']}")

    # Replay the recovered parameter directly, without running another search.
    replay = dict(plan, overrides={**plan.get("overrides", {}), parameter: value})
    del replay["fit"]
    files = {"recipe.json": plan, "resolved-recipe.json": replay, "checks.json": dict(checks=checks),
             "seed.json": before["json"], "seed.glb": before["glb"],
             "scene.json": after["json"], "model.glb": after["glb"]}
    if case is caldera:
        # Generate the independent rendering reference only after verification.
        ideal = call("load", dict(scene=vanes.ideal(vanes.seed(), truth)))
        files["ideal.glb"] = call("export", dict(format="glb", ifRevision=ideal["revision"]))

    summary = dict(parameter=parameter, initialMm=fit["initial"], recoveredMm=value,
                   referenceMm=truth, parameterErrorMm=abs(value - truth),
                   evaluations=fit["evaluations"], targetCount=fit["targets"]["pointCount"],
                   heldOutCount=fit["verify"]["pointCount"],
                   heldOutPeakMm=max(row["delivered"]["maxErrorMm"] for row in reports),
                   lockedParts=len(plan["lockParts"]), maxBoundDriftMm=drift, totalToolCalls=len(calls))
    files["report.json"] = dict(summary, discovery=discovery, allToolCalls=calls,
                                changedParts=changed, baseline=baseline, fit=fit, delivered=reports)
    output.mkdir()
    for name, data in files.items():
        with (output / name).open("xb") as stream:
            stream.write(data if isinstance(data, bytes) else pretty(data).encode())
    return summary


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("feta", help="Feta executable name or path")
    parser.add_argument("-o", "--output", required=True, type=Path, help="New output directory")
    parser.add_argument("--case", choices=["caldera", "display", "both"], default="both")
    parser.add_argument("--baseline", action="store_true",
                        help="Run the same 20 trials as individual edits in a temporary MCP session")
    parser.add_argument("--view", action="store_true", help="Also generate offline review.html files")
    args = parser.parse_args()
    try:
        args.output.mkdir(parents=True, exist_ok=False)
        for case in (caldera, display):
            if args.case not in ("both", case.__name__):
                continue
            path = args.output / case.__name__
            with subprocess.Popen([args.feta, "mcp", "--compact"], encoding="utf-8",
                                  stdin=subprocess.PIPE, stdout=subprocess.PIPE) as server:
                summary = run(connect(server), case, path, args.baseline)
            if args.view:
                subprocess.run([args.feta, "visualize", path / "scene.json", "--compare",
                                path / "seed.json", "--checks", path / "checks.json", "-o",
                                path / "review.html"], check=True, stdout=subprocess.DEVNULL)
            print(pretty({case.__name__: summary}), end="")
    except (OSError, RuntimeError, ValueError, KeyError, TypeError, IndexError,
            subprocess.CalledProcessError) as error:
        parser.error(str(error))


if __name__ == "__main__":
    main()
