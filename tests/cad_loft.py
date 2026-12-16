"""Optional Open CASCADE tests for swept and lofted solids in millimetres."""

import math
from pathlib import Path
import runpy
import unittest

CAD = runpy.run_path(str(Path(__file__).resolve().parents[1] / "src/cad/build.py"))


def build(*features):
    _, report = CAD["build_features"]({"features": features, "outputs": [features[-1]["id"]]})
    return report["parts"][0]


def ring(name, station, radius, bore):
    return dict(op="sketch", id=name, origin_mm=[0, 0, station],
                profile=dict(type="circle", radius_mm=radius),
                holes=[dict(type="circle", radius_mm=bore)])


class LoftTests(unittest.TestCase):
    def test_multiple_bends_preserve_the_open_bore(self):
        for radius in [0, 8]:
            with self.subTest(bend_radius=radius):
                pipe = dict(id="pipe", op="sweep", sketch="ring", bend_radius_mm=radius,
                            path_mm=[[0, 0, 5], [0, 0, 25], [30, 0, 25], [30, 20, 25]])
                mm = build(ring("ring", 5, 2, 1), pipe)
                length = 70 - 4 * radius + math.pi * radius
                self.assertEqual(mm["solids"], 1)
                self.assertAlmostEqual(mm["volume_mm3"], 3 * math.pi * length, places=4)
                self.assertAlmostEqual(mm["bounds_mm"][1][2], 27, places=5)

    def test_two_tangent_arcs_with_no_straight_section_between_them(self):
        path = [[0, 0, 0], [0, 0, 15], [16, 0, 15], [16, 0, 0]]
        pipe = dict(id="pipe", op="sweep", sketch="ring", bend_radius_mm=8, path_mm=path)
        mm = build(ring("ring", 0, 2, 1), pipe)
        self.assertAlmostEqual(mm["volume_mm3"], 3 * math.pi * (14 + 8 * math.pi), places=5)

    def test_smooth_and_ruled_lofts_in_reverse_station_order(self):
        sections = [ring("a", 10, 4, 2), ring("b", 0, 6, 2), ring("c", -10, 4, 2)]
        loft = dict(id="body", op="loft", sketches=["a", "b", "c"])
        ruled = build(*sections, dict(loft, ruled=True))
        smooth = build(*sections, loft)
        # The ruled outer surface comprises two conical frusta. The smooth
        # radius varies as 6 - 2t² from t = -1 to t = 1. Both have a 2 mm bore.
        self.assertAlmostEqual(ruled["volume_mm3"], 20 * math.pi * (76/3 - 4), places=5)
        self.assertAlmostEqual(smooth["volume_mm3"], 20 * math.pi * (36 - 8 + 4/5 - 4), places=4)

    def test_invalid_sweeps_identify_the_feature(self):
        profile = ring("ring", 0, 2, 1)
        for path, radius in [
                ([[0, 0, 0], [0, 0, 15], [20, 0, 15]], 16),
                ([[0, 0, 1], [0, 0, 20]], 0),
                ([[0, 0, 0], [1, 0, 20]], 0),
                ([[0, 0, 0], [0, 0, 20], [0, 0, 10]], 4),
                ([[0, 0, 0], [0, 0, 20], [30, 0, 20], [30, 0, 1], [0, 0, 1]], 0)]:
            with self.subTest(path=path), self.assertRaisesRegex(ValueError, "feature 'pipe'"):
                build(profile, dict(id="pipe", op="sweep", sketch="ring", path_mm=path,
                                    bend_radius_mm=radius))

    def test_invalid_loft_sections_identify_the_feature(self):
        a, b, c = ring("a", 0, 4, 2), ring("b", 10, 6, 2), ring("c", 20, 4, 2)
        for section in [dict(c, plane="xz"), dict(c, holes=[]),
                        dict(c, origin_mm=[0, 0, 10]), dict(c, origin_mm=[0, 0, 5])]:
            with self.subTest(section=section), self.assertRaisesRegex(ValueError, "feature 'body'"):
                build(a, b, section, dict(id="body", op="loft", sketches=["a", "b", "c"]))

    def test_crossed_bores_cannot_pass_as_independent_holes(self):
        a, b = ring("a", 0, 10, 2), ring("b", 15, 10, 2)
        a["holes"] = [dict(type="circle", radius_mm=2, center_mm=[x, 0]) for x in [-3, 3]]
        b["holes"] = a["holes"][::-1]
        with self.assertRaisesRegex(ValueError, "feature 'body'"):
            build(a, b, dict(id="body", op="loft", sketches=["a", "b"]))


if __name__ == "__main__":
    unittest.main()
