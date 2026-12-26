"""Fit the involutes with Feta, then key both pinions to the rolling axles."""
from math import atan2, degrees, pi, sin, cos
from shapely import affinity, Polygon
from gear_cases import seed
from .solids import (CY, RED, GOLD, DARK, TEAL, STEEL, STROKE, THROW, hexagon, disk,
                     locate, profile, merge)
import trimesh as tm


def tooth_profiles(call):
    op = "scene_fit_gears"
    if op not in call("discover_tools", dict(query="gear pair", limit=5))["ranked"]:
        raise ValueError("Missing spur gear solver")
    scene = seed(False)
    scene["parts"].pop()
    for p, x, y, r in zip(scene["parts"], (0, 60), (40, CY), (4, 3)):
        p["shape"]["origin"] = [x, y, -17]
        p["shape"]["profile"]["radius"] = r
    args = dict(scene=scene, parts=["Input pin", "Output pin"], names=["Input", "Cam"],
                driverTeeth=20, drivenTeeth=40, faceWidthMm=8, boreClearanceMm=.2, backlashMm=.5)
    fields = call("discover_tools", dict(name=op))["tool"]["inputSchema"]["properties"]
    if not args.keys() <= fields.keys():
        raise ValueError("Missing gear dimensions")
    result = call(op, args)
    outlines = []
    for part in result["scene"]["parts"][-2:]:
        p = part["shape"]
        x, y, _ = p["origin"]
        outlines.append(Polygon([(1000*(u+x), 1000*(v+y)) for u, v in p["profile"]["points"]]))
    return outlines, result["gears"]


def gears(kit, outlines):
    small, large = outlines
    # Advancing the contact normal rotates the driven pair by (1+40/20)
    # times the change in bearing. Cut each hex AFTER indexing its teeth.
    phase = 3*(pi-2*atan2(CY-40, 60))
    other = affinity.translate(affinity.rotate(small, degrees(phase), origin=(0, 40)), 120)
    for name, x, outline in [("Rear", 0, small), ("Front", 120, other)]:
        joint = name+" axle"
        kit.xy(name+" shaft", STEEL, hexagon(x, 40, 8), 0, 76, 2, stock=True, joint=joint,
               note="8 mm across flats hex bar x 76")
        # At home the large witness points to the nose. Smaller dots above
        # it identify the part AND which side must face the near rail.
        indexed = outline-hexagon(x, 40)-disk(x+14, 40, 1.9)-disk(x+14, 45.5, 1.15)
        if name == "Front":
            indexed -= disk(x+10, 45.5, 1.15)
        kit.xy(name+" pinion", RED, indexed, -11, 8, 2, joint=joint)
        # Flanged journals trap each axle between the rails.
        for side, k in [("Far", -1), ("Near", 1)]:
            outer = profile(disk(0, 0, 9), 3.6)
            hub = merge(outer, profile(disk(0, 0, 7), 10.4))
            bore = profile(hexagon(0, 0), 12).apply_translation([0, 0, -1])
            mesh = tm.boolean.difference([hub, bore], engine="manifold")
            kit.add(f"{side} {name} journal", GOLD, mesh, locate((x, 40, 15*k), y=(0, k, 0)),
                    2 if k < 0 else 5, joint=joint)

    kit.pin("Cam arbor", 6, (60, CY, -25), 19.6, 1)
    kit.xy("Cam thrust ring", GOLD, disk(60, CY, 6)-disk(60, CY, 3.08), -17.2, 3.6, 1)
    kit.xy("Cam keeper", GOLD, disk(60, CY, 5.8)-disk(60, CY, 3.08), -6, 1.2, 3)
    cam = large-disk(60, CY, 3.18)-disk(60+STROKE, CY, 2.58)
    for i in range(8):
        cam -= disk(60+30*cos(i*pi/4), CY+30*sin(i*pi/4), 7)
    kit.xy("Crown", TEAL, cam, -11, 8, 3, joint="Cam")
    kit.pin("Eccentric", 5, (60+STROKE, CY, -15), 22, 3, joint="Cam")


def wheels(kit):
    # A recessed tread with a short 45 degree top lip for support-free printing.
    section = [(0, 0), (38, 0), (39, 1), (39, 3.6), (37, 4.2),
               (37, 7.8), (39, 9.8), (39, 11), (38, 12), (0, 12), (0, 0)]
    blank = tm.creation.revolve(section, sections=96)
    for label, x, phase in [("Rear", 0, 1), ("Front", 120, -1)]:
        for side, k in [("Far", -1), ("Near", 1)]:
            name = side+" "+label
            off = (0, 0, 100*k)
            joint = label+" axle"
            dx = THROW*phase*k
            cutter = profile(hexagon(0, 0), 14)
            bore = profile(disk(dx, 0, 2.58), 14)
            holes = [c.apply_translation([0, 0, -1]) for c in (cutter, bore)]
            mesh = tm.boolean.difference([blank, *holes], engine="manifold")
            kit.add(name+" wheel", "#ecae66", mesh, locate((x, 40, k*26), y=(0, k, 0)), 7,
                    joint=joint, offset=off, hide=True)
            tyre = tm.creation.torus(38.5, 1.5, major_sections=96, minor_sections=12)
            kit.add(name+" tyre", DARK, tyre, locate((x, 40, k*32)), 7,
                    note="Silicone ring ID72 x 3", stock=True, joint=joint, offset=off, hide=True)
            kit.pin(name+" crank", 5, (x+dx, 40, 26 if k>0 else -48), 22, 7,
                    joint=joint, offset=off)
