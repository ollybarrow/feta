"""Fixed frames and independent witness points for a geared rocker in the XY plane."""

from copy import deepcopy
from dataclasses import dataclass
import math

import linkage_cases as linkage
from gear_cases import GEARS


TOOL = "scene_fit_geared_rocker"
PINS = ["Input pin", "Middle pin", "Output pin"]
PARTS = GEARS + linkage.LINKS[1:]


@dataclass
class Drawing:
    scene: dict
    middle: int
    span: tuple
    teeth: tuple

    def brief(self, swing, revise, control):
        a, b = self.teeth
        fixed = ["Base", *PINS]
        if revise:
            text = (f"Increase this rocker’s swing to {swing} degrees. Keep the drive ratio, "
                    "driver, base and pins fixed.")
            fixed.append("Driver")
            part, pick = "Rocker", [0.129, 0, 0.002]
            targets = linkage.LINKS if control else PARTS[1:]
        else:
            text = (f"Fit a geared rocker to this frame. Drive it from this pin with {a} teeth. "
                    f"Give it {swing} degrees of swing once every {b//a} input turns. Use 4 mm thick "
                    "gears and links, 0.2 mm radial clearance and 0.2 mm circular backlash. "
                    "Keep the base and all three pins fixed.")
            part, pick = PINS[0], [0, 0, 0.006]
            targets = GEARS + linkage.LINKS if control else PARTS
        return dict(scene=self.scene["name"], part=part, instruction=text, pointM=pick,
                    pointSource="pickedSurface", lockParts=fixed, targets=targets)

    def steps(self, dims, swing, revise, control):
        common = dict(boreClearanceMm=0.2, replace=revise)
        gears = dict(driverTeeth=self.teeth[0], drivenTeeth=self.teeth[1], backlashMm=0.2)
        linkage_args = dict(swingDeg=swing, rockerMm=dims["rockerMm"], couplerMm=dims["couplerMm"],
                            widthMm=10, thicknessMm=4, studRadiusMm=2, axialGapMm=0.5)
        if control:
            # Keep the two main operators in one guarded transaction.
            return [
                dict(op="scene_fit_gears", args=dict(parts=PINS[:2], names=GEARS, faceWidthMm=4,
                                                     **gears, **common)),
                dict(op="scene_fit_linkage", args=dict(parts=PINS[1:], names=linkage.LINKS,
                                                       **linkage_args, **common)),
            ]
        return [dict(op=TOOL, args=dict(parts=PINS, names=PARTS, **gears, **linkage_args, **common))]

    def control_motion(self, steps):
        # Even after synchronizing both operators' clips, the shared crank
        # pivot puts the crank and the driven wheel in the same slab.
        motion = deepcopy(steps[1]["linkage"]["motion"])
        crank, = [j for j in motion["joints"] if j["id"] == "crank"]
        crank["parts"].append("part:Follower")
        motion["joints"].append(dict(id="driver", kind="hinge", axis=[0, 0, 1], pivot=[0, 0, 0],
                                     parts=["part:Driver"], drive=dict(joint="crank",
                                                                      ratio=-self.teeth[1]/self.teeth[0])))
        return motion

    def drawings(self, dims):
        # Solve in a local frame around the middle pin, then move the
        # independent linkage drawing to the shaft on the geared frame.
        for time, points in linkage.drawings([(0, 0), self.span], dims):
            centers = [[x + self.middle, y] for x, y in points]
            checks = linkage.walls(centers)
            checks[0]["name"] = "Follower"
            checks[-2]["name"] = "Middle pin"
            checks.append(dict(name="Driver", points=[], unit="mm", tolerance=0.05))
            # The first wheel rotates in reverse. The second starts with
            # a valley on the centreline. Check every tip and root valley.
            module = 2 * self.middle / sum(self.teeth)
            for i, (wheel, count) in enumerate(zip([checks[-1], checks[0]], self.teeth, strict=True)):
                turn = time * math.pi * (1 if i else -self.teeth[1] / self.teeth[0])
                for j in range(2 * count):
                    angle = i * math.pi + j * math.pi / count + turn
                    radius = module * (count / 2 + (1 if j % 2 == i else -1.25))
                    wheel["points"].append([i*self.middle + radius*math.cos(angle),
                                            radius*math.sin(angle), 0])
            yield time, checks


def frame(pump):
    scene = linkage.seed(False)
    scene["name"] = "Inclined pump" if pump else "Flapping toy"
    first, middle, base = scene["parts"]
    distance, span, teeth = (36, (45.6, 60.8), (18, 54)) if pump else (45, (80, 0), (20, 40))
    middle["name"] = PINS[1]
    middle["shape"]["origin"][0] = distance
    output = dict(first, name=PINS[2], shape=dict(first["shape"], origin=[distance+span[0], span[1], -6]))
    scene["parts"].insert(2, output)
    base["shape"]["origin"] = [36, 26, -10] if pump else [56, 12, -10]
    base["shape"]["profile"]["size"] = [132, 136] if pump else [166, 116]
    return Drawing(scene, distance, span, teeth)
