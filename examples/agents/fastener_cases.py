"""Fixed drawings, independent surface witnesses and the client-side bolt layout."""

from dataclasses import dataclass
import math

from display_case import POSTS


@dataclass(frozen=True)
class Drawing:
    panels: tuple
    centers: tuple
    grip: float
    length: int
    vertical: bool = False

    @property
    def axis(self):
        return [0, 1, 0] if self.vertical else [0, 0, -1]

    @property
    def hardware(self):
        return [f"M4 {n + 1} {part}" for n in range(len(self.centers)) for part in ("Bolt", "Nut")]

    def point(self, center, depth=0, r=0, angle=0):
        u = center[0] + r * math.cos(angle)
        v = center[1] + r * math.sin(angle)
        return [u, -5 + depth, v] if self.vertical else [u, v, self.grip - depth]

    def pick(self, scene, fixed, refit=False):
        text = (f"Bolt this to the {self.panels[1]} through all matching holes. Use the shortest "
                "M4 stock with at least 2 mm past each nut and 0.15 mm radial panel clearance. "
                "Keep all existing parts fixed.")
        if refit:
            text = ("Make this bezel 3 mm thicker and refit the bolts to the same requirements. "
                    "Keep the nuts and everything else fixed.")
        point = self.point((0, 0) if self.vertical else (0, 30))
        return dict(scene=scene, part=self.panels[0], instruction=text, lockParts=fixed,
                    pointSource="pickedSurface", pointM=[x / 1000 for x in point])


CASE = Drawing(("Bezel", "Back"), tuple(POSTS.values()), 23.5, 30)
REVISED = Drawing(CASE.panels, CASE.centers, 26.5, 35)
BRACKET = Drawing(("Clamp", "Rail"), ((-22, 4), (22, -4)), 12, 20, True)


def bracket():
    parts = []
    for i, name in enumerate(BRACKET.panels):
        # Opposite extrusions, different local sketch origins and reversed hole order.
        x, z = (4, 1) if i else (0, 0)
        holes = [dict(type="circle", center=[u - x, v - z], radius=2.25)
                 for u, v in BRACKET.centers]
        shape = dict(type="profile_extrusion", plane="xz", origin=[x, 0, z],
                     distance=7 if i else -5, tolerance=0.01,
                     profile=dict(type="rectangle", size=[80, 34], radius=4),
                     holes=holes[::-1] if i else holes)
        parts.append(dict(name=name, shape=shape))
    return dict(version=1, unit="mm", name="Rail bracket", parts=parts)


def control(d):
    # On the baseline, the agent supplies every seat, orientation and stock length.
    vertices = [[7 / math.sqrt(3) * f(math.tau * j / 6) for f in (math.cos, math.sin)]
                for j in range(6)]
    profile = [[-4, 0], [-4, 3.5], [0, 3.5], [0, 2], [d.length, 2], [d.length, 0]]
    steps = []
    for n, uv in enumerate(d.centers):
        bolt, nut = d.hardware[n * 2:n * 2 + 2]
        steps.append(dict(op="revolve_profile", args=dict(
            name=bolt, origin_mm=d.point(uv), axis=d.axis, profile_mm=profile)))
        steps.append(dict(op="extrude_profile", args=dict(
            name=nut, plane="xz" if d.vertical else "xy",
            origin_mm=d.point(uv, d.grip if d.vertical else d.grip + 3.2), distance_mm=3.2,
            profile=dict(type="polygon", points_mm=vertices),
            holes=[dict(type="circle", radius_mm=2.05)])))
    return steps


def drawing(d):
    # Stations come from the fixture drawing, independent of the fit report.
    points = {part: [] for part in (*d.panels, *d.hardware)}
    for n, uv in enumerate(d.centers):
        bolt, nut = d.hardware[n * 2:n * 2 + 2]
        for j in range(24):
            a = math.tau * (j + 0.37) / 24
            for t, r in [(-4, 3), (-2, 3.5), (0, 3), (1, 2), (d.grip / 2, 2),
                         (d.grip + 2, 2), (d.length - 0.5, 2), (d.length, 1)]:
                points[bolt].append(d.point(uv, t, r, a))
            for t, r in [(0, 3), (1.6, 2.05), (3.2, 3)]:
                points[nut].append(d.point(uv, d.grip + t, r, a))
            for panel, t, offset in [(d.panels[0], 0, 1), (d.panels[1], d.grip, -1)]:
                points[panel].extend([d.point(uv, t, 3, a),
                                      d.point(uv, t + offset, 2.25 if d.vertical else 2.2, a)])
        for j in range(6):
            points[nut].append(d.point(uv, d.grip + 1.6, 3.5, math.tau * (j + 0.5) / 6))
    return [dict(name=name, unit="mm", tolerance=0.05, points=pts) for name, pts in points.items()]
