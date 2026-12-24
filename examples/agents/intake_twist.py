"""Recover both centre depth and spanwise twist on Caldera's eight intake vanes."""

from fascia import vanes
from fascia.geometry import mesh


def position(name, s, t, truth):
    """Evaluate the unrounded design independently of the measured grid."""
    nose = truth["noseMm"] + truth["twistMm"] * (2 * s - 1)
    return vanes.position(name, s, t, nose)


def prepare(call):
    source = vanes.seed()
    revision = call("load", dict(scene=source, ifRevision=0))["revision"]
    plan = vanes.recipe(source, vanes.DEFAULT_NOSE)
    plan["parameters"]["twistMm"] = 0
    for step in plan["steps"]:
        # Add a spanwise change in nose depth to the calibrated front/top
        # sections. Both edges of the parabolic section stay anchored.
        grid = step["args"]["grid"]
        for j, row in enumerate(grid):
            t = j / (len(grid) - 1)
            for i, point in enumerate(row):
                s = i / (len(row) - 1)
                weight = (2 * s - 1) * 4 * t * (1 - t)
                if weight:
                    point[2] = {"$add": [point[2], {"$mul": ["$twistMm", weight]}]}

    truth = dict(noseMm=7.35, twistMm=1.7)
    targets, verify = [], []
    for name in vanes.VANES:
        samples = [position(name, s, t, truth)
                   for s in (0.2, 0.5, 0.8) for t in (0.25, 0.5, 0.75)]
        targets.append(dict(name=name, unit="mm", tolerance=0.1, points=samples))
        # Holdouts fall between both the fitted stations and the measured grid.
        checks = [position(name, (i + 0.47) / 19, (j + 0.43) / 17, truth)
                  for i in range(19) for j in range(17)]
        verify.append(dict(name=name, unit="mm", tolerance=vanes.TOLERANCE, points=checks))
    plan["fit"] = dict(parameters=[dict(parameter="noseMm", min=2, max=11),
                                   dict(parameter="twistMm", min=-3, max=3)],
                       targets=targets, verify=verify)
    return revision, plan, truth, vanes.VANES


def ideal(truth):
    """Build the independent camera reference only after choosing the fitted dimensions."""
    scene = vanes.seed()
    for part in scene["parts"]:
        name = part["name"]
        if name in vanes.VANES:
            rows = [[position(name, i / 32, j / 48, truth) for i in range(33)]
                    for j in range(49)]
            part["shape"] = mesh(rows)
            if name.endswith("L"):
                part["shape"]["indices"].reverse()
    return scene
