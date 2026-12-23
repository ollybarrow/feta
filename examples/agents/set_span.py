"""Move B along A → B with --distance-mm or replay the signed XYZ target with --from-preview."""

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


def placement(request, distance, delta, span):
    if distance is not None:
        if not finite(distance) or distance <= 0:
            raise ValueError("--distance-mm must be positive and finite")
        if abs(distance - span) < 1e-9:
            raise ValueError("The requested distance is already set")
        target = [v / span * distance for v in delta]
        offset = [v / span * (distance - span) / 1000 for v in delta]
        return target, offset, distance

    preview = request.get("placement")
    if not isinstance(preview, dict) or set(preview) != {"targetDeltaMm"}:
        raise ValueError("--from-preview requires placement with only targetDeltaMm")
    target = xyz(preview["targetDeltaMm"])
    if any(abs(v) > 1_000_000 for v in target):
        raise ValueError("Each targetDeltaMm component must be within ±1,000,000 mm")
    # The viewer copies unedited components from the original, validated vector.
    original = request["measurement"]["deltaMm"]
    if math.dist(target, original) < 1e-9:
        raise ValueError("The requested placement is already set")
    return target, [(y - x) / 1000 for x, y in zip(original, target)], math.hypot(*target)


def checks(a, b):
    return [dict(name=p["name"], unit="mm", tolerance=PACKED_MM,
                 points=[[v * 1000 for v in p["pointM"]]]) for p in (a, b)]


def verify(call, points, revision, expected):
    report = call("verify_surfaces", dict(checks=points, ifRevision=revision))
    if not report["pass"] or any(p["native"]["maxErrorMm"] > NATIVE_MM for p in report["parts"]):
        raise ValueError("Stale or inaccurate anchors on native or Packed surfaces")
    if [p["name"] for p in report["parts"]] != [p["name"] for p in points]:
        raise ValueError("Expected measured parts in A, B order")
    for key, limit in (("native", NATIVE_MM), ("packed", PACKED_MM)):
        a, b = (xyz(p[key]["worst"]["closestMm"]) for p in report["parts"])
        actual = [y - x for x, y in zip(a, b)]
        if math.dist(actual, expected) > 2 * limit:
            raise ValueError(f"Measured {key} offset outside tolerance")
        report[key + "DeltaMm"] = actual
        report[key + "DistanceMm"] = math.dist(a, b)
    return report


def literal(name):
    # Keep user-defined names literal during recipe parameter resolution.
    return "$" + name if name.startswith("$") else name


def build(send, scene, request, distance):
    a, b, delta, span = anchors(scene, request)
    desired, offset, distance = placement(request, distance, delta, span)
    call, calls = record_calls(send)
    revision = call("load", dict(scene=scene))["revision"]
    original = call("export", dict(format="json", ifRevision=revision))
    before = verify(call, checks(a, b), revision, delta)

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
    after = verify(call, plan, revision, desired)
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
    # The decoded GLB's closest points must match the verified Packed points exactly.
    summary = dict(part=b["name"], originalMm=span, targetMm=distance, offsetM=offset,
                   targetDeltaMm=desired, nativeDeltaMm=after["nativeDeltaMm"],
                   deliveredDeltaMm=after["packedDeltaMm"],
                   nativeMm=after["nativeDistanceMm"], deliveredMm=after["packedDistanceMm"],
                   lockedParts=len(request["lockParts"]), totalToolCalls=len(calls))
    report = dict(summary, before=before, after=after, delivered=delivered, allToolCalls=calls,
                  nativeToleranceMm=NATIVE_MM, packedToleranceMm=PACKED_MM, anchors=[a, b])
    report["pass"] = True
    files = {"scene.json": current, "model.glb": glb, "recipe.json": pretty(recipe).encode(),
             "checks.json": pretty(dict(checks=plan)).encode(), "report.json": pretty(report).encode()}
    return files, summary, original


def main():
    parser = argparse.ArgumentParser(description=__doc__, allow_abbrev=False)
    parser.add_argument("feta")
    parser.add_argument("scene", type=Path)
    parser.add_argument("request", type=Path)
    target = parser.add_mutually_exclusive_group(required=True)
    target.add_argument("--distance-mm", type=float, help="Move along A → B to this distance")
    target.add_argument("--from-preview", action="store_true", help="Use the saved XYZ target")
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
