"""Stock, nominal drawings and the through-hole control for adjustable shelves."""

from dataclasses import dataclass
import math

from dado_cases import bookcase, box


@dataclass
class Drawing:
    scene: dict
    panels: list
    shelves: list
    levels: list  # Pin axis heights from the drawing, in mm.
    inside: float  # Half the distance between side panels.
    station: float  # Depth coordinate of both rows, mirrored around zero.
    sideways: bool = False

    def xyz(self, across, height, depth):
        return [depth, height, across] if self.sideways else [across, height, depth]

    def seats(self):
        count = 0
        for shelf, level in zip(self.shelves, self.levels, strict=True):
            for side, panel in zip((-1, 1), self.panels, strict=True):
                for row in (-self.station, self.station):
                    count += 1
                    yield panel, side, row, shelf, level, f"Peg {count}"

    def pick(self, move):
        pins = [seat[-1] for seat in self.seats()]
        names = [p["name"] for p in self.scene["parts"]]
        if move:
            names += pins
            part, targets = self.shelves[0], [self.shelves[0], *pins[:4]]
            point = self.xyz(0, self.levels[0] + 2.5, 0)
            text = ("Move this shelf up 32 mm with its four pins. Use the existing holes. "
                    "Keep everything else fixed.")
        else:
            part, targets = self.panels[0], self.panels + pins
            point = self.xyz(-self.inside, 60, 0)
            text = ("Fit all shelves on four 5 × 20 mm round pins each, 37 mm from the front "
                    "and back shelf edges. Drill both sides 10 mm deep with 0.1 mm radial "
                    "clearance. Give each shelf spare positions 32 mm above and below. "
                    "Keep at least 3 mm of wood behind each hole and leave the shelves and case fixed.")
        return dict(scene=self.scene["name"], part=part, targets=targets, instruction=text,
                    lockParts=[n for n in names if n not in targets],
                    pointM=[v / 1000 for v in point], pointSource="pickedSurface")


def cabinet():
    case = bookcase(False)
    for part in case.scene["parts"]:
        if part["name"] in case.inserts:
            part["shape"]["size"][0] = 1181.2  # Leave a 1 mm gap at either end.
    return Drawing(case.scene, case.targets, case.inserts, [218.5, 457.5], 591.6, 113)


def stand():
    # A shorter, single-tier display case turned across the other horizontal axis.
    sides = ["End A", "End B"]
    parts = [box("Base", "#155B61", 0, 8, 0, 200, 16, 320),
             box("Display ledge", "#EDB663", 0, 119.5, 0, 184, 15, 318)]
    for side, z in zip(sides, (-167, 167)):
        parts.append(box(side, "#367379", 0, 150, z, 200, 300, 14))
    scene = dict(version=1, name="Display stand", unit="mm", parts=parts)
    return Drawing(scene, sides, ["Display ledge"], [109.5], 160, 55, sideways=True)


def control(d):
    """Rebuild the side plates with through cuts, then place each round pin."""
    steps = []
    axis = d.xyz(1, 0, 0)
    for panel, sign in zip(d.panels, (-1, 1)):
        shape = next(p["shape"] for p in d.scene["parts"] if p["name"] == panel)
        height = shape["size"][1]
        thickness = shape["size"][axis.index(1)]
        holes = []
        for name, _, row, _, level, _ in d.seats():
            if name == panel:
                for dy in (-32, 0, 32):
                    center = [level + dy - height / 2, row]
                    holes.append(dict(type="circle", center_mm=center[::-1] if d.sideways else center,
                                      radius_mm=2.6))
        dims = [height, shape["size"][0 if d.sideways else 2]]
        args = dict(name=panel, plane="xy" if d.sideways else "yz",
                    origin_mm=d.xyz(sign * d.inside, height / 2, 0), distance_mm=sign * thickness,
                    profile=dict(type="rectangle", size_mm=dims[::-1] if d.sideways else dims),
                    holes=holes, tolerance_mm=0.01)
        steps.append(dict(op="extrude_profile", args=args, replace=True))
    for _, side, row, _, level, pin in d.seats():
        args = dict(name=pin, origin_mm=d.xyz(side * d.inside, level, row), axis=axis,
                    profile_mm=[[-10, 0], [-10, 2.5], [10, 2.5], [10, 0]], tolerance_mm=0.01)
        steps.append(dict(op="revolve_profile", args=args))
    return steps


def witnesses(d, move):
    """Analytic points in world millimetres, independent of the generated geometry."""
    walls = {panel: [] for panel in d.panels}
    floors = {panel: [] for panel in d.panels}
    for panel, side, row, shelf, level, pin in d.seats():
        face = side * d.inside
        installed = level + (32 if move and shelf == d.shelves[0] else 0)
        walls[pin] = []
        for dy in (-32, 0, 32):
            floors[panel].append(d.xyz(face + side * 10, level + dy, row))
        # Include the shelf underside directly above the projecting pin.
        walls.setdefault(shelf, []).append(d.xyz(face - side * 6, installed + 2.5, row))
        for j in range(20):
            angle = math.tau * (j + 0.37) / 20
            u, v = math.cos(angle), math.sin(angle)
            for dy in (-32, 0, 32):
                for t in (1, 5, 9):
                    walls[panel].append(d.xyz(face + side * t, level + dy + 2.6 * u, row + 2.6 * v))
            for t, r in ((-10, 1), (-8, 2.5), (0, 2.5), (8, 2.5), (10, 1)):
                walls[pin].append(d.xyz(face + t, installed + r * u, row + r * v))

    def checks(samples):
        return [dict(name=name, unit="mm", tolerance=0.05, points=points)
                for name, points in samples.items()]
    return checks(walls), checks(floors)
