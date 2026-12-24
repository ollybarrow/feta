"""Replay a mounting request on two assemblies, then move the references by 4 mm."""

import argparse
from copy import deepcopy
import json
import math
from pathlib import Path
import subprocess
import sys

root = Path(__file__).resolve().parents[2]
sys.path.insert(0, str(root / "examples/agents"))

from display_case import POSTS, design
from extend_part import bind_viewer
from surface import connect, measure_parts, pretty, read_object
from transfer_holes import transfer


def bezel(display, shift):
    scene = deepcopy(display)
    scene["name"] = "Beacon display"
    for p in scene["parts"]:
        shape = p["shape"]
        if p["name"] in POSTS:
            x = shape["origin"][0]
            shape["origin"][0] += math.copysign(shift/1000, x)
        elif p["name"] == "Back":
            for hole in shape["holes"]:
                hole["center"][0] += math.copysign(shift/1000, hole["center"][0])
        elif p["name"] == "Bezel":
            # Offset the sketch origin without moving the frame or its opening.
            shape["holes"] = [c for c in shape["holes"] if c["type"] != "circle"]
            shape["origin"][0] = 0.007
            for contour in [shape["profile"], *shape["holes"]]:
                contour["center"][0] = -0.007
    instruction = ("Match this new bezel to all four posts, with 0.2 mm extra radius. "
                   "Leave the screen opening and everything else fixed.")
    return scene, "Bezel", list(POSTS), [0.023, 0.031, 0.0235], instruction


def backing(_, shift):
    scene = read_object(root / "examples/disassembly/rail.json")
    for hole in scene["parts"][0]["shape"]["holes"][1:]:
        hole["center"][0] -= math.copysign(shift, hole["center"][0])
    shape = dict(type="box", size=[172, 54, 5], center=[0, 0, -11.5])
    scene["parts"].append(dict(name="Backing", shape=shape, color="#C18B54"))
    instruction = ("Match this backing to the two rail bores with 0.2 mm extra radius. "
                   "Keep the rail, stop and slider fixed.")
    return scene, "Backing", ["Rail"], [0, 0.024, -0.009], instruction


def reference(target, shift):
    # Independent drawing dimensions, without reading any proposed hole.
    if target == "Bezel":
        centers = [(x + math.copysign(shift, x), y) for x, y in POSTS.values()]
        return centers, 2.4, 21, 23.5
    return [(shift-73, 0), (73-shift, 0)], 3.7, -14, -9


def samples(target, shift):
    centers, r, start, end = reference(target, shift)
    # Include the middle of each face on a 48-sided bore as well as its corners.
    angles = [i * math.tau / 96 for i in range(96)]
    points = [[x + r*math.cos(a), y + r*math.sin(a), start + (end-start)*f]
              for x, y in centers for f in (0.12, 0.5, 0.88) for a in angles]
    return dict(name=target, points=points, unit="mm", tolerance=0.05)


def fixed(call, request):
    # Control: save the literal design coordinates from the first assembly.
    target = request["part"]
    rev = request["revision"]
    original = json.loads(call("export", dict(format="json", ifRevision=rev)))
    part = next(p for p in original["parts"] if p["name"] == target)
    if target == "Backing":
        outline = dict(type="rectangle", size=[0.172, 0.054])
        part["shape"] = dict(type="profile_extrusion", origin=[0, 0, -0.014], plane="xy",
                             distance=0.005, tolerance=0.00001, profile=outline, holes=[])
    shape = part["shape"]
    centers, radius, _, _ = reference(target, 0)
    for x, y in centers:
        center = [x/1000 - shape["origin"][0], y/1000]
        shape["holes"].append(dict(type="circle", center=center, radius=radius/1000))
    job = dict(steps=[dict(op="put", args=dict(part=part))], ifRevision=rev)
    assert call("transaction", dict(job, dryRun=True))["changedParts"] == [target]
    result = call("transaction", job)
    assert result["committed"] and result["changedParts"] == [target]
    return call("export", dict(format="glb", ifRevision=rev+1))


