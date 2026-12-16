"""Rebuild the desktop driver's scene.json with Python 3 and SciPy.

Dimensions below are millimetres. The screw shanks and anchor bores are
smooth, unthreaded envelopes for a rigid extraction study.
"""
import json
from math import cos, sin, tau
from pathlib import Path

from scipy.spatial import Delaunay

parts = []
sites = [(91 * cos(i * tau / 3), 91 * sin(i * tau / 3)) for i in range(3)]


def metres(p):
    return [round(v / 1000, 8) for v in p]


def part(name, color, metal, roughness, shape):
    parts.append(dict(name=name, color=color, shape=shape,
                      material=dict(metallic=metal, roughness=roughness)))


def lathe(profile):
    return dict(type="lathe", axis=[0, 1, 0], segments=96,
                closed=profile[0][1] != 0, profile=list(map(metres, profile)))


class Shell:
    def __init__(self):
        self.points, self.indices = [], []

    def ring(self, y, r, site=(0, 0), n=96):
        x, z = site
        start = len(self.points)
        for i in range(n):
            a = i * tau / n
            self.points.append(metres((x + r * cos(a), y, z - r * sin(a))))
        return list(range(start, start + n))

    def band(self, a, b):
        for i in range(len(a)):
            self.indices.extend([a[i-1], a[i], b[i], a[i-1], b[i], b[i-1]])

    def profile(self, stations, site=(0, 0), n=96):
        rings = [self.ring(y, r, site, n) for y, r in stations]
        for lo, hi in zip(rings, rings[1:]):
            self.band(lo, hi)
        return rings[0], rings[-1]

    def face(self, rim, holes=(), up=True):
        # Circular holes have empty circumdisks. Discard those cap triangles.
        ids = rim + [v for h in holes for v in h]
        pts = [[self.points[v][0], self.points[v][2]] for v in ids]
        masks = list(map(set, holes))
        for simplex in Delaunay(pts).simplices:
            a, b, c = [ids[i] for i in simplex]
            if not any({a, b, c} <= hole for hole in masks):
                self.indices.extend([a, c, b] if up else [a, b, c])

    def mesh(self):
        return dict(type="mesh", positions=self.points, indices=self.indices)


# Recessed cup with blind sockets. The turned shoulder supports the brass band.
cup = Shell()
bottom, rim = cup.profile([(0, 99), (0.3, 100), (3, 103), (4, 103.5),
                           (6, 104), (16.7, 104), (17, 103.7), (17, 100),
                           (17.4, 99.8), (21.8, 99.8), (22, 99.6)])
cup.face(bottom, up=False)
inside, floor = cup.profile([(22, 83), (21.8, 82.8), (5.3, 82.8), (5, 82.5)])
cup.face(floor)
sockets = []
for at in sites:
    socket, end = cup.profile([(22, 3.5), (21.7, 3.2), (9, 3.2)], at, 24)
    sockets.append(socket)
    cup.face(end)
cup.face(rim, [inside, *sockets])
part("base", "#13363D", .48, .31, cup.mesh())

part("trim-band", "#F3B965", .84, .26,
     lathe([(17, 100.2), (17, 103.2), (17.5, 103.7), (21.5, 103.7),
            (22, 103.2), (22, 100.2)]))
part("diaphragm", "#324754", .24, .47,
     lathe([(5, 0), (5, 77), (5.2, 78), (8, 81), (10, 82), (18, 82),
            (18, 72), (18.5, 71), (21, 70), (22, 69), (22.2, 68),
            (21.8, 67), (20, 66), (18, 65), (17.4, 64), (17.4, 63),
            (18, 62), (19, 61), (19.2, 60), (18.5, 59), (17, 58),
            (16, 57), (13, 45), (10, 29), (10, 0)]))
part("dust-cap", "#EBA854", .72, .28,
     lathe([(10, 0), (10, 28), (10.4, 28), (11.2, 27.7), (14, 24),
            (17.2, 18), (19.1, 12), (20.1, 6), (20.4, 0)]))
part("suspension", "#13222A", .04, .57,
     lathe([(18, 72), (18, 82), (22, 82), (22, 78), (22.6, 77.5),
            (23, 77), (23.3, 76), (23, 75), (22, 74), (19, 72)]))

# Through-drilled retaining lid, with a raised outer lip and a recessed inner lip.
lid = Shell()
lo, hi = lid.profile([(22, 103), (22.6, 103.8), (23, 104), (27, 104),
                      (28.5, 103.5), (29.5, 102.5), (30, 101), (30, 99),
                      (29.7, 98.5), (28.3, 97.5), (28, 97)])
top, underside = lid.profile([(28, 84), (28.8, 83.4), (29, 82.8),
                              (29, 81.5), (28.5, 81), (24, 78.6),
                              (23.5, 78.5), (22, 78.5)])
holes = [lid.profile([(28, 4), (27.5, 3.5), (22, 3.5)], at, 24) for at in sites]
lid.face(hi, [top] + [a for a, b in holes])
lid.face(lo, [underside] + [b for a, b in holes], up=False)
part("lid", "#197477", .55, .27, lid.mesh())

for i, at in enumerate(sites, 1):
    screw = Shell()
    tip, head = screw.profile([(10, 2.4), (10.6, 3), (28, 3), (28, 5.3),
                               (28.4, 5.7), (31, 5.7), (32, 5.2), (32.4, 4.6)], at, 24)
    hexagon, seat = screw.profile([(32.4, 2.7), (32, 2.4), (29, 2.4)], at, 6)
    screw.face(tip, up=False)
    screw.face(head, [hexagon])
    screw.face(seat)
    part(f"screw-{i}", "#D3DFE0", .88, .23, screw.mesh())

scene = dict(version=1, name="Cove desktop speaker driver", parts=parts)
Path(__file__).with_name("scene.json").write_text(json.dumps(scene, separators=(",", ":")) + "\n")
