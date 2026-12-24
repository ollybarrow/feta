"""Measure the minimum gap and the entire keyed outline on reopened GLBs."""

import argparse
import json
import math
from pathlib import Path
import subprocess
import sys

root = Path(__file__).resolve().parents[2]
sys.path.insert(0, str(root / "examples/agents"))

from display_case import design
from extend_part import bind_viewer
from fit_opening import fit
from span_gap import minimum
from surface import connect, measure_parts, pretty, read_object


def port(scene, name, points, start, depth):
    section = dict(type="polygon", points=[[x/1000, y/1000] for x, y in points])
    shape = dict(type="profile_extrusion", origin=[0, 0, start/1000], plane="xy",
                 distance=depth/1000, tolerance=0.00001, profile=section)
    scene["parts"].append(dict(name=name, shape=shape, color="#F17F30"))


def display(call, path, revised):
    scene = read_object(path) if path else call("model_recipe", design())["scene"]
    scene["name"] = "Beacon meter"
    x, width, key = (12, 11, 5) if revised else (0, 9, 3)
    points = [(x-width, -35), (x+width, -35), (x+width, -29), (x+key, -29),
              (x+key, -27), (x-key, -27), (x-key, -29), (x-width, -29)]
    port(scene, "Keyed port", points, 18, 9)
    return scene, "Bezel", "Keyed port", points, [21.4, 22.25, 23.1], [0.023, 0.031, 0.0235]


def slide():
    guide = dict(type="box", center=[0, 0, -0.0025], size=[0.074, 0.042, 0.005])
    parts = [dict(name="Guide", shape=guide, color="#38546B")]
    scene = dict(version=1, name="Cross slide", parts=parts)
    for name, x in [("Left foot", -0.03), ("Right foot", 0.03)]:
        foot = dict(type="box", center=[x, 0, -0.012], size=[0.01, 0.038, 0.014])
        parts.append(dict(name=name, shape=foot, color="#9CB8C9"))
    points = [(-4, -13), (4, -13), (4, -4), (16, -4), (16, 4), (4, 4),
              (4, 13), (-4, 13), (-4, 4), (-16, 4), (-16, -4), (-4, -4)]
    port(scene, "Shaft", points, -19, 25)
    return scene, "Guide", "Shaft", points, [-4, -2.5, -1], [0.024, 0, 0]


def probes(name, points, levels):
    # Drawing edge normals and depth stations are independent of every output.
    samples = []
    for (x, y), (u, v) in zip(points, points[1:] + points[:1]):
        dx, dy = u-x, v-y
        length = math.hypot(dx, dy)
        for t in [0.25, 0.5, 0.75]:
            for z in levels:
                samples.append([x+t*dx+0.25*dy/length, y+t*dy-0.25*dx/length, z])
    # These drawings have right angles. A convex tip needs a quarter circle,
    # while a re-entrant corner joins two parallel offsets at their intersection.
    for i, (x, y) in enumerate(points):
        a, b = points[i-1]
        u, v = points[(i+1) % len(points)]
        theta = math.atan2(y-b, x-a) - math.pi/2
        if (x-a)*(v-y) > (y-b)*(u-x):
            arc = [theta + math.radians(angle) for angle in (15, 45, 75)]
            offsets = [(math.cos(t), math.sin(t)) for t in arc]
        else:
            offsets = [(math.cos(theta)+math.sin(theta), math.sin(theta)-math.cos(theta))]
        for dx, dy in offsets:
            samples.extend([x+0.25*dx, y+0.25*dy, z] for z in levels)
    return dict(name=name, unit="mm", tolerance=0.05, points=samples)