def reject_wrong_scope(call, request, recipe):
    def guarded(name, args):
        assert name in {"export", "discover_tools"}, "Invalid requests must fail before a transaction"
        return call(name, args)

    for bad, replay, expected in [
        (dict(request, sourceSha256="0"*64), recipe, "source snapshot"),
        (dict(request, lockParts=request["lockParts"][1:]), recipe, "Lock every part"),
        (request, dict(recipe, steps=recipe["steps"] * 2), "Recipe does not match"),
    ]:
        try:
            transfer(guarded, bad, recipe=replay)
        except ValueError as error:
            assert expected in str(error)
        else:
            raise AssertionError("Accepted a mismatched source, scope or recipe")


def run(args, make, shift, recipe):
    with subprocess.Popen([args.feta, "mcp", "--compact"], encoding="utf-8",
                          stdin=subprocess.PIPE, stdout=subprocess.PIPE) as server:
        call = connect(server)
        display = None
        if make == bezel:
            display = (read_object(args.display) if args.display
                       else call("model_recipe", design())["scene"])
        scene, target, names, point, instruction = make(display, shift)
        rev = call("load", dict(scene=scene))["revision"]
        pick = dict(part=target, scene=scene["name"], instruction=instruction,
                    pointM=point, pointSource="pickedSurface",
                    lockParts=[p["name"] for p in scene["parts"] if p["name"] != target])
        request = bind_viewer(call, pick, rev)
        if args.control:
            glb = fixed(call, request)
        else:
            matches = call("discover_tools", dict(query="transfer holes", limit=4))
            assert matches["ranked"][0] == "scene_transfer_holes"
            if recipe is None:
                files, info, original = transfer(call, request, names, 0.2)
            else:
                reject_wrong_scope(call, request, recipe)
                files, info, original = transfer(call, request, recipe=recipe)
                assert json.loads(files["recipe.json"]) == recipe
            assert info["holeCount"] == len(reference(target, shift)[0])
            recipe = json.loads(files["recipe.json"])
            glb = files["model.glb"]
            if target == "Bezel":
                def window(blob):
                    return next(p for p in json.loads(blob)["parts"]
                                if p["name"] == target)["shape"]["holes"][0]
                assert window(original) == window(files["scene.json"])
            try:
                transfer(call, request, recipe=recipe)
            except RuntimeError as error:
                assert "revision" in str(error).lower()
            else:
                raise AssertionError("Stale selection accepted")
        checks = samples(target, shift)
        result, = measure_parts(call, glb, [checks], grouped=True)
        print(target, shift, result["pass"], result["pointCount"], result["delivered"]["maxErrorMm"])
        assert result["pass"] == (not args.control or shift == 0)
        if args.output:
            out = args.output / f"{target}-{shift}"
            out.mkdir()
            for name, data in [("scene", scene), ("request", request), ("checks", dict(checks=[checks]))]:
                (out / f"{name}.json").write_text(pretty(data), encoding="utf-8")
            (out / "wall-report.json").write_text(pretty(result), encoding="utf-8")
            (out / "model.glb").write_bytes(glb)
            if recipe:
                (out / "recipe.json").write_text(pretty(recipe), encoding="utf-8")
    return recipe


if __name__ == "__main__":
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("feta")
    parser.add_argument("--control", action="store_true", help="Replay fixed coordinates")
    parser.add_argument("--display", type=Path, help="Display recipe output in metres")
    parser.add_argument("-o", "--output", type=Path, help="New folder for replay inputs and GLBs")
    options = parser.parse_args()
    if options.output:
        options.output.mkdir(parents=True)
    for assembly in [bezel, backing]:
        saved = run(options, assembly, 0, None)
        run(options, assembly, 4, saved)
