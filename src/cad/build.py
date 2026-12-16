"""Build named boundary representations from Feta scenes or feature histories."""

import json
import math
from pathlib import Path
import runpy
import sys

from OCP.Bnd import Bnd_Box
from OCP.BRep import BRep_Builder
from OCP.BRepAdaptor import BRepAdaptor_Curve, BRepAdaptor_Surface
from OCP.BRepAlgoAPI import BRepAlgoAPI_Fuse, BRepAlgoAPI_Cut, BRepAlgoAPI_Common, BRepAlgoAPI_Check
from OCP.BRepBndLib import BRepBndLib
from OCP.BRepBuilderAPI import (BRepBuilderAPI_MakePolygon, BRepBuilderAPI_MakeFace,
                                BRepBuilderAPI_GTransform, BRepBuilderAPI_Transform,
                                BRepBuilderAPI_Copy)
from OCP.BRepCheck import BRepCheck_Analyzer
from OCP.BRepFilletAPI import BRepFilletAPI_MakeFillet, BRepFilletAPI_MakeChamfer
from OCP.BRepGProp import BRepGProp
from OCP.BRepOffsetAPI import BRepOffsetAPI_MakeThickSolid, BRepOffsetAPI_MakeOffsetShape
from OCP.BRepPrimAPI import (BRepPrimAPI_MakeBox, BRepPrimAPI_MakeSphere,
                             BRepPrimAPI_MakeRevol, BRepPrimAPI_MakeCylinder)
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
from OCP.gp import gp_Ax1, gp_Ax2, gp_Dir, gp_GTrsf, gp_Mat, gp_Pnt, gp_Trsf, gp_Vec, gp_XYZ

BOOLEAN = {"union": BRepAlgoAPI_Fuse, "subtract": BRepAlgoAPI_Cut, "intersect": BRepAlgoAPI_Common}
AXES = {"x": (1, 0, 0), "y": (0, 1, 0), "z": (0, 0, 1)}


def mm(v):
    return [x * 1000 for x in v]


def axis_of(spec):
    return gp_Ax1(gp_Pnt(*mm(spec["origin"])), gp_Dir(*spec["axis"]))


def box(center, size):
    if not all(d > 0 for d in size):
        raise ValueError("box dimensions must be positive")
    low = [x - d / 2 for x, d in zip(center, size)]
    return BRepPrimAPI_MakeBox(gp_Pnt(*low), *size).Shape()


def cylinder(origin, axis, radius, height):
    if not (radius > 0 and height > 0):
        raise ValueError("radius and height must be positive")
    placement = gp_Ax2(gp_Pnt(*origin), gp_Dir(*AXES[axis]))
    return BRepPrimAPI_MakeCylinder(placement, radius, height).Shape()


def primitive(spec):
    kind = spec["type"]
    if kind == "box":
        return box(mm(spec["center"]), mm(spec["size"]))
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


def bounds_mm(shape):
    bounds = Bnd_Box()
    # Measure analytic extrema without mesh deflection or vertex tolerances.
    BRepBndLib.AddOptimal_s(shape, bounds, False, False)
    values = bounds.Get()
    return [list(values[:3]), list(values[3:])]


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
            if not 0 < props.Mass() < math.inf:
                raise ValueError("solid has nonpositive or nonfinite volume")
    return shape


def boolean(kind, body, *cutters):
    # OCCT's two-argument constructor builds immediately, before we can protect
    # the inputs. Earlier features must remain usable by other history branches.
    operation = BOOLEAN[kind]()
    arguments = TopTools_ListOfShape()
    arguments.Append(body)
    tools = TopTools_ListOfShape()
    for cutter in cutters:
        tools.Append(cutter)
    operation.SetArguments(arguments)
    operation.SetTools(tools)
    operation.SetNonDestructive(True)
    operation.Build()
    if not operation.IsDone():
        raise ValueError(f"{kind} failed")
    operation.SimplifyResult()
    return operation.Shape()


