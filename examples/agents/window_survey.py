"""Fit the width, height and centre of a display window with fixed mounting holes."""

import math

import display_case


def rounded_edges(width, height, radius, x=0, y=0):
    """Sample straight runs and all four arcs between the survey stations."""
    a, b = width / 2 - radius, height / 2 - radius
    for sign in (-1, 1):
        for i in range(12):
            t = (i + 0.5) / 6 - 1
            yield x + sign * width / 2, y + t * b
            yield x + t * a, y + sign * height / 2
        for vertical in (-1, 1):
            for i in range(8):
                angle = (i + 0.5) * math.pi / 16
                yield (x + sign * (a + radius * math.cos(angle)),
                       y + vertical * (b + radius * math.sin(angle)))


def checkpoints(truth):
    # Use the design dimensions directly, independent of the tessellated candidate.
    outline = list(rounded_edges(truth["widthMm"], truth["heightMm"], 5,
                                 truth["xMm"], truth["yMm"]))
    outline.extend(rounded_edges(160, 82, 8))
    for x, y in display_case.POSTS.values():
        for i in range(32):
            angle = (i + 0.5) * math.tau / 32
            outline.append((x + 2.2 * math.cos(angle), y + 2.2 * math.sin(angle)))
    return [[x, y, z] for x, y in outline for z in (21.4, 22.25, 23.1)]


def prepare(call):
    scene = call("model_recipe", display_case.design())["scene"]
    scene["name"] = "Beacon meter"
    revision = call("load", dict(scene=scene, ifRevision=0))["revision"]
    locked = [p["name"] for p in scene["parts"] if p["name"] != "Bezel"]
    bezel = next(step for step in display_case.design(160)["steps"]
                 if step["args"]["name"] == "Bezel")
    bezel["args"]["profile"] = display_case.rect(160, 82, 8)
    bezel["args"]["holes"][-1] = display_case.rect("$widthMm", "$heightMm", 5, "$xMm", "$yMm")
    plan = dict(steps=[bezel], lockParts=locked,
                parameters=dict(widthMm=136, heightMm=42, xMm=0, yMm=0))
    bounds = dict(widthMm=(130, 138), heightMm=(38, 44), xMm=(-2, 2), yMm=(-1, 1))
    samples = [[x, y, 22.25] for x in (-64.9, 67.7) for y in (-10, 0, 10)]
    samples.extend([x, y, 22.25] for y in (-20.7, 19.9) for x in (-55, 0, 55))
    truth = dict(widthMm=132.6, heightMm=40.6, xMm=1.4, yMm=-0.4)
    plan["fit"] = dict(
        parameters=[dict(parameter=k, min=a, max=b) for k, (a, b) in bounds.items()],
        targets=[dict(name="Bezel", points=samples, unit="mm", tolerance=0.05)],
        verify=[dict(name="Bezel", points=checkpoints(truth), unit="mm", tolerance=0.05)])
    return revision, plan, truth, ["Bezel"]
