"""Optional CAD kernel checks. Run with the Python interpreter that has OCP."""

from collections import Counter
import json
from pathlib import Path
import runpy
import tempfile
import unittest

from OCP.BRep import BRep_Builder
from OCP.BRepAlgoAPI import BRepAlgoAPI_Cut
from OCP.BRepPrimAPI import BRepPrimAPI_MakeBox, BRepPrimAPI_MakeCylinder, BRepPrimAPI_MakeSphere
from OCP.IFSelect import IFSelect_RetDone
from OCP.IGESControl import IGESControl_Writer
from OCP.STEPControl import STEPControl_AsIs, STEPControl_Writer
from OCP.TopLoc import TopLoc_Location
from OCP.TopoDS import TopoDS_Compound
from OCP.gp import gp_Ax2, gp_Dir, gp_Pnt, gp_Trsf, gp_Vec

convert = runpy.run_path(str(Path(__file__).resolve().parents[1] / "src/cad/import.py"))["convert"]


class ImportTests(unittest.TestCase):
    def read(self, shapes, iges=False):
        with tempfile.TemporaryDirectory() as tmp:
            src = Path(tmp) / ("test.igs" if iges else "test.stp")
            output = Path(tmp) / "scene.json"
            writer = IGESControl_Writer() if iges else STEPControl_Writer()
            for shape in shapes:
                if iges:
                    self.assertTrue(writer.AddShape(shape))
                else:
                    self.assertEqual(writer.Transfer(shape, STEPControl_AsIs), IFSelect_RetDone)
            status = writer.Write(str(src))
            self.assertEqual(status, True if iges else IFSelect_RetDone)
            convert(src, output, 0.1)
            return [p["shape"] for p in json.loads(output.read_text())["parts"]]

    def test_analytic_primitives_and_a_bored_block(self):
        block = BRepPrimAPI_MakeBox(10., 20., 30.)
        ball = BRepPrimAPI_MakeSphere(gp_Pnt(10., 20., 30.), 20.)
        post = BRepPrimAPI_MakeCylinder(gp_Ax2(gp_Pnt(1., 2., 3.), gp_Dir(1., 1., 0.)), 5., 40.)
        bit = BRepPrimAPI_MakeCylinder(gp_Ax2(gp_Pnt(5., 10., -1.), gp_Dir(0., 0., 1.)), 2., 32.)
        drilled = BRepAlgoAPI_Cut(block.Shape(), bit.Shape())
        box, sphere, cylinder, mesh = self.read([b.Shape() for b in [block, ball, post, drilled]])
        self.assertEqual(box["type"], "box")
        self.assertEqual(box["size"], [.01, .02, .03])
        self.assertEqual(sphere["type"], "ellipsoid")
        self.assertEqual(sphere["center"], [.01, .02, .03])
        self.assertEqual(sphere["radii"], [.02] * 3)
        self.assertEqual(cylinder["type"], "lathe")
        self.assertAlmostEqual(cylinder["profile"][1][1], .005)
        self.assertAlmostEqual(cylinder["profile"][2][0] - cylinder["profile"][1][0], .04)
        self.assertEqual(mesh["type"], "mesh")
        self.assertGreater(len(mesh["indices"]), 36)
        self.assertEqual(len(mesh["normals"]), len(mesh["positions"]))

    def test_translated_instances_keep_world_coordinates(self):
        block = BRepPrimAPI_MakeBox(10., 20., 30.)
        builder, compound = BRep_Builder(), TopoDS_Compound()
        builder.MakeCompound(compound)
        builder.Add(compound, block.Shape())
        transform = gp_Trsf()
        transform.SetTranslation(gp_Vec(200., 300., 400.))
        builder.Add(compound, block.Shape().Moved(TopLoc_Location(transform)))
        parts = self.read([compound])
        self.assertEqual(sorted(s["center"] for s in parts), [[.005, .01, .015], [.205, .31, .415]])

    def test_iges_trimmed_curves_share_mesh_edges_for_printing(self):
        block = BRepPrimAPI_MakeBox(25., 16., 5.).Shape()
        axis = gp_Ax2(gp_Pnt(12., 8., -1.), gp_Dir(0., 0., 1.))
        bore = BRepPrimAPI_MakeCylinder(axis, 4., 7.).Shape()
        [mesh] = self.read([BRepAlgoAPI_Cut(block, bore).Shape()], iges=True)
        edges = Counter()
        for i in range(0, len(mesh["indices"]), 3):
            a, b, c = (tuple(mesh["positions"][j]) for j in mesh["indices"][i:i + 3])
            edges.update([(a, b), (b, c), (c, a)])
        self.assertGreater(len(edges), 36)
        for (a, b), count in edges.items():
            self.assertEqual(count, 1)
            self.assertEqual(edges[b, a], 1)

    def test_iges_sphere_omits_degenerate_pole_triangles(self):
        ball = BRepPrimAPI_MakeSphere(gp_Pnt(10., 20., 30.), 20.)
        [mesh] = self.read([ball.Shape()], iges=True)
        self.assertEqual(mesh["type"], "mesh")
        for i in range(0, len(mesh["indices"]), 3):
            face = {tuple(mesh["positions"][j]) for j in mesh["indices"][i:i + 3]}
            self.assertEqual(len(face), 3)

    def test_invalid_source_publishes_nothing(self):
        with tempfile.TemporaryDirectory() as tmp:
            source, result = Path(tmp) / "invalid.step", Path(tmp) / "output.json"
            source.write_text("empty")
            with self.assertRaises(ValueError):
                convert(source, result, .1)
            self.assertFalse(result.exists())


if __name__ == "__main__":
    unittest.main()
