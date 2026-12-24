"""Dimensioned pocket fixtures and independent points on the intended cut surfaces."""

from dataclasses import dataclass
import math

from display_case import POSTS, design, rect, style
from window_survey import rounded_edges


@dataclass
class Case:
    scene_name: str
    build: dict
    panel: str
    depths: dict
    point: list
    instruction: str
    samples: list


def circle(x, y, radius):
    return dict(type="circle", center_mm=[x, y], radius_mm=radius)


def rim(x, y, radius):
    for i in range(48):
        angle = math.tau * (i + 0.5) / 48
        yield x + radius * math.cos(angle), y + radius * math.sin(angle)


def walls(edge, low, high):
    return [[x, y, low + t * (high - low)] for x, y in edge for t in (0.2, 0.5, 0.8)]


def slab(name, profile, base, thickness, holes=()):
    args = dict(name=name, origin_mm=[0, 0, base], distance_mm=thickness,
                profile=profile, holes=list(holes))
    return dict(op="extrude_profile", args=args)


def display():
    plan = design()
    glass = style(["Glass"], "#8DDEED", 0.05)
    glass["args"]["material"].update(opacity=0.22, alpha_mode="blend", roughness=0.14)
    plan["steps"].extend([slab("Glass", rect(142, 46, 7), 22.8, 0.7), glass])

    # The cover rests on a narrow ledge around the existing through window.
    samples = walls(rounded_edges(142.5, 46.5, 7.25), 22.8, 23.5)
    samples.extend([x, y, 22.8] for x, y in rounded_edges(139, 44, 6))
    samples.extend(walls(rounded_edges(136, 42, 5), 21, 22.8))
    for x, y in POSTS.values():
        samples.extend(walls(rim(x, y, 2.2), 21, 23.5))
    intent = "Recess this bezel for the glass with 0.25 mm side clearance. Leave the rest fixed."
    return Case("Beacon", plan, "Bezel", {"Glass": 0.7}, [0, 0.031, 0.0235], intent, samples)


def plate(shifted):
    # A second supplier moves the badge and changes the dial's insertion depth.
    x, y, floor = (-17, 4, 3.8) if shifted else (-22, 0, 5)
    holes = [circle(i, 0, 2.5) for i in (-55, 55)]
    plan = dict(steps=[
        slab("Plate", rect(126, 58, 10), 0, 8, holes),
        slab("Badge", rect(46, 26, 6, x, y), 6.5, 1.5),
        slab("Dial", circle(29, 0, 13), floor, 12 - floor),
        style(["Plate"], "#304156", 0.45),
        style(["Badge"], "#53CEBF", 0.35),
        style(["Dial"], "#FFAA49", 0.65),
    ])
    samples = walls(rounded_edges(46.5, 26.5, 6.25, x, y), 6.5, 8)
    samples.extend(walls(rim(29, 0, 13.25), floor, 8))
    samples.extend([x + i, y + j, 6.5] for i in range(-20, 21, 4) for j in range(-10, 11, 2))
    for radius in (4, 8, 12):
        samples.extend([u, v, floor] for u, v in rim(29, 0, radius))
    for i in (-55, 55):
        samples.extend(walls(rim(i, 0, 2.5), 0, 8))
    intent = "Seat the badge and dial in this plate with 0.25 mm side clearance. Keep both inserts fixed."
    return Case("Studio remote", plan, "Plate", {"Badge": 1.5, "Dial": 8 - floor},
                [0, 0.022, 0.008], intent, samples)


def layers(call, scene):
    """Alternative control. A short lower plate and a wider opening in the lip."""
    plate = next(p for p in scene["parts"] if p["name"] == "Bezel")
    scene["parts"].remove(plate)
    for name, z, height in [("Base", 21, 1.8), ("Lip", 22.8, 0.7)]:
        args = design()["steps"][2]["args"]
        args.update(name=name, origin_mm=[0, 0, z], distance_mm=height, profile=rect(160, 82, 8))
        args["holes"][-1] = rect(142.5, 46.5, 7.25) if name == "Lip" else rect(136, 42, 5)
        part = call("extrude_profile", args)["part"]
        scene["parts"].append(dict(plate, name=name, shape=part["shape"]))
    return call("scene_join", dict(parts=["Base", "Lip"], name="Bezel", scene=scene))["scene"]
