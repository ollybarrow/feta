"""Reference drawings and independent 3MF checks for splitting a long panel."""

from dataclasses import dataclass
import math

import display_case
import hatch_cases
from plate_checks import meshes


@dataclass
class Panel:
    scene: dict
    name: str
    length: int
    width: int
    offset: int
    holes: list

    @property
    def side(self):
        return self.name == "Side"

    def brief(self):
        locked = [p["name"] for p in self.scene["parts"] if p["name"] != self.name]
        return dict(scene=self.scene["name"], part=self.name, lockParts=locked,
                    pointSource="pickedSurface", pointM=[.003 if self.side else 0, 0, 0],
                    instruction="Split this panel to print flat at full size on a 180 × 130 × 60 mm "
                    "printer with 5 mm margins. Use dovetails with at least 0.25 mm clearance. "
                    "Keep every hole and leave everything else fixed.")

    def point(self, x, y):
        return [1.5, x, y] if self.side else [x, y, 1.5]

    def checks(self, names, cuts, key):
        groups = {name: [] for name in names}
        lo = self.offset-self.length/2
        groups[names[0]].append(self.point(lo, 0))
        groups[names[-1]].append(self.point(lo+self.length, 0))
        for x, y, radius in self.holes:
            member = names[sum(c < x for c in cuts)]
            for i in range(48):
                angle = math.tau * (i+.5) / 48
                groups[member].append(self.point(x+radius*math.cos(angle), y+radius*math.sin(angle)))
        for i, x in enumerate(cuts):
            for name, allowance in [(names[i], 0), (names[i+1], .265)]:
                groups[name].extend(self.point(u, v) for u, v in seam(x, self.width, allowance, key))
        return [dict(name=n, points=pts, unit="mm", tolerance=.025) for n, pts in groups.items()]


def display(call, moved):
    recipe = display_case.design()
    recipe["overrides"] = dict(width=440)
    offset = 92 if moved else 73
    ports = [(x, 0, 5) for x in (-offset, offset)]
    recipe["steps"][0]["args"]["holes"].extend(
        dict(type="circle", radius_mm=r, center_mm=[x, y]) for x, y, r in ports)
    mounts = [(x, y, 2.2) for x, y in display_case.POSTS.values()]
    return Panel(call("model_recipe", recipe)["scene"], "Back", 440, 82, 0, mounts+ports)


def sensor():
    scene = hatch_cases.sensor().scene
    side, sleeve, base = [p["shape"] for p in scene["parts"][:3]]
    for piece in (side, sleeve, base):
        piece["profile"]["size"][0] = .300
        piece["origin"][1] = .025
    sleeve["holes"][0]["size"][0] = .290
    holes = [(x, y, 1.9) for x in (-119, 169) for y in (-31, 31)] + [(27, 0, 6)]
    side["holes"] = [dict(type="circle", center=[(x-25)/1000, y/1000], radius=r/1000)
                     for x, y, r in holes]
    return Panel(scene, "Side", 300, 78, 25, holes)


def seam(x, width, allowance, key):
    # Two 8 mm tails, 10.4 mm at the root and 16 mm across the tip.
    # Solve the offset flank at each sample using its unit normal.
    start = x + allowance
    for y in (-key, key):
        for i in range(17):
            u = start + i/2
            half = 5.2 + .35*(u-x) + allowance*math.hypot(1, .35)
            for sign in (-1, 1):
                yield u, y+sign*half
        for i in range(-7, 8):
            yield start+8, y+i
    for y in (-width*.44, 0, width*.44):
        yield start, y


def restore(points, source, spec, side):
    up, turn = spec["up"], spec["turn_deg"]
    if up not in (("+x", "-x") if side else ("+z", "-z")) or turn not in (0, 90):
        raise ValueError("Sections must lie flat")

    def rotate(x, y, z):
        if turn:
            x, y = y, -x
        if side:
            return (z, -x, -y) if up == "+x" else (-z, x, -y)
        return (x, y, z) if up == "+z" else (x, -y, -z)

    # Source 3MF stores a Z-up assembly. Recover translation without trusting the manifest.
    expected = [(x, z, -y) for x, y, z in source]
    actual = [rotate(*q) for q in points]
    shift = [min(a)-min(b) for a, b in zip(zip(*expected), zip(*actual), strict=True)]
    world = [(x+shift[0], y+shift[1], z+shift[2]) for x, y, z in actual]
    err = max(math.dist(a, b) for a, b in zip(world, expected, strict=True))
    if err > .0001:
        raise ValueError("A placed vertex moved relative to its neighbours")
    return [(y, z) if side else (x, y) for x, y, z in world], err


def edges(points, faces):
    for face in faces:
        segment = {points[i] for i in face}
        if len(segment) == 2:
            yield tuple(segment)


def distance(p, a, b):
    x, y = p[0]-a[0], p[1]-a[1]
    u, v = b[0]-a[0], b[1]-a[1]
    t = min(1, max(0, (x*u+y*v)/(u*u+v*v)))
    return math.hypot(x-u*t, y-v*t)


def minimum_web(panel, cuts, key):
    # Check Euclidean distances from the bore centres to all segments of
    # both mating edges, including the re-entrant corners of each socket.
    closest = math.inf
    for x in cuts:
        for g in (0, .265):
            base, tip = x+g, x+g+8
            neck = 5.2 + g*(math.hypot(1, .35)+.35)
            wide = neck + 2.8
            points = [(base, -panel.width/2)]
            for y in (-key, key):
                points.extend([(base, y-neck), (tip, y-wide), (tip, y+wide), (base, y+neck)])
            points.append((base, panel.width/2))
            for a, b in zip(points, points[1:]):
                for u, v, r in panel.holes:
                    closest = min(closest, distance((u, v), a, b)-r)
    return closest


def verify_plates(plates, args, reference, side):
    source = meshes(reference)
    walls, errors = {}, []
    for report, data in plates:
        occupied = []
        objects = meshes(data, plate=True)
        for spec in report["placements"]:
            name, = spec["parts"]
            if name in walls or name not in args["parts"]:
                raise ValueError("Duplicate or unrelated section")
            points, faces = objects.pop(name)
            original, triangles = source[name]
            lo, hi = tuple(map(min, zip(*points))), tuple(map(max, zip(*points)))
            width, depth, height = args["bedMm"]
            if (triangles != faces or abs(lo[2]) > .0001 or hi[2] > height
                    or min(lo[0], lo[1], width-hi[0], depth-hi[1]) < args["marginMm"]-.0001):
                raise ValueError("Invalid 3MF fit or topology")
            for low, high in occupied:
                if max(max(low[i]-hi[i], lo[i]-high[i]) for i in (0, 1)) < args["gapMm"]-.0001:
                    raise ValueError("Printed sections too close")
            occupied.append((lo, hi))
            flat, error = restore(points, original, spec, side)
            walls[name] = list(edges(flat, faces))
            errors.append(error)
        if objects or not occupied:
            raise ValueError("Unexpected plate contents")
    names = args["parts"]
    if set(walls) != set(names):
        raise ValueError("Incomplete section set")
    # For disjoint straight walls the shortest segment has an endpoint on a vertex.
    gaps = []
    for left, right in zip(names, names[1:]):
        gaps.append(min(distance(p, *edge) for a, b in [(left, right), (right, left)]
                        for segment in walls[a] for p in segment for edge in walls[b]))
    if min(gaps) < .25 or max(gaps) > .30:
        raise ValueError("Unexpected clearance on restored 3MF sections")
    return dict(plates=len(plates), printedParts=len(names), gap3mfMm=gaps,
                maxVertexErrorMm=max(errors))
