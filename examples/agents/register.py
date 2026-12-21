"""Fit a 31-part heat sink to four landmarks and verify 24 other corners on the Packed GLB."""

import argparse
import itertools
import math
from pathlib import Path
import subprocess

from surface import connect, measure_glb, pretty

AXIS = [-1, 2, 3]
ANGLE = 27
TOOL = "register_landmarks"


def survey(point):
    """Simulate a survey in mm using a known rigid pose, independent of Feta."""
    angle = math.radians(ANGLE)
    c, s = math.cos(angle), math.sin(angle)
    x, y, z = point
    axis = [n / math.sqrt(14) for n in AXIS]
    i, j, k = axis
    cross = [j * z - k * y, k * x - i * z, i * y - j * x]
    dot = i * x + j * y + k * z
    return [t + c * u + s * v + (1 - c) * q * dot
            for t, u, v, q in zip([140, 60, -35], point, cross, axis)]


def layout(call):
    scene = dict(version=1, name="Heat sink", unit="mm", parts=[
        dict(name="base", shape=dict(type="box", size=[160, 8, 100]), color="#D8834C"),
        dict(name="fin", shape=dict(type="box", size=[3, 24, 42])),
    ])
    bank = ["fin"] + [f"fin_{n}" for n in range(2, 16)]
    fins = bank + ["back_" + name for name in bank]
    # Scene operations take metres even when the source part dimensions use mm.
    steps = [
        ("scene_mate", dict(parts=["fin"], reference="base", axis="y", side="max")),
        ("scene_translate", dict(parts=["fin"], offset=[-0.07, 0, -0.024])),
        ("scene_linear_array", dict(parts=["fin"], step=[0.01, 0, 0], count=15)),
        ("scene_mirror", dict(parts=bank, axis="z", plane=0, copyPrefix="back_")),
        ("scene_material", dict(parts=fins, color="#2B6973", material=dict(metallic=0.62, roughness=0.31))),
    ]
    for op, args in steps:
        scene = call(op, dict(scene=scene, ifRevision=0, **args))["scene"]
    return scene


def request_for(scene):
    # Fit only the four base mid-plane landmarks. Check corners on three solids.
    landmarks = itertools.product([-80, 80], [0], [-50, 50])
    pairs = [dict(source=p, target=survey(p)) for p in landmarks]
    checks = []
    for name, center, half in [
        ("base", [0, 0, 0], [80, 4, 50]),
        ("fin", [-70, 16, -24], [1.5, 12, 21]),
        ("back_fin_15", [70, 16, 24], [1.5, 12, 21]),
    ]:
        corners = [[q + u * v for q, u, v in zip(center, half, sign)]
                   for sign in itertools.product([-1, 1], repeat=3)]
        checks.append(dict(name=name, points=[survey(p) for p in corners]))
    return dict(scene=scene, unit="mm", tolerance=0.01, pairs=pairs, checkpoints=checks)


def discover(call, baseline):
    name = "scene_rotate" if baseline else TOOL
    query = "scene rotate" if baseline else "align measured landmarks"
    ranked = call("discover_tools", dict(query=query, limit=4))["ranked"]
    if name not in ranked:
        raise ValueError(f"{name} missing from search results for {query!r}")
    tool = call("discover_tools", dict(name=name))["tool"]
    inputs = list(tool["inputSchema"]["properties"])
    if tool["name"] != name or not inputs:
        raise ValueError(f"Missing input schema for {name}")
    return dict(query=query, ranked=ranked, tool=name, inputs=inputs)


def known_pose(call, request):
    # Give the baseline the exact rotation. The four source points average to zero.
    rotation = call("scene_rotate", dict(scene=request["scene"], direction=AXIS,
                                         degrees=ANGLE, pivot=[0, 0, 0], ifRevision=0))
    pairs = request["pairs"]
    offset = [sum(p["target"][i] for p in pairs) / (1000 * len(pairs)) for i in range(3)]
    return call("scene_translate", dict(scene=rotation["scene"], offset=offset, ifRevision=0))


def validate(geometry):
    parts = geometry["parts"]
    if len(parts) != 31 or geometry["units"] != "m":
        raise ValueError("Expected 31 parts in metres")
    errors = []
    for part in parts:
        topology = part["topology"]
        if (not part["watertight"] or topology["components"] != 1 or
                any(v for k, v in topology.items() if k != "components")):
            raise ValueError(f"Invalid solid {part['part']!r}")
        volume = 160 * 8 * 100 if part["part"] == "base" else 3 * 24 * 42
        errors.append(abs(part["volumeM3"] * 1e9 - volume))
    if max(errors) > 1:
        raise ValueError("Part volume changed by more than 1 cubic millimetre")
    return dict(partCount=len(parts), watertight=True, maxVolumeErrorMm3=max(errors))


def run(call, output, baseline):
    discovery = discover(call, baseline)
    request = request_for(layout(call))
    files = {"request.json": request}
    report = {"discovery": discovery, "baseline": baseline, "pass": False}
    if baseline:
        result = known_pose(call, request)
    else:
        result = call(TOOL, dict(request, ifRevision=0))
        report["registration"] = result["report"]
    if baseline or result["pass"]:
        applied = call("load", dict(scene=result["scene"], ifRevision=result["revision"]))
        revision = applied["revision"]
        report["validation"] = validate(call("inspect_geometry", dict(ifRevision=revision)))
        model = call("export", dict(format="glb", standard=False, ifRevision=revision))
        checks = [measure_glb(call, model, dict(group, unit=request["unit"],
                              tolerance=request["tolerance"], ifRevision=revision))
                  for group in request["checkpoints"]]
        report.update({
            "packedBytes": len(model), "verification": checks,
            "pointCount": sum(c["pointCount"] for c in checks),
            "maxErrorMm": max(c["delivered"]["maxErrorMm"] for c in checks),
            "outsideTolerance": sum(c["delivered"]["outsideTolerance"] for c in checks),
            "pass": all(c["pass"] for c in checks),
        })
        files.update({"scene.json": result["scene"], "model.glb": model})
    files["report.json"] = report
    output.mkdir(parents=True, exist_ok=False)
    for name, value in files.items():
        with (output / name).open("xb") as stream:
            stream.write(value if isinstance(value, bytes) else pretty(value).encode())
    return report


def main():
    parser = argparse.ArgumentParser(
        description=__doc__, epilog="Exit 0 on pass, 1 outside tolerance, 2 on error."
    )
    parser.add_argument("feta", help="Feta executable name or path")
    parser.add_argument("-o", "--output", required=True, type=Path, help="New output directory")
    parser.add_argument("--baseline", action="store_true",
                        help="Supply the exact pose manually and use default Packed precision")
    args = parser.parse_args()
    if args.output.exists():
        parser.error(f"Output already exists: {args.output}")
    try:
        with subprocess.Popen([args.feta, "mcp", "--compact"], encoding="utf-8",
                              stdin=subprocess.PIPE, stdout=subprocess.PIPE) as server:
            report = run(connect(server), args.output, args.baseline)
        print(pretty(report), end="")
        return 0 if report["pass"] else 1
    except (OSError, ValueError, RuntimeError, KeyError, TypeError, IndexError) as error:
        parser.error(str(error))


if __name__ == "__main__":
    raise SystemExit(main())
