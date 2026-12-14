"""Read a single local STEP or IGES model with Open CASCADE, in millimetres."""

import base64
import json
import math
from pathlib import Path
import struct
import sys
import zlib

from OCP.Bnd import Bnd_Box
from OCP.BRep import BRep_Tool
from OCP.BRepAdaptor import BRepAdaptor_Surface
from OCP.BRepBndLib import BRepBndLib
from OCP.BRepBuilderAPI import BRepBuilderAPI_Sewing
from OCP.BRepCheck import BRepCheck_Analyzer
from OCP.BRepGProp import BRepGProp
from OCP.BRepLib import BRepLib_ToolTriangulatedShape
from OCP.BRepMesh import BRepMesh_IncrementalMesh
from OCP.GeomAbs import GeomAbs_Cylinder, GeomAbs_Plane, GeomAbs_Sphere
from OCP.GProp import GProp_GProps
from OCP.IFSelect import IFSelect_RetDone
from OCP.IGESControl import IGESControl_Reader
from OCP.IGESGeom import IGESGeom_BSplineSurface
from OCP.STEPControl import STEPControl_Reader
from OCP.StepBasic import StepBasic_ProductDefinition
from OCP.TopAbs import TopAbs_COMPOUND, TopAbs_COMPSOLID, TopAbs_FACE, TopAbs_REVERSED, TopAbs_SHELL, TopAbs_SOLID
from OCP.TopExp import TopExp_Explorer
from OCP.TopLoc import TopLoc_Location
from OCP.TopoDS import TopoDS, TopoDS_Iterator


def part_name(raw, used):
    # Feta's name limit counts UTF-8 bytes, including the disambiguating suffix.
    raw = "".join(c for c in raw if c.isprintable()).strip() or "Part"
    for i in range(1, len(used) + 2):
        suffix = "" if i == 1 else f".{i}"
        name = raw.encode()[:128 - len(suffix)].decode(errors="ignore").rstrip() + suffix
        if name not in used:
            used.add(name)
            return name


def components(shape, depth=0):
    # The iterator composes parent locations and orientations on assembly instances.
    if depth > 64:
        raise ValueError("assembly exceeds 64 nesting levels")
    if shape.ShapeType() in (TopAbs_COMPOUND, TopAbs_COMPSOLID):
        children = []
        it = TopoDS_Iterator(shape, True, True)
        while it.More():
            children.append(it.Value())
            it.Next()
        # IGES often describes one body as a collection of trimmed faces.
        if any(child.ShapeType() != TopAbs_FACE for child in children):
            for child in children:
                yield from components(child, depth + 1)
            return
    yield shape


def sew_iges_body(shape):
    # Trimmed IGES faces can describe one body without shared edge topology.
    # Mesh shared curves once to avoid cracks from independent sampling.
    if shape.ShapeType() != TopAbs_COMPOUND:
        return shape
    count = 0
    for _ in faces(shape):
        count += 1
        if count > 2048:
            return shape
    if count < 2:
        return shape
    sewing = BRepBuilderAPI_Sewing(0.00001)  # millimetres
    sewing.Add(shape)
    sewing.Perform()
    shell = sewing.SewedShape()
    # Only use a single closed shell that retained every input face. Leave
    # sheets, assemblies and ambiguous joins in their original form.
    if (not shell.IsNull() and shell.ShapeType() == TopAbs_SHELL
            and not sewing.NbFreeEdges() and not sewing.NbMultipleEdges()
            and not sewing.NbDeletedFaces() and sum(1 for _ in faces(shell)) == count
            and BRepCheck_Analyzer(shell).IsValid()):
        return shell
    return shape


def face_normal(a, b, c):
    x, y, z = (q - p for p, q in zip(a, b))
    u, v, w = (q - p for p, q in zip(a, c))
    return y * w - z * v, z * u - x * w, x * v - y * u


