"""Optional Open CASCADE checks for the millimetre feature history."""

import json
import math
from pathlib import Path
import runpy
import subprocess
import sys
import tempfile
import unittest

from OCP.IFSelect import IFSelect_RetDone
from OCP.IGESControl import IGESControl_Reader
from OCP.STEPControl import STEPControl_Reader
from OCP.TopAbs import TopAbs_FACE

BUILDER = Path(__file__).resolve().parents[1] / "src/cad/build.py"
CAD = runpy.run_path(str(BUILDER))
PLATE = dict(id="plate", op="box", size_mm=[20, 20, 10], center_mm=[0, 0, 5])
BOSS = dict(id="boss", op="cylinder", origin_mm=[0, 0, 0], axis="z", radius_mm=2, height_mm=12)


def build(features, *outputs):
    return CAD["build_features"](dict(features=features, outputs=outputs))


class FeatureTests(unittest.TestCase):
    def test_boolean_branches_preserve_both_inputs(self):
        features = [PLATE, BOSS] + [dict(id=k, op=k, target="plate", tool="boss")
                                    for k in ("subtract", "union", "intersect")]
        parts, report = build(features, "union", "plate", "boss")
        self.assertEqual(list(parts), ["union", "plate", "boss"])
        totals = [4000, 48 * math.pi, 4000 - 40 * math.pi, 4000 + 8 * math.pi, 40 * math.pi]
        for row, total in zip(report["features"], totals, strict=True):
            self.assertEqual(row["solids"], 1)
            self.assertAlmostEqual(row["volume_mm3"], total)
        plate = CAD["measurements"](parts["plate"])
        self.assertAlmostEqual(plate["area_mm2"], 1600)
        self.assertEqual(plate["bounds_mm"], [[-10, -10, 0], [10, 10, 10]])
        self.assertEqual(plate["faces"], 6)
        self.assertEqual(report["parts"][1], {"name": "plate", **plate})

    def test_blind_and_through_holes_follow_each_axis(self):
        for i, axis in enumerate("xyz"):
            with self.subTest(axis=axis):
                center = [0, 0, 5]
                center[i] = 1e6
                through = dict(id="thru", op="hole", target="plate", axis=axis,
                               center_mm=center, diameter_mm=4)
                start = [0, 0, 5]
                start[i] = [-10, -10, 0][i]
                blind = dict(through, id="blind", center_mm=start, depth_mm=2)
                _, report = build([PLATE, through, blind], "thru", "blind")
                depth = PLATE["size_mm"][i]
                self.assertAlmostEqual(report["parts"][0]["volume_mm3"], 4000 - depth * 4 * math.pi)
                self.assertAlmostEqual(report["parts"][1]["volume_mm3"], 4000 - 8 * math.pi)
                self.assertEqual(through["center_mm"][i], 1e6)

    def test_edge_operations_and_shell(self):
        features = [
            PLATE,
            dict(id="rounded", op="fillet", target="plate", radius_mm=2, axis="z"),
            dict(id="bevel", op="chamfer", target="plate", distance_mm=2, axis="z"),
            dict(id="shell", op="hollow", target="plate", thickness_mm=1, opening="+z"),
        ]
        _, report = build(features, "rounded", "bevel", "shell")
        rounded, bevel, shell = report["parts"]
        self.assertAlmostEqual(rounded["volume_mm3"], 4000 - (4 - math.pi) * 40)
        self.assertAlmostEqual(bevel["volume_mm3"], 4000 - 80)
        self.assertAlmostEqual(shell["volume_mm3"], 4000 - 18 * 18 * 9)

    def test_linear_pattern_fuses_overlaps_and_preserves_seed(self):
        row = dict(id="row", op="linear_pattern", target="plate", count=4, step_mm=[-10, 0, 0])
        array = dict(row, id="array", count=3, step_mm=[-24, 4, 2])
        disabled = dict(row, id="disabled", suppressed=True)
        parts, report = build([PLATE, row, array, disabled], "plate", "row", "array", "disabled")
        seed, merged, copies, alias = report["parts"]
        self.assertEqual(CAD["measurements"](parts["plate"])["bounds_mm"], seed["bounds_mm"])
        self.assertEqual(merged["solids"], 1)
        self.assertAlmostEqual(merged["volume_mm3"], 50 * 20 * 10)
        self.assertEqual(merged["bounds_mm"], [[-40, -10, 0], [10, 10, 10]])
        self.assertEqual(copies["solids"], 3)
        self.assertEqual(copies["bounds_mm"], [[-58, -10, 0], [10, 18, 14]])
        self.assertEqual(alias, dict(seed, name="disabled"))

    def test_circular_pattern_as_a_multi_solid_cutter(self):
        features = [
            PLATE, dict(BOSS, origin_mm=[6, -1, 0]),
            dict(id="ring", op="circular_pattern", target="boss", count=4,
                 axis="z", origin_mm=[1, -1, 0]),
            dict(id="drilled", op="subtract", target="plate", tool="ring"),
        ]
        _, report = build(features, "ring", "drilled")
        ring, result = report["parts"]
        self.assertEqual(ring["solids"], 4)
        for point, expected in zip(ring["bounds_mm"], [[-6, -8, 0], [8, 6, 12]]):
            for value, coord in zip(point, expected):
                self.assertAlmostEqual(value, coord)
        self.assertEqual(result["solids"], 1)
        self.assertAlmostEqual(result["volume_mm3"], 4000 - 4 * math.pi * 2**2 * 10)

    def test_nested_pattern_solid_limit(self):
        row = dict(id="row", op="linear_pattern", target="boss", count=5, step_mm=[5, 0, 0])
        grid = dict(row, id="grid", target="row", count=2, step_mm=[0, 5, 0])
        _, report = build([BOSS, row, grid], "grid")
        self.assertEqual(report["parts"][0]["solids"], 10)
        with self.assertRaisesRegex(ValueError, "feature 'grid'.*512 solids"):
            build([BOSS, row, dict(grid, count=128)], "grid")
        for bad in [dict(row, count=1), dict(row, count=129), dict(row, step_mm=[0, 0, 0])]:
            with self.assertRaisesRegex(ValueError, "feature 'row'"):
                build([BOSS, bad], "row")

    def test_reuse_one_sketch_for_two_sweeps(self):
        features = [
            dict(id="section", op="sketch", plane="xy",
                 profile=dict(type="rectangle", center_mm=[2.5, 3], size_mm=[5, 2])),
            dict(id="bar", op="extrude", sketch="section", distance_mm=-3),
            dict(id="sleeve", op="revolve", sketch="section", axis="u", angle_deg=360),
        ]
        _, report = build(features, "bar", "sleeve")
        self.assertEqual(report["features"][0]["status"], "sketched")
        self.assertAlmostEqual(report["parts"][0]["volume_mm3"], 30)
        self.assertAlmostEqual(report["parts"][1]["volume_mm3"], 60 * math.pi)

    def test_invalid_geometry_and_dependencies_identify_feature(self):
        for bad in [
                dict(BOSS, id="bad", radius_mm=-1),
                dict(id="bad", op="chamfer", target="boss", distance_mm=1, axis="y"),
                dict(id="bad", op="hole", target="plate", center_mm=[20, 0, 0],
                     diameter_mm=2, axis="z"),
                dict(id="bad", op="subtract", target="plate", tool="far"),
                dict(id="bad", op="intersect", target="plate", tool="far"),
                dict(id="bad", op="union", target="plate", tool="missing"),
                dict(id="bad", op="extrude", sketch="plate", distance_mm=3)]:
            with self.subTest(feature=bad), self.assertRaisesRegex(ValueError, "feature 'bad'"):
                build([PLATE, BOSS, dict(BOSS, id="far", origin_mm=[50, 0, 0]), bad], "bad")
        with self.assertRaisesRegex(ValueError, "output 'boss'"):
            build([dict(BOSS, suppressed=True)], "boss")

    def test_suppression_and_selected_outputs_round_trip(self):
        features = [
            PLATE, BOSS,
            dict(id="drill", op="subtract", target="plate", tool="boss", suppressed=True),
            dict(id="omit", op="cylinder", suppressed=True),
        ]
        job = dict(features=features, outputs=["drill", "plate"])
        with tempfile.TemporaryDirectory() as tmp:
            source = Path(tmp) / "job.json"
            source.write_text(json.dumps(job))
            for ext, reader in [("step", STEPControl_Reader()), ("iges", IGESControl_Reader())]:
                path = Path(tmp) / f"model.{ext}"
                result = subprocess.run([sys.executable, "-IB", str(BUILDER), str(source), str(path)],
                                        cwd=tmp, capture_output=True, text=True)
                self.assertEqual(result.returncode, 0, result.stderr)
                report = json.loads((Path(tmp) / "report.json").read_text())
                self.assertEqual([r["name"] for r in report["parts"]], job["outputs"])
                self.assertEqual([r["status"] for r in report["features"]],
                                 ["built", "built", "suppressed", "suppressed"])
                self.assertNotIn("volume_mm3", report["features"][-1])
                self.assertEqual(reader.ReadFile(str(path)), IFSelect_RetDone)
                self.assertTrue(reader.TransferRoots())
                shape = reader.OneShape()
                self.assertEqual(len(list(CAD["items"](shape, TopAbs_FACE))), 12)
                if ext == "step":
                    self.assertAlmostEqual(CAD["measurements"](shape)["volume_mm3"], 8000)


if __name__ == "__main__":
    unittest.main()
