"""Build a grooved pulley via MCP and check its profile before and after Packed export."""

import argparse
import hashlib
import math
from pathlib import Path
import subprocess

from surface import connect, pretty


SPEC = dict(
    name="pulley",
    profile_mm=[[0, 45], [8, 45], [8, 32], [22, 32], [22, 45], [30, 45], [30, 6], [0, 6]],
    fillets_mm=[2, 1, 5, 5, 1, 2, 0.75, 0.75],
    tolerance_mm=0.01,
)


def samples():
    """Use analytic quarter circles and straight spans independent of the tessellation."""
    # Axial station, radial distance of centre, starting angle, turn direction.
    corners = [
        (2, 43, 180, -1), (7, 44, 90, -1), (13, 37, 180, 1), (17, 37, 270, 1),
        (23, 44, 180, -1), (28, 43, 90, -1), (29.25, 6.75, 0, -1), (0.75, 6.75, -90, -1),
    ]
    section = []
    for (z, r, start, sign), radius in zip(corners, SPEC["fillets_mm"]):
        for i in range(13):
            a = math.radians(start + sign * 90 * (i + 0.5) / 13)
            section.append((z + radius * math.cos(a), r + radius * math.sin(a)))
    section.extend([(4, 45), (15, 6), (15, 32), (26, 45), (0, 18), (30, 18), (8, 40), (22, 40)])
    angles = [math.tau * (i + 0.31) / 17 for i in range(17)]
    return [[r * math.cos(a), z, r * math.sin(a)] for z, r in section for a in angles]


def individual_tools(call, manual):
    profile = []
    points = SPEC["profile_mm"]
    for i, radius in enumerate(SPEC["fillets_mm"]):
        fillet = call("geom_fillet_corner", dict(start=points[i - 1], corner=points[i],
                                                end=points[(i + 1) % len(points)], radius=radius))
        a, c, b = (fillet[k] for k in ("start", "center", "end"))
        # Bisect the right angle between the two endpoint radii.
        mid = [x + (y + z - 2 * x) / math.sqrt(2) for x, y, z in zip(c, a, b)]
        arc = call("geom_sample_arc", dict(start=a + [0], middle=mid + [0],
                                           end=b + [0], segments=16 if manual else 4))
        profile.extend(p[:2] for p in arc["points"])
    shape = dict(type="lathe", closed=True, axis=[0, 1, 0], profile=profile)
    if manual:
        shape["segments"] = 256
    return dict(name=SPEC["name"], unit="mm", shape=shape, material=dict(keep_positions=manual))


def run(client, output, mode):
    name, query = ("revolve_profile", "turned pulley") if mode == "revolve" else (
        "geom_fillet_corner", "fillet corner")
    ranked = client("discover_tools", dict(query=query, limit=4))["ranked"]
    tool = client("discover_tools", dict(name=name))["tool"]
    if name not in ranked or tool["name"] != name or not tool["inputSchema"]["properties"]:
        raise ValueError(f"Cannot discover {name} for {query!r}")
    calls = []

    def call(op, args):
        calls.append(op)
        return client(op, args)

    tol = SPEC["tolerance_mm"]
    if mode == "revolve":
        proposal = call(name, SPEC)
        part = proposal["part"]
        bound = proposal["measurements"]["errorBoundMm"]
        if not 0 <= bound <= tol or not part["material"]["keep_positions"]:
            raise ValueError("Expected a tolerance-bounded part with preserved float positions")
    else:
        part = individual_tools(call, mode == "manual")
    part["material"].update(metallic=0.8, roughness=0.29)
    part["color"] = "#D29A54"
    scene = dict(version=1, name="Pulley", parts=[part])
    revision = call("put", dict(part=part, ifRevision=0))["revision"]
    scale = call("check_scale", dict(part=part["name"], unit="mm", expectedSize=[90, 30, 90],
                                     tolerance=tol, ifRevision=revision))
    geometry = call("inspect_geometry", dict(ifRevision=revision))["parts"][0]
    if not scale["pass"] or not geometry["watertight"] or geometry["topology"]["components"] != 1:
        raise ValueError("Expected one watertight solid spanning 90 × 30 × 90 mm")
    # On the active session this checks both the native mesh and decoded Packed GLB.
    sample_args = dict(name=part["name"], unit="mm", tolerance=tol, points=samples())
    report = call("measure_surface_error", dict(sample_args, ifRevision=revision))
    if report["pointCount"] != 1904:
        raise ValueError("Incomplete reference sample set")
    if mode != "baseline" and not report["pass"]:
        raise ValueError(f"Pulley outside {tol} mm tolerance: {report}")
    if mode == "revolve":
        report["measurements"] = proposal["measurements"]
        if max(report[k]["maxErrorMm"] for k in ("native", "packed")) > bound:
            raise ValueError("A measured deviation exceeds the reported error bound")
    model = call("export", dict(format="glb", ifRevision=revision))
    report.update(mode=mode, discovery=dict(query=query, ranked=ranked),
                  calls=calls, callCount=len(calls), scale=scale, geometry=geometry,
                  packedBytes=len(model), sha256=hashlib.sha256(model).hexdigest())
    output.mkdir(parents=True, exist_ok=False)
    files = {"revolve.json": SPEC, "scene.json": scene, "samples.json": sample_args,
             "report.json": report, "model.glb": model}
    for filename, data in files.items():
        with (output / filename).open("xb") as stream:
            stream.write(data if isinstance(data, bytes) else pretty(data).encode())
    return report


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("feta", help="Feta executable name or path")
    parser.add_argument("-o", "--output", required=True, type=Path, help="New output directory")
    modes = parser.add_mutually_exclusive_group()
    modes.add_argument("--baseline", action="store_const", dest="mode", const="baseline",
                       help="32 sides, 4 chords per corner. Report the expected tolerance miss.")
    modes.add_argument("--manual", action="store_const", dest="mode", const="manual",
                       help="256 sides, 16 chords per corner and preserved float positions")
    args = parser.parse_args()
    if args.output.exists():
        parser.error(f"Output already exists: {args.output}")
    try:
        with subprocess.Popen([args.feta, "mcp", "--compact"], encoding="utf-8",
                              stdin=subprocess.PIPE, stdout=subprocess.PIPE) as server:
            report = run(connect(server), args.output, args.mode or "revolve")
        print(pretty(report), end="")
    except (OSError, ValueError, RuntimeError, KeyError, TypeError, IndexError) as error:
        parser.error(str(error))


if __name__ == "__main__":
    main()
