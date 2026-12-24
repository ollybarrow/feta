"""Prepare two selected-part requests and independently check the revised GLBs via MCP."""

import argparse
from hashlib import sha256
import math
from pathlib import Path
import subprocess

from display_case import BARS, POSTS, checkpoints, design
from surface import connect, discover_surfaces, measure_parts, pretty, read_object


BOLT = "Make this bolt 5 mm longer and keep the head fixed."
STOP = "Make this stop 5 mm thicker and keep the base fixed."


def meter(scene):
    if scene.get("unit", "m") != "m":
        raise ValueError("Use a native display_case scene in metres")
    parts = list(scene["parts"])
    profile = [(-3, 0), (-3, 3.6), (-2.6, 4), (0, 4), (0, 2), (11.6, 2), (12, 1.6), (12, 0)]
    for i, (x, y) in enumerate(POSTS.values(), 1):
        shape = dict(type="lathe", origin=[x/1000, y/1000, 0.0235], axis=[0, 0, -1],
                     segments=64, profile=[[s/1000, r/1000] for s, r in profile])
        parts.append(dict(name=f"Bolt {i}", color="#DF974A", shape=shape))
    return dict(scene, name="Beacon meter", parts=parts)


def check(name, points):
    return dict(name=name, unit="mm", tolerance=0.05, points=points)


def rings(x, y, stations):
    # Sample between tessellation vertices, in world millimetres.
    angles = [math.tau * (i + 0.25) / 32 for i in range(32)]
    return [[x + r * math.cos(a), y + r * math.sin(a), z]
            for z, r in stations for a in angles]


def led_checks(width=160):
    checks = checkpoints(width)
    checks.append(check("Frame", [[0, 41, 12], [0, -41, 12]]))
    checks.append(check("Screen", [[0, 23, 19], [0, -23, 19]]))
    for i, name in enumerate(BARS):
        x = (i - 4) * (width - 36) / 9
        checks.append(check(name, [[x, -12, 22.5], [x, -16, 21.75]]))
    for i, (x, y) in enumerate(POSTS.values(), 1):
        # Head cap, bevel, barrel and seat stay fixed. Only Bolt 3 reaches z=6.5.
        tip = 6.5 if i == 3 else 11.5
        stations = [(26.5, 2), (26.3, 3.8), (24.5, 4), (23.5, 3),
                    (22, 2), (tip + 1, 2), (tip + 0.2, 1.8), (tip, 1)]
        checks.append(check(f"Bolt {i}", rings(x, y, stations)))
    return checks


def rail_checks():
    points = [[0, 10, 0], [0, 10, -9]]
    for x in (-73, 73):
        points.extend(rings(x, 0, [(-4, 3.5)]))
    checks = [check("Rail", points)]
    for name, x, top in [("Stop", -36, 21), ("Slider", 36, 16)]:
        points = rings(x, 0, [(0.25, 3.5), (10, 3.5), (top - 0.25, 3.5)])
        points.extend([[x + dx, y, z] for dx in (-6, 6) for y in (-10, 10) for z in (0, top)])
        checks.append(check(name, points))
    return checks


def prepare(call, output, scene, part, instruction, checks):
    revision = call("load", dict(scene=scene, ifRevision=0))["revision"]
    request = dict(scene=scene["name"], part=part, instruction=instruction, revision=revision,
                   lockParts=[p["name"] for p in scene["parts"] if p["name"] != part])
    original = call("export", dict(format="json", ifRevision=revision))
    request["sourceSha256"] = sha256(original).hexdigest()
    model = call("export", dict(format="glb", ifRevision=revision))
    output.mkdir()
    for key, value in [("scene", scene), ("request", request), ("checks", dict(checks=checks))]:
        (output / f"{key}.json").write_text(pretty(value), encoding="utf-8")
    (output / "model.glb").write_bytes(model)


def verify(call, path, part, checks):
    discover_surfaces(call)
    rows = measure_parts(call, path.read_bytes(), checks, grouped=True)
    errors = {r["name"]: r["delivered"]["maxErrorMm"] for r in rows}
    return {"part": part, "pass": all(r["pass"] for r in rows), "toleranceMm": 0.05,
            "pointCount": sum(r["pointCount"] for r in rows), "maxErrorMm": errors[part],
            "otherPartsMaxErrorMm": max(err for name, err in errors.items() if name != part)}


def run(args):
    display = read_object(args.display) if args.display else None
    width = 160
    if display is not None:
        parts = {p["name"]: p["shape"] for p in display["parts"]}
        width = parts["Back"]["profile"]["size"][0] * 1000
    if args.output:
        args.output.mkdir(parents=True, exist_ok=False)
    report = {}
    jobs = [("led", "Bolt 3", BOLT, led_checks(width)), ("rail", "Stop", STOP, rail_checks())]
    for i, (key, part, instruction, checks) in enumerate(jobs):
        with subprocess.Popen([args.feta, "mcp", "--compact"], encoding="utf-8",
                              stdin=subprocess.PIPE, stdout=subprocess.PIPE) as server:
            call = connect(server)
            if args.verify:
                report[key] = verify(call, args.verify[i], part, checks)
                continue
            if key == "led":
                if display is None:
                    proposal = call("model_recipe", design())
                    if not proposal["pass"]:
                        raise ValueError("Display failed its dimension checks")
                    display = proposal["scene"]
                scene = meter(display)
            else:
                scene = read_object(Path(__file__).resolve().parents[1] / "disassembly/rail.json")
            prepare(call, args.output / key, scene, part, instruction, checks)
    if report:
        print(pretty(report), end="")
        return 0 if all(r["pass"] for r in report.values()) else 1


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("feta", help="Feta executable name or path")
    parser.add_argument("--display", type=Path, help="Use the same custom display scene for both runs")
    mode = parser.add_mutually_exclusive_group(required=True)
    mode.add_argument("-o", "--output", type=Path, help="New directory for the led and rail jobs")
    mode.add_argument("--verify", type=Path, nargs=2, metavar=("LED.glb", "RAIL.glb"))
    try:
        return run(parser.parse_args())
    except (OSError, RuntimeError, ValueError, KeyError, TypeError, IndexError) as error:
        parser.error(str(error))


if __name__ == "__main__":
    raise SystemExit(main())