def pattern(body, op):
    count = op["count"]
    if not isinstance(count, int) or not 2 <= count <= 128:
        raise ValueError("pattern count must be an integer from 2 to 128")
    if count * sum(1 for _ in items(body, TopAbs_SOLID)) > 512:
        raise ValueError("pattern exceeds 512 solids before fusion")
    if op["op"] == "linear_pattern":
        step = gp_Vec(*op["step_mm"])
        if not step.Magnitude() > 0:
            raise ValueError("step_mm must be nonzero")
    else:
        axis = gp_Ax1(gp_Pnt(*op["origin_mm"]), gp_Dir(*AXES[op["axis"]]))
    # Position each copy relative to the seed, then fuse all instances at once.
    # This merges overlapping copies and keeps separated ones as a multi-solid.
    copies = []
    for i in range(1, count):
        transform = gp_Trsf()
        if op["op"] == "linear_pattern":
            transform.SetTranslation(step.Multiplied(i))
        else:
            transform.SetRotation(axis, math.tau * i / count)
        copies.append(BRepBuilderAPI_Transform(body, transform, True).Shape())
    return boolean("union", body, *copies)


def finish_edges(body, kind, size, axis):
    if not size > 0:
        raise ValueError(f"{kind} size must be positive")
    maker = BRepFilletAPI_MakeFillet(body) if kind == "fillet" else BRepFilletAPI_MakeChamfer(body)
    for item in items(body, TopAbs_EDGE):
        edge = TopoDS.Edge_s(item)
        if axis:
            curve = BRepAdaptor_Curve(edge)
            if curve.GetType() != GeomAbs_Line:
                continue
            d = curve.Line().Direction().Coord()["xyz".index(axis)]
            if abs(d) < 1 - 1e-9:
                continue
        maker.Add(size, edge)
    if not maker.NbContours():
        raise ValueError(f"no matching {kind} edges")
    maker.Build()
    if not maker.IsDone():
        raise ValueError(f"{kind} failed. Check the size and edge selection")
    return maker.Shape()


def hollow(body, thickness, opening):
    if not thickness > 0:
        raise ValueError("wall thickness must be positive")
    if opening is None:
        inside = BRepOffsetAPI_MakeOffsetShape()
        inside.PerformByJoin(body, -thickness, 1e-6)
        if not inside.IsDone():
            raise ValueError("could not offset the solid inward")
        core = validate(inside.Shape(), True)
        return boolean("subtract", body, core)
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


def hole(body, op):
    origin = list(op["center_mm"])
    axis = op["axis"]
    depth = op.get("depth_mm")
    if depth is None:
        # Through holes span the target even when the sketch plane lies outside
        # it. Overshoot both ends to avoid coincident end faces.
        i = "xyz".index(axis)
        low, high = bounds_mm(body)
        origin[i] = low[i] - 1
        depth = high[i] - low[i] + 2
    cutter = cylinder(origin, axis, op["diameter_mm"] / 2, depth)
    return boolean("subtract", body, cutter)


def modify(parts, op):
    target = op["target"]
    body = parts[target]
    kind = op["op"]
    if kind in BOOLEAN:
        tool = op["tool"]
        if tool == target:
            raise ValueError("target and tool must be different parts")
        return boolean(kind, body, parts[tool])
    if kind == "hole":
        return hole(body, op)
    if kind in ("linear_pattern", "circular_pattern"):
        return pattern(body, op)
    if kind == "fillet":
        return finish_edges(body, kind, op["radius_mm"], op.get("axis"))
    if kind == "chamfer":
        return finish_edges(body, kind, op["distance_mm"], op.get("axis"))
    if kind == "hollow":
        return hollow(body, op["thickness_mm"], op.get("opening"))
    raise ValueError(f"unknown operation {kind}")


def apply(parts, op):
    """The original scene operation format edits a named part in place."""
    target = op["target"]
    validate(parts[target], True)
    if op["op"] in BOOLEAN:
        validate(parts[op["tool"]], True)
    parts[target] = validate(modify(parts, op), True)
    if op["op"] in BOOLEAN and not op.get("keep_tool"):
        del parts[op["tool"]]


def measurements(shape):
    validate(shape, True)
    volume, area = GProp_GProps(), GProp_GProps()
    BRepGProp.VolumeProperties_s(shape, volume)
    BRepGProp.SurfaceProperties_s(shape, area)
    return {"solids": len(list(items(shape, TopAbs_SOLID))),
            "faces": len(list(items(shape, TopAbs_FACE))),
            "volume_mm3": volume.Mass(), "area_mm2": area.Mass(),
            "bounds_mm": bounds_mm(shape)}


