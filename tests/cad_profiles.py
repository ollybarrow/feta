"""Exact sketch and sweep checks. Run with python -IB tests/cad_profiles.py."""

import math
from pathlib import Path
import runpy
import unittest

from OCP.Bnd import Bnd_Box
from OCP.BRepAdaptor import BRepAdaptor_Surface
from OCP.BRepBndLib import BRepBndLib
from OCP.BRepCheck import BRepCheck_Analyzer
from OCP.BRepGProp import BRepGProp
from OCP.GeomAbs import GeomAbs_Cylinder, GeomAbs_Torus
from OCP.GProp import GProp_GProps
from OCP.TopAbs import TopAbs_FACE, TopAbs_SOLID
from OCP.TopExp import TopExp_Explorer
from OCP.TopoDS import TopoDS


CAD = runpy.run_path(str(Path(__file__).resolve().parents[1] / "src/cad/profiles.py"))
make_sketch = CAD["make_sketch"]
extrude = CAD["extrude"]
revolve = CAD["revolve"]


def circle(u, v, r):
    return dict(type="circle", center_mm=[u, v], radius_mm=r)


def rectangle(u, v, w, h):
    return dict(type="rectangle", center_mm=[u, v], size_mm=[w, h])


def polygon(points):
    return dict(type="polygon", points_mm=points)


def surfaces(shape):
    explorer = TopExp_Explorer(shape, TopAbs_FACE)
    while explorer.More():
        yield BRepAdaptor_Surface(TopoDS.Face_s(explorer.Current())).GetType()
        explorer.Next()


class ProfileTests(unittest.TestCase):
    def check_solid(self, shape, volume, bounds=None):
        self.assertEqual(shape.ShapeType(), TopAbs_SOLID)
        self.assertTrue(BRepCheck_Analyzer(shape).IsValid())
        props = GProp_GProps()
        BRepGProp.VolumeProperties_s(shape, props)
        self.assertAlmostEqual(props.Mass(), volume)
        if bounds is not None:
            box = Bnd_Box()
            BRepBndLib.AddOptimal_s(shape, box, False, False)
            for observed, expected in zip(box.Get(), bounds):
                self.assertAlmostEqual(observed, expected, places=6)

    def test_signed_extrusion_and_local_coordinates(self):
        # Local rectangle spans [-8,12] x [-7,9]. Both holes are through.
        for plane, bounds in [
            ("xy", (2, 13, 30, 22, 29, 35)),
            ("xz", (2, 20, 23, 22, 25, 39)),
            ("yz", (10, 12, 23, 15, 32, 39)),
        ]:
            with self.subTest(plane=plane):
                sketch = dict(plane=plane, origin_mm=[10, 20, 30],
                              profile=rectangle(2, 1, 20, 16),
                              holes=[circle(-3, 0, 2), rectangle(4, 1, 2, 4)])
                face = make_sketch(sketch)
                volume = (20 * 16 - 4 * math.pi - 8) * 5
                forward = extrude(face, sketch, dict(distance_mm=5))
                self.check_solid(forward, volume, bounds)
                self.assertEqual(list(surfaces(forward)).count(GeomAbs_Cylinder), 1)
                backward = extrude(face, sketch, dict(distance_mm=-5))
                normal = next(i for i, axis in enumerate("xyz") if axis not in plane)
                shifted = [b - 5 if i % 3 == normal else b for i, b in enumerate(bounds)]
                self.check_solid(backward, volume, shifted)

    def test_concave_polygon_and_hole_ignore_winding(self):
        outer = [[0, 0], [8, 0], [8, 4], [4, 4], [4, 8], [0, 8], [0, 0]]
        hole = [[1, 1], [3, 1], [3, 3]]
        for outline in [outer, outer[::-1]]:
            for cut in [hole, hole[::-1]]:
                sketch = dict(profile=polygon(outline), holes=[polygon(cut)])
                shape = extrude(make_sketch(sketch), sketch, dict(distance_mm=2))
                self.check_solid(shape, (48 - 2) * 2)

    def test_partial_revolution_follows_right_hand_rule_at_sketch_origin(self):
        sketch = dict(plane="xz", origin_mm=[10, 20, 30], profile=rectangle(0, 4, 10, 4))
        shape = revolve(make_sketch(sketch), sketch, dict(axis="u", angle_deg=90))
        # Positive rotation about X moves +Z toward -Y.
        self.check_solid(shape, math.pi * (6**2 - 2**2) * 10 / 4, (5, 14, 30, 15, 20, 36))

    def test_full_revolution_on_axis_and_with_circular_section(self):
        sketch = dict(plane="yz", origin_mm=[10, 20, 30], profile=rectangle(2, 0, 4, 6))
        solid = revolve(make_sketch(sketch), sketch, dict(axis="v", angle_deg=360))
        self.check_solid(solid, math.pi * 4**2 * 6, (6, 16, 27, 14, 24, 33))
        self.assertIn(GeomAbs_Cylinder, surfaces(solid))

        sketch["profile"] = circle(-6, 0, 1.25)
        torus = revolve(make_sketch(sketch), sketch, dict(axis="v", angle_deg=360))
        self.check_solid(torus, 2 * math.pi**2 * 6 * 1.25**2)
        self.assertIn(GeomAbs_Torus, surfaces(torus))

    def test_invalid_holes(self):
        for holes in [
            [circle(12, 0, 1)],  # outside
            [circle(9, 0, 2)],  # crossing
            [circle(9, 0, 1)],  # tangent
            [circle(0, 0, 1), circle(2, 0, 1)],
            [circle(0, 0, 1), circle(1, 0, 1)],
            [circle(0, 0, 3), circle(0, 0, 1)],  # nested
            [rectangle(0, 0, 24, 24)],  # enclosing the outer profile
        ]:
            with self.subTest(holes=holes), self.assertRaises(ValueError):
                make_sketch(dict(profile=circle(0, 0, 10), holes=holes))

    def test_invalid_profiles_and_sweeps(self):
        for profile in [
            circle(0, 0, 0), rectangle(0, 0, 2, -3),
            polygon([[0, 0], [1, 0], [2, 0]]),
            polygon([[0, 0], [2, 0], [2, 0], [2, 1]]),
            polygon([[0, 0], [3, 0], [0, 3], [1, 3]]),  # crossing, nonzero signed area
            polygon([[0, 0], [2, 0], [3, 1], [2, 2], [2, 0], [1, 1], [0, 1]]),  # pinched
        ]:
            with self.subTest(profile=profile), self.assertRaises(ValueError):
                make_sketch(dict(profile=profile))
        sketch = dict(profile=circle(2, 0, 1))
        face = make_sketch(sketch)
        with self.assertRaises(ValueError):
            extrude(face, sketch, dict(distance_mm=0))
        with self.assertRaisesRegex(ValueError, "crosses"):
            revolve(face, sketch, dict(axis="u", angle_deg=360))
        for angle in [-1, 0, 361]:
            with self.assertRaises(ValueError):
                revolve(face, sketch, dict(axis="v", angle_deg=angle))


if __name__ == "__main__":
    unittest.main()
