"""Build a drive plate through Feta MCP and check the curved walls of the packed GLB."""

import argparse
import math
from pathlib import Path
import subprocess

from surface import connect, measure_glb, pretty


def plate():
    holes = [dict(type="circle", center_mm=[0, 0], radius_mm=21)]
    holes.extend(dict(type="circle", center_mm=[x, y], radius_mm=3.5)
                 for x in (-55, 55) for y in (-27, 27))
    holes.extend(dict(type="slot", center_mm=[0, y], length_mm=24, width_mm=8)
                 for y in (-34, 34))
    return dict(name="plate", plane="xy", distance_mm=6, tolerance_mm=0.01, holes=holes,
                profile=dict(type="rectangle", size_mm=[160, 96], radius_mm=32))


def checkpoints():
    # Sample the intended circular arcs at mid-thickness, independent of tessellation.
    points = []

    def arc(x, y, radius, start, sweep, count):
        for i in range(count):
            a = math.radians(start + sweep * i / count)
            points.append([x + radius * math.cos(a), y + radius * math.sin(a), 3])

    for i, (x, y) in enumerate([(48, 16), (-48, 16), (-48, -16), (48, -16)]):
        arc(x, y, 32, i * 90, 90, 360)
    for x in (-55, 55):
        for y in (-27, 27):
            arc(x, y, 3.5, 0, 360, 720)
    arc(0, 0, 21, 0, 360, 1440)
    for y in (-34, 34):
        arc(8, y, 4, -90, 180, 360)
        arc(-8, y, 4, 90, 180, 360)
    return dict(name="plate", unit="mm", tolerance=0.01, points=points)


def rebuild(call):
    """Reproduce the sketch workflow with the optional local CAD backend."""
    def profile(kind, **args):
        return call("profile_" + kind, args)["feature"]["resolved"]

    outer = profile("rounded_rectangle", width_mm=160, height_mm=96, radius_mm=32)
    slot = profile("rounded_slot", length_mm=24, width_mm=8)
    flange = profile("flange", width_mm=160, height_mm=96, bore_mm=42,
                     pitch_u_mm=110, pitch_v_mm=54, hole_mm=7)
    holes = flange["holes"]
    for center in (-34, 34):
        points = [[x, y + center] for x, y in slot["profile"]["points_mm"]]
        holes.append(dict(type="polygon", points_mm=points))
    sketch = dict(id="outline", plane="xy", profile=outer["profile"], holes=holes)
    design = call("create_sketch", dict(name="Drive plate", feature=sketch))["design"]
    extrusion = dict(id="plate", sketch="outline", distance_mm=6)
    design = call("extrude", dict(design=design, feature=extrusion))["design"]
    return design, call("cad_rebuild", dict(design=design, toleranceMm=0.005))


def discover(client, baseline):
    name = "profile_rounded_rectangle" if baseline else "extrude_profile"
    query = name.replace("_", " ")
    ranked = client("discover_tools", dict(query=query, limit=4))["ranked"]
    if name not in ranked:
        raise ValueError(f"{name} missing from search results for {query!r}")
    tool = client("discover_tools", dict(name=name))["tool"]
    if tool["name"] != name or not tool["inputSchema"]["properties"]:
        raise ValueError(f"Missing input schema for {name}")
    return dict(query=query, ranked=ranked, tool=name, inputs=list(tool["inputSchema"]["properties"]))


def check_geometry(geometry):
    part, = geometry["parts"]
    if part["part"] != "plate" or geometry["units"] != "m":
        raise ValueError("Expected one plate in metres")
    size = [value * 1000 for value in part["size"]]
    if len(size) != 3 or any(abs(a - b) > 0.01 for a, b in zip(size, [160, 96, 6])):
        raise ValueError(f"Unexpected dimensions in mm: {size}")
    topology = part["topology"]
    # For a closed triangle mesh V - E + F = V - F/2 = 2 - 2g, with g = 7 holes.
    if (not part["watertight"] or topology["components"] != 1 or
            any(value for key, value in topology.items() if key != "components") or
            part["weldedVertices"] - part["triangles"] / 2 != -12):
        raise ValueError("Expected one closed, consistently wound plate with seven through holes")


def run(client, output, baseline):
    discovery = discover(client, baseline)
    calls = []

    def call(name, args):
        calls.append(name)
        return client(name, args)

    request = plate()
    samples = checkpoints()
    files = {"request.json": request, "check.json": samples}
    if baseline:
        files["design.json"], result = rebuild(call)
        scene = result["scene"]
        measurements = result["parts"]
    else:
        result = call("extrude_profile", request)
        scene = dict(version=1, name="Drive plate", parts=[result["part"]])
        measurements = result["measurements"]

    part, = scene["parts"]
    part.update(color="#29777B", material=dict(metallic=0.68, roughness=0.32))
    if baseline:
        applied = call("load", dict(scene=scene, ifRevision=result["revision"]))
    else:
        applied = call("put", dict(part=part, ifRevision=result["revision"]))
    revision = applied["revision"]
    geometry = call("inspect_geometry", dict(ifRevision=revision))
    check_geometry(geometry)
    model = call("export", dict(format="glb", standard=False, ifRevision=revision))
    verified = measure_glb(call, model, dict(samples, ifRevision=revision))
    report = {"discovery": discovery, "calls": calls, "measurements": measurements,
              "geometry": geometry, "packedBytes": len(model), "verification": verified,
              "pass": verified["pass"]}
    files.update({"scene.json": scene, "model.glb": model, "report.json": report})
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
                        help="Compare the older CAD workflow. Expect exit 1 at 0.01 mm.")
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