def facet_levels(reader, roots):
    # The native IGES exporter writes one bilinear patch per triangle. The
    # last two poles coincide. Meshing that singular edge produces slivers,
    # so reconstruct the exact triangle from its poles and group by level.
    layers = {}
    for i in range(1, roots + 1):
        patch = reader.RootForTransfer(i)
        if not (isinstance(patch, IGESGeom_BSplineSurface)
                and patch.DegreeU() == patch.DegreeV() == 1
                and patch.NbPolesU() == patch.NbPolesV() == 2
                and not patch.HasTransf()
                and patch.Pole(0, 1).Coord() == patch.Pole(1, 1).Coord()
                and all(patch.Weight(u, v) == 1 for u in range(2) for v in range(2))):
            raise ValueError("invalid Feta IGES triangle patch")
        model = layers.setdefault(patch.Level(), dict(type="mesh", positions=[], normals=[], indices=[]))
        points = [metres(patch.Pole(u, v).Coord()) for u, v in [(0, 0), (1, 0), (0, 1)]]
        normal = face_normal(*points)
        if not any(normal):
            raise ValueError("degenerate Feta IGES patch")
        start = len(model["positions"])
        model["indices"].extend([start, start + 1, start + 2])
        model["positions"].extend(points)
        model["normals"].extend([normal] * 3)
    for level, model in layers.items():
        yield f"level_{level}", model


def read(path):
    # STEPControl imports embedded shapes only. XCAF's automatic external
    # document resolution is deliberately not part of this reader.
    reader = IGESControl_Reader() if path.suffix.lower() in (".igs", ".iges") else STEPControl_Reader()
    if reader.ReadFile(str(path)) != IFSelect_RetDone:
        raise ValueError("Open CASCADE could not read the CAD file")
    roots = reader.NbRootsForTransfer()
    if isinstance(reader, IGESControl_Reader):
        header = reader.Model().GlobalSection()
        if (header.SendName() and header.SendName().ToCString() == "Feta"
                and header.UnitValue() == header.Scale() == 1
                and roots and isinstance(reader.RootForTransfer(1), IGESGeom_BSplineSurface)):
            if 3 * roots > 1000000:
                raise ValueError("IGES triangle patches exceed one million vertices")
            yield from facet_levels(reader, roots)
            return
        if roots > 512:
            if reader.TransferRoots() != roots:
                raise ValueError("failed to translate all IGES surfaces")
            yield "surfaces", reader.OneShape()
            return
    if roots > 512:
        raise ValueError("CAD input exceeds 512 roots")
    for i in range(1, roots + 1):
        root = reader.RootForTransfer(i)
        name = f"part_{i:03}"
        if isinstance(root, StepBasic_ProductDefinition):
            label = root.Formation().OfProduct().Name()
            if label:
                name = label.ToCString() or name
        previous = reader.NbShapes()
        if not reader.TransferOneRoot(i) or reader.NbShapes() <= previous:
            raise ValueError(f"failed to translate CAD root {i}")
        for j in range(previous + 1, reader.NbShapes() + 1):
            for shape in components(reader.Shape(j)):
                if isinstance(reader, IGESControl_Reader):
                    shape = sew_iges_body(shape)
                yield name, shape


def faces(shape):
    it = TopExp_Explorer(shape, TopAbs_FACE)
    while it.More():
        yield TopoDS.Face_s(it.Current())
        it.Next()


def metres(coords):
    return [x / 1000 for x in coords]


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


