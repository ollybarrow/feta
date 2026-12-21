"""Caldera, an original off-road front clip. All dimensions are design choices in mm."""
from math import cos, pi, sin

from .geometry import barrel, mesh, mirror, plate, point, rim, strip, surround

BROW = "Painted brow"
PAINT = "#578885", .42, .26
BLACK = "#181D23", .13, .41
SHADE = "#080C10", .08, .68
ALLOY = "#AFB8BA", .85, .32
STEEL = "#454C50", .67, .34
ORANGE = "#FC601C", .22, .27
GLASS = "#173043", .58, .12
LIGHT = "#E5FAFF", .04, .26


def brow(u, v):
    """Independent cubic design law for the upper leading edge."""
    return point(1000*u, 344 + 130*v, 6 + v*(65-v*(81+39*v)))


def intake(side):
    x, w, outer, taper, spans = (769, 170, 231, -.001, 15) if side else (0, 447, 538, .001, 36)

    def contour(d, z):
        return rim(x, 150, w+d, 83+d, 31+d, z, taper, spans=spans)

    # Exact rectangular borders tile into the surrounding panels. The duct is open.
    edge = rim(x, 150, outer, 108, 28, 0, square=True, spans=spans)
    return mesh([edge, contour(19, 2), contour(9, 7), contour(4, 6), contour(0, 2)], True)


VALANCE = [(5, -34), (14, -6), (20, 0), (36, 4), (40, 3), (42, 0)]
BRIDGE = [(258, 0), (263, -8), (270, -13), (328, -13), (337, -9), (344, 6)]
COVER = [(474, -49), (489, -76), (496, -99), (505, -198), (508, -265)]


def corner(y, z, t):
    # Turn through the corner, t=0 at the edge seam and t=1 at the wheel arch.
    height = y+22 + max(0, 210-y)*.21*t
    width = min(49, (508-y)*1.18, 10+y)
    return [930 + width*(1-(1-t)**6), height, z-170 - (267+z)*t]


def return_panel(profile):
    return mesh([[corner(y, z, i/20) for i in range(21)] for y, z in profile])


def returns(pair):
    shoulder = [brow(0, i/24)[1:] for i in range(24)]
    pair("Lower return", BLACK, return_panel(VALANCE))
    pair("Wing return", PAINT, return_panel([(42, 0), (72, 0), (210, 0), (258, 0)]))
    pair("Lamp return", BLACK, return_panel(BRIDGE))
    pair("Upper return", PAINT, return_panel(shoulder+COVER))
    pair("Side reflector", ORANGE, mesh([
        [[x+2, y, z] for x, y, z in (corner(h, -13, .4+.43*i/12) for i in range(13))]
        for h in (281, 306)]))


def honeycomb():
    # Raised, hollow hex cells stand clear of the dark radiator.
    walls = dict(type="mesh", positions=[], indices=[])
    for j in range(-3, 4):
        for i in range(-16, 17):
            x, y = (i+(j%2)*.5)*24, 150+j*20.785
            cell = mesh([[point(x+r*cos(a*pi/3+pi/6), y+r*sin(a*pi/3+pi/6), z)
                          for a in range(6)] for r, z in [(13.8, -37), (12, -37), (12, -53)]], True)
            offset = len(walls["positions"])
            walls["positions"].extend(cell["positions"])
            walls["indices"].extend(offset+k for k in cell["indices"])
    return walls


def main_grille(add):
    add("Centre shell", PAINT, intake(False))
    add("Grille surround", BLACK, surround(0, 150, 447, 83, 31,
        [(0, 2), (-3, 3), (-13, 2), (-17, -3), (-21, -40), (-21, -60)], .001))
    add("Grille brightwork", ALLOY, surround(0, 150, 447, 83, 31, [(-3, 4), (-8, 4)], .001))
    add("Radiator guard", STEEL, honeycomb())
    for n, (y, span) in enumerate([(117, 420), (181, 449)], 1):
        add(f"Crossbar {n}", BLACK, strip(-span, span,
            [(y-14, -37), (y-11, -9), (y-7, -4), (y+8, -4), (y+12, -11), (y+15, -37)]))
        add(f"Crossbar edge {n}", STEEL, strip(-span, span, [(y+3, -3), (y+7, -3)]))


