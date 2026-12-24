"""Replay an agent's signed length decision for a revision-bound selected part."""

import argparse
from hashlib import sha256
import json
import math
from pathlib import Path
import subprocess
import tempfile

from set_span import literal
from surface import connect, measure_parts, pretty, read_object, record_calls


def bind_viewer(call, request, revision):
    """Pair a fresh pick with its known source. Never rebind a stale job."""
    if "revision" in request or "sourceSha256" in request:
        raise ValueError("Request already bound to a scene")
    if request.get("pointSource") != "pickedSurface":
        raise ValueError("Expected a part picked on the model")
    original = call("export", dict(format="json", ifRevision=revision))
    if json.loads(original)["name"] != request["scene"]:
        raise ValueError("Different scene")
    hit = call("measure_surface_error", dict(name=request["part"], points=[request["pointM"]],
               unit="m", tolerance=0.00005, ifRevision=revision))
    if not hit["pass"]:
        raise ValueError("Picked location misses the source part")
    return dict(request, revision=revision, sourceSha256=sha256(original).hexdigest())


def plan(original, request, by_mm, fixed_face):
    # Revisions are session-local. Also match the exact canonical source snapshot.
    if sha256(original).hexdigest() != request["sourceSha256"]:
        raise ValueError("Different source snapshot, review the selection again")
    scene = json.loads(original)
    part, instruction = request["part"], request["instruction"]
    names = {p["name"] for p in scene["parts"]}
    if request["scene"] != scene["name"] or part not in names:
        raise ValueError("Wrong scene or missing selected part")
    if not isinstance(instruction, str) or not instruction.strip():
        raise ValueError("Expected a change request")
    locked = request["lockParts"]
    if not isinstance(locked, list) or sorted(locked) != sorted(names - {part}):
        raise ValueError("Lock every part except the target")
    if type(by_mm) not in (float, int) or not math.isfinite(by_mm) or by_mm == 0:
        raise ValueError("Expected a nonzero signed change in mm")
    args = dict(parts=[literal(part)], byMm=by_mm)
    if fixed_face is not None:
        args["fixedFace"] = fixed_face
    recipe = dict(steps=[dict(op="scene_extend", args=args)])
    if locked:
        recipe["lockParts"] = list(map(literal, locked))
    return recipe


def extend(send, request, by_mm, fixed_face=None):
    """Run in an isolated MCP session holding the agent's original scene."""
    call, calls = record_calls(send)
    tool = call("discover_tools", dict(name="scene_extend"))["tool"]
    if not {"byMm", "fixedFace", "parts"} <= tool["inputSchema"]["properties"].keys():
        raise ValueError("Missing scene_extend schema")
    revision, part = request["revision"], request["part"]
    if type(revision) is not int or revision < 1:
        raise ValueError("Missing source revision")
    original = call("export", dict(format="json", ifRevision=revision))
    recipe = plan(original, request, by_mm, fixed_face)
    job = dict(steps=[dict(op="model_recipe", args=recipe)], ifRevision=revision)
    preview = call("transaction", dict(job, dryRun=True))
    if not preview["pass"] or preview["committed"] or preview["changedParts"] != [part]:
        raise ValueError("Unexpected preview scope")
    step = preview["recipes"][0]["steps"][0]
    info = step["extension"]
    if (step["bakedParts"] or info["part"] != part or info["byMm"] != by_mm
            or abs(info["afterMm"] - info["beforeMm"] - by_mm) > 0.05):
        raise ValueError("Preview missed the length target or lost the editable shape")
    result = call("transaction", job)
    if (not result["committed"] or result["revision"] != revision + 1
            or result["changedParts"] != [part] or result["recipes"][0]["steps"][0] != step):
        raise ValueError("Unexpected revision or recipe result")
    current = call("export", dict(format="json", ifRevision=revision + 1))
    old, new = (json.loads(data)["parts"] for data in (original, current))
    if ([p["name"] for p in old] != [p["name"] for p in new]
            or [p["name"] for p, q in zip(old, new) if p != q] != [part]):
        raise ValueError("Unexpected part changes in exported scene")
    glb = call("export", dict(format="glb", ifRevision=revision + 1))
    delivery, = measure_parts(call, glb, [info["check"]], grouped=True)
    if not delivery["pass"]:
        raise ValueError("Export missed surface checks")
    summary = dict(part=part, beforeMm=info["beforeMm"], afterMm=info["afterMm"],
                   packedBeforeMm=info["packedBeforeMm"], packedAfterMm=info["packedAfterMm"],
                   fixedEndDriftMm=info["fixedEndDriftMm"],
                   lockedParts=len(request["lockParts"]), revision=revision + 1,
                   deliveredPeakMm=delivery["delivered"]["maxErrorMm"], calls=len(calls))
    report = dict(summary, request=request, extension=info, delivery=delivery, toolCalls=calls)
    files = {"scene.json": current, "model.glb": glb, "recipe.json": pretty(recipe).encode(),
             "checks.json": pretty(dict(checks=[info["check"]])).encode(),
             "report.json": pretty(report).encode()}
    return files, summary, original


