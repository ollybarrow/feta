"""Sweep a coolant line over two perpendicular bends and verify its Packed GLB."""

import argparse
import math
from pathlib import Path
import subprocess

from surface import connect, measure_glb, pretty


PATH = [[0, 0, 0], [0, 0, 80], [105, 0, 80], [105, 90, 80]]
TOLERANCE = 0.05


def checkpoints():
    # Independent of either mesh. The second bend always targets R32, even for CAD.
    points = []
    for radius in (7, 9):
        for i in range(23):
            angle = (i + 0.37) * math.tau / 23
            u, v = radius * math.cos(angle), radius * math.sin(angle)
            points.extend([[u, v, 20], [50, u, 80 + v], [105 + u, 60, 80 + v]])
            for j in range(17):
                bend = (j + 0.4) * math.pi / 34
                c, s = math.cos(bend), math.sin(bend)
                points.extend([[24 - (24 - u) * c, v, 56 + (24 - u) * s],
                               [73 + (32 - u) * s, 32 - (32 - u) * c, 80 + v]])
    return dict(name="tube", unit="mm", tolerance=TOLERANCE, points=points)


def proposal(cad_radius):
    if cad_radius is None:
        return "sweep_tube", dict(name="tube", path_mm=PATH, outside_mm=18, wall_mm=2,
                                  bend_radii_mm=[24, 32], tolerance_mm=TOLERANCE)
    section = dict(id="section", op="sketch", plane="xy",
                   profile=dict(type="circle", radius_mm=9),
                   holes=[dict(type="circle", radius_mm=7)])
    sweep = dict(id="tube", op="sweep", sketch="section", path_mm=PATH, bend_radius_mm=cad_radius)
    design = dict(version=1, name="Coolant", units="mm", features=[section, sweep])
    return "cad_rebuild", dict(design=design, toleranceMm=TOLERANCE)


def discover(client, name, request):
    query = "bend a hollow tube" if name == "sweep_tube" else "cad rebuild"
    ranked = client("discover_tools", dict(query=query, limit=4))["ranked"]
    tool = client("discover_tools", dict(name=name))["tool"]
    schema = tool["inputSchema"]
    if name not in ranked or tool["name"] != name:
        raise ValueError(f"Cannot discover {name} for {query!r}")
    if not request.keys() <= schema["properties"].keys() or set(schema.get("required", [])) - request.keys():
        raise ValueError(f"Request does not match {name} input fields")
    return dict(query=query, ranked=ranked, tool=name, inputs=list(schema["properties"]))


def check_geometry(geometry, cad_radius, measurements):
    part, = geometry["parts"]
    if part["part"] != "tube" or geometry["units"] != "m":
        raise ValueError("Expected one tube in metres")
    # One closed orientable component with Euler characteristic zero has one through hole.
    topology = part["topology"]
    if (not part["watertight"] or topology["components"] != 1 or
            any(value for key, value in topology.items() if key != "components") or
            2 * part["weldedVertices"] != part["triangles"]):
        raise ValueError("Expected a watertight tube with one open bore")
    # Each quarter circle replaces two straight sections of length R.
    radii = 24 + 32 if cad_radius is None else 2 * cad_radius
    length = 80 + 105 + 90 + (math.pi / 2 - 2) * radii
    volume = math.pi * (9**2 - 7**2) * length
    mesh_volume = part["volumeM3"] * 1e9
    if not math.isclose(mesh_volume, volume, rel_tol=0.01):
        raise ValueError("Mesh volume differs from the swept annulus by over 1%")
    if cad_radius is None:
        if (not measurements["watertight"] or
                not math.isclose(measurements["centerlineMm"], length, abs_tol=1e-6) or
                not math.isclose(measurements["volumeMm3"], mesh_volume, rel_tol=1e-5)):
            raise ValueError("Inconsistent tube measurements")
    return dict(centerlineMm=length, volumeMm3=volume, meshVolumeMm3=mesh_volume)


def run(client, output, cad_radius):
    name, request = proposal(cad_radius)
    discovery = discover(client, name, request)
    calls = []

    def call(tool, arguments):
        calls.append(tool)
        return client(tool, arguments)

    result = call(name, request)
    if cad_radius is None:
        part = result["part"]
        if not part["material"]["keep_positions"]:
            raise ValueError("Expected preserved float positions")
        scene = dict(version=1, name="Coolant", parts=[part])
        measurements = result["measurements"]
    else:
        scene = result["scene"]
        part, = scene["parts"]
        measurements = result["parts"]
    part.update(color="#29777B", material=dict(metallic=0.68, roughness=0.32, keep_positions=True))
    if cad_radius is None:
        applied = call("put", dict(part=part, ifRevision=result["revision"]))
    else:
        applied = call("load", dict(scene=scene, ifRevision=result["revision"]))
    revision = applied["revision"]
    geometry = call("inspect_geometry", dict(ifRevision=revision))
    analytic = check_geometry(geometry, cad_radius, measurements)
    model = call("export", dict(format="glb", standard=False, ifRevision=revision))
    samples = checkpoints()
    verified = measure_glb(call, model, dict(samples, ifRevision=revision))
    if verified["pointCount"] != 1702:
        raise ValueError("Incomplete checkpoint set")
    report = {"discovery": discovery, "calls": calls, "measurements": measurements,
              "geometry": geometry, "analytic": analytic, "packedBytes": len(model),
              "verification": verified, "pass": verified["pass"]}
    camera = {"toward_camera": [0.64, 0.83, -1.0]}
    files = {"request.json": request, "check.json": samples, "scene.json": scene, "camera.json": camera,
             "model.glb": model, "report.json": report}
    output.mkdir(parents=True, exist_ok=False)
    for filename, data in files.items():
        with (output / filename).open("xb") as stream:
            stream.write(data if isinstance(data, bytes) else pretty(data).encode())
    return report


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("output", type=Path, help="New output directory")
    parser.add_argument("--feta", default="feta", help="Feta executable name or path")
    parser.add_argument("--cad-radius", type=float, metavar="MM",
                        help="Compare a uniform-radius CAD sweep. Allow the expected tolerance miss.")
    args = parser.parse_args()
    if args.output.exists():
        parser.error(f"Output already exists: {args.output}")
    try:
        with subprocess.Popen([args.feta, "mcp", "--compact"], encoding="utf-8",
                              stdin=subprocess.PIPE, stdout=subprocess.PIPE) as server:
            report = run(connect(server), args.output, args.cad_radius)
        verified = report["verification"]
        delivered = verified["delivered"]
        print(pretty({"tool": report["discovery"]["tool"], "pointCount": verified["pointCount"],
                      "maxErrorMm": delivered["maxErrorMm"],
                      "outsideTolerance": delivered["outsideTolerance"], "pass": report["pass"]}), end="")
        return 0 if report["pass"] or args.cad_radius is not None else 1
    except (OSError, ValueError, RuntimeError, KeyError, TypeError, IndexError) as error:
        parser.error(str(error))


if __name__ == "__main__":
    raise SystemExit(main())
