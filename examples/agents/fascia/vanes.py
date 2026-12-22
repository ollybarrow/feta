"""Synthetic reference measurements and independent checks for Caldera's intake."""

import copy

from . import brow, scene
from .geometry import mesh, point

TOLERANCE = 0.3
DEFAULT_NOSE = 5
VANES = [f"Duct vane {i} {side}" for i in range(1, 5) for side in "RL"]


def seed():
    # Same editable assembly as examples/agents/fascia.py.
    grid = [[brow(i / 4, j / 3) for i in range(-4, 5)] for j in range(4)]
    return scene(dict(type="spline_surface", grid=grid, tolerance=0.2))


def position(name, s, t, nose_mm):
    """A full width section follows the bowed fascia, with a parabolic nose."""
    y = 94 + 37 * (int(name.split()[2]) - 1)
    width = 137 - (y - 150) * 0.16
    x = (769 + (2 * s - 1) * width) * (1 if name.endswith("R") else -1)
    return point(x, y + (t - 0.5) * 23, -44 + (36 + nose_mm) * 4 * t * (1 - t))


def survey(name, nose_mm=None):
    def station(s, t):
        # Corresponding orthographic landmarks, calibrated at 20 pixels/mm.
        x, y, z = position(name, s, t, DEFAULT_NOSE)
        front = round(x * 20), round(y * 20)
        top = round(x * 20), round(-z * 20)
        z0 = -top[1] / 20
        weight = 4 * t * (1 - t)
        if nose_mm is None:
            delta = {"$sub": ["$noseMm", DEFAULT_NOSE]}
            depth = {"$add": [z0, {"$mul": [delta, weight]}]}
        else:
            depth = z0 + (nose_mm - DEFAULT_NOSE) * weight
        return [front[0] / 20, front[1] / 20, depth]

    grid = [[station(i / 4, j / 4) for i in range(5)] for j in range(5)]
    return dict(name=name, unit="mm", grid=grid, flip=name.endswith("L"), tolerance=TOLERANCE)


def recipe(source, nose_mm):
    locked = [part["name"] for part in source["parts"] if part["name"] not in VANES]
    steps = [dict(op="fit_surface", args=survey(name), replace=True) for name in VANES]
    plan = dict(parameters=dict(noseMm=DEFAULT_NOSE), lockParts=locked, steps=steps)
    if nose_mm != DEFAULT_NOSE:
        plan["overrides"] = dict(noseMm=nose_mm)
    return plan


def ideal(source, nose_mm):
    """Dense evaluation mesh for a held-out camera view. Never passed into the fit."""
    target = copy.deepcopy(source)
    for part in target["parts"]:
        name = part["name"]
        if name in VANES:
            part["shape"] = mesh([[position(name, i / 32, j / 48, nose_mm) for i in range(33)]
                                  for j in range(49)])
            if name.endswith("L"):
                part["shape"]["indices"].reverse()
    return target


def checkpoints(name, nose_mm):
    # Unrounded analytic samples. Offsets avoid all survey stations.
    points = [position(name, (i + 0.47) / 19, (j + 0.43) / 17, nose_mm)
              for i in range(19) for j in range(17)]
    return dict(name=name, unit="mm", tolerance=TOLERANCE, points=points)
