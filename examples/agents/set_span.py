"""Move the second measured part along A → B. Only --distance-mm directs the edit."""

import argparse
import json
import math
from pathlib import Path
import subprocess
import tempfile

from surface import connect, measure_parts, pretty, read_object, record_calls

NATIVE_MM = 0.001
PACKED_MM = 0.05


def finite(x):
    return type(x) in (int, float) and math.isfinite(x)


def xyz(values):
    if not isinstance(values, list) or len(values) != 3 or not all(map(finite, values)):
        raise ValueError("Expected three finite coordinates")
    return values


def anchors(scene, request):
    if request["pointSource"] != "measurement" or request["scene"] != scene["name"]:
        raise ValueError("Expected a measurement request from this scene")
    if not isinstance(request["instruction"], str) or not request["instruction"].strip():
        raise ValueError("Missing change description")
    data = request["measurement"]
    if not isinstance(data["points"], list) or len(data["points"]) != 2:
        raise ValueError("Expected two measurement points")
    a, b = data["points"]
    if a["name"] == b["name"]:
        raise ValueError("Measure between two different parts")
    names = {part["name"] for part in scene["parts"]}
    for point in (a, b):
        if point["name"] not in names or point["kind"] not in ("vertex", "surface"):
            raise ValueError("Unknown part or measurement kind")
        xyz(point["pointM"])
    if request["part"] != b["name"] or xyz(request["pointM"]) != b["pointM"]:
        raise ValueError("The change must target the second measurement point")
    locked = request["lockParts"]
    if not isinstance(locked, list) or sorted(locked) != sorted(names - {b["name"]}):
        raise ValueError("Lock every part except the second measured part")
    delta = [(y - x) * 1000 for x, y in zip(a["pointM"], b["pointM"])]
    span = math.hypot(*delta)
    if not finite(span) or span <= 0:
        raise ValueError("The measurement needs a finite, nonzero span")
    if (not finite(data["distanceMm"]) or abs(data["distanceMm"] - span) > 1e-8
            or math.dist(xyz(data["deltaMm"]), delta) > 1e-8):
        raise ValueError("Stored span or delta does not match the anchors")
    return a, b, delta, span


def checks(a, b):
    return [dict(name=p["name"], unit="mm", tolerance=PACKED_MM,
                 points=[[v * 1000 for v in p["pointM"]]]) for p in (a, b)]


def verify(call, points, revision, expected):
    report = call("verify_surfaces", dict(checks=points, ifRevision=revision))
    if not report["pass"] or any(p["native"]["maxErrorMm"] > NATIVE_MM for p in report["parts"]):
        raise ValueError("Stale or inaccurate anchors on native or Packed surfaces")
    for key, limit in (("native", NATIVE_MM), ("packed", PACKED_MM)):
        distance = math.dist(*(p[key]["worst"]["closestMm"] for p in report["parts"]))
        if abs(distance - expected) > 2 * limit:
            raise ValueError(f"Measured {key} span outside tolerance")
        report[key + "DistanceMm"] = distance
    return report


def literal(name):
    # Keep user-defined names literal during recipe parameter resolution.
    return "$" + name if name.startswith("$") else name


def build(send, scene, request, distance):
    if not finite(distance) or distance <= 0:
        raise ValueError("--distance-mm must be positive and finite")
    a, b, delta, span = anchors(scene, request)
    if abs(distance - span) < 1e-9:
        raise ValueError("The requested distance is already set")
    call, calls = record_calls(send)
    revision = call("load", dict(scene=scene))["revision"]
    original = call("export", dict(format="json", ifRevision=revision))
    before = verify(call, checks(a, b), revision, span)

    offset = [v / span * (distance - span) / 1000 for v in delta]
    target = dict(b, pointM=[x + dx for x, dx in zip(b["pointM"], offset)])
    move = dict(op="scene_translate", args=dict(parts=[literal(b["name"])], offset=offset))
    recipe = dict(lockParts=list(map(literal, request["lockParts"])), steps=[move])
    step = dict(op="model_recipe", args=recipe)
    result = call("transaction", dict(steps=[step], ifRevision=revision))
    if (not result["committed"] or result["revision"] != revision + 1
            or result["changedParts"] != [b["name"]]):
        raise ValueError("Expected a single revision moving only the second part")
    revision = result["revision"]
    plan = checks(a, target)
    after = verify(call, plan, revision, distance)
    current = call("export", dict(format="json", ifRevision=revision))

    def fixed(raw):
        return [p for p in json.loads(raw)["parts"] if p["name"] != b["name"]]

    if fixed(original) != fixed(current):
        raise ValueError("A locked part definition changed")
    glb = call("export", dict(format="glb", ifRevision=revision))
    delivered = measure_parts(call, glb, plan, grouped=True)
    for row, measured in zip(delivered, after["parts"], strict=True):
        if (not row["pass"] or row["name"] != measured["name"]
                or row["delivered"] != measured["packed"]):
            raise ValueError("Delivered GLB does not match the verified surfaces")
    summary = dict(part=b["name"], originalMm=span, targetMm=distance, offsetM=offset,
                   nativeMm=after["nativeDistanceMm"], deliveredMm=after["packedDistanceMm"],
                   lockedParts=len(request["lockParts"]), totalToolCalls=len(calls))
    report = dict(summary, before=before, after=after, delivered=delivered, allToolCalls=calls,
                  nativeToleranceMm=NATIVE_MM, packedToleranceMm=PACKED_MM, anchors=[a, b])
    report["pass"] = True
    files = {"scene.json": current, "model.glb": glb, "recipe.json": pretty(recipe).encode(),
             "checks.json": pretty(dict(checks=plan)).encode(), "report.json": pretty(report).encode()}
    return files, summary, original


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("feta")
    parser.add_argument("scene", type=Path)
    parser.add_argument("request", type=Path)
    parser.add_argument("--distance-mm", required=True, type=float)
    parser.add_argument("-o", "--output", required=True, type=Path, help="New output directory")
    args = parser.parse_args()
    try:
        if args.output.exists() or args.output.is_symlink():
            raise ValueError("Choose a new output directory")
        scene, request = read_object(args.scene), read_object(args.request)
        with subprocess.Popen([args.feta, "mcp", "--compact"], encoding="utf-8",
                              stdin=subprocess.PIPE, stdout=subprocess.PIPE) as server:
            files, summary, original = build(connect(server), scene, request, args.distance_mm)
        args.output.parent.mkdir(parents=True, exist_ok=True)
        with tempfile.TemporaryDirectory(dir=args.output.parent) as stage:
            root = Path(stage)
            (root / "before.json").write_bytes(original)
            for name, data in files.items():
                (root / name).write_bytes(data)
            subprocess.run([args.feta, "visualize", root / "scene.json", "--compare",
                            root / "before.json", "--checks", root / "checks.json",
                            "-o", root / "review.html"], check=True, stdout=subprocess.DEVNULL)
            args.output.mkdir()
            for name in (*files, "review.html"):
                (root / name).rename(args.output / name)
        print(pretty(summary), end="")
    except KeyError as error:
        parser.error(f"Missing required field {error}")
    except (OSError, OverflowError, RuntimeError, ValueError, TypeError, IndexError,
            subprocess.CalledProcessError) as error:
        parser.error(str(error))


if __name__ == "__main__":
    main()
