"""Two crossing grids and their dimensioned drawings, independent of the fit report."""

from dataclasses import dataclass

import dado_cases
from dado_cases import box


def literal(panel, axis, thickness, station, span, face, far, floor, intervals, row, upright):
    # Keep the comparison compact at one micron resolution. Reserve two
    # microns of extra clearance for roundoff when converted to float32.
    def mm(value):
        x = round(value, 3)
        return int(x) if x == int(x) else x

    stop = floor + (-.002 if row else .002)
    edge = [(span[0], far), (span[0], face)]
    for a, b in intervals:
        edge.extend([(a-.002, face), (a-.002, stop), (b+.002, stop), (b+.002, face)])
    edge.extend([(span[1], face), (span[1], far)])
    origin = [0, 0, 0]
    origin[axis] = mm(station - thickness/2)
    points = [[mm(x), mm(y)] if upright or row else [mm(y), mm(x)] for x, y in edge]
    args = dict(name=panel, plane=("yz", "xz", "xy")[axis], origin_mm=origin,
                distance_mm=thickness, profile=dict(type="polygon", points_mm=points))
    return dict(op="extrude_profile", replace=True, args=args)


@dataclass
class Grid:
    scene: dict
    rows: list
    columns: list
    # Board name, centre station and thickness. Rows face +Z when upright, +Y when flat.
    upright: bool
    width: float
    height: tuple
    depths: tuple
    floors: tuple
    pick: list

    @property
    def panels(self):
        return [b[0] for b in self.rows + self.columns]

    @property
    def moving(self):
        return self.columns[1][0]

    def request(self, revise):
        if revise:
            targets = [self.moving, *(b[0] for b in self.rows)]
            text = ("Move this divider 32 mm to the right and recut its mating slots. "
                    "Keep the same fit. Leave everything else fixed.")
        else:
            targets = self.panels
            text = ("Cross-lap the shelves and dividers. Let the dividers slide in from the front."
                    if self.upright else
                    "Cross-lap the rails and dividers. Let the dividers drop in from above.")
            text += " Leave a 0.2 mm gap at each cheek and between floors, at least 8 mm of stock and keep the case fixed."
        locks = [p["name"] for p in self.scene["parts"] if p["name"] not in targets]
        return dict(scene=self.scene["name"], instruction=text, part=self.moving, targets=targets,
                    lockParts=locks, pointM=[p/1000 for p in self.pick], pointSource="pickedSurface")

    def drawings(self, revise, control):
        """Original plate edges and slot faces in world mm, with the revised divider station."""
        columns = [(n, x + (32 if revise and n == self.moving else 0), t) for n, x, t in self.columns]
        steps, checks = [], []
        for row, boards, mates in [(True, self.rows, columns), (False, columns, self.rows)]:
            span = (-self.width/2, self.width/2) if row else self.height
            face, far = self.depths[int(not row)]
            floor = self.floors[int(not row)]
            intervals = [(c-t/2-0.2, c+t/2+0.2) for _, c, t in mates]
            for name, station, thickness in boards:
                if control and (row or not revise or name == self.moving):
                    axis = (1 if self.upright else 2) if row else 0
                    steps.append(literal(name, axis, thickness, station, span, face, far, floor,
                                         intervals, row, self.upright))
                points = []
                for a, b in intervals:
                    for k in range(3):
                        across = station + (k-1)*thickness/3
                        for j in range(9):
                            t = (j+.5)/9
                            depth = floor + t*(face-floor)
                            for along, d in [(a, depth), (b, depth), (a+t*(b-a), floor)]:
                                x, h = (along, across) if row else (across, along)
                                points.append([x, h, d] if self.upright else [x, d, h])
                if row and revise:
                    # The obsolete slot must have disappeared from the entry edge.
                    x = self.columns[1][1]
                    points.append([x, station, face] if self.upright else [x, face, station])
                checks.append(dict(name=name, points=points, unit="mm", tolerance=.05))
        return steps, checks


def bookcase():
    scene = dado_cases.bookcase(False).scene
    scene["name"] = "Alder bookcase"
    rows = [("Lower shelf", 230, 18), ("Upper shelf", 469, 18)]
    columns = [("West", -310, 18), ("Middle", 0, 18), ("East", 310, 18)]
    for panel in scene["parts"]:
        if panel["name"] in ("Lower shelf", "Upper shelf"):
            panel["shape"]["size"][0] = 1183.2
            panel["color"] = "#EDB971"
    for name, x, t in columns:
        scene["parts"].append(box(name, "#D87747", x, 355.6, -3, t, 675.2, 282))
    return Grid(scene, rows, columns, True, 1183.2, (18, 693.2),
                ((150, -150), (-144, 138)), (-3.1, -2.9), [0, 355, 138])


def drawer():
    rows = [("Rear rail", -55, 12), ("Front rail", 50, 14)]
    columns = [("Left divider", -87, 10), ("Right divider", 54, 8)]
    parts = [box("Floor", "#335455", 0, -4, 0, 440, 8, 300)]
    for sign, side, end in [(-1, "Left", "Rear"), (1, "Right", "Front")]:
        parts.append(box(side, "#82705A", sign*214, 40, 0, 12, 80, 300))
        parts.append(box(end, "#927452", 0, 40, sign*144, 416, 80, 12))
    for name, z, t in rows:
        parts.append(box(name, "#EFC07F", 0, 36, z, 416, 72, t))
    for name, x, t in columns:
        parts.append(box(name, "#C96843", x, 32, 0, t, 64, 276))
    scene = dict(name="Tool drawer", version=1, unit="mm", parts=parts)
    return Grid(scene, rows, columns, False, 416, (-138, 138),
                ((72, 0), (0, 64)), (31.9, 32.1), [54, 64, 0])
