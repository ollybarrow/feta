"""Fit a panel to a named part and recheck the clearance in the exported assembly."""

import argparse
from hashlib import sha256
import json
from pathlib import Path
import subprocess
import tempfile

from extend_part import bind_viewer, review
from set_span import literal
from space_row import names
from span_gap import PACKED_MM, finite, minimum
from surface import connect, measure_parts, pretty, read_object, record_calls


TOOL = "scene_fit_opening"


def plan(original, request, source, clearance):
    if sha256(original).hexdigest() != request["sourceSha256"]:
        raise ValueError("Request and source snapshot differ")
    scene = json.loads(original)
    known = {p["name"] for p in scene["parts"]}
    panel, instruction = request["part"], request["instruction"]
    if request["scene"] != scene["name"] or panel not in known:
        raise ValueError("Wrong scene or unknown panel")
    if not isinstance(instruction, str) or not instruction.strip():
        raise ValueError("Missing change request")
    locked = request["lockParts"]
    if not isinstance(locked, list) or sorted(locked) != sorted(known - {panel}):
        raise ValueError("Lock every part except the selected panel")
    if source not in locked:
        raise ValueError("Select a locked reference part")
    if not finite(clearance) or not 0.01 <= clearance <= 10:
        raise ValueError("Expected a clearance between 0.01 and 10 mm")
    args = dict(parts=[literal(panel)], fromPart=literal(source), clearanceMm=clearance)
    return dict(lockParts=list(map(literal, locked)), steps=[dict(op=TOOL, args=args)])


def preview_opening(preview, panel, source, clearance):
    if not preview["pass"] or preview["committed"] or preview["changedParts"] != [panel]:
        raise ValueError("Unexpected preview scope")
    step = preview["recipes"][0]["steps"][0]
    info = step["opening"]
    check = info["check"]
    if (step["bakedParts"] or info["part"] != panel or info["fromPart"] != source
            or info["clearanceMm"] != clearance or info["vertices"] < 3
            or check["name"] != panel or check["unit"] != "m" or not check["points"]
            or not 0 < check["tolerance"] <= PACKED_MM / 1000):
        raise ValueError("Unexpected opening or missing surface checks")
    for gap in (info["nativeGapMm"], info["packedGapMm"]):
        if not finite(gap) or not clearance <= gap <= clearance + PACKED_MM:
            raise ValueError("Opening clearance outside tolerance")
    return step


def check_scene(original, current, panel, vertices):
    old, new = (json.loads(data)["parts"] for data in (original, current))
    if ([p["name"] for p in old] != [p["name"] for p in new]
            or [p["name"] for p, q in zip(old, new) if p != q] != [panel]):
        raise ValueError("Unexpected part changes in the exported assembly")
    old_part, new_part = (next(p for p in parts if p["name"] == panel) for parts in (old, new))
    before, after = old_part["shape"], new_part["shape"]
    if dict(old_part, shape=after) != new_part:
        raise ValueError("Unexpected change to panel properties")
    if before["type"] == "profile_extrusion" and dict(before, holes=after["holes"]) != after:
        raise ValueError("Opening changed the panel section or depth")
    holes = after["holes"]
    if (after["type"] != "profile_extrusion" or not holes
            or holes[:-1] != before.get("holes", []) or holes[-1]["type"] != "polygon"
            or len(holes[-1]["points"]) != vertices):
        raise ValueError("Expected one new editable opening with all prior cuts intact")


def fit(call, request, from_part=None, clearance_mm=None, recipe=None):
    """Run an agent decision or replay one saved decision in an isolated MCP session."""
    call, calls = record_calls(call)
    tool = call("discover_tools", dict(name=TOOL))["tool"]
    if not {"parts", "fromPart", "clearanceMm"} <= tool["inputSchema"]["properties"].keys():
        raise ValueError("Missing opening schema")
    revision, panel = request["revision"], request["part"]
    if type(revision) is not int or revision < 1:
        raise ValueError("Missing source revision")
    original = call("export", dict(format="json", ifRevision=revision))
    if recipe is not None:
        if from_part is not None or clearance_mm is not None:
            raise ValueError("Replay takes the saved reference and clearance")
        args = recipe["steps"][0]["args"]
        from_part, = names([args["fromPart"]])
        clearance_mm = args["clearanceMm"]
    # Never dispatch an arbitrary step from a saved recipe.
    proposed = plan(original, request, from_part, clearance_mm)
    if recipe is not None and recipe != proposed:
        raise ValueError("Recipe does not match the reviewed target, reference and locks")
    job = dict(steps=[dict(op="model_recipe", args=proposed)], ifRevision=revision)
    preview = call("transaction", dict(job, dryRun=True))
    step = preview_opening(preview, panel, from_part, clearance_mm)
    result = call("transaction", job)
    if (not result["committed"] or result["revision"] != revision + 1
            or result["changedParts"] != [panel] or result["recipes"][0]["steps"][0] != step):
        raise ValueError("Unexpected commit result")
    info = step["opening"]
    current = call("export", dict(format="json", ifRevision=revision + 1))
    check_scene(original, current, panel, info["vertices"])
    glb = call("export", dict(format="glb", ifRevision=revision + 1))
    pair = dict(a=panel, b=from_part, ifRevision=revision + 1)
    distance, points = minimum(call, pair, glb)
    if not clearance_mm <= distance <= clearance_mm + PACKED_MM:
        raise ValueError("Reopened GLB missed the requested clearance")
    checks = [info["check"]]
    delivery, = measure_parts(call, glb, checks, grouped=True)
    peak = delivery["delivered"]["maxErrorMm"]
    if not delivery["pass"] or not 0 <= peak <= PACKED_MM:
        raise ValueError("Reopened GLB missed the opening walls")
    summary = dict(part=panel, fromPart=from_part, clearanceMm=clearance_mm,
                   nativeGapMm=info["nativeGapMm"], packedGapMm=info["packedGapMm"],
                   deliveredGapMm=distance, deliveredSamplePeakMm=peak, vertices=info["vertices"],
                   lockedParts=len(request["lockParts"]), revision=revision + 1, calls=len(calls))
    report = dict(summary, request=request, opening=info, deliveredPointsMm=points,
                  delivery=delivery, toolCalls=calls)
    files = {"scene.json": current, "model.glb": glb, "recipe.json": pretty(proposed).encode(),
             "request.json": pretty(request).encode(), "checks.json": pretty(dict(checks=checks)).encode(),
             "report.json": pretty(report).encode()}
    return files, summary, original


def main():
    parser = argparse.ArgumentParser(description=__doc__, allow_abbrev=False)
    parser.add_argument("feta", help="Feta executable")
    parser.add_argument("scene", type=Path)
    parser.add_argument("request", type=Path, help="Selection bound to the source revision")
    parser.add_argument("--from-viewer", action="store_true",
                        help="Bind a fresh viewer pick to its exact saved source")
    choice = parser.add_mutually_exclusive_group(required=True)
    choice.add_argument("--from-part", help="Agent-selected reference part")
    choice.add_argument("--recipe", type=Path, help="Replay a saved opening on a fresh request")
    parser.add_argument("--clearance-mm", type=float, help="Minimum gap around the reference part")
    parser.add_argument("-o", "--output", type=Path, required=True, help="New output directory")
    args = parser.parse_args()
    if (args.clearance_mm is None) != (args.from_part is None):
        parser.error("Supply --from-part and --clearance-mm together or use --recipe alone")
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
            files, summary, original = fit(send, request, args.from_part, args.clearance_mm, recipe)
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