def rectangle(call, original, target, points, revision):
    # Fit the bounding rectangle to the current drawing, including each revision.
    part = next(p for p in json.loads(original)["parts"] if p["name"] == target)
    if target == "Guide":
        profile = dict(type="rectangle", size=[0.074, 0.042])
        part["shape"] = dict(type="profile_extrusion", plane="xy", origin=[0, 0, -0.005],
                             distance=0.005, tolerance=0.00001, profile=profile, holes=[])
    center = [(min(a) + max(a))/2000 for a in zip(*points)]
    size = [(max(a) - min(a) + 0.5)/1000 for a in zip(*points)]
    part["shape"]["holes"].append(dict(type="rectangle", center=center, size=size))
    job = dict(steps=[dict(op="put", args=dict(part=part))], ifRevision=revision)
    assert call("transaction", dict(job, dryRun=True))["changedParts"] == [target]
    assert call("transaction", job)["committed"]
    return {file: call("export", dict(format=fmt, ifRevision=revision+1))
            for file, fmt in [("scene.json", "json"), ("model.glb", "glb")]}


def run(call, args, case, recipe):
    scene, target, source, drawing, levels, point = (
        slide() if case == "slide" else display(call, args.display, case == "revised"))
    instruction = f"Fit this panel around the {source} with 0.25 mm clearance. Keep all other parts and openings fixed."
    revision = call("load", dict(scene=scene, ifRevision=0))["revision"]
    request = bind_viewer(call, dict(part=target, scene=scene["name"], instruction=instruction,
                          pointM=point, pointSource="pickedSurface",
                          lockParts=[p["name"] for p in scene["parts"] if p["name"] != target]), revision)
    original = call("export", dict(format="json", ifRevision=revision))
    ranked = call("discover_tools", dict(query="fit opening", limit=4))["ranked"]
    if args.control:
        files = rectangle(call, original, target, drawing, revision)
    else:
        assert ranked[0] == "scene_fit_opening"
        if recipe is None:
            files, _, _ = fit(call, request, source, 0.25)
        else:
            for bad, plan in [(dict(request, lockParts=[]), recipe),
                              (dict(request, sourceSha256="0"*64), recipe),
                              (request, dict(recipe, steps=recipe["steps"]*2))]:
                try:
                    fit(call, bad, recipe=plan)
                except ValueError:
                    continue
                raise AssertionError("Accepted a mismatched request or recipe")
            files, _, _ = fit(call, request, recipe=recipe)
            assert json.loads(files["recipe.json"]) == recipe
        recipe = json.loads(files["recipe.json"])
        try:
            fit(call, request, recipe=recipe)
        except RuntimeError as error:
            assert "revision" in str(error).lower()
        else:
            raise AssertionError("Accepted stale request")
    glb = files["model.glb"]
    check = probes(target, drawing, levels)
    report, = measure_parts(call, glb, [check], grouped=True)
    gap, _ = minimum(call, dict(a=target, b=source), glb)
    stats = report["delivered"]
    print(case, ranked[0], gap, stats["maxErrorMm"], stats["outsideTolerance"], report["pointCount"])
    assert 0.24999 <= gap <= 0.30 and report["pass"] != args.control
    if args.output:
        out = args.output / case
        out.mkdir()
        files["blank.json"] = original
        for key, obj in [("request", request), ("drawing", dict(checks=[check])),
                         ("measured", dict(report, gapMm=gap))]:
            files[key+".json"] = pretty(obj).encode()
        for key, data in files.items():
            (out / key).write_bytes(data)
    return recipe


if __name__ == "__main__":
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("feta")
    parser.add_argument("--control", action="store_true")
    parser.add_argument("--display", type=Path, help="Calibrated display scene in metres")
    parser.add_argument("-o", "--output", type=Path)
    options = parser.parse_args()
    if options.output:
        options.output.mkdir(parents=True)
    saved = None
    for fixture in ["display", "revised", "slide"]:
        with subprocess.Popen([options.feta, "mcp", "--compact"], encoding="utf-8",
                              stdin=subprocess.PIPE, stdout=subprocess.PIPE) as server:
            saved = run(connect(server), options, fixture, saved if fixture == "revised" else None)
