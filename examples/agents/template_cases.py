"""Independent projected stencil drawings and nominal wall probes in millimetres."""

from dataclasses import dataclass
import math
import struct
import zlib

import display_case
import hatch_cases


def png(rows, width, height):
    def chunk(tag, data):
        return struct.pack(">I", len(data)) + tag + data + struct.pack(">I", zlib.crc32(tag+data))

    header = struct.pack(">IIBBBBB", width, height, 8, 0, 0, 0, 0)
    return (b"\x89PNG\r\n\x1a\n" + chunk(b"IHDR", header)
            + chunk(b"IDAT", zlib.compress(b"".join(rows))) + chunk(b"IEND", b""))


def stencil(size, window, bores, camera, invert):
    """Rasterise a planar object directly at pixel centres, without an image library."""
    width, height, cx, cy, s, p, q, m, n = camera
    fg, bg = (244, 30) if invert else (30, 244)
    rows = [bytearray([0]) + bytearray([bg])*width for _ in range(height)]

    def fill(row, left, right, ink):
        start, end = math.ceil(left-.5), math.ceil(right-.5)
        if start < 1 or end >= width:
            raise ValueError("Clipped drawing")
        row[start+1:end+1] = bytes([ink])*(end-start)

    def project(x, y):
        d = 1+m*x+n*y
        return cx+(s*x+p*y)/d, cy+(q*x-s*y)/d

    # Project four edges and fill each scanline between its two intersections.
    for (u, v, w, h), ink in [((0, 0, *size), fg), (window, bg)]:
        corners = [project(u+i*w/2, v+j*h/2) for i, j in [(-1, -1), (1, -1), (1, 1), (-1, 1)]]
        if min(y for _, y in corners) < 1 or max(y for _, y in corners) > height-1:
            raise ValueError("Clipped drawing")
        for i, row in enumerate(rows):
            y = i+.5
            ends = [x0+(x1-x0)*(y-y0)/(y1-y0) for (x0, y0), (x1, y1)
                    in zip(corners, corners[1:]+corners[:1]) if (y0 > y) != (y1 > y)]
            if ends:
                fill(row, min(ends), max(ends), ink)

    # At screen ordinate y, the inverse map is (a*x+b, c*x+d)/(e*x+f)
    # for x relative to cx. The two roots below bound the projected bore.
    det = s*s+p*q
    a, c = s/det, q/det
    e = -m*a-n*c
    for i, row in enumerate(rows):
        y = i+.5-cy
        b, d = p*y/det, -s*y/det
        f = 1-m*b-n*d
        for u, v, r in bores:
            dx, dy, x0, y0 = a-u*e, c-v*e, b-u*f, d-v*f
            aa = dx*dx+dy*dy-r*r*e*e
            ab = dx*x0+dy*y0-r*r*e*f
            bb = x0*x0+y0*y0-r*r*f*f
            disc = ab*ab-aa*bb
            if disc > 0:
                half = math.sqrt(disc)/aa
                mid = cx-ab/aa
                fill(row, mid-half, mid+half, bg)
    return png(rows, width, height)


@dataclass
class Drawing:
    name: str
    size: tuple
    window: tuple
    bores: list
    camera: tuple

    @property
    def side(self):
        return self.name == "Side"

    def image(self):
        return stencil(self.size, self.window, self.bores, self.camera, self.side)

    def target(self):
        return [self.window] + [(x, y, 2*r, 2*r) for x, y, r in self.bores]

    def checks(self):
        # Include the corners of the aperture and points near both panel faces.
        x, y, w, h = self.window
        wall = []
        for i in range(33):
            f, g = i/32-.5, (i+1)/34-.5
            for sign in (-1, 1):
                wall.extend([(x+sign*w/2, y+f*h), (x+g*w, y+sign*h/2)])
        for u, v, r in self.bores:
            for i in range(48):
                theta = math.tau*(i+.5)/48
                wall.append((u+r*math.cos(theta), v+r*math.sin(theta)))
        points = [[z, a, b] if self.side else [a, b, z] for a, b in wall
                  for z in ((.35, 2.65) if self.side else (21.35, 23.15))]
        return [dict(name=self.name, unit="mm", tolerance=.15, points=points)]


def drawing(case):
    if case == "sensor":
        bores = [(u, v, 1.9) for u in (-46, 46) for v in (-31, 31)] + [(33, -8, 3.2)]
        return Drawing("Side", (104, 78), (-2, 1.25, 42, 26), sorted(bores),
                       (1600, 1160, 800, 580, 11, .6, -.8, .001, -.0016))
    holes = sorted((x, y, 2.2) for x, y in display_case.POSTS.values())
    if case == "revised":
        return Drawing("Bezel", (160, 82), (-1, .5, 128, 38), holes,
                       (1660, 990, 760, 480, 8.2, -.5, -.95, -.0013, .001))
    return Drawing("Bezel", (160, 82), (1, -1, 132, 42), holes,
                   (1710, 1020, 900, 535, 8, .7, .65, .0017, .001))


def seed(call, side):
    if side:
        scene = hatch_cases.sensor().scene
        stock = scene["parts"][0]["shape"]
        stock.update(origin=[0, .012, -.008], holes=[])
        stock["profile"]["center"] = [-.012, .008]
        return scene
    plan = display_case.design()
    plan["steps"][2]["args"]["holes"].pop()  # Mount holes already approved.
    scene = call("model_recipe", plan)["scene"]
    scene["name"] = "Beacon"
    return scene


def control(call, panel, drawing, encoded, rev):
    """Give the existing orthographic tracer both known dimensions and preserve approved bores."""
    width, height = drawing.size
    trace = call("reverse_image", dict(imageBase64=encoded, widthMm=width,
                 thicknessMm=panel["shape"]["distance"]*1000, ifRevision=rev))
    cuts = trace["design"]["features"][0]["holes"]
    if len(cuts) != len(drawing.target()):
        raise ValueError("Control missed a contour")
    stock = panel["shape"]
    offset = stock["profile"].get("center", (0, 0))
    stock["holes"] = [h for h in stock.get("holes", []) if h["type"] == "circle"]
    features = []
    for i, cut in enumerate(cuts):
        # reverse_image's first cutout is the largest by pixel area (the window).
        points = [[v["$mul"][0]*size for size, v in zip((width, height), xy)]
                  for xy in cut["points_mm"]]
        x, y = zip(*points)
        features.append([(min(x)+max(x))/2, (min(y)+max(y))/2, max(x)-min(x), max(y)-min(y)])
        if drawing.side or i == 0:
            local = [[c+v/1000 for c, v in zip(offset, xy)] for xy in points]
            stock["holes"].append(dict(type="polygon", points=local))
    return dict(steps=[dict(op="put", args=dict(part=panel))]), trace, features


def errors(drawing, observed):
    # Ground truth is used only after inference. Pair by nearest centre
    # and require a distinct match for each physical opening.
    wanted = drawing.target()
    if len(wanted) != len(observed):
        raise ValueError("Unexpected number of openings")
    matches = [min(observed, key=lambda m: math.dist(m[:2], t[:2])) for t in wanted]
    if len(set(map(tuple, matches))) != len(wanted):
        raise ValueError("Expected distinct matching openings")
    return dict(targetMm=wanted, measuredMm=matches,
                peakCentreMm=max(math.dist(t[:2], m[:2]) for t, m in zip(wanted, matches)),
                peakSizeMm=max(abs(t[i]-m[i]) for t, m in zip(wanted, matches) for i in (2, 3)))
