"""Build named boundary representations from validated Feta primitives with OCCT."""

import json
import math
from pathlib import Path
import sys

from OCP.BRep import BRep_Builder
from OCP.BRepAdaptor import BRepAdaptor_Curve, BRepAdaptor_Surface
from OCP.BRepAlgoAPI import BRepAlgoAPI_Fuse, BRepAlgoAPI_Cut, BRepAlgoAPI_Common
from OCP.BRepBuilderAPI import (BRepBuilderAPI_MakePolygon, BRepBuilderAPI_MakeFace,
                                BRepBuilderAPI_GTransform, BRepBuilderAPI_Transform)
from OCP.BRepCheck import BRepCheck_Analyzer
from OCP.BRepFilletAPI import BRepFilletAPI_MakeFillet
from OCP.BRepGProp import BRepGProp
from OCP.BRepOffsetAPI import BRepOffsetAPI_MakeThickSolid, BRepOffsetAPI_MakeOffsetShape
from OCP.BRepPrimAPI import BRepPrimAPI_MakeBox, BRepPrimAPI_MakeSphere, BRepPrimAPI_MakeRevol
from OCP.GeomAbs import GeomAbs_Plane, GeomAbs_Line
from OCP.GProp import GProp_GProps
from OCP.IFSelect import IFSelect_RetDone
from OCP.IGESControl import IGESControl_Writer
from OCP.STEPCAFControl import STEPCAFControl_Writer
from OCP.TCollection import TCollection_ExtendedString
from OCP.TDataStd import TDataStd_Name
from OCP.TDocStd import TDocStd_Document
from OCP.TopAbs import TopAbs_SOLID, TopAbs_EDGE, TopAbs_FACE, TopAbs_REVERSED
from OCP.TopExp import TopExp
from OCP.TopTools import TopTools_IndexedMapOfShape, TopTools_ListOfShape
from OCP.TopoDS import TopoDS, TopoDS_Compound
from OCP.XCAFDoc import XCAFDoc_DocumentTool
from OCP.gp import gp_Ax1, gp_Ax2, gp_Dir, gp_GTrsf, gp_Mat, gp_Pnt, gp_Trsf, gp_XYZ

BOOLEAN = {"union": BRepAlgoAPI_Fuse, "subtract": BRepAlgoAPI_Cut, "intersect": BRepAlgoAPI_Common}


def mm(v):
    return [x * 1000 for x in v]


def axis_of(spec):
    return gp_Ax1(gp_Pnt(*mm(spec["origin"])), gp_Dir(*spec["axis"]))


def primitive(spec):
    kind = spec["type"]
    if kind == "box":
        size = mm(spec["size"])
        low = [x - d / 2 for x, d in zip(mm(spec["center"]), size)]
        return BRepPrimAPI_MakeBox(gp_Pnt(*low), *size).Shape()
    if kind == "ellipsoid":
        center = mm(spec["center"])
        x, y, z = mm(spec["radii"])
        if x == y == z:
            return BRepPrimAPI_MakeSphere(gp_Pnt(*center), x).Shape()
        # Affine scaling of a sphere produces rational B-spline patches.
        sphere = BRepPrimAPI_MakeSphere(1.).Shape()
        matrix = gp_Mat(x, 0, 0, 0, y, 0, 0, 0, z)
        transform = gp_GTrsf(matrix, gp_XYZ(*center))
        return BRepBuilderAPI_GTransform(sphere, transform, True).Shape()
    if kind == "lathe":
        axis = axis_of(spec)
        radial = gp_Ax2(axis.Location(), axis.Direction()).XDirection().Coord()
        along, origin = axis.Direction().Coord(), axis.Location().Coord()
        profile = BRepBuilderAPI_MakePolygon()
        for station, radius in spec["profile"]:
            profile.Add(gp_Pnt(*(o + 1000 * (station * a + radius * r)
                                 for o, a, r in zip(origin, along, radial))))
        # A closed profile or one ending on the axis encloses a solid.
        # Leave other profiles open exactly as in the native mesh generator.
        if spec["closed"] or spec["profile"][0][1] == spec["profile"][-1][1] == 0:
            profile.Close()
            section = BRepBuilderAPI_MakeFace(profile.Wire(), True).Face()
        else:
            section = profile.Wire()
        return BRepPrimAPI_MakeRevol(section, axis, True).Shape()
    if kind == "radial_pattern":
        source = primitive(spec["shape"])
        axis = axis_of(spec)
        result = TopoDS_Compound()
        builder = BRep_Builder()
        builder.MakeCompound(result)
        for i in range(spec["count"]):
            rot = gp_Trsf()
            rot.SetRotation(axis, math.tau * i / spec["count"])
            builder.Add(result, BRepBuilderAPI_Transform(source, rot, True).Shape())
        return result
    raise ValueError(f"{kind} has no analytic CAD builder. Use ordinary build for faceted export")


def items(shape, kind):
    found = TopTools_IndexedMapOfShape()
    TopExp.MapShapes_s(shape, kind, found)
    for i in range(1, found.Extent()+1):
        yield found.FindKey(i)


