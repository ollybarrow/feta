"""The crosshead's X pin runs in two slotted wing cranks."""
from math import radians, cos, sin
from shapely import Polygon, box, affinity
from .solids import (CY, STROKE, FLIGHT, CREAM, GOLD, TEAL, disk,
                     bar, profile, locate, drill)


def lift(kit):
    stem = box(54, CY, 66, FLIGHT+8) | bar((47, CY), (73, CY), 8)
    slot = bar((60-STROKE-.6, CY), (60+STROKE+.6, CY), 2.82)
    link = profile(stem-slot, 10)
    cutter = profile(disk(FLIGHT, 5, 2.58), 16).apply_transform(locate((52, 0, 0), (0, 1, 0), (0, 0, 1)))
    kit.add("Lift", GOLD, drill(link, cutter), locate((0, 0, -5)), 4, joint="Lift")
    guide = box(39, -19, 81, 19) - box(53.7, -5.3, 66.3, 5.3)
    kit.add("Slide guide", TEAL, profile(guide, 20), locate((0, 120, 0), y=(0, 0, -1)),
            4, hide=True)
    kit.pin("Crosspin", 5, (37, FLIGHT, 0), 46, 6, True, joint="Lift", offset=(90, 0, 0))
    bridge = box(-31, 132, 31, 165) | bar((-24, 165), (24, 165), 7)
    for z in (-24, 24):
        bridge -= disk(z, FLIGHT, 3.1)
    for label, x in [("Rear", 26), ("Front", 86)]:
        kit.add(label+" saddle", CREAM, profile(bridge, 8), locate((x, 0, 0), (0, 0, -1)),
                6, offset=(0, 105, 0), hide=True)


def wings(kit):
    angle = radians(42)
    c, s = cos(angle), sin(angle)
    for side, k, x in [("Near", 1, 45), ("Far", -1, 75)]:
        joint = side+" flap"
        # Local u points outward from each root. The inboard slot takes a
        # common 5 mm pin. A through tab registers a separate feather blank.
        arm = bar((-27.5, 0), (0, 0), 6.7) | disk(0, 0, 8)
        tab = box(-2, -5, 56, 5) | box(24, 5, 40, 8.8)
        arm |= affinity.rotate(tab, 42, origin=(0, 0))
        arm = arm-disk(0, 0, 3.3)-bar((-27.5, 0), (-23.4, 0), 2.82)
        matrix = locate((x+5*k, FLIGHT, k*24), (0, 0, k))
        kit.add(side+" lever", TEAL, profile(arm, 10), matrix, 8, joint=joint, offset=(0, 60, 80*k))
        kit.pin(side+" spindle", 6, (26, FLIGHT, k*24), 68, 8, True, offset=(90, 0, 0))
        for a, b in [(34.3, x-5.3), (x+5.3, 85.7)]:
            label = "long" if b-a>20 else "short"
            spacer = disk(FLIGHT, k*24, 5.6)-disk(FLIGHT, k*24, 3.24)
            kit.add(f"{side} {label} spacer", GOLD, profile(spacer, b-a),
                    locate((a, 0, 0), (0, 1, 0), (0, 0, 1)), 8, offset=(0, 100, 0))
        feather = Polygon([(36, 13), (85, 13), (90, 30), (84, 54), (60, 91),
                           (4, 120), (-48, 130), (-13, 103), (-55, 101),
                           (-13, 78), (-57, 74), (-6, 54), (-45, 49), (8, 34), (-23, 23)])
        blade = feather.buffer(-2).buffer(2) - box(x-5.25, 23.75, x+5.25, 40.25)
        mount = locate((0, FLIGHT+5*c, k*(24-5*s)), (k, 0, 0), (0, s, k*c))
        # X cross span points down. Start at the top surface and extrude down.
        mount[:3, 3] -= 4*mount[:3, 2]
        kit.add(side+" wing", CREAM, profile(affinity.scale(blade, k, 1, origin=(0, 0)), 4),
                mount, 9, joint=joint, offset=(0, 80, 80*k))
