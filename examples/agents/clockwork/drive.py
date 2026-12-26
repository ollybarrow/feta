"""One input displacement closes every pin/slot contact. Distances in mm."""
from math import sin, cos, atan2, degrees, pi
from .solids import CY, HIP, FLIGHT, THROW, STROKE

PERIOD = 4*pi*40


def joints():
    yield "Rear axle", (0, 40, 0), (0, 0, 1)
    yield "Cam", (60, CY, 0), (0, 0, 1)
    yield "Front axle", (120, 40, 0), (0, 0, 1)
    yield "Lift", None, (0, 1, 0)
    for side, sign in [("Near", 1), ("Far", -1)]:
        yield side+" flap", (0, FLIGHT, sign*24), (1, 0, 0)
        for end, x in [("Front", 120), ("Rear", 0)]:
            yield f"{side} {end} leg", (x, HIP, 0), (0, 0, 1)


def solve(mm):
    rear = -mm/40
    cam = -rear*20/40
    front = -cam*40/20
    lift = STROKE*sin(cam)
    result = {"Rear axle": rear, "Front axle": front, "Cam": cam, "Lift": lift}
    for side, sign in [("Near", 1), ("Far", -1)]:
        result[side+" flap"] = sign*atan2(lift, 24)
        for end, phi, dx in [("Front", front, -sign*THROW), ("Rear", rear, sign*THROW)]:
            line = atan2(dx*cos(phi), HIP-40-dx*sin(phi))
            result[f"{side} {end} leg"] = line-atan2(dx, HIP-40)
    return result


def plan(kit):
    tracks = []
    for name, center, axis in joints():
        parts = ["part:"+i["name"] for i in kit.items if i["joint"] == name]
        joint = dict(id=name, axis=axis, kind="hinge" if center else "slider", parts=parts)
        if center:
            joint["pivot"] = [u/1000 for u in center]
        if name in ("Cam", "Front axle"):
            ref, ratio = ("Rear axle", -.5) if name == "Cam" else ("Cam", -2)
            joint["drive"] = dict(joint=ref, ratio=ratio)
        else:
            keys = []
            for i in range(481):
                value = solve(PERIOD*i/480)[name]
                keys.append([i/120, degrees(value) if center else value/1000])
            joint["keys"] = keys
        tracks.append(joint)
    checks = [dict(kind="loop", max=.000001), dict(kind="travel", joint="Lift", min=.02399),
              dict(kind="travel", joint="Cam", min=359.99)]
    return dict(name="Mechanical Pippin", joints=tracks, checks=checks, duration=4, fps=120)
