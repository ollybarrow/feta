"""Non-destructive solid operations and in-place edits of named parts."""

import math

from OCP.BRepAdaptor import BRepAdaptor_Curve, BRepAdaptor_Surface
from OCP.BRepAlgoAPI import BRepAlgoAPI_Fuse, BRepAlgoAPI_Cut, BRepAlgoAPI_Common
from OCP.BRepBuilderAPI import BRepBuilderAPI_Transform
from OCP.BRepFilletAPI import BRepFilletAPI_MakeFillet, BRepFilletAPI_MakeChamfer
from OCP.BRepOffsetAPI import BRepOffsetAPI_MakeThickSolid, BRepOffsetAPI_MakeOffsetShape
from OCP.GeomAbs import GeomAbs_Plane, GeomAbs_Line
from OCP.TopAbs import TopAbs_SOLID, TopAbs_EDGE, TopAbs_FACE, TopAbs_REVERSED
from OCP.TopTools import TopTools_ListOfShape
from OCP.TopoDS import TopoDS
from OCP.gp import gp_Ax1, gp_Dir, gp_Pnt, gp_Trsf, gp_Vec

from .solids import AXES, bounds_mm, cylinder, items, validate

BOOLEAN = {"union": BRepAlgoAPI_Fuse, "subtract": BRepAlgoAPI_Cut, "intersect": BRepAlgoAPI_Common}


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