def review(feta, root, part):
    # A new tip may be hidden inside a cover. Offer the same camera comparison
    # on the selected part in isolation, without touching the assembly export.
    def compare(prefix, output):
        subprocess.run([feta, "visualize", root / (prefix + "scene.json"), "--compare",
                        root / (prefix + "before.json"), "--checks", root / "checks.json",
                        "-o", root / output], check=True, stdout=subprocess.DEVNULL)

    compare("", "review.html")
    for name in ("before.json", "scene.json"):
        scene = read_object(root / name)
        scene["parts"] = [p for p in scene["parts"] if p["name"] == part]
        (root / ("detail-" + name)).write_text(pretty(scene), encoding="utf-8")
    compare("detail-", "detail.html")


def main():
    parser = argparse.ArgumentParser(description=__doc__, allow_abbrev=False)
    parser.add_argument("feta", help="Feta executable")
    parser.add_argument("scene", type=Path)
    parser.add_argument("request", type=Path, help="Selection with source digest and revision")
    parser.add_argument("--from-viewer", action="store_true",
                        help="Bind a fresh viewer pick to its exact saved source")
    parser.add_argument("--by-mm", type=float, required=True, help="Agent decision in mm")
    parser.add_argument("--fixed-face", help="Agent-selected stationary face for boxes only")
    parser.add_argument("-o", "--output", type=Path, required=True, help="New output directory")
    args = parser.parse_args()
    try:
        if args.output.exists() or args.output.is_symlink():
            raise ValueError("Choose a new output directory")
        scene, request = read_object(args.scene), read_object(args.request)
        with subprocess.Popen([args.feta, "mcp", "--compact"], encoding="utf-8",
                              stdin=subprocess.PIPE, stdout=subprocess.PIPE) as server:
            send, calls = record_calls(connect(server))
            revision = send("load", dict(scene=scene, ifRevision=0))["revision"]
            if args.from_viewer:
                request = bind_viewer(send, request, revision)
            files, summary, original = extend(send, request, args.by_mm, args.fixed_face)
            summary["totalToolCalls"] = len(calls)
            files["request.json"] = pretty(request).encode()
        args.output.parent.mkdir(parents=True, exist_ok=True)
        with tempfile.TemporaryDirectory(dir=args.output.parent) as stage:
            root = Path(stage)
            (root / "before.json").write_bytes(original)
            for name, data in files.items():
                (root / name).write_bytes(data)
            review(args.feta, root, request["part"])
            args.output.mkdir()
            for name in (*files, "review.html", "detail.html"):
                (root / name).rename(args.output / name)
        print(pretty(summary), end="")
    except (KeyError, OSError, OverflowError, RuntimeError, ValueError, TypeError, IndexError,
            subprocess.CalledProcessError) as error:
        parser.error(str(error))


if __name__ == "__main__":
    main()
