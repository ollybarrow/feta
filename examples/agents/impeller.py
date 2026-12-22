"""Build a parametric impeller via MCP, check the solid arrays and export a Packed GLB."""

import argparse
import hashlib
import json
import math
from pathlib import Path
import subprocess

from surface import connect, pretty


def seed():
    def part(name, profile, depth, holes=()):
        shape = dict(type="profile_extrusion", plane="xz", profile=profile,
                     holes=holes, distance=depth, tolerance=0.025)
        return dict(name=name, shape=shape)

    def annulus(name, radius, depth):
        return part(name, dict(type="circle", radius=radius), depth, [dict(type="circle", radius=6)])

    def edge(i, side):
        t = i / 12
        angle = math.radians(45 * t * t - 12 * t + side * (4 - 2.5 * t))
        radius = 18 + 35 * t
        return [radius * math.cos(angle), radius * math.sin(angle)]

    outline = [edge(i, -1) for i in range(13)] + [edge(i, 1) for i in reversed(range(13))]
    return dict(version=1, name="Impeller", unit="mm", parts=[
        annulus("base", 56, 6), annulus("hub", 16, 18),
        part("vane", dict(type="polygon", points=outline), 12),
        part("pin", dict(type="circle", radius=2), 2),
    ])


def names(name, count):
    return [name] + [f"{name}_{i}" for i in range(2, count + 1)]


def recipe(vanes):
    def mate(name, reference):
        return dict(op="scene_mate", args=dict(parts=[name], reference=reference, axis="y", side="max"))

    def ring(name, count):
        args = dict(parts=[name], direction=[0, 1, 0], pivot=[0, 0, 0], count=count)
        return dict(op="scene_radial_array", args=args, saveAs=name + "s")

    def finish(color, parts=None, use=None):
        args = dict(color=color, material=dict(metallic=0.71, roughness=0.31))
        if parts:
            args["parts"] = parts
        step = dict(op="scene_material", args=args)
        if use:
            step["use"] = use
        return step

    # The seed uses mm. Scene transforms use metres.
    orbit = {"$div": ["$pinOrbitMm", 1000]}
    steps = [
        mate("hub", "base"), finish("#254655", parts=["base", "hub"]),
        dict(op="scene_align", args=dict(parts=["vane"], axis="y", mark="min", at=0.006)),
        ring("vane", "$vaneCount"), finish("#50B6B0", use="vanes"),
        mate("pin", "hub"),
        dict(op="scene_translate", args=dict(parts=["pin"], offset=[orbit, 0, 0])),
        ring("pin", 6), finish("#E58C40", use="pins"),
    ]
    return dict(scene=seed(), parameters=dict(vaneCount=12, pinOrbitMm=11),
                overrides=dict(vaneCount=vanes), steps=steps)


def baseline(call, plan):
    """Resolve these two parameters and replay the same individual tools on older Feta."""
    scene = plan["scene"]
    vanes = plan["overrides"]["vaneCount"]
    groups = dict(vanes=names("vane", vanes), pins=names("pin", 6))
    transferred = 0
    for step in plan["steps"]:
        args = dict(step["args"], scene=scene, ifRevision=0)
        if step.get("use"):
            args["parts"] = groups[step["use"]]
        if args.get("count") == "$vaneCount":
            args["count"] = vanes
        if step["op"] == "scene_translate":
            args["offset"] = [plan["parameters"]["pinOrbitMm"] / 1000, 0, 0]
        scene = call(step["op"], args)["scene"]
        # Every proposed scene comes back to the client and goes straight back to Feta.
        transferred += 2 * len(json.dumps(scene, separators=(",", ":")).encode())
    return dict(op="load", args=dict(scene=scene)), transferred


