"""Original display and sensor drawings for the service hatch comparison."""

from dataclasses import dataclass
import json
import math

import display_case
from intake import bounds
from surface import measure_parts


@dataclass
class Case:
    scene: dict
    panel: str
    devices: list
    body: tuple  # in-plane box (low u, high u, low v, high v) in mm
    assembly: tuple

    @property
    def side(self):
        return self.panel == "Side"

    def point(self, u, v, depth):
        return [depth, u, v] if self.side else [u, v, depth]

    def brief(self):
        fixed = [p["name"] for p in self.scene["parts"] if p["name"] != self.panel]
        device, socket = self.devices
        return dict(scene=self.scene["name"], part=self.panel, lockParts=fixed,
                    pointSource="pickedSurface", pointM=self.point(0, 0, .003 if self.side else 0),
                    instruction=f"Fit a removable service hatch here so the {device} and {socket} "
                                "come out together with at least 1 mm clearance. Keep everything else fixed.")


def box(name, size, center, color):
    shape = dict(type="box", size=[v/1000 for v in size], center=[v/1000 for v in center])
    return dict(name=name, shape=shape, color=color)


def display(call, revised):
    scene = call("model_recipe", display_case.design())["scene"]
    socket = ([18, 12, 4.2], [-31, 4, 9.1]) if revised else ([13, 10, 4.2], [28, 0, 9.1])
    scene["parts"].extend([box("Controller", [52, 28, 1.6], [0, 0, 12], "#288958"),
                           box("Socket", *socket, "#C1CBDB")])
    assembly = (-40, 26, -14, 14) if revised else (-26, 34.5, -14, 14)
    return Case(scene, "Back", ["Controller", "Socket"], (-26, 26, -14, 14), assembly)


def sensor():
    def panel(name, x, depth, holes, color):
        shape = dict(type="profile_extrusion", plane="yz", origin=[x, 0, 0], distance=depth,
                     tolerance=.00001, profile=dict(type="rectangle", size=[.104, .078], radius=.006),
                     holes=holes)
        return dict(name=name, shape=shape, color=color)

    screws = [dict(type="circle", center=[u, v], radius=.0019)
              for u in (-.046, .046) for v in (-.031, .031)]
    parts = [panel("Side", 0, .003, screws, "#396574"),
             panel("Sleeve", -.020, .020, [dict(type="rectangle", size=[.094, .068])], "#264555"),
             panel("Base", -.022, .002, [], "#192F41"),
             box("Sensor", [4, 36, 22], [-11, 0, 0], "#45AE84"),
             box("Plug", [4, 12, 11], [-7, -6, 12.5], "#D9A141")]
    return Case(dict(version=1, name="Field sensor", parts=parts), "Side", ["Sensor", "Plug"],
                (-18, 18, -11, 11), (-18, 18, -11, 18))


def panel(snapshot, name):
    return next(p for p in json.loads(snapshot["json"])["parts"] if p["name"] == name)


def control(case, before):
    # An aperture for the main board alone leaves the connector trapped.
    target = panel(before, case.panel)
    x, y, z, w = case.body
    target["shape"]["holes"].append(dict(type="rectangle", radius=.001,
                                         size=[(y-x+2)/1000, (w-z+2)/1000]))
    return dict(steps=[dict(op="put", args=dict(part=target))])


def drawing(case, before, opening, fitted):
    u0, u1, v0, v1 = opening

    def rim(points, x, y, h, r):
        for i in range(16):
            theta = math.pi*i/8
            for z in h:
                points.append(case.point(x+r*math.cos(theta), y+r*math.sin(theta), z))

    face, cover = [], []
    for h in panel(before, case.panel)["shape"]["holes"]:
        rim(face, *(p*1000 for p in h["center"]), (.3, 2.7), h["radius"]*1000)
    for u, du in [(u0, -1), (u1, 1)]:
        for v, dv in [(v0, -1), (v1, 1)]:
            for i in range(9):
                theta = math.pi*i/16
                for z in (.3, 2.7):
                    face.append(case.point(u+du*(math.cos(theta)-1), v+dv*(math.sin(theta)-1), z))
            if fitted:
                x, y = u+du*5, v+dv*5
                rim(face, x, y, (.3, 2.7), 1.8)
                rim(cover, x, y, (3.3, 4.7) if case.side else (-.3, -1.7), 1.8)
            face.extend([case.point(u, (v0+v1)/2, 1.5), case.point((u0+u1)/2, v, 1.5)])
    checks = [dict(name=case.panel, points=face, tolerance=.025, unit="mm")]
    if fitted:
        checks.append(dict(name="Hatch", points=cover, tolerance=.025, unit="mm"))
    return checks


def verify(call, case, before, after, fitted):
    addition = 5 if fitted else 1
    restored = panel(after, case.panel)
    del restored["shape"]["holes"][-addition:]
    if restored != panel(before, case.panel):
        raise ValueError("Panel or original holes changed")
    names = [p["name"] for p in json.loads(after["json"])["parts"]]
    extents = bounds(call, after["glb"], names)
    projection = []
    for axis in ("yz" if case.side else "xy"):
        for end, extreme in [("min", min), ("max", max)]:
            projection.append(1000*extreme(extents[n, end, axis] for n in case.devices))
    if math.dist(projection, case.assembly) > .005:
        raise ValueError("Module dimensions changed")
    sides = [-1, 1, -1, 1]
    nominal = case.assembly if fitted else case.body
    opening = [c+d*(1.02 if fitted else 1) for c, d in zip(nominal, sides)]
    checks = drawing(case, before, opening, fitted)
    walls = measure_parts(call, after["glb"], checks, grouped=True)
    if not all(w["pass"] for w in walls):
        raise ValueError("Opening or bores missed the independent drawing")
    margin = min(d*(edge-part) for edge, part, d in zip(opening, projection, sides))
    if (fitted and margin < 1) or (not fitted and margin >= 0):
        raise ValueError("Unexpected drawing margin")
    return checks, walls, margin, extents
