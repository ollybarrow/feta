"""Read a single local STEP or IGES model with Open CASCADE, in millimetres."""

import base64
import json
import math
from pathlib import Path
import struct
import sys
import zlib

from OCP.BRep import BRep_Tool
from OCP.BRepCheck import BRepCheck_Analyzer
from OCP.BRepLib import BRepLib_ToolTriangulatedShape
from OCP.BRepMesh import BRepMesh_IncrementalMesh
from OCP.TopAbs import TopAbs_REVERSED
from OCP.TopLoc import TopLoc_Location

# Python -I excludes the script directory. Only the private, bundled helper
# package is needed here. Restore the caller's path for direct runpy users.
sys.path.insert(0, str(Path(__file__).resolve().parent))
try:
    from feta_occt.reader import face_normal, faces, metres, read
    from feta_occt.recognition import primitive
finally:
    del sys.path[0]


def part_name(raw, used):
    # Feta's name limit counts UTF-8 bytes, including the disambiguating suffix.
    raw = "".join(c for c in raw if c.isprintable()).strip() or "Part"
    for i in range(1, len(used) + 2):
        suffix = "" if i == 1 else f".{i}"
        name = raw.encode()[:128 - len(suffix)].decode(errors="ignore").rstrip() + suffix
        if name not in used:
            used.add(name)
            return name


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