def corners(pair):
    returns(pair)
    pair("Cheek", PAINT, intake(True))
    pair("Brake duct", BLACK, surround(769, 150, 170, 83, 31,
        [(0, 2), (-4, 3), (-12, 4), (-17, -4), (-21, -60)], -.001))
    for n in range(4):
        y = 94+37*n
        width = 166-(y-150)*.16
        pair(f"Duct vane {n+1}", STEEL, strip(769-width, 769+width,
            [(y-13, -52), (y-7, -11), (y-4, -6), (y+2, -6), (y+16, -52)], 12))
    pair("Recovery socket", BLACK, plate(542, 104, 50, 53, 23, 2))
    pair("Recovery eye", ORANGE, surround(542, 104, 41, 32, 20,
        [(0, 2), (0, 51), (-1, 59), (-4, 62), (-13, 62), (-17, 59), (-18, 54), (-18, 2)]))
    pair("Sensor ring", STEEL, barrel(542, 199, [(17, 0), (15, 3), (12, 4)]))
    pair("Sensor face", BLACK, barrel(542, 199, [(12, 3), (11, 4), (.1, 5)]))


def lamps(add, pair):
    add("Lamp carrier", BLACK, strip(-1000, 1000, BRIDGE))
    add("Light guide", LIGHT, strip(-876, 876, [(320, -7), (321, -3), (330, -3), (331, -6)]))
    pair("Projector mask", SHADE, plate(709, 293, 180, 25, 22, -10))
    for i, x in enumerate([573, 646, 720, 800], 1):
        pair(f"Projector {i} bezel", STEEL, barrel(x, 293,
            [(22, -11), (22, -5), (21, -3), (17, -3), (14, -6)]))
        pair(f"Projector {i} lens", GLASS, barrel(x, 293, [(15, -7), (12, -3), (8, -1), (.1, 0)]))
        pair(f"Projector {i} iris", LIGHT, barrel(x, 293, [(10, -1), (8, .1)]))
    for i in range(5):
        pair(f"Indicator {i+1}", ORANGE, plate(907+i*16, 299, 6, 28, 5, -6))
    add("Camera plinth", STEEL, barrel(0, 296, [(17, -13), (17, -6), (13, -3), (10, -6)]))
    add("Camera optic", GLASS, barrel(0, 296, [(11, -7), (9, -4), (.1, -3)]))


def shield(add, pair):
    add("Lower valance", BLACK, strip(-1000, 1000, VALANCE))
    contours = [(-24, -218, 354), (-29, -92, 381), (-24, -31, 392),
                (23, 30, 456), (31, 38, 463), (46, 38, 463), (52, 32, 458), (54, -3, 451)]
    rows = [[point(x*i/24, y, z) for i in range(-24, 25)] for y, z, x in contours]
    add("Sump guard", ALLOY, mesh(rows))
    pair("Folded edge", STEEL, mesh([[point(x, y, z), point(x, y, z-46)]
                                     for y, z, x in contours]))
    for i in range(-3, 4):
        add(f"Skid stiffener {i+4}", STEEL, mesh([[point(i*110+d, y, z+p)
            for d, p in [(-19, 0), (-15, 4), (15, 4), (19, 0)]]
            for y, z in [(-22, -28), (-19, -19), (13, 22), (18, 24)]]))
    for i in range(-2, 3):
        add(f"Skid vent {i+3}", BLACK, plate(139*i, 39, 54, 6, 5, 40))
    pair("Guard bolt", STEEL, barrel(414, 39, [(8, 39), (8, 42), (.1, 42)], 6))


def scene(leading_edge):
    parts = []

    def add(name, finish, shape):
        color, metal, rough = finish
        material = dict(metallic=metal, roughness=rough, double_sided=True)
        if finish in (PAINT, GLASS):
            material.update(clearcoat=.9, clearcoat_roughness=.14)
        parts.append(dict(name=name, shape=shape, color=color, material=material))

    def pair(name, finish, shape):
        add(name+" R", finish, shape)
        add(name+" L", finish, mirror(shape))

    add(BROW, PAINT, leading_edge)
    add("Top rail", PAINT, strip(-1000, 1000, COVER+[(505, -267), (438, -267)]))
    add("Radiator", SHADE, strip(-1000, 1000, [(34, -63), (349, -63)]))
    main_grille(add)
    corners(pair)
    lamps(add, pair)
    shield(add, pair)
    return dict(version=1, unit="mm", name="Caldera front module", parts=parts)