def section_body(solids):
    body, *holes = solids
    for solid in [body, *holes]:
        validate(solid, True)
        if not BRepAlgoAPI_Check(solid).IsValid():
            raise ValueError("section surface intersects itself, check bends and profiles")
    if not holes:
        return body
    result = boolean("subtract", body, *holes)
    # Two bores can cross between otherwise valid sections. A plain topology
    # check can accept their intersecting interior walls after a multi-cut.
    if not BRepAlgoAPI_Check(result).IsValid():
        raise ValueError("invalid bore surfaces, check hole order and clearance")
    return result


def build_features(job):
    """Resolve an ordered history without consuming any earlier shape or tool."""
    profiles = runpy.run_path(str(Path(__file__).with_name("profiles.py")))
    sketches, bodies, stats = {}, {}, {}
    history = []
    seen = set()
    for feature in job["features"]:
        name, kind = feature["id"], feature["op"]
        if name in seen:
            raise ValueError(f"duplicate feature {name!r}")
        seen.add(name)
        row = {"id": name, "op": kind, "status": "built"}
        history.append(row)
        try:
            if feature.get("suppressed"):
                row["status"] = "suppressed"
                if "target" in feature:
                    target = feature["target"]
                    bodies[name], stats[name] = bodies[target], stats[target]
                    row.update(stats[name])
                continue
            if kind == "sketch":
                sketches[name] = (profiles["make_sketch"](feature), feature)
                row["status"] = "sketched"
                continue
            if kind in ("extrude", "revolve"):
                face, sketch = sketches[feature["sketch"]]
                shape = profiles[kind](face, sketch, feature)
            elif kind == "sweep":
                sketch = sketches[feature["sketch"]][1]
                shape = section_body(profiles["sweep"](sketch, feature))
            elif kind == "loft":
                sections = [sketches[key][1] for key in feature["sketches"]]
                shape = section_body(profiles["loft"](sections, feature))
            elif kind == "box":
                shape = box(feature["center_mm"], feature["size_mm"])
            elif kind == "cylinder":
                shape = cylinder(feature["origin_mm"], feature["axis"],
                                 feature["radius_mm"], feature["height_mm"])
            else:
                shape = modify(bodies, feature)
            result = measurements(shape)
            if kind in ("subtract", "hole"):
                before = stats[feature["target"]]["volume_mm3"]
                after = result["volume_mm3"]
                if after >= before or math.isclose(after, before, rel_tol=1e-12):
                    raise ValueError("cut did not remove any material")
            bodies[name], stats[name] = shape, result
            row.update(result)
        except KeyError as exc:
            raise ValueError(f"feature {name!r} ({kind}) references missing {exc}") from exc
        except Exception as exc:
            raise ValueError(f"feature {name!r} ({kind}): {exc}") from exc

    parts = {}
    for name in job["outputs"]:
        if name not in bodies:
            raise ValueError(f"output {name!r} is not an available solid")
        if name in parts:
            raise ValueError(f"duplicate output {name!r}")
        shape = bodies[name]
        # XCAF merges two labels for the very same shape. Preserve both names
        # if the caller outputs a feature alongside its suppressed successor.
        parts[name] = BRepBuilderAPI_Copy(shape).Shape() if shape in parts.values() else shape
    if not parts:
        raise ValueError("feature history needs at least one output")
    return parts, {"features": history, "parts": [{"name": n, **stats[n]} for n in parts]}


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


def build_scene(job):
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
    stats = []
    for name, shape in parts.items():
        stats.append({"name": name, "solids": len(list(items(shape, TopAbs_SOLID))),
                      "faces": len(list(items(shape, TopAbs_FACE)))})
    return parts, stats


def build(source, output):
    job = json.loads(Path(source).read_text(encoding="utf-8"))
    parts, report = build_features(job) if "features" in job else build_scene(job)
    export(parts, Path(output))
    Path("report.json").write_text(json.dumps(report, allow_nan=False), encoding="ascii")


if __name__ == "__main__":
    try:
        build(sys.argv[1], sys.argv[2])
    except Exception as exc:
        sys.exit(f"CAD build failed: {exc}")
