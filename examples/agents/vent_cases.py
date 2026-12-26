"""Reference assemblies and independent checks for fit_vents.py."""

from dataclasses import dataclass
import json
import math

import display_case
from surface import measure_glb


@dataclass
class Case:
    scene: dict
    panel: str
    avoid: list
    rib: str
    obstacles: str

    @property
    def instruction(self):
        return ("Give this cover at least 2200 mm² of clear ventilation with 3 mm slots "
                f"and at least 2 mm of web. Avoid {self.obstacles}. Keep all other parts fixed.")


def display(call, revised):
    plan = display_case.design()
    plan["parameters"]["width"] = 188
    scene = call("model_recipe", plan)["scene"]
    scene["name"] = "Beacon meter"
    x, width = (-30, 26) if revised else (13, 18)
    channel = dict(type="box", size=[width/1000, .052, .004], center=[x/1000, 0, .005])
    scene["parts"].append(dict(name="Cable channel", shape=channel, color="#CE9941"))
    return Case(scene, "Back", ["Frame", *display_case.POSTS, "Cable channel"],
                "Cable channel", "the frame, posts and cable channel")


def speaker():
    def disc(name, x, holes, color):
        shape = dict(type="profile_extrusion", plane="yz", origin=[x, 0, 0], distance=.003,
                     tolerance=.00001, profile=dict(type="circle", radius=.066), holes=holes)
        return dict(name=name, shape=shape, color=color)

    screws = [dict(type="circle", center=[y, z], radius=.0022)
              for y in (-.040, .040) for z in (-.037, .037)]
    brace = dict(type="box", size=[.005, .020, .124], center=[.0055, 0, 0])
    parts = [disc("Grille", 0, screws, "#385B68"),
             dict(name="Brace", shape=brace, color="#CE9941"),
             disc("Ring", .008, [dict(type="circle", radius=.058)], "#304055")]
    scene = dict(version=1, name="Studio speaker", parts=parts)
    return Case(scene, "Grille", ["Brace", "Ring"], "Brace", "the brace and ring")


def part(data, name):
    match, = (p for p in json.loads(data["json"])["parts"] if p["name"] == name)
    return match


def uniform_rows(call, before, case):
    # Transfer profile_vent's outer dimensions and row centres to native slots.
    panel = part(before, case.panel)
    pattern = dict(rows=8, slot_length_mm=100, slot_width_mm=3, web_mm=3, border_mm=4)
    rows = call("profile_vent", pattern)["feature"]["resolved"]["holes"]
    for row in rows:
        u, v = zip(*row["points_mm"])
        center = [(max(axis) + min(axis))/2000 for axis in (u, v)]
        panel["shape"]["holes"].append(dict(type="slot", center=center,
                                           length=(max(u)-min(u))/1000, width=(max(v)-min(v))/1000))
    return dict(steps=[dict(op="put", args=dict(part=panel))])


def checkpoints(shape):
    # Sample both ends of every through wall independently of the tessellation.
    points = []
    for hole in shape["holes"]:
        x, y = (v*1000 for v in hole["center"])
        angle = math.radians(hole.get("angle_deg", 0))
        c, s = math.cos(angle), math.sin(angle)
        if hole["type"] == "slot":
            radius = hole["width"] * 500
            half = hole["length"] * 500 - radius
        else:
            radius, half = hole["radius"] * 1000, 0
        samples = [(sign*(half + radius*math.cos(i*math.pi/8)), radius*math.sin(i*math.pi/8))
                   for sign in (-1, 1) for i in range(-4, 5)]
        if half:
            samples.extend([(0, radius), (0, -radius)])
        for u, v in samples:
            a, b = x + c*u - s*v, y + s*u + c*v
            for depth in (.25, 2.75):
                points.append([a, b, depth] if shape["plane"] == "xy" else [depth, a, b])
    return points


def distances(x, y, dx, dy, display, neighbors):
    # Distances from the slot centreline to the original drawing in mm.
    # The frame and ring are convex inside, so checking both ends suffices.
    u, v = abs(x) + dx, abs(y) + dy
    if display:
        # Rounded 182 × 76 mm opening with a 5 mm corner radius.
        a, b = u - 86, v - 33
        yield 5 - math.hypot(max(a, 0), max(b, 0)) - min(0, max(a, b))
        # Each post surrounds a smaller coaxial panel hole.
        for px, py in display_case.POSTS.values():
            yield math.hypot(max(0, abs(x-px)-dx), max(0, abs(y-py)-dy)) - 5
    else:
        yield 58 - math.hypot(u, v)
        for px in (-40, 40):
            for py in (-37, 37):
                yield math.hypot(max(0, abs(x-px)-dx), max(0, abs(y-py)-dy)) - 2.2
    for px, py, du, dv in neighbors:
        yield math.hypot(max(0, abs(x-px)-dx-du), max(0, abs(y-py)-dy-dv)) - 1.5


def obstruction(case, before, slots, control):
    # The rib crosses the straight sides of each control slot. Fitted rows
    # can run either way and must miss the rib.
    rib = part(before, case.rib)["shape"]
    display = case.panel == "Back"
    axes = (0, 1) if display else (1, 2)
    cx, cy = (rib["center"][axis]*1000 for axis in axes)
    w, h = (rib["size"][axis]*500 for axis in axes)
    blocked, web = 0, math.inf
    neighbors = []
    for slot in slots:
        if slot["type"] != "slot" or not math.isclose(slot["width"], .003):
            raise ValueError("Expected 3 mm slots")
        angle = math.radians(slot["angle_deg"])
        if abs(math.sin(2*angle)) > 1e-8:
            raise ValueError("Expected axis-aligned slots in this test")
        half = (slot["length"] - slot["width"]) * 500
        dx, dy = half*abs(math.cos(angle)), half*abs(math.sin(angle))
        x, y = (v*1000 for v in slot["center"])
        web = min(web, min(distances(x, y, dx, dy, display, neighbors)) - 1.5)
        neighbors.append((x, y, dx, dy))
        if control:
            if abs(x-cx) + w > dx or abs(y-cy) + 1.5 > h:
                raise ValueError("Control slot does not span the rib")
            blocked += 2*w*3
        else:
            web = min(web, math.hypot(max(0, abs(x-cx)-w-dx), max(0, abs(y-cy)-h-dy)) - 1.5)
    if web < 2 - 1e-6:
        raise ValueError("Insufficient web in drawing")
    return blocked


def verify(call, case, before, after, control):
    original = part(before, case.panel)
    panel = part(after, case.panel)
    holes = panel["shape"]["holes"]
    count = len(original["shape"]["holes"])
    slots = holes[count:]
    if not slots or (control and len(slots) != 8):
        raise ValueError("Unexpected slot count")
    checks = dict(name=case.panel, unit="mm", tolerance=.025, points=checkpoints(panel["shape"]))
    del holes[count:]
    if panel != original:
        raise ValueError("Original panel or holes changed")
    blocked = obstruction(case, before, slots, control)
    measured = measure_glb(call, after["glb"], checks)
    if not measured["pass"] or measured["pointCount"] != len(checks["points"]):
        raise ValueError("Reopened GLB misses slot or mounting hole walls")
    return len(slots), blocked, checks, measured
