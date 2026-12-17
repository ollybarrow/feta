"""Recognize simple solids before committing the tessellation budget."""

import math

from OCP.Bnd import Bnd_Box
from OCP.BRepAdaptor import BRepAdaptor_Surface
from OCP.BRepBndLib import BRepBndLib
from OCP.BRepGProp import BRepGProp
from OCP.GeomAbs import GeomAbs_Cylinder, GeomAbs_Plane, GeomAbs_Sphere
from OCP.GProp import GProp_GProps
from OCP.TopAbs import TopAbs_SOLID

from .reader import faces, metres


def primitive(shape, tolerance):
    if shape.ShapeType() != TopAbs_SOLID:
        return None
    # Bound the recognition pass. Detailed bodies go straight to meshing.
    surfaces = []
    for face in faces(shape):
        if len(surfaces) >= 12:
            return None
        surfaces.append(BRepAdaptor_Surface(face))
    types = [s.GetType() for s in surfaces]
    box = Bnd_Box()
    BRepBndLib.AddOptimal_s(shape, box, False, False)
    bounds = box.Get()
    lo, hi = bounds[:3], bounds[3:]
    mid = [(a + b) / 2 for a, b in zip(lo, hi)]
    size = [b - a for a, b in zip(lo, hi)]
    if min(size) <= 0:
        return None
    props = GProp_GProps()
    BRepGProp.VolumeProperties_s(shape, props)
    volume = props.Mass()
    # Full volume plus surface checks prevent recognizing a bored, truncated
    # or partial solid as its uncut primitive.
    def full(expected):
        return math.isclose(expected, volume, rel_tol=1e-8)

    def segments(radius, sphere=False):
        # The native lathe and ellipsoid support up to 256 segments. Fall
        # back to meshing if the requested sampling needs more resolution.
        error = tolerance / (2 if sphere else 1)
        angle = math.asin(math.sqrt(min(1, error / (2 * radius))))
        return max(16, 4 * math.ceil(math.pi / (8 * angle)))

    def boundary_plane(surface):
        # Volume alone cannot exclude a narrow slot on a large block.
        plane = surface.Plane()
        normal = plane.Axis().Direction().Coord()
        i = max(range(3), key=lambda k: abs(normal[k]))
        position = plane.Location().Coord()[i]
        return (abs(normal[i]) >= 1 - 1e-14
                and min(abs(position - lo[i]), abs(position - hi[i])) <= 1e-7)

    if (types.count(GeomAbs_Plane) == len(types) and full(math.prod(size))
            and all(map(boundary_plane, surfaces))):
        return dict(type="box", center=metres(mid), size=metres(size)), 24
    if types == [GeomAbs_Sphere]:
        sphere = surfaces[0].Sphere()
        radius = sphere.Radius()
        n = segments(radius, True)
        if n <= 256 and full(4 * math.pi * radius**3 / 3):
            return dict(type="ellipsoid", center=metres(sphere.Location().Coord()),
                        radii=[radius / 1000] * 3, segments=n), 2 + n * (n // 2 - 1)
    if len(types) == 3 and types.count(GeomAbs_Plane) == 2 and GeomAbs_Cylinder in types:
        wall = surfaces[types.index(GeomAbs_Cylinder)]
        cylinder = wall.Cylinder()
        axis = cylinder.Axis().Direction()
        if any(abs(axis.Dot(s.Plane().Axis().Direction())) < 1 - 1e-12
               for s in surfaces if s.GetType() == GeomAbs_Plane):
            return None
        radius = cylinder.Radius()
        length = wall.LastVParameter() - wall.FirstVParameter()
        n = segments(radius)
        if n <= 256 and full(math.pi * radius**2 * length):
            h, r = length / 2000, radius / 1000
            return dict(type="lathe", origin=metres(mid), axis=list(axis.Coord()),
                        profile=[[-h, 0], [-h, r], [h, r], [h, 0]],
                        segments=n), 4 * n + 2
    return None
