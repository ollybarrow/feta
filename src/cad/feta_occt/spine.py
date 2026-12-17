"""Build tangent sweep paths in the plane of the starting profile."""

import math

from OCP.BRepBuilderAPI import BRepBuilderAPI_MakeEdge, BRepBuilderAPI_MakeWire
from OCP.GC import GC_MakeArcOfCircle
from OCP.Precision import Precision
from OCP.gp import gp_Dir, gp_Pnt, gp_Vec

TOL = Precision.Confusion_s()


def make_spine(plane, path, radius):
    if not 2 <= len(path) <= 128 or len(set(map(tuple, path))) != len(path):
        raise ValueError("sweep path_mm needs 2 to 128 distinct points")
    if radius < 0 or 0 < radius <= TOL:
        raise ValueError("bend_radius_mm must be zero or above kernel tolerance")
    points = [gp_Pnt(*p) for p in path]
    segments = [gp_Vec(a, b) for a, b in zip(points, points[1:])]
    if any(s.Magnitude() <= TOL for s in segments):
        raise ValueError("path segments must be longer than kernel tolerance")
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
