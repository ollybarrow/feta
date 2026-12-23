"""Build the Ridge wall rack and snowboard fixture, in millimetres.

Run python3 -B examples/disassembly/board.py NEW_DIRECTORY. The mounts form
one fixed part. Bindings travel with the board in a straight vertical lift.
"""
import argparse
import json
from math import cos, pi, radians, sin
from pathlib import Path


def rounded(w, h, radius):
    """Counterclockwise rounded rectangle given its half dimensions."""
    for i, (x, y) in enumerate([(1, 1), (-1, 1), (-1, -1), (1, -1)]):
        for j in range(5):
            angle = (4*i + j) * pi / 8
            yield (x*(w-radius) + radius*cos(angle), y*(h-radius) + radius*sin(angle))


class Body:
    def __init__(self):
        self.points, self.faces = [], []

    def vertex(self, point):
        self.points.append([round(v / 1000, 8) for v in point])
        return len(self.points)-1

    def solid(self, sections):
        """Join corresponding vertices and cap the two convex end sections."""
        rings = [[self.vertex(p) for p in row] for row in sections]
        for a, b in zip(rings, rings[1:]):
            for i in range(len(a)):
                self.faces.extend([a[i-1], a[i], b[i], a[i-1], b[i], b[i-1]])
        for cap, points in [(rings[0][::-1], sections[0]), (rings[-1], sections[-1])]:
            center = self.vertex(sum(axis)/len(cap) for axis in zip(*points))
            for i in range(len(cap)):
                self.faces.extend([center, cap[i-1], cap[i]])

    def part(self, name, color):
        shape = dict(type="mesh", positions=self.points, indices=self.faces)
        return dict(name=name, color=color, shape=shape)


def binding(board, side):
    """Angled footbed, ankle support, independent raised toe and instep straps."""
    a = radians(-12*side)

    def local(x, y, z):
        return (side*290 + x*cos(a)-y*sin(a), y*cos(a)+x*sin(a), z)

    def pad(x, y, profiles):
        board.solid([[local(x+u, y+v, z) for u, v in rounded(w, h, r)]
                     for z, w, h, r in profiles])

    pad(0, 0, [(0, 77, 126, 24), (10, 78, 127, 25), (14, 76, 125, 23)])
    pad(0, 6, [(14, 57, 95, 22), (20, 55, 93, 20)])
    for x in (-67, 67):
        pad(x, 0, [(14, 8, 86, 7), (44, 7, 83, 6)])

    # The heel cup sweeps out beyond the deck's edge.
    board.solid([[local(u, y+v, z) for u, v in rounded(width, depth, 6)]
                 for z, y, width, depth in [(14, -107, 54, 13), (67, -115, 61, 12),
                                            (134, -122, 64, 10), (176, -133, 58, 9),
                                            (190, -137, 47, 7)]])
    for y, w, rise in [(60, 14, .8), (-47, 21, 1.28)]:
        rings = []
        for i in range(25):
            t = pi*i/24
            rings.append([local((67+u)*cos(t), y+v, 44+rise*(67+u)*sin(t))
                          for u, v in rounded(5, w, 3)])
        board.solid(rings)


def snowboard():
    board = Body()
    # The sidecut flattens at each 150 mm bearing land. Both tips curl up.
    profile = [(0, 126), (80, 126.5), (160, 128), (240, 131), (320, 135),
               (390, 140), (540, 140), (610, 146), (656, 148)]
    for i in range(1, 16):
        t = i*pi/32
        profile.append((656+124*sin(t), 18+130*cos(t)))
    profile.append((780, 18))
    stations = [(-x, w) for x, w in profile[:0:-1]] + profile
    rings = []
    for x, width in stations:
        lift = 46*(max(0, abs(x)-615)/165)**2
        rings.append([(x, y, z+lift-6) for y, z in rounded(width, 6, 1.8)])
    board.solid(rings)
    # Three bevelled, raised tread bars provide grip between the bindings.
    for y, half in [(-35, 68), (0, 49), (35, 30)]:
        board.solid([[(u, y+v, z) for u, v in rounded(half-inset, 13-inset, 5)]
                     for z, inset in [(0, 0), (3, 0), (7, 4)]])
    for side in (-1, 1):
        binding(board, side)
    return board.part("board", "#11777E")


def brackets():
    rack = Body()
    for x in (-465, 465):
        # Mounting plate and a tapered shelf under the deck. The retaining
        # lip stays 6 mm in front of the deck throughout its vertical travel.
        rack.solid([[(x+u, -125+v, z) for u, v in rounded(w, h, 15)]
                    for z, w, h in [(-74, 51, 99), (-61, 51, 99), (-58, 48, 96)]])
        # A raised back stop supports the flat underside of the board at Z=-12.
        rack.solid([[(x+u, -78+v, z) for u, v in rounded(w, h, 12)]
                    for z, w, h in [(-58, 36, 39), (-19, 32, 34), (-12, 27, 29)]])
        rack.solid([[(x+u, y, -58+d-v) for u, v in rounded(w, d, 6)]
                    for y, w, d in [(-196, 37, 9), (-162, 55, 43), (-140, 55, 43)]])
        rack.solid([[(x+u, y, 14-v) for u, v in rounded(w, d, 4)]
                    for y, w, d in [(-140, 46, 8), (-111, 32, 8), (-108, 29, 5)]])
    return rack.part("wall brackets", "#394358")


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("output", type=Path)
    dest = parser.parse_args().output
    scene = dict(version=1, name="Ridge snowboard rack", parts=[brackets(), snowboard()])
    rules = dict(anchor="wall brackets", directions={"board": ["+y"]}, gapMm=160)
    dest.mkdir()
    (dest / "scene.json").write_text(json.dumps(scene, separators=(",", ":"))+"\n")
    (dest / "rules.json").write_text(json.dumps(rules, indent=2)+"\n")
    rules["mount"] = dict(part="board", heightMm=1400, ridge=True, drop=True)
    (dest / "mount.json").write_text(json.dumps(rules, indent=2)+"\n")


if __name__ == "__main__":
    main()