def validate(shape, require_solid=False):
    if shape.IsNull() or not next(items(shape, TopAbs_FACE), None):
        raise ValueError("operation produced no faces")
    if not BRepCheck_Analyzer(shape).IsValid():
        raise ValueError("Open CASCADE rejected the resulting boundary representation")
    if require_solid:
        solids = list(items(shape, TopAbs_SOLID))
        if not solids:
            raise ValueError("operation needs nonempty solid geometry")
        for solid in solids:
            props = GProp_GProps()
            BRepGProp.VolumeProperties_s(solid, props)
            if not props.Mass() > 0:
                raise ValueError("solid has nonpositive volume")
    return shape


def fillet(body, radius, axis):
    maker = BRepFilletAPI_MakeFillet(body)
    for item in items(body, TopAbs_EDGE):
        edge = TopoDS.Edge_s(item)
        if axis:
            curve = BRepAdaptor_Curve(edge)
            if curve.GetType() != GeomAbs_Line:
                continue
            d = curve.Line().Direction().Coord()["xyz".index(axis)]
            if abs(d) < 1 - 1e-9:
                continue
        maker.Add(radius, edge)
    if not maker.NbContours():
        raise ValueError("no matching fillet edges")
    maker.Build()
    if not maker.IsDone():
        raise ValueError("fillet failed. Check the radius and edge selection")
    return maker.Shape()


def hollow(body, thickness, opening):
    if opening is None:
        inside = BRepOffsetAPI_MakeOffsetShape()
        inside.PerformByJoin(body, -thickness, 1e-6)
        if not inside.IsDone():
            raise ValueError("could not offset the solid inward")
        core = validate(inside.Shape(), True)
        return BRepAlgoAPI_Cut(body, core).Shape()
    axis = "xyz".index(opening[1])
    sign = 1 if opening[0] == "+" else -1
    candidates = []
    for item in items(body, TopAbs_FACE):
        face = TopoDS.Face_s(item)
        surface = BRepAdaptor_Surface(face)
        if surface.GetType() != GeomAbs_Plane:
            continue
        plane = surface.Plane()
        d = plane.Axis().Direction().Coord()[axis]
        if face.Orientation() == TopAbs_REVERSED:
            d = -d
        if sign * d > 1 - 1e-9:
            candidates.append((sign * plane.Location().Coord()[axis], face))
    if not candidates:
        raise ValueError("no outward planar face in the requested opening direction")
    outer = max(c[0] for c in candidates)
    remove = TopTools_ListOfShape()
    for value, face in candidates:
        if abs(value - outer) < 1e-6:
            remove.Append(face)
    maker = BRepOffsetAPI_MakeThickSolid()
    maker.MakeThickSolidByJoin(body, remove, -thickness, 1e-6)
    if not maker.IsDone():
        raise ValueError("could not hollow the solid at this thickness")
    return maker.Shape()


def apply(parts, op):
    target = op["target"]
    body = validate(parts[target], True)
    kind = op["op"]
    if kind in BOOLEAN:
        tool = op["tool"]
        if tool == target:
            raise ValueError("target and tool must be different parts")
        cutter = validate(parts[tool], True)
        operation = BOOLEAN[kind](body, cutter)
        if not operation.IsDone():
            raise ValueError("boolean failed")
        operation.SimplifyResult()
        result = operation.Shape()
        if not op.get("keep_tool"):
            del parts[tool]
    elif kind == "fillet":
        result = fillet(body, op["radius_mm"], op.get("axis"))
    elif kind == "hollow":
        result = hollow(body, op["thickness_mm"], op.get("opening"))
    else:
        raise ValueError(f"unknown operation {kind}")
    parts[target] = validate(result, True)


def export(parts, path):
    if path.suffix == ".iges":
        writer = IGESControl_Writer("MM", 0)
        for name, shape in parts.items():
            if not writer.AddShape(shape):
                raise ValueError(f"IGES transfer failed for {name!r}")
        if not writer.Write(str(path)):
            raise ValueError("IGES write failed")
        return
    doc = TDocStd_Document(TCollection_ExtendedString("MDTV-XCAF"))
    tool = XCAFDoc_DocumentTool.ShapeTool_s(doc.Main())
    for name, shape in parts.items():
        label = tool.AddShape(shape, False)
        TDataStd_Name.Set_s(label, TCollection_ExtendedString(name, True))
    writer = STEPCAFControl_Writer()
    writer.SetNameMode(True)
    if not writer.Transfer(doc) or writer.Write(str(path)) != IFSelect_RetDone:
        raise ValueError("STEP transfer failed")


def build(source, output):
    job = json.loads(Path(source).read_text(encoding="utf-8"))
    parts = {}
    for part in job["parts"]:
        name = part["name"]
        try:
            parts[name] = validate(primitive(part["shape"]))
        except Exception as exc:
            raise ValueError(f"part {name!r}: {exc}") from exc
    for i, op in enumerate(job["operations"]):
        try:
            apply(parts, op)
        except KeyError as exc:
            raise ValueError(f"operation {i+1} references missing part {exc}") from exc
        except Exception as exc:
            raise ValueError(f"operation {i+1} ({op['op']}): {exc}") from exc
    export(parts, Path(output))
    stats = []
    for name, shape in parts.items():
        stats.append({"name": name, "solids": len(list(items(shape, TopAbs_SOLID))),
                      "faces": len(list(items(shape, TopAbs_FACE)))})
    Path("report.json").write_text(json.dumps(stats), encoding="ascii")


if __name__ == "__main__":
    try:
        build(sys.argv[1], sys.argv[2])
    except Exception as exc:
        sys.exit(f"CAD build failed: {exc}")
