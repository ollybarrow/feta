"""Transfer a named mounting pattern into one selected part via a guarded MCP recipe."""

import argparse
from hashlib import sha256
import json
from pathlib import Path
import subprocess
import tempfile

from extend_part import bind_viewer, review
from set_span import literal
from space_row import names
from span_gap import PACKED_MM, finite, xyz
from surface import connect, measure_parts, pretty, read_object, record_calls


TOOL = "scene_transfer_holes"


def plan(original, request, from_parts, extra_mm):
    if sha256(original).hexdigest() != request["sourceSha256"]:
        raise ValueError("Request and source snapshot differ")
    scene = json.loads(original)
    target, instruction = request["part"], request["instruction"]
    known = {p["name"] for p in scene["parts"]}
    if scene["name"] != request["scene"] or target not in known:
        raise ValueError("Wrong scene or unknown target")
    if not isinstance(instruction, str) or not instruction.strip():
        raise ValueError("Missing change request")
    locked = request["lockParts"]
    if not isinstance(locked, list) or sorted(locked) != sorted(known - {target}):
        raise ValueError("Lock every part except the selected plate")
    if (not isinstance(from_parts, list) or not 1 <= len(from_parts) <= 32
            or len(set(from_parts)) != len(from_parts) or not set(from_parts) <= set(locked)):
        raise ValueError("Expected 1 to 32 distinct locked pattern sources")
    if not finite(extra_mm) or extra_mm < 0:
        raise ValueError("Expected a finite, nonnegative radial allowance in mm")
    args = dict(parts=[literal(target)], fromParts=list(map(literal, from_parts)),
                radialClearanceMm=extra_mm)
    return dict(lockParts=list(map(literal, locked)), steps=[dict(op=TOOL, args=args)])


def preview_pattern(preview, target, sources, extra_mm):
    if not preview["pass"] or preview["committed"] or preview["changedParts"] != [target]:
        raise ValueError("Unexpected preview scope")
    step = preview["recipes"][0]["steps"][0]
    info = step["holeTransfer"]
    if (step["bakedParts"] or info["part"] != target or info["check"]["name"] != target
            or not 0 <= info["maxErrorMm"] <= PACKED_MM
            or {h["source"] for h in info["holes"]} != set(sources)):
        raise ValueError("Preview missed the named pattern or lost editability")
    for hole in info["holes"]:
        xyz(hole["centerM"])
        delta = hole["diameterMm"] - hole["sourceDiameterMm"]
        if not finite(delta) or abs(delta - 2 * extra_mm) > 1e-6:
            raise ValueError("Unexpected hole diameter")
    return step


def transfer(send, request, from_parts=None, extra_mm=None, recipe=None):
    """Apply the agent's decision or replay it on a newly reviewed snapshot."""
    call, calls = record_calls(send)
    tool = call("discover_tools", dict(name=TOOL))["tool"]
    if not {"parts", "fromParts", "radialClearanceMm"} <= tool["inputSchema"]["properties"].keys():
        raise ValueError("Missing hole transfer schema")
    revision, target = request["revision"], request["part"]
    if type(revision) is not int or revision < 1:
        raise ValueError("Missing source revision")
    original = call("export", dict(format="json", ifRevision=revision))
    if recipe is not None:
        if from_parts is not None or extra_mm is not None:
            raise ValueError("Replay takes the saved sources and allowance")
        args = recipe["steps"][0]["args"]
        from_parts = names(args["fromParts"])
        extra_mm = args["radialClearanceMm"]
    elif extra_mm is None:
        extra_mm = 0
    # Reconstruct the only permitted operation and compare its entire scope.
    proposed = plan(original, request, from_parts, extra_mm)
    if recipe is not None and recipe != proposed:
        raise ValueError("Recipe does not match the reviewed target, sources and locks")
    job = dict(steps=[dict(op="model_recipe", args=proposed)], ifRevision=revision)
    preview = call("transaction", dict(job, dryRun=True))
    step = preview_pattern(preview, target, from_parts, extra_mm)
    result = call("transaction", job)
    if (not result["committed"] or result["revision"] != revision + 1
            or result["changedParts"] != [target] or result["recipes"][0]["steps"][0] != step):
        raise ValueError("Unexpected commit result")
    current = call("export", dict(format="json", ifRevision=revision + 1))
    old, new = (json.loads(data)["parts"] for data in (original, current))
    if ([p["name"] for p in old] != [p["name"] for p in new]
            or [p["name"] for p, q in zip(old, new) if p != q] != [target]):
        raise ValueError("Unexpected part changes in the exported assembly")
    info = step["holeTransfer"]
    glb = call("export", dict(format="glb", ifRevision=revision + 1))
    checks = [info["check"]]
    delivery, = measure_parts(call, glb, checks, grouped=True)
    peak = delivery["delivered"]["maxErrorMm"]
    if not delivery["pass"] or not 0 <= peak <= PACKED_MM:
        raise ValueError("Reopened GLB missed the mounting pattern")
    summary = dict(part=target, holeCount=len(info["holes"]), radialClearanceMm=extra_mm,
                   lockedParts=len(request["lockParts"]), revision=revision + 1,
                   deliveredSamplePeakMm=peak, maxErrorMm=max(info["maxErrorMm"], peak),
                   calls=len(calls))
    report = dict(summary, request=request, holeTransfer=info, delivery=delivery, toolCalls=calls)
    files = {"scene.json": current, "model.glb": glb, "recipe.json": pretty(proposed).encode(),
             "request.json": pretty(request).encode(), "checks.json": pretty(dict(checks=checks)).encode(),
             "report.json": pretty(report).encode()}
    return files, summary, original


def main():
    parser = argparse.ArgumentParser(description=__doc__, allow_abbrev=False)
    parser.add_argument("feta", help="Feta executable")
    parser.add_argument("scene", type=Path)
    parser.add_argument("request", type=Path, help="Selection with source digest and revision")
    parser.add_argument("--from-viewer", action="store_true",
                        help="Bind a fresh viewer pick to its exact saved source")
    decision = parser.add_mutually_exclusive_group(required=True)
    decision.add_argument("--from-parts", nargs="+", help="Agent-selected pattern sources")
    decision.add_argument("--recipe", type=Path, help="Replay a saved pattern on a fresh request")
    parser.add_argument("--extra-mm", type=float, help="Additional radius per bore in mm")
    parser.add_argument("-o", "--output", type=Path, required=True, help="New output directory")
    args = parser.parse_args()
    try:
        if args.output.exists() or args.output.is_symlink():
            raise ValueError("Choose a new output directory")
        scene, request = read_object(args.scene), read_object(args.request)
        recipe = read_object(args.recipe) if args.recipe else None
        with subprocess.Popen([args.feta, "mcp", "--compact"], encoding="utf-8",
                              stdin=subprocess.PIPE, stdout=subprocess.PIPE) as server:
            send, calls = record_calls(connect(server))
            revision = send("load", dict(scene=scene, ifRevision=0))["revision"]
            if args.from_viewer:
                request = bind_viewer(send, request, revision)
            files, summary, original = transfer(send, request, args.from_parts, args.extra_mm, recipe)
            summary["totalToolCalls"] = len(calls)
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
