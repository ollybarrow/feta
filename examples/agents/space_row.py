"""Replay a Build station equal-gap recipe and measure the exported row over MCP."""

import argparse
import json
from pathlib import Path
import subprocess
import tempfile

from span_gap import NATIVE_MM, PACKED_MM, finite, minimum
from surface import connect, pretty, read_object, record_calls


def names(values):
    if not isinstance(values, list) or not all(isinstance(v, str) and v for v in values):
        raise ValueError("Expected a list of part names")
    # model_recipe expands parameters before it validates the scene edit.
    if any(v.startswith("$") and not v.startswith("$$") for v in values):
        raise ValueError("Escape a leading $ in a part name with $$")
    return [v[1:] if v.startswith("$$") else v for v in values]


def validate(scene, recipe):
    steps = recipe.get("steps")
    if (set(recipe) != {"steps", "lockParts"} or not isinstance(steps, list)
            or len(steps) != 1 or not isinstance(steps[0], dict)
            or set(steps[0]) != {"op", "args"} or steps[0]["op"] != "scene_distribute"):
        raise ValueError("Expected one scene_distribute step and lockParts")
    args = steps[0]["args"]
    if (not isinstance(args, dict) or set(args) != {"parts", "axis", "spacing"}
            or args["spacing"] != "surface" or args["axis"] not in ("x", "y", "z")):
        raise ValueError("Expected parts, a world axis and surface spacing")
    row = names(args["parts"])
    known = {part["name"] for part in scene["parts"]}
    if not 3 <= len(row) <= 12 or len(set(row)) != len(row) or not set(row) <= known:
        raise ValueError("Choose 3 to 12 distinct parts in the original scene")
    if sorted(names(recipe["lockParts"])) != sorted(known - set(row[1:-1])):
        raise ValueError("Lock both ends and every part outside the row")
    return row, args["axis"]


def spread(values):
    return max(values) - min(values)


def verify(call, result, row, axis, glb):
    info = result["recipes"][0]["steps"][0]["distribution"]
    if info["parts"] != row or info["axis"] != axis:
        raise ValueError("Expected the row in increasing order along the selected axis")
    offsets, before, native = info["offsetsMm"], info["beforeMm"], info["afterMm"]
    if (len(offsets) != len(row) or offsets[0] != 0 or offsets[-1] != 0
            or not all(map(finite, offsets)) or len(before) != len(row) - 1
            or len(native) != len(before) or any(not finite(v) or v < 0 for v in before + native)):
        raise ValueError("Invalid spacing report or shifted endpoints")
    if spread(native) > 2 * NATIVE_MM:
        raise ValueError("Native row gap spread exceeds tolerance")
    delivered, witnesses = [], []
    for a, b in zip(row, row[1:]):
        pair = dict(a=a, b=b, ifRevision=result["revision"])
        distance, points = minimum(call, pair, glb)
        delivered.append(distance)
        witnesses.append(points)
    if (spread(delivered) > 2 * PACKED_MM
            or any(abs(a - b) > 2 * PACKED_MM for a, b in zip(native, delivered))):
        raise ValueError("GLB row gaps exceed tolerance")
    summary = dict(parts=row, axis=axis, offsetsMm=offsets, beforeMm=before,
                   nativeMm=native, deliveredMm=delivered, beforeSpreadMm=spread(before),
                   nativeSpreadMm=spread(native), deliveredSpreadMm=spread(delivered))
    return summary, witnesses


def build(send, scene, recipe):
    row, axis = validate(scene, recipe)
    call, calls = record_calls(send)
    tool = call("discover_tools", dict(name="scene_distribute"))["tool"]
    properties = tool["inputSchema"]["properties"]
    if "surface" not in properties.get("spacing", {}).get("enum", []):
        raise ValueError("This Feta version lacks scene_distribute surface spacing")
    revision = call("load", dict(scene=scene))["revision"]
    original = call("export", dict(format="json", ifRevision=revision))
    step = dict(op="model_recipe", args=recipe)
    result = call("transaction", dict(steps=[step], ifRevision=revision))
    if not result["committed"] or result["revision"] != revision + 1:
        raise ValueError("Expected a single committed revision")
    revision = result["revision"]
    current = call("export", dict(format="json", ifRevision=revision))
    old, new = (json.loads(data)["parts"] for data in (original, current))
    if [p["name"] for p in old] != [p["name"] for p in new]:
        raise ValueError("The assembly part list changed")
    changed = sorted(p["name"] for p, q in zip(old, new) if p != q)
    if changed != sorted(result["changedParts"]) or not set(changed) <= set(row[1:-1]):
        raise ValueError("Unexpected part changes outside the proposed edit")
    glb = call("export", dict(format="glb", ifRevision=revision))
    summary, witnesses = verify(call, result, row, axis, glb)
    summary.update(lockedParts=len(recipe["lockParts"]), changedParts=changed, totalToolCalls=len(calls))
    report = dict(summary, deliveredPointsMm=witnesses, allToolCalls=calls,
                  nativeToleranceMm=2 * NATIVE_MM, deliveredToleranceMm=2 * PACKED_MM)
    report["pass"] = True
    files = {"scene.json": current, "model.glb": glb, "recipe.json": pretty(recipe).encode(),
             "report.json": pretty(report).encode()}
    return files, summary, original


def main():
    parser = argparse.ArgumentParser(description=__doc__, allow_abbrev=False)
    parser.add_argument("feta", help="Feta executable")
    parser.add_argument("scene", type=Path, help="Original scene")
    parser.add_argument("recipe", type=Path, help="Saved equal-gap recipe")
    parser.add_argument("-o", "--output", type=Path, required=True, help="New output directory")
    args = parser.parse_args()
    try:
        if args.output.exists() or args.output.is_symlink():
            raise ValueError("Choose a new output directory")
        scene, recipe = read_object(args.scene), read_object(args.recipe)
        with subprocess.Popen([args.feta, "mcp", "--compact"], encoding="utf-8",
                              stdin=subprocess.PIPE, stdout=subprocess.PIPE) as server:
            files, summary, original = build(connect(server), scene, recipe)
        args.output.parent.mkdir(parents=True, exist_ok=True)
        with tempfile.TemporaryDirectory(dir=args.output.parent) as stage:
            root = Path(stage)
            (root / "before.json").write_bytes(original)
            for name, data in files.items():
                (root / name).write_bytes(data)
            subprocess.run([args.feta, "visualize", root / "scene.json", "--compare",
                            root / "before.json", "-o", root / "review.html"],
                           check=True, stdout=subprocess.DEVNULL)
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
