"""Build and resize an LED level meter around four fixed mounting posts via Feta MCP."""

import argparse
import math
from pathlib import Path
import subprocess

from surface import connect, discover_surfaces, measure_parts, pretty, record_calls


POSTS = {f"Post {i}": (x, y) for i, (x, y) in enumerate(
    [(-57, -30), (57, -30), (57, 30), (-57, 30)], 1)}
LEVELS = [9, 18, 28, 20, 13, 24, 32, 22, 12]
SHELL = ["Back", "Frame", "Bezel", "Screen"]
BARS = [f"LED {i+1}" for i in range(len(LEVELS))]


def rect(w, h, r, x=0, y=0):
    return dict(type="rectangle", size_mm=[w, h], radius_mm=r, center_mm=[x, y])


def style(parts, color, metallic):
    finish = dict(metallic=metallic, roughness=0.33)
    return dict(op="scene_material", args=dict(parts=parts, color=color, material=finish))


def design(resize=None):
    steps = []

    def slab(name, profile, z, depth, holes=None):
        args = dict(name=name, origin_mm=[0, 0, z], profile=profile,
                    distance_mm=depth, holes=holes or [])
        steps.append(dict(op="extrude_profile", replace=resize is not None, args=args))

    def span(inset):
        return {"$sub": ["$width", inset]}

    outline = rect("$width", 82, 8)
    holes = [dict(type="circle", center_mm=xy, radius_mm=2.2) for xy in POSTS.values()]
    slab("Back", outline, 0, 3, holes)
    slab("Frame", outline, 3, 18, [rect(span(6), 76, 5)])
    slab("Bezel", outline, 21, 2.5, holes + [rect(span(24), 42, 5)])
    slab("Screen", rect(span(16), 46, 6), 17, 4)
    for i, (name, height) in enumerate(zip(BARS, LEVELS)):
        x = {"$mul": [i - 4, "$pitch"]}
        bar = rect({"$sub": ["$pitch", 4]}, height, 2, x, height/2 - 16)
        slab(name, bar, 21, 1.5)

    params = {"width": 160, "pitch": {"$div": [span(36), 9]}}
    size = dict(unit="mm", expectedSize=["$width", 82, 23.5], tolerance=0.01)
    recipe = dict(parameters=params, steps=steps,
                  checks=[dict(id="case", tool="check_scale", args=size)])
    if resize is None:
        for name, (x, y) in POSTS.items():
            post = dict(name=name, origin_mm=[x, y, 3], axis=[0, 0, 1],
                        profile_mm=[[0, 2.2], [0, 5], [18, 5], [18, 2.2]])
            steps.append(dict(op="revolve_profile", args=post))
        steps.extend([style(["Back", "Frame"], "#344558", 0.55),
                      style(["Bezel"], "#C3D2D9", 0.72),
                      style(["Screen"], "#0C1926", 0.1),
                      style(BARS[:6], "#37E2BF", 0.1),
                      style(BARS[6:], "#FFA547", 0.1)])
    else:
        recipe.update(lockParts=list(POSTS), overrides=dict(width=resize))
    return recipe


def checkpoints(width):
    # Probe the actual exported bore walls at mid-depth and both ends of the bezel.
    points = {"Back": [], "Bezel": []}
    for post, (x, y) in POSTS.items():
        points[post] = []
        for name, z in (("Back", 1.5), (post, 12), ("Bezel", 22.25)):
            for i in range(32):
                a = math.tau * (i + 0.5) / 32
                points[name].append([x + 2.2 * math.cos(a), y + 2.2 * math.sin(a), z])
    points["Bezel"].extend([[x, 0, 22.25] for x in (-width/2, width/2)])
    return [dict(name=name, unit="mm", tolerance=0.05, points=samples)
            for name, samples in points.items()]


def verify(call, model, checks, grouped):
    reports = measure_parts(call, model, checks, grouped)
    for row in reports:
        if not row["pass"]:
            raise ValueError(f"Export outside tolerance on {row['name']}")
    return dict(sampleCount=sum(row["pointCount"] for row in reports),
                maxErrorMm=max(row["delivered"]["maxErrorMm"] for row in reports))


def build(call, recipe, rev, output, review=None):
    grouped = review is not None
    proposal = dict(op="model_recipe", args=recipe)
    done = call("transaction", dict(ifRevision=rev, steps=[proposal]))
    expected = set(SHELL + BARS)
    if not rev:
        expected.update(POSTS)
    if not done["committed"] or set(done["changedParts"]) != expected:
        raise ValueError(f"Unexpected revision outcome: {done}")
    revision = done["revision"]
    parts = call("inspect_geometry", dict(ifRevision=revision))["parts"]
    if {p["part"] for p in parts} != set(SHELL + BARS + list(POSTS)):
        raise ValueError("Unexpected assembly members")
    for p in parts:
        if not p["watertight"] or p["topology"]["components"] != 1 or not p["volumeM3"]:
            raise ValueError(f"Invalid solid: {p['part']}")
    model = call("export", dict(format="glb", ifRevision=revision))
    if grouped:
        scene = call("export", dict(format="json", ifRevision=revision))
    width = done["recipes"][0]["parameters"]["width"]
    checks = checkpoints(width)
    report = dict(widthMm=width, changed=done["changedParts"], solids=len(parts),
                  **verify(call, model, checks, grouped))
    output.mkdir(parents=True, exist_ok=False)
    if grouped:
        # Cumulative counts include discovery once for the entire session.
        report.update(review, totalToolCalls=len(review["allToolCalls"]))
        (output / "scene.json").write_bytes(scene)
        (output / "checks.json").write_text(pretty(dict(checks=checks)), encoding="utf-8")
    (output / "recipe.json").write_text(pretty(recipe), encoding="utf-8")
    (output / "report.json").write_text(pretty(report), encoding="utf-8")
    (output / "model.glb").write_bytes(model)
    print(pretty(report), end="")
    return revision


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("feta", help="Feta executable name or path")
    parser.add_argument("-o", "--output", required=True, type=Path)
    parser.add_argument("--width", default=188, type=int, help="New width in mm (161 to 260)")
    parser.add_argument("--grouped", action="store_true",
                        help="Verify all bores per GLB together and save scene.json and checks.json")
    args = parser.parse_args()
    if not 161 <= args.width <= 260:
        parser.error("--width must be between 161 and 260")
    try:
        args.output.mkdir(parents=True, exist_ok=False)
        with subprocess.Popen([args.feta, "mcp", "--compact"], encoding="utf-8",
                              stdin=subprocess.PIPE, stdout=subprocess.PIPE) as server:
            call = connect(server)
            review = None
            if args.grouped:
                call, calls = record_calls(call)
                review = dict(discovery={"verify_surfaces": discover_surfaces(call)},
                              allToolCalls=calls)
            revision = build(call, design(), 0, args.output / "initial", review)
            build(call, design(args.width), revision, args.output / "wider", review)
    except (OSError, RuntimeError, ValueError, KeyError) as error:
        parser.error(str(error))


if __name__ == "__main__":
    main()
