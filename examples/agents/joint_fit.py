"""Recover several dimensions from registered surface measurements through MCP."""

import argparse
from hashlib import sha256
import json
from pathlib import Path
import subprocess

import calibrate
from extend_part import bind_viewer
import intake_twist
from surface import connect, measure_parts, pretty, read_object, record_calls
import window_survey


def bind(call, plan, before, revision, case, pick):
    scene = json.loads(before["json"])
    if case == "display":
        intent = "Fit this window to the measured display edges. Keep the mounting holes and all other parts fixed."
        selection = read_object(pick) if pick else dict(
            part="Bezel", scene=scene["name"], lockParts=plan["lockParts"], instruction=intent,
            pointSource="pickedSurface", pointM=[0, 0.031, 0.0235])
        request = bind_viewer(call, selection, revision)
        if request["part"] != "Bezel" or request["instruction"] != intent:
            raise ValueError("This benchmark only handles its reviewed display brief")
    else:
        request = dict(scene=scene["name"], revision=revision, lockParts=plan["lockParts"],
                       sourceSha256=sha256(before["json"]).hexdigest(),
                       instruction="Match all eight intake vanes to the surveyed sections. Keep the lights and grille fixed.")
    if (request["sourceSha256"] != sha256(before["json"]).hexdigest()
            or sorted(request["lockParts"]) != sorted(plan["lockParts"])):
        raise ValueError("Mismatched original assembly or protected parts")
    return request


def solve(call, plan, request, control):
    """One guarded revision. The control varies one parameter at a time in declaration order."""
    fit, revision = plan["fit"], request["revision"]
    values, count = {}, 0
    if control:
        for bound in fit["parameters"][:-1]:
            # Carry the scalar minimum forward even if other dimensions still miss.
            trial = dict(plan, overrides=values, fit=dict(bound, targets=fit["targets"]))
            result = call("model_recipe", dict(trial, ifRevision=revision))["fit"]
            values[bound["parameter"]] = result["value"]
            count += result["evaluations"]
        final = dict(fit["parameters"][-1], targets=fit["targets"], verify=fit["verify"])
        plan = dict(plan, overrides=values, fit=final)
    job = dict(ifRevision=revision, steps=[dict(op="model_recipe", args=plan)])
    result = call("transaction", job)
    recipe, = result["recipes"]
    evidence = recipe["fit"]
    if control:
        values[evidence["parameter"]] = evidence["value"]
    else:
        values = evidence["values"]
    if (set(values) != set(plan["parameters"])
            or any(recipe["parameters"][k] != x for k, x in values.items())):
        raise ValueError("Unexpected fit parameters")
    return result, evidence, values, count + evidence["evaluations"]


def run(send, case, control, pick, root, offsets_first=False):
    call, calls = record_calls(send)
    query = "fit dimensions from surface measurements"
    ranked = call("discover_tools", dict(query=query, limit=4))["ranked"]
    fields = call("discover_tools", dict(name="model_recipe"))["tool"]["inputSchema"]["properties"]
    if "model_recipe" not in ranked or not control and "parameters" not in fields["fit"]["properties"]:
        raise ValueError("This example needs model_recipe with joint fitting")
    prepare = window_survey.prepare if case == "display" else intake_twist.prepare
    revision, plan, truth, expected = prepare(call)
    if case == "display" and offsets_first:
        bounds = plan["fit"]["parameters"]
        plan["fit"]["parameters"] = bounds[2:] + bounds[:2]
    before = calibrate.export(call, revision)
    request = bind(call, plan, before, revision, case, pick)
    result, fit, values, builds = solve(call, plan, request, control)
    passed = fit["targets"]["pass"] and fit["verify"]["pass"]
    if (sorted(result["changedParts"]) != sorted(expected) or result["committed"] != passed
            or result["revision"] != revision + int(passed)):
        raise ValueError("Unexpected transaction scope")
    checks = plan["fit"]["verify"]
    summary = dict(committed=passed, evaluations=builds, values=values, reference=truth,
                   errorsMm={k: abs(values[k] - x) for k, x in truth.items()},
                   lockedParts=len(plan["lockParts"]), targetCount=fit["targets"]["pointCount"],
                   targetPeakMm=max(row["packed"]["maxErrorMm"] for row in fit["targets"]["parts"]),
                   heldOutCount=fit["verify"]["pointCount"],
                   heldOutPeakMm=max(row["packed"]["maxErrorMm"] for row in fit["verify"]["parts"]))
    files = {"seed.json": before["json"], "seed.glb": before["glb"],
             "recipe.json": plan, "request.json": request, "checks.json": dict(checks=checks)}
    after = calibrate.export(call, result["revision"])
    if not passed:
        if not control or result["applied"] or before != after:
            raise ValueError(f"Rejected fit or unsafe rollback: {summary}")
    else:
        summary["lockedDriftMm"] = calibrate.locked_parts(call, before, after, plan["lockParts"])
        measured = measure_parts(call, after["glb"], checks, grouped=True)
        for check, ref in zip(measured, fit["verify"]["parts"], strict=True):
            if not check["pass"] or check["name"] != ref["name"] or check["delivered"] != ref["packed"]:
                raise ValueError("Reopened GLB differs from the verified candidate")
        replay = dict(plan, overrides=values)
        del replay["fit"]
        files.update({"scene.json": after["json"], "model.glb": after["glb"],
                      "resolved-recipe.json": replay, "delivered.json": measured})
        if case == "caldera":
            ideal = call("load", dict(scene=intake_twist.ideal(truth), ifRevision=revision+1))
            files["ideal.glb"] = call("export", dict(format="glb", ifRevision=ideal["revision"]))
    summary["totalToolCalls"] = len(calls)
    files["report.json"] = dict(summary, control=control, discovery=ranked, fit=fit, calls=calls)
    root.mkdir()
    for name, data in files.items():
        with (root / name).open("xb") as out:
            out.write(data if isinstance(data, bytes) else pretty(data).encode())
    return summary


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("feta", help="Feta executable")
    parser.add_argument("--control", action="store_true", help="One sequential sweep with scalar fits")
    parser.add_argument("--offsets-first", action="store_true", help="Order display offsets before dimensions")
    parser.add_argument("--case", choices=["caldera", "display", "both"], default="both")
    parser.add_argument("--display-pick", type=Path, help="Fresh Build station request on the exact display fixture")
    parser.add_argument("-o", "--output", type=Path, required=True)
    args = parser.parse_args()
    try:
        args.output.mkdir(parents=True)
        for case in ("display", "caldera"):
            if args.case not in (case, "both"):
                continue
            root = args.output / case
            with subprocess.Popen([args.feta, "mcp", "--compact"], encoding="utf-8",
                                  stdin=subprocess.PIPE, stdout=subprocess.PIPE) as server:
                summary = run(connect(server), case, args.control, args.display_pick, root, args.offsets_first)
            print(pretty({case: summary}), end="", flush=True)
            if summary["committed"]:
                subprocess.run([args.feta, "visualize", root / "scene.json", "--compare",
                                root / "seed.json", "--checks", root / "checks.json",
                                "-o", root / "review.html"], check=True, stdout=subprocess.DEVNULL)
    except (OSError, RuntimeError, ValueError, KeyError, TypeError, IndexError,
            subprocess.CalledProcessError) as error:
        parser.error(str(error))


if __name__ == "__main__":
    main()
