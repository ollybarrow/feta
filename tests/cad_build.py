"""Optional Open CASCADE checks for precision operations and output geometry."""

import json
import math
from pathlib import Path
import runpy
import tempfile
import unittest

from OCP.BRepCheck import BRepCheck_Analyzer
from OCP.BRepGProp import BRepGProp
from OCP.GProp import GProp_GProps
from OCP.IFSelect import IFSelect_RetDone
from OCP.IGESControl import IGESControl_Reader
from OCP.STEPControl import STEPControl_Reader
from OCP.TopAbs import TopAbs_FACE, TopAbs_SOLID

ROOT = Path(__file__).resolve().parents[1]
CAD = runpy.run_path(str(ROOT / "src/cad/build.py"))


def volume(shape):
    props = GProp_GProps()
    BRepGProp.VolumeProperties_s(shape, props)
    return props.Mass()


class BuildTests(unittest.TestCase):
    def setUp(self):
        source = json.loads((ROOT / "examples/cad/plate.json").read_text())
        self.parts = {}
        for part in source["parts"]:
            shape = part["shape"]
            # Mirror the defaults inserted by Feta's scene parser.
            if shape["type"] == "lathe":
                shape.update(origin=[0, 0, 0], closed=False)
            self.parts[part["name"]] = CAD["primitive"](shape)

    def test_plate_round_trip(self):
        plan = json.loads((ROOT / "examples/cad/plate-ops.json").read_text())
        for op in plan["operations"]:
            CAD["apply"](self.parts, op)
        self.assertEqual(list(self.parts), ["plate"])
        base = (80 * 48 - (4 - math.pi) * 4**2) * 12
        expected = base + math.pi * (14**2 * 8 - 6**2 * 20)
        with tempfile.TemporaryDirectory() as tmp:
            for ext, reader in [("step", STEPControl_Reader()), ("iges", IGESControl_Reader())]:
                path = Path(tmp) / f"plate.{ext}"
                CAD["export"](self.parts, path)
                self.assertEqual(reader.ReadFile(str(path)), IFSelect_RetDone)
                self.assertTrue(reader.TransferRoots())
                shape = reader.OneShape()
                self.assertTrue(BRepCheck_Analyzer(shape).IsValid())
                self.assertEqual(len(list(CAD["items"](shape, TopAbs_FACE))), 13)
                if ext == "step":
                    self.assertEqual(len(list(CAD["items"](shape, TopAbs_SOLID))), 1)
                    self.assertAlmostEqual(volume(shape), expected, places=5)

    def test_hollow_with_and_without_opening(self):
        for opening, depth in [(None, 8), ("+y", 10)]:
            parts = self.parts.copy()
            CAD["apply"](parts, dict(op="hollow", target="plate", opening=opening, thickness_mm=2))
            self.assertAlmostEqual(volume(parts["plate"]), 80 * 12 * 48 - 76 * depth * 44)

    def test_intersection_preserves_tool_when_requested(self):
        CAD["apply"](self.parts, dict(op="intersect", target="plate", tool="boss", keep_tool=True))
        self.assertAlmostEqual(volume(self.parts["plate"]), math.pi * 14**2 * 2)
        self.assertAlmostEqual(volume(self.parts["boss"]), math.pi * 14**2 * 10)

    def test_invalid_operations_fail(self):
        with self.assertRaises(ValueError):
            CAD["apply"](self.parts, dict(op="subtract", target="plate", tool="plate"))
        with self.assertRaises(ValueError):
            CAD["apply"](self.parts, dict(op="fillet", target="boss", radius_mm=3, axis="x"))


if __name__ == "__main__":
    unittest.main()