def validate(geometry, vanes):
    parts = {p["part"]: p for p in geometry["parts"]}
    expected = ["base", "hub"] + names("vane", vanes) + names("pin", 6)
    if geometry["units"] != "m" or set(parts) != set(expected):
        raise ValueError("Unexpected parts or geometry units")
    for name, part in parts.items():
        if not part["watertight"] or part["topology"]["components"] != 1 or not part["volumeM3"]:
            raise ValueError(f"Expected one closed solid for {name}")

    # Compare every copy to its seed, rotating about world +Y.
    errors = []
    for name, count in [("vane", vanes), ("pin", 6)]:
        x, y, z = parts[name]["volumeCentroid"]
        for i, label in enumerate(names(name, count)):
            angle = math.tau * i / count
            c, s = math.cos(angle), math.sin(angle)
            target = [c * x + s * z, y, c * z - s * x]
            errors.append(1000 * math.dist(target, parts[label]["volumeCentroid"]))
            if not math.isclose(parts[label]["volumeM3"], parts[name]["volumeM3"], rel_tol=1e-5):
                raise ValueError(f"Volume changed on {label}")
    if max(errors) > 0.01:
        raise ValueError("A rotated centroid missed the target by more than 0.01 mm")
    return dict(partCount=len(parts), watertight=True, maxCentroidErrorMm=max(errors))


def run(client, output, vanes, manual):
    name = "scene_radial_array" if manual else "model_recipe"
    query = "radial array" if manual else "parametric modelling recipe"
    ranked = client("discover_tools", dict(query=query, limit=4))["ranked"]
    tool = client("discover_tools", dict(name=name))["tool"]
    if name not in ranked or tool["name"] != name or not tool["inputSchema"]["properties"]:
        raise ValueError(f"Cannot discover {name} for {query!r}")
    calls = []

    def call(op, args):
        calls.append(op)
        return client(op, args)

    plan = recipe(vanes)
    step, transferred = baseline(call, plan) if manual else (dict(op="model_recipe", args=plan), 0)
    check = dict(id="envelope", tool="check_scale",
                 args=dict(unit="mm", expectedSize=[112, 26, 112], tolerance=0.01))
    applied = call("transaction", dict(steps=[step], checks=[check], ifRevision=0))
    if not applied["committed"] or applied["revision"] != 1 or not applied["checks"][0]["pass"]:
        raise ValueError(f"Envelope check failed: {applied['checks']}")
    revision = applied["revision"]
    validation = validate(call("inspect_geometry", dict(ifRevision=revision)), vanes)
    model = call("export", dict(format="glb", ifRevision=revision))
    report = dict(vanes=vanes, baseline=manual, discovery=dict(query=query, ranked=ranked),
                  calls=calls, callCount=len(calls), sceneRoundTripBytes=transferred,
                  checks=applied["checks"], validation=validation,
                  packedBytes=len(model), sha256=hashlib.sha256(model).hexdigest())
    if not manual:
        report["recipe"] = applied["recipes"][0]
    output.mkdir(parents=True, exist_ok=False)
    for filename, value in [("recipe.json", plan), ("report.json", report), ("model.glb", model)]:
        with (output / filename).open("xb") as stream:
            stream.write(value if isinstance(value, bytes) else pretty(value).encode())
    return report


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("feta", help="Feta executable name or path")
    parser.add_argument("-o", "--output", required=True, type=Path, help="New output directory")
    parser.add_argument("--vanes", default=12, type=int, help="Vane count (2–36, default 12)")
    parser.add_argument("--baseline", action="store_true", help="Run nine separate scene proposals")
    args = parser.parse_args()
    if args.output.exists():
        parser.error(f"Output already exists: {args.output}")
    if not 2 <= args.vanes <= 36:
        parser.error("Choose 2–36 vanes to keep the blades separated")
    try:
        with subprocess.Popen([args.feta, "mcp", "--compact"], encoding="utf-8",
                              stdin=subprocess.PIPE, stdout=subprocess.PIPE) as server:
            report = run(connect(server), args.output, args.vanes, args.baseline)
        print(pretty(report), end="")
    except (OSError, ValueError, RuntimeError, KeyError, TypeError, IndexError) as error:
        parser.error(str(error))


if __name__ == "__main__":
    main()
