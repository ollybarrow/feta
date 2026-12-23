"""Revise all eight Caldera intake vanes in one guarded MCP transaction."""

import argparse
import base64
import math
from pathlib import Path
import subprocess

from fascia.vanes import DEFAULT_NOSE, TOLERANCE, VANES, checkpoints, ideal, recipe, seed, survey
from surface import connect, discover_surfaces, measure_parts, pretty, record_calls


def discover(client, baseline):
    ranked = {}
    for name, query in [("model_recipe", "parametric modelling recipe"),
                        ("fit_surface", "fit surface to grid")]:
        ranked[name] = client("discover_tools", dict(query=query, limit=4))["ranked"]
        schema = client("discover_tools", dict(name=name))["tool"]["inputSchema"]
        fields = schema["properties"]
        if name not in ranked[name] or not fields:
            raise ValueError(f"Cannot discover {name} for {query!r}")
        if not baseline and name == "model_recipe":
            step = fields["steps"]["items"]["properties"]
            if ("fit_surface" not in step["op"]["enum"] or "replace" not in step
                    or "lockParts" not in fields):
                raise ValueError("Missing generator or lock support. Use --baseline on older Feta.")
    return ranked


def manual_steps(call, source, nose_mm):
    parts = {part["name"]: part for part in source["parts"]}
    steps = []
    for name in VANES:
        fit = call("fit_surface", survey(name, nose_mm))
        if not fit["pass"]:
            raise ValueError(f"{name} failed fitting: {fit['report']}")
        part = fit["part"]
        part.update(color=parts[name]["color"], material=parts[name]["material"])
        steps.append(dict(op="put", args=dict(part=part)))
    return steps


def score(client, model, checks, grouped):
    reports = measure_parts(client, model, checks, grouped)
    count = sum(row["pointCount"] for row in reports)
    errors = {row["name"]: row["delivered"] for row in reports}
    misses = sum(row["outsideTolerance"] for row in errors.values())
    return {
        "pass": misses == 0, "pointCount": count, "toleranceMm": TOLERANCE,
        "outsideTolerance": misses, "parts": errors,
        "maxErrorMm": max(row["maxErrorMm"] for row in errors.values()),
    }


def bounds(client, model, locked):
    # Group by initial to read all six extrema in one audit. The 3 m envelope
    # only collects coordinates. Compare each named part exactly after export.
    checks = [dict(label=f"{letter} {metric} {axis}", parts=letter + "*", metric=metric,
                   axis=axis, target=0, tolerance=3, basis="Caldera fits within ±3 m")
              for letter in sorted({name[0] for name in locked})
              for metric in ("min", "max") for axis in "xyz"]
    plan = dict(frame="Y up", checks=checks)
    result = client("audit", dict(plan=plan, glbBase64=base64.b64encode(model).decode()))
    readings = {}
    for row in result["results"]:
        for name, value in zip(row["names"], row["actual"], strict=True):
            key = name, row["metric"], row["axis"]
            if key in readings:
                raise ValueError(f"Repeated part in GLB: {name}")
            readings[key] = value
    if (not result["pass"] or {key[0] for key in readings} != set(locked)
            or len(readings) != 6 * len(locked)):
        raise ValueError("Invalid locked part names or bounds in GLB")
    return readings


def run(request, output, baseline, nose_mm, grouped=False):
    client, all_calls = record_calls(request)
    discovery = discover(client, baseline)
    if grouped:
        discovery["verify_surfaces"] = discover_surfaces(client)
    source = seed()
    plan = recipe(source, nose_mm)
    call, calls = record_calls(client)

    revision = call("load", dict(scene=source))["revision"]
    original = client("export", dict(format="glb", ifRevision=revision))
    steps = manual_steps(call, source, nose_mm) if baseline else [dict(op="model_recipe", args=plan)]
    result = call("transaction", dict(ifRevision=revision, steps=steps))
    if not result["committed"] or result["revision"] != revision + 1:
        raise ValueError("Expected one committed revision")
    if sorted(result["changedParts"]) != sorted(VANES):
        raise ValueError(f"Unexpected part changes: {result['changedParts']}")
    model = call("export", dict(format="glb", ifRevision=result["revision"]))
    if grouped:
        scene = client("export", dict(format="json", ifRevision=result["revision"]))

    # Only load, modelling and GLB delivery count towards construction.
    # All other calls, including the editable scene export, count towards the total.
    locked = plan["lockParts"]
    before = bounds(client, original, locked)
    after = bounds(client, model, locked)
    drift = max(abs(after[key] - value) * 1000 for key, value in before.items())
    if drift != 0:
        raise ValueError(f"Locked bounds moved by {drift} mm")
    checks = [checkpoints(name, nose_mm) for name in VANES]
    initial = score(client, original, checks, grouped)
    final = score(client, model, checks, grouped)
    target = client("load", dict(scene=ideal(source, nose_mm)))
    reference = client("export", dict(format="glb", ifRevision=target["revision"]))
    report = dict(baseline=baseline, noseMm=nose_mm, discovery=discovery,
                  calls=calls, callCount=len(calls), allToolCalls=all_calls,
                  totalToolCalls=len(all_calls), changedParts=result["changedParts"],
                  lockedParts=len(locked), maxBoundDriftMm=drift, seed=initial, model=final)
    files = {"seed.glb": original, "model.glb": model, "ideal.glb": reference,
             "seed.json": source, "recipe.json": plan, "report.json": report}
    if grouped:
        files.update({"scene.json": scene, "checks.json": {"checks": checks}})
    output.mkdir(parents=True, exist_ok=False)
    for name, data in files.items():
        with (output / name).open("xb") as stream:
            stream.write(data if isinstance(data, bytes) else pretty(data).encode())
    return report


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("feta", help="Feta executable name or path")
    parser.add_argument("-o", "--output", type=Path, required=True, help="New output directory")
    parser.add_argument("--baseline", action="store_true", help="Fit and stage eight parts manually")
    parser.add_argument("--grouped", action="store_true",
                        help="Verify all vanes per GLB together and save scene.json and checks.json")
    parser.add_argument("--nose-mm", type=float, default=DEFAULT_NOSE,
                        help="Additional depth at the centre of each vane in mm (default 5)")
    args = parser.parse_args()
    if args.output.exists():
        parser.error(f"Output already exists: {args.output}")
    if not math.isfinite(args.nose_mm):
        parser.error("Choose a finite nose depth")
    try:
        with subprocess.Popen([args.feta, "mcp", "--compact"], encoding="utf-8",
                              stdin=subprocess.PIPE, stdout=subprocess.PIPE) as server:
            report = run(connect(server), args.output, args.baseline, args.nose_mm, args.grouped)
        for field in ("seed", "model"):
            del report[field]["parts"]
        print(pretty(report), end="")
        return 0 if report["model"]["pass"] else 1
    except (OSError, ValueError, RuntimeError, KeyError, TypeError, IndexError) as error:
        parser.error(str(error))


if __name__ == "__main__":
    raise SystemExit(main())
