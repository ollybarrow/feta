"""Independent drawings and GLB checks for the flush fastener benchmark, in mm."""

from dataclasses import dataclass
import math

import display_case
import fastener_cases
from intake import bounds


@dataclass(frozen=True)
class Drawing:
    stock: fastener_cases.Drawing
    span: float
    head_depth: float
    nut_depth: float
    length: int
    original_length: int

    @property
    def targets(self):
        return [*self.stock.panels, *self.stock.hardware]

    def point(self, center, depth, radius=0, angle=0):
        # Local (u, v, t) from the outside front face. The bracket faces -Y.
        u = center[0] + radius * math.cos(angle)
        v = center[1] + radius * math.sin(angle)
        return [u, depth-6, v] if self.stock.vertical else [u, v, 27-depth]

    def pick(self, scene):
        locked = [p["name"] for p in scene["parts"] if p["name"] not in self.targets]
        point = self.point((0, 0) if self.stock.vertical else (0, 30), 0)
        brief = (f"Recess the heads in this panel and trap the hex nuts in the {self.stock.panels[1]}. "
                 "Keep the hardware at least 0.25 mm inside both faces, with 0.2 mm side clearance "
                 "and 1.2 mm of material under each seat. Use the shortest stocked M4 bolts with "
                 "at least 1 mm past the nuts. Leave everything else fixed.")
        return dict(scene=scene["name"], part=self.stock.panels[0], lockParts=locked,
                    instruction=brief, pointSource="pickedSurface", pointM=[v/1000 for v in point])

    def checks(self):
        # Use the same recessed drawing on the control and the proposed change.
        points = {name: [] for name in self.targets}
        front, back = self.stock.panels
        bore = 2.25 if self.stock.vertical else 2.2
        head, nut = self.head_depth, self.span-self.nut_depth
        for i, center in enumerate(self.stock.centers):
            bolt, hexagon = self.stock.hardware[2*i:2*i+2]
            for j in range(24):
                a = (j+.5)*math.tau/24
                for part, depths in (
                    (front, [(0, 4.8), (head/2, 3.7), (head, 3), ((head+6)/2, bore)]),
                    (back, [(self.span, 4.8), (nut, 3), ((self.span-7+nut)/2, bore)]),
                    (bolt, [(head-4, 3), (head-2, 3.5), (head, 3), (head+1, 2),
                            (head+self.length-1, 2), (head+self.length, 1)]),
                    (hexagon, [(nut, 3), (nut+1.6, 2.05), (nut+3.2, 3)]),
                ):
                    points[part].extend(self.point(center, t, r, a) for t, r in depths)
            # Probe each flat away from its midpoint to distinguish a hex trap from a circle.
            for j in range(6):
                for offset in (-.4, 0, .4):
                    a = (j+.5)*math.tau/6+offset
                    for part, t, flat in [(back, (nut+self.span)/2, 3.7), (hexagon, nut+1.6, 3.5)]:
                        points[part].append(self.point(center, t, flat/math.cos(offset), a))
        return [dict(name=k, points=v, tolerance=.05, unit="mm") for k, v in points.items()]

    def measure(self, call, model, names, control):
        box = bounds(call, model, names)
        lo, hi, axis, sign = ("min", "max", "y", 1) if self.stock.vertical else ("max", "min", "z", -1)

        def at(name, face):
            return box[name, face, axis] * sign * 1000

        front, back = self.stock.panels
        if self.stock.vertical and abs(box["End stop", "min", "x"] - box[back, "max", "x"]) > 5e-6:
            raise ValueError("End stop must touch the end of the rail")
        start, end = at(front, lo), at(back, hi)
        for delta, target in [(end-start, self.span), (at(front, hi)-start, 6), (end-at(back, lo), 7)]:
            if abs(delta-target) > .005:
                raise ValueError("Panel span or thickness changed")
        results = []
        length = self.original_length if control else self.length
        for bolt, nut in zip(self.stock.hardware[::2], self.stock.hardware[1::2], strict=True):
            top, tip = at(bolt, lo), at(bolt, hi)
            if abs(tip-top-4-length) > .005 or tip-at(nut, hi) < 1-.005:
                raise ValueError("Unexpected bolt length or projection past nut")
            results.append(dict(bolt=bolt, headMm=start-top, tipMm=tip-end,
                                nutMm=at(nut, hi)-end, beyondNutMm=tip-at(nut, hi)))
        return results


DISPLAY = Drawing(fastener_cases.CASE, 31, 4.6, 5.6, 25, 40)
BRACKET = Drawing(fastener_cases.BRACKET, 13, 4.25, 4.95, 8, 20)


def stock(call, d):
    if d.stock.vertical:
        scene = fastener_cases.bracket()
        scene["parts"][0]["shape"]["distance"] = -6
        scene["parts"].append(dict(name="End stop", shape=dict(
            type="box", size=[6, 7, 16], center=[47, 3.5, 0])))
        return scene
    plan = display_case.design()
    plan["steps"][0]["args"].update(origin_mm=[0, 0, -4], distance_mm=7)
    plan["steps"][2]["args"]["distance_mm"] = 6
    plan["checks"][0]["args"]["expectedSize"][-1] = d.span
    scene = call("model_recipe", plan)["scene"]
    scene["name"] = "Beacon"
    return scene
