"""Millimetre solids. A blank stays in print coordinates alongside its rigid installation."""
from math import cos, sin, pi
import numpy as np
from shapely import Polygon, Point, LineString
import trimesh as tm

CREAM, GOLD, TEAL, DARK = "#fff0cf", "#efaa49", "#148c86", "#273041"
RED, RUBY, STEEL = "#ed4a3f", "#b63141", "#87909b"
CY = 40 + (67.5**2-60**2)**.5
HIP = 107
FLIGHT = 165
THROW = 17
STROKE = 12


def disk(x, y, r):
    return Point(x, y).buffer(r, quad_segs=16)


def bar(a, b, r):
    return LineString([a, b]).buffer(r, quad_segs=12)


def hexagon(x, y, af=8.18):
    return Polygon([(x+af/3**.5*cos(i*pi/3), y+af/3**.5*sin(i*pi/3)) for i in range(6)])


def profile(poly, t):
    shape = poly.simplify(.003, preserve_topology=True)
    if not isinstance(shape, Polygon) or not shape.is_valid:
        raise ValueError("Expected a connected valid profile")
    return tm.creation.extrude_polygon(shape, t, engine="earcut")


def locate(o=(0, 0, 0), x=(1, 0, 0), y=(0, 1, 0)):
    mat = np.eye(4)
    mat[:3, :3] = np.column_stack((x, y, np.cross(x, y)))
    mat[:3, 3] = o
    return mat


def tilt(angle, axis, point):
    return tm.transformations.rotation_matrix(angle, axis, point)


def merge(*meshes):
    return tm.boolean.union(list(meshes), engine="manifold")


def drill(mesh, cutter):
    return tm.boolean.difference([mesh, cutter], engine="manifold")


class Kit:
    def __init__(self):
        self.items = []

    def add(self, name, color, mesh, matrix, step, *, joint=None, stock=False,
            hide=False, offset=(0, 0, 110), note=None):
        if not mesh.is_volume or mesh.body_count != 1:
            raise ValueError(f"Check solid {name}")
        self.items.append(dict(name=name, color=color, mesh=mesh, step=step, joint=joint,
                               world=mesh.copy().apply_transform(matrix), stock=stock,
                               hide=hide, offset=offset, note=note))

    def xy(self, name, color, poly, z, t, step, **kw):
        self.add(name, color, profile(poly, t), locate((0, 0, z-t/2)), step, **kw)

    def pin(self, name, d, xyz, length, step, along_x=False, **kw):
        mat = locate(xyz, (0, 1, 0), (0, 0, 1)) if along_x else locate(xyz)
        self.add(name, STEEL, profile(disk(0, 0, d/2), length), mat, step, stock=True,
                 note=f"Smooth round rod D{d} x {length}", **kw)

    def scene(self):
        parts = []
        for item in self.items:
            mesh = item["world"]
            shape = dict(type="mesh", positions=mesh.vertices.round(5).tolist(),
                         indices=mesh.faces.ravel().tolist())
            parts.append(dict(name=item["name"], color=item["color"], shape=shape))
        return dict(version=1, name="Pippin mechanical", unit="mm", parts=parts)
