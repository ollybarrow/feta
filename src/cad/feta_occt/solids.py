"""Construct analytic shapes and measure validated boundary representations."""

import math

from OCP.Bnd import Bnd_Box
from OCP.BRep import BRep_Builder
from OCP.BRepBndLib import BRepBndLib
from OCP.BRepBuilderAPI import (BRepBuilderAPI_MakePolygon, BRepBuilderAPI_MakeFace,
                                BRepBuilderAPI_GTransform, BRepBuilderAPI_Transform)
from OCP.BRepCheck import BRepCheck_Analyzer
from OCP.BRepGProp import BRepGProp
from OCP.BRepPrimAPI import (BRepPrimAPI_MakeBox, BRepPrimAPI_MakeSphere,
                             BRepPrimAPI_MakeRevol, BRepPrimAPI_MakeCylinder)
from OCP.GProp import GProp_GProps
from OCP.TopAbs import TopAbs_SOLID, TopAbs_FACE
from OCP.TopExp import TopExp
from OCP.TopTools import TopTools_IndexedMapOfShape
from OCP.TopoDS import TopoDS_Compound
from OCP.gp import gp_Ax1, gp_Ax2, gp_Dir, gp_GTrsf, gp_Mat, gp_Pnt, gp_Trsf, gp_XYZ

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


def measurements(shape):
    validate(shape, True)
    volume, area = GProp_GProps(), GProp_GProps()
    BRepGProp.VolumeProperties_s(shape, volume)
    BRepGProp.SurfaceProperties_s(shape, area)
    return {"solids": len(list(items(shape, TopAbs_SOLID))),
            "faces": len(list(items(shape, TopAbs_FACE))),
            "volume_mm3": volume.Mass(), "area_mm2": area.Mass(),
            "bounds_mm": bounds_mm(shape)}