def triangulate(shape, tolerance, remaining):
    mesh = BRepMesh_IncrementalMesh(shape, tolerance, False, 0.3, False)
    if not mesh.IsDone():
        raise ValueError("Open CASCADE could not tessellate the shape")
    positions, normals, indices = [], [], []
    for face in faces(shape):
        location = TopLoc_Location()
        tri = BRep_Tool.Triangulation_s(face, location)
        if not tri or not tri.NbTriangles():
            raise ValueError("a face has no triangulation")
        if len(positions) + tri.NbNodes() > remaining or len(indices) + tri.NbTriangles() * 3 > 6000000:
            raise ValueError("CAD mesh exceeds the geometry budget. Increase --tolerance-mm")
        BRepLib_ToolTriangulatedShape.ComputeNormals_s(face, tri)
        transform = location.Transformation()
        reverse = face.Orientation() == TopAbs_REVERSED
        start = len(positions) - 1
        for i in range(1, tri.NbNodes() + 1):
            p = tri.Node(i).Transformed(transform)
            n = tri.Normal(i).Transformed(transform)
            # Adjacent faces can evaluate a point on an axis as e.g.
            # -7e-16 mm on one side and exactly zero on the other. Remove
            # sub-femtometre noise before exact vertex matching in Feta.
            positions.append(metres(0. if abs(v) < 1e-12 else v for v in p.Coord()))
            normals.append(n.Reversed().Coord() if reverse else n.Coord())
        # Check the same float32 positions that Feta will actually use.
        rounded = [struct.unpack("<3f", struct.pack("<3f", *p)) for p in positions[start+1:]]
        before = len(indices)
        for i in range(1, tri.NbTriangles() + 1):
            a, b, c = tri.Triangle(i).Get()
            if reverse != transform.IsNegative():
                b, c = c, b
            if not any(face_normal(rounded[a-1], rounded[b-1], rounded[c-1])):
                # OCCT can return zero-area triangles at a pole. Never
                # remove a resolvable detail just because float32 lost it.
                p, q, r = (positions[j + start] for j in (a, b, c))
                if any(face_normal(p, q, r)) and min(math.dist(p, q), math.dist(q, r), math.dist(r, p)) > 1e-10:
                    raise ValueError("triangle collapsed at Feta float32 precision")
                continue
            indices.extend((a + start, b + start, c + start))
        if len(indices) == before:
            raise ValueError("entire face collapsed at Feta float32 precision")
    if not indices:
        raise ValueError("only solids and surfaces can be imported")
    return dict(type="mesh", positions=positions, normals=normals, indices=indices), len(positions)


def compact(mesh):
    # Feta mesh_buffer stores column-major float32 lanes followed by a
    # wrapping delta stream of indices. Keep small residual meshes readable.
    raw = bytearray()
    for values in (mesh["positions"], mesh["normals"]):
        for lane in zip(*values):
            raw.extend(struct.pack(f"<{len(lane)}f", *lane))
    previous = 0
    for index in mesh["indices"]:
        raw.extend(struct.pack("<I", (index - previous) & 0xffffffff))
        previous = index
    return dict(type="mesh_buffer", origin=[0]*3, offset=[0]*3, scale=[1]*3,
                vertices=len(mesh["positions"]), indices=len(mesh["indices"]),
                uv=False, colors=False, data=base64.b64encode(zlib.compress(raw)).decode())


def convert(source, output, tolerance):
    if not math.isfinite(tolerance) or not 1e-5 <= tolerance <= 1000:
        raise ValueError("expected --tolerance-mm between 0.00001 and 1000")
    remaining = 1000000
    used, parts = set(), []
    for raw, shape in read(Path(source)):
        if len(parts) >= 512:
            raise ValueError("CAD assembly exceeds 512 parts")
        name = part_name(raw, used)
        if isinstance(shape, dict):
            model, count = shape, len(shape["positions"])
        else:
            if shape.IsNull() or not BRepCheck_Analyzer(shape).IsValid():
                raise ValueError(f"invalid CAD shape in {name!r}")
            model, count = primitive(shape, tolerance) or triangulate(shape, tolerance, remaining)
        remaining -= count
        if remaining < 0:
            raise ValueError("CAD assembly exceeds one million vertices")
        if model["type"] == "mesh" and count > 10000:
            model = compact(model)
        parts.append(dict(name=name, shape=model))
    if not parts:
        raise ValueError("CAD file has no transferable parts")
    scene = dict(version=1, name="Imported CAD", parts=parts)
    for attempt in range(2):
        data = json.dumps(scene, separators=(",", ":"), allow_nan=False)
        if len(data) <= 8 << 20:
            Path(output).write_text(data, encoding="ascii")
            return
        if attempt == 0:
            for part in parts:
                if part["shape"]["type"] == "mesh":
                    part["shape"] = compact(part["shape"])
    raise ValueError("CAD scene exceeds 8 MiB. Increase --tolerance-mm")


if __name__ == "__main__":
    try:
        convert(sys.argv[1], sys.argv[2], float(sys.argv[3]))
    except Exception as exc:
        sys.exit(f"CAD import failed: {exc}")
