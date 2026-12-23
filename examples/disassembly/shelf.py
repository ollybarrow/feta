"""Make the Linde oak wall cabinet and two independent steel brackets.

Run python3 -B examples/disassembly/shelf.py NEW_DIRECTORY. Sizes below
are in mm. The case, slats and internal shelf move as a single payload.
"""

import argparse
import json
from math import cos, sin, tau
from pathlib import Path

from board import Body, rounded


def plank(body, x, z, width, depth, bottom, top, radius, bevel):
    """A routed board with a broad flat bearing surface, stacked along +Y."""
    rings = []
    for y, d in [(bottom, bevel), (bottom+bevel, 0), (top-bevel, 0), (top, bevel)]:
        outline = rounded(width/2-d, depth/2-d, radius-d)
        rings.append([(x+u, y, z-v) for u, v in outline])
    body.solid(rings)


def upright(body, x, y, width, height, back, front, radius):
    """Rounded vertical panels. Chamfer only the exposed face."""
    bevel = min(radius/2, 2)
    rings = []
    for z, d in [(back, 0), (front-bevel, 0), (front, bevel)]:
        outline = rounded(width/2-d, height/2-d, radius-d)
        rings.append([(x+u, y+v, z) for u, v in outline])
    body.solid(rings)


def cabinet():
    case = Body()
    for y in (0, 230):
        plank(case, 0, 159, 1250, 292, y, y+20, 23, 3)
    upright(case, 0, 125, 1176, 210, 17, 27, 4)
    for side in (-1, 1):
        upright(case, side*598, 125, 20, 210, 23, 296, 6)
        upright(case, side*221, 125, 20, 210, 27, 289, 6)
        # A recessed door panel and a row of individually profiled battens.
        for y in (60, 190):
            upright(case, side*580, y, 16, 24, 247, 269, 3)
        upright(case, side*409, 125, 354, 204, 269, 284, 5)
        for i in range(16):
            x = side*(244+22*i)
            upright(case, x, 125, 18, 200, 284, 299, 6)
    plank(case, 0, 152, 422, 244, 118, 132, 9, 2)
    part = case.part("cabinet", "#C98D54")
    part["material"] = dict(roughness=0.49)
    return part


def bolt(body, x, y):
    """Washer and hex head envelopes, integral to the bracket for the lift."""
    circle = [(cos(i*tau/24), sin(i*tau/24)) for i in range(24)]
    # Four segments per hex flat keep the flange and head in one shell.
    hexagon = []
    for a, b in zip(circle[::4], circle[4::4]+circle[:1]):
        hexagon.extend([(a[0]+t*(b[0]-a[0]), a[1]+t*(b[1]-a[1]))
                        for t in (0, .25, .5, .75)])
    profile = [(15, 10, circle), (17, 10, circle), (18, 9, circle),
               (18, 7, hexagon), (23, 7, hexagon), (24, 6, hexagon)]
    body.solid([[(x+r*u, y+r*v, z) for u, v in ring] for z, r, ring in profile])


def bracket(x, name):
    steel = Body()
    # Seating plate against the cabinet underside and a vertical wall strap.
    plank(steel, x, 127, 82, 254, -18, 0, 12, 2)
    upright(steel, x, -141, 74, 246, 0, 15, 12)
    # The brace meets the wall strap at Z=15 and plate at Y=-18.
    profile = [(-239, 15), (-208, 15), (-18, 202), (-18, 236)]
    steel.solid([[(x+u, y, z) for y, z in profile] for u in (-10, 10)])
    for u in (-23, 23):
        for y in (-43, -238):
            bolt(steel, x+u, y)
    part = steel.part(name, "#374657")
    part["material"] = dict(metallic=0.82, roughness=0.32)
    return part


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("output", type=Path)
    dest = parser.parse_args().output
    left, right = "left bracket", "right bracket"
    scene = dict(version=1, name="Linde wall cabinet",
                 parts=[bracket(-438, left), bracket(438, right), cabinet()])
    rules = dict(anchor=left, before=[["cabinet", right]], gapMm=120,
                 directions={"cabinet": ["+y"], right: ["+z"]},
                 mount=dict(part="cabinet", heightMm=1150, drop=True))
    dest.mkdir()
    (dest/"scene.json").write_text(json.dumps(scene, separators=(",", ":"))+"\n")
    (dest/"mount.json").write_text(json.dumps(rules, indent=2)+"\n")


if __name__ == "__main__":
    main()
