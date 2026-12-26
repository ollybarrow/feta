"""The rocker drives diagonally opposed hips and two counter-rotating wings."""
from math import pi, sin
from .running import SIDES, hinge, selectors, TEAL
from .shape import disc, slab, taper
from .portrait import GOLD, INK, IVORY, SCARLET

HIP = 106
KNEE = 58
WING = 83, 124, 26


def legs(parts, motion, side, sign, middle):
    for label, x, direction in [("front", 125, 1), ("rear", 0, -1)]:
        name = side+" "+label
        # Two separate layers let the shank fold up beside the thigh.
        def cut(label, profile, z, depth, paint=IVORY):
            return slab(name+" "+label, paint, [(x+u, v) for u, v in profile], sign*z, depth)

        upper = [
            cut("thigh", [(-15, 111), (-8, 121), (9, 121), (17, 107), (12, 87),
                          (7, 68), (8, 49), (-9, 49), (-8, 69), (-15, 88)], 40, 9),
            disc(name+" rosette", TEAL, x, HIP, sign*45.5, 10, 2),
            disc(name+" boss", GOLD, x, HIP, sign*47, 6.4, 1),
            disc(name+" button", "#ffdc85", x, HIP, sign*48, 3.8, 1),
            disc(name+" knee pin", GOLD, x, KNEE, sign*50, 3, 12),
        ]
        lower = [
            cut("shin", [(-9, 62), (0, 69), (10, 62), (7, 46), (6, 22), (10, 11),
                         (-11, 11), (-6, 27), (-7, 44)], 50, 9),
            cut("hoof", [(-9, 20), (7, 20), (17, 8), (18, 4), (-12, 4)], 50, 11, INK),
            cut("sock", [(-9, 25), (8, 25), (9, 19), (-9, 19)], 50, 10, SCARLET),
            disc(name+" knee ring", "#c58448", x, KNEE, sign*55, 5.5, 1),
            disc(name+" rivet", "#ffdb86", x, KNEE, sign*56, 3.2, 1),
        ]
        parts.extend(upper+lower)
        parts.append(disc(name+" journal", GOLD, x, HIP, sign*26, 5.5, 21))
        ratio = -sign*direction*.9
        thigh = hinge(name, upper, x, HIP, drive=dict(joint="rocker", ratio=ratio, offset=-middle*ratio))
        # Flex only during the forward swing. Positive rocker velocity starts
        # at the first reversal. The other diagonal is in stance at that time.
        t0, _ = min(motion["joints"][1]["keys"], key=lambda k: k[1])
        keys = [[i/60, -direction*47*max(0, -sign*direction*sin(pi*(i/60-t0)))**2] for i in range(121)]
        knee = hinge(name+" knee", lower, x, KNEE, parent=name, keys=keys)
        motion["joints"].extend([thigh, knee])
        motion["checks"].extend([
            dict(kind="travel", joint=name, min=40.45, max=40.55),
            dict(kind="attachment", a=name+" knee pin", b=name+" shin",
                 anchor=[x/1000, KNEE/1000, sign*.05], max=1e-6),
        ])


def wing(parts, motion, side, sign, middle):
    x, y, z = WING
    # Cut the wings upright. Rotation about their leading spars opens the fan.
    def feather(label, points, offset, width, color):
        return slab(side+" "+label, color, [(x+u, y+v) for u, v in points],
                    sign*(z+offset), width, 3)

    parts.append(slab(side+" shoulder", TEAL, [(62, 113), (65, 130), (103, 131), (106, 111)],
                      sign*18, 4))
    parts.append(taper(side+" wing pin", GOLD, (60, y, sign*z), (105, y, sign*z), 4, 4))
    for a in (65, 101):
        parts.append(disc(f"{side} socket {a}", GOLD, a, y, sign*23, 5, 9))
    moving = [
        taper(side+" hinge", TEAL, (70, y, sign*z), (96, y, sign*z), 6.4, 6.4),
        feather("wing", [(-10, -1), (9, -1), (14, 29), (3, 63), (-28, 94), (-69, 113),
                          (-106, 116), (-70, 43), (-45, 24), (-17, 12)], 0, 5, "#f8cf78"),
    ]
    for i, (u, v) in enumerate([(-123, 120), (-127, 94), (-118, 70), (-104, 48), (-83, 30)]):
        # Separate, staggered primaries with a softly hooked tip.
        start = -2-6*i
        profile = [(start, 21+i*2), (10-i*14, 87-11*i), (u+34, v), (u-9, v),
                   (u+6, v-14), (u+25, v-24), (start-14, 16)]
        moving.append(feather(f"plume {i}", profile, 3.4+i*1.7, 1.8,
                              ["#fff9e9", IVORY, "#fffaf0", IVORY, "#ffefca"][i]))
    moving.extend([
        feather("coverts", [(7, 4), (12, 36), (-3, 67), (-25, 86), (-51, 92), (-31, 70),
                            (-57, 75), (-33, 50), (-68, 57), (-41, 30), (-71, 37),
                            (-44, 17), (-13, 7), (-11, 2)], 11.5, 2.6, TEAL),
        feather("leading edge", [(1, 4), (10, 42), (-9, 68), (-35, 82), (-13, 53),
                                 (-35, 58), (-15, 36), (-48, 42), (-10, 9)], 13, 1.5, "#67cabb"),
        disc(side+" wing seal", GOLD, x-5, y+21, sign*(z+14), 7, 1.8),
        disc(side+" pearl", IVORY, x-5, y+21, sign*(z+15), 3.6, 1),
    ])
    parts.extend(moving)
    name = side+" flight"
    ratio = 1.4*sign
    motion["joints"].append(dict(id=name, kind="hinge", parts=selectors(moving), axis=[1, 0, 0],
                                 pivot=[x/1000, y/1000, sign*z/1000],
                                 drive=dict(joint="rocker", ratio=ratio, offset=sign*39-ratio*middle)))
    motion["checks"].append(dict(kind="travel", joint=name, min=62.95, max=63.05))


def gait(parts, motion):
    angles = [a for _, a in motion["joints"][1]["keys"]]
    middle = (min(angles)+max(angles))/2
    for side, sign in SIDES:
        legs(parts, motion, side, sign, middle)
        wing(parts, motion, side, sign, middle)
