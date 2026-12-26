"""Wheelsets and paired eccentric gears driven by the same rear axle."""

from copy import deepcopy
from math import cos, sin, pi

from geared_rocker_cases import frame, TOOL
from linkage_cases import lengths
from .shape import disc, slab
from .portrait import GOLD, INK, IVORY, RUBY, SCARLET

RADIUS = 40
TEAL = "#137979"
SIDES = [("Near", 1), ("Far", -1)]


def selectors(parts):
    return ["part:"+p["name"] for p in parts]


def hinge(name, parts, x, y, **kwargs):
    return dict(id=name, parts=selectors(parts), kind="hinge", axis=[0, 0, 1],
                pivot=[x/1000, y/1000, 0], **kwargs)


def train(call):
    # Locate the near-side mechanism in its own layer clear of the tyres.
    drawing = frame(False)
    del drawing.scene["parts"][-1]
    for pin in drawing.scene["parts"]:
        pin["shape"]["origin"][1:] = [RADIUS, 18]
    args = drawing.steps(lengths(80, 45), 45, False, False)[0]["args"]
    if TOOL not in call("discover_tools", dict(query="push toy", limit=5))["ranked"]:
        raise ValueError("Missing push toy mechanism")
    proposal = call(TOOL, dict(args, scene=drawing.scene))
    motion = proposal["gearedRocker"]["motion"]
    motion["name"] = "Pippin in stride"
    crank, rocker, rod, driver = motion["joints"]
    parts = []
    for pin in proposal["scene"]["parts"][:3]:
        pin["shape"].update(distance=.060)
        pin["shape"]["origin"][2] = -.030
        pin["color"] = GOLD
        parts.append(pin)

    # Reflect the same fitted plates about the centre plane. Both sides turn
    # about +Z. The two linkages therefore share all four solved joint tracks.
    for orig, color in zip(proposal["scene"]["parts"][3:], [SCARLET, TEAL, RUBY, GOLD, INK, INK], strict=True):
        copy = deepcopy(orig)
        copy["name"] = "Far "+orig["name"]
        plate = copy["shape"]
        plate["origin"][2] = -plate["origin"][2]-plate["distance"]
        for joint in motion["joints"]:
            if "part:"+orig["name"] in joint["parts"]:
                joint["parts"].extend(selectors([copy]))
        orig["color"] = copy["color"] = color
        parts.extend([orig, copy])
    front = []
    for side, sign in SIDES:
        # Painted dots on the flywheel leave the eccentric stud visible.
        marks = [disc(f"{side} flywheel inlay {i}", "#76c9b9", 45+21*cos(i*pi/4),
                      RADIUS+21*sin(i*pi/4), sign*26.35, 3.6, .7) for i in range(8)]
        crank["parts"].extend(selectors(marks))
        parts.extend(marks)
        for name, x in [("rear", 0), ("front", 125)]:
            prefix = side+" "+name
            wheel = [
                disc(prefix+" tyre", INK, x, RADIUS, sign*12, RADIUS, 14, 34),
                disc(prefix+" rim", "#b27844", x, RADIUS, sign*12, 34, 13, 3.2),
                disc(prefix+" face", "#ffca72", x, RADIUS, sign*19, 32, 1, 3.2),
                disc(prefix+" pinstripe", "#fff0be", x, RADIUS, sign*19.7, 30, .4, 28),
            ]
            for i in range(6):
                t = (i+.5)*pi/3
                wheel.append(disc(f"{prefix} pip {i}", "#bd6639", x+23*cos(t),
                                  RADIUS+23*sin(t), sign*19.7, 2.8, .4))
            parts.extend(wheel)
            if x:
                front.extend(wheel)
            else:
                driver["parts"].extend(selectors(wheel))
    motion["joints"].append(hinge("steed", front, 125, RADIUS, drive=dict(joint="driver", ratio=1)))
    parts.extend([
        slab("Carriage", "#b87742", [(-11, 28), (136, 28), (136, 98), (-11, 98)], 0, 8),
        slab("Barrel", IVORY, [(-24, 98), (-17, 125), (0, 134), (107, 134), (148, 130),
                               (150, 95), (137, 81), (112, 81), (90, 88), (28, 80),
                               (0, 81), (-23, 86)], 0, 32, 3),
    ])
    return parts, motion
