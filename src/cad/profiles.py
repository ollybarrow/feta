"""Build planar sketches and sweep their exact OCCT faces. All lengths are mm."""

import math

from OCP.BRepAlgoAPI import BRepAlgoAPI_Check
from OCP.BRepBuilderAPI import (BRepBuilderAPI_MakeEdge, BRepBuilderAPI_MakeFace,
                                BRepBuilderAPI_MakePolygon, BRepBuilderAPI_MakeWire,
                                BRepBuilderAPI_RightCorner)
from OCP.BRepOffsetAPI import BRepOffsetAPI_MakePipeShell, BRepOffsetAPI_ThruSections
from OCP.BRepPrimAPI import BRepPrimAPI_MakePrism, BRepPrimAPI_MakeRevol
from OCP.BRepTools import BRepTools, BRepTools_WireExplorer
from OCP.ElSLib import ElSLib
from OCP.GC import GC_MakeArcOfCircle
from OCP.Precision import Precision
from OCP.gp import gp_Ax2, gp_Ax3, gp_Circ, gp_Dir, gp_Pln, gp_Pnt, gp_Vec


X, Y, Z = (1, 0, 0), (0, 1, 0), (0, 0, 1)
# U and V follow the named axes. On XZ, U cross V points along negative Y
# while a positive extrusion still moves along positive Y.
FRAMES = {"xy": (X, Y, Z), "xz": (X, Z, Y), "yz": (Y, Z, X)}
TOL = Precision.Confusion_s()


def _plane(sketch):
    u, v, _ = FRAMES[sketch.get("plane", "xy")]
    origin = gp_Pnt(*sketch.get("origin_mm", (0, 0, 0)))
    normal = gp_Dir(*u).Crossed(gp_Dir(*v))
    return gp_Pln(gp_Ax3(origin, normal, gp_Dir(*u)))


def _wire(plane, profile):
    """Return a counterclockwise wire in sketch coordinates."""
    kind = profile["type"]
    u, v = profile.get("center_mm", (0, 0))
    if kind == "circle":
        radius = profile["radius_mm"]
        if radius <= TOL:
            raise ValueError("circle radius must be positive and above kernel tolerance")
        center = ElSLib.Value_s(u, v, plane)
        axes = gp_Ax2(center, plane.Axis().Direction(), plane.XAxis().Direction())
        edge = BRepBuilderAPI_MakeEdge(gp_Circ(axes, radius)).Edge()
        return BRepBuilderAPI_MakeWire(edge).Wire()
    if kind == "rectangle":
        w, h = profile["size_mm"]
        if min(w, h) <= TOL:
            raise ValueError("rectangle sizes must be positive and above kernel tolerance")
        x0, x1 = u - w / 2, u + w / 2
        y0, y1 = v - h / 2, v + h / 2
        points = [(x0, y0), (x1, y0), (x1, y1), (x0, y1)]
    elif kind == "polygon":
        points = profile["points_mm"]
        if points and points[0] == points[-1]:
            points = points[:-1]
        if len(points) < 3:
            raise ValueError("polygon needs at least three vertices")
        x0, y0 = points[0]
        area2 = math.fsum((x - x0) * (b - y0) - (y - y0) * (a - x0)
                          for (x, y), (a, b) in zip(points, points[1:]))
        if abs(area2) <= TOL**2:
            raise ValueError("polygon has zero area or self-intersects")
        if area2 < 0:
            points = points[::-1]
    else:
        raise ValueError(f"unknown sketch profile {kind!r}")

    polygon = BRepBuilderAPI_MakePolygon()
    for i, (x, y) in enumerate(points):
        polygon.Add(ElSLib.Value_s(x, y, plane))
        if i and not polygon.Added():
            raise ValueError("polygon contains a zero-length edge")
    polygon.Close()
    if not polygon.IsDone():
        raise ValueError("cannot close sketch profile")
    return polygon.Wire()


def make_sketch(feature):
    plane = _plane(feature)
    builder = BRepBuilderAPI_MakeFace(plane, _wire(plane, feature["profile"]), True)
    for hole in feature.get("holes", []):
        wire = _wire(plane, hole)
        wire.Reverse()
        builder.Add(wire)
    # Check for self-interference too. Topology alone can allow a pinched
    # polygon where nonadjacent vertices occupy the same point.
    if not builder.IsDone() or not BRepAlgoAPI_Check(builder.Face()).IsValid():
        raise ValueError("sketch profiles must be simple closed loops with disjoint "
                         "holes strictly inside the outer profile")
    return builder.Face()


def extrude(sketch_face, sketch_feature, feature):
    distance = feature["distance_mm"]
    if abs(distance) <= TOL:
        raise ValueError("extrusion distance must be nonzero and above kernel tolerance")
    _, _, direction = FRAMES[sketch_feature.get("plane", "xy")]
    vector = gp_Vec(*direction).Multiplied(distance)
    return BRepPrimAPI_MakePrism(sketch_face, vector, True).Shape()


def revolve(sketch_face, sketch_feature, feature):
    plane = _plane(sketch_feature)
    u0, u1, v0, v1 = BRepTools.UVBounds_s(sketch_face)
    if feature["axis"] == "u":
        axis, low, high = plane.XAxis(), v0, v1
    elif feature["axis"] == "v":
        axis, low, high = plane.YAxis(), u0, u1
    else:
        raise ValueError("revolve axis must be u or v")
    if low < -TOL and high > TOL:
        raise ValueError("sketch profile crosses the axis of revolution")
    angle = feature.get("angle_deg", 360)
    if not 0 < angle <= 360:
        raise ValueError("revolve angle must be in (0, 360] degrees")
    if angle == 360:
        return BRepPrimAPI_MakeRevol(sketch_face, axis, True).Shape()
    return BRepPrimAPI_MakeRevol(sketch_face, axis, math.radians(angle), True).Shape()


def _sections(sketches, spans):
    """Use fresh wires so the kernel cannot modify shared input sketches."""
    loops = [[s["profile"], *s.get("holes", [])] for s in sketches]
    if any(len(row) != len(loops[0]) for row in loops):
        raise ValueError("loft sketches need matching hole counts in the same order")
    # A long path can multiply even a modest profile into many thousands of
    # faces. Limit work before constructing any pipe or section surfaces.
    def edges(profile):
        return {"circle": 1, "rectangle": 4}.get(profile["type"], len(profile.get("points_mm", [])))

    if spans * sum(max(map(edges, group)) for group in zip(*loops)) > 8192:
        raise ValueError("sweep or loft exceeds 8192 profile edges times spans")
    planes = [_plane(s) for s in sketches]
    for group in zip(*loops):
        yield [_wire(p, profile) for p, profile in zip(planes, group)]


def _spine(sketch, path, radius):
    if not 2 <= len(path) <= 128 or len(set(map(tuple, path))) != len(path):
        raise ValueError("sweep path_mm needs 2 to 128 distinct points")
    if radius < 0 or 0 < radius <= TOL:
        raise ValueError("bend_radius_mm must be zero or above kernel tolerance")
    points = [gp_Pnt(*p) for p in path]
    segments = [gp_Vec(a, b) for a, b in zip(points, points[1:])]
    if any(s.Magnitude() <= TOL for s in segments):
        raise ValueError("path segments must be longer than kernel tolerance")
    plane = _plane(sketch)
    if points[0].Distance(plane.Location()) > TOL:
        raise ValueError("start path_mm at the sketch origin_mm")
    if not gp_Dir(segments[0]).IsParallel(plane.Axis().Direction(), 1e-9):
        raise ValueError("the first path segment must be perpendicular to the sketch plane")
    # Replace each corner by a tangent circular arc. Both adjacent segments
    # give up the same length, measured to the intersection of their tangents.
    trim = [0.0] * len(points)
    for i, (a, b) in enumerate(zip(segments, segments[1:]), start=1):
        angle = a.Angle(b)
        if math.pi - angle < 1e-9:
            raise ValueError(f"path reverses at point {i}")
        if radius and angle > 1e-9:
            trim[i] = radius * math.tan(angle / 2)
    wire = BRepBuilderAPI_MakeWire()
    start = points[0]
    spans = 0
    for i, segment in enumerate(segments):
        length = segment.Magnitude() - trim[i] - trim[i+1]
        if length < -TOL:
            raise ValueError(f"bend_radius_mm is too large for segment {i}")
        tangent = segment.Normalized()
        end = points[i+1].Translated(tangent.Multiplied(-trim[i+1]))
        if length > TOL:
            wire.Add(BRepBuilderAPI_MakeEdge(start, end).Edge())
            spans += 1
        start = end
        if trim[i+1]:
            start = points[i+1].Translated(segments[i+1].Normalized().Multiplied(trim[i+1]))
            arc = GC_MakeArcOfCircle(end, tangent, start)
            if not arc.IsDone():
                raise ValueError(f"failed to construct bend at point {i+1}")
            wire.Add(BRepBuilderAPI_MakeEdge(arc.Value()).Edge())
            spans += 1
    if not wire.IsDone():
        raise ValueError("failed to connect sweep path")
    return wire.Wire(), spans


def sweep(sketch, feature):
    """Return the outer sweep and each bore separately for a single cut."""
    spine, spans = _spine(sketch, feature["path_mm"], feature.get("bend_radius_mm", 0))
    first = BRepTools_WireExplorer(spine).CurrentVertex()
    for (wire,) in _sections([sketch], spans):
        pipe = BRepOffsetAPI_MakePipeShell(spine)
        pipe.SetTransitionMode(BRepBuilderAPI_RightCorner)
        pipe.Add(wire, first)
        pipe.Build()
        if not pipe.IsDone() or not pipe.MakeSolid():
            raise ValueError("failed to sweep profile, check segment lengths and bend clearance")
        yield pipe.Shape()


def loft(sketches, feature):
    if not 2 <= len(sketches) <= 64:
        raise ValueError("loft needs 2 to 64 sketches")
    plane = sketches[0].get("plane", "xy")
    if any(s.get("plane", "xy") != plane for s in sketches):
        raise ValueError("loft sketches must lie on parallel planes")
    axis = FRAMES[plane][2].index(1)
    stations = [s.get("origin_mm", (0, 0, 0))[axis] for s in sketches]
    steps = [b - a for a, b in zip(stations, stations[1:])]
    if not (min(steps) > TOL or max(steps) < -TOL):
        raise ValueError("loft sections must progress along the normal without doubling back")
    for wires in _sections(sketches, len(steps)):
        maker = BRepOffsetAPI_ThruSections(True, feature.get("ruled", False))
        for wire in wires:
            maker.AddWire(wire)
        maker.Build()
        if not maker.IsDone():
            raise ValueError("failed to loft sections, check profile compatibility")
        yield maker.Shape()
