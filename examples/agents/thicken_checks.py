"""Inspect the actual Z-up 3MFs from Feta's curved panel benchmark."""

from io import BytesIO
import math
import xml.etree.ElementTree as ET
from zipfile import ZipFile


def objects(blob, names, kind):
    with ZipFile(BytesIO(blob)) as archive:
        root = ET.fromstring(archive.read("3D/3dmodel.model"))
    nodes = root.findall("{*}resources/{*}object")
    item, = root.findall("{*}build/{*}item")
    parts = [node for node in nodes if node.find("{*}mesh") is not None]
    refs = [item]
    if len(names) > 1:
        group, = [n for n in nodes if n.get("id") == item.get("objectid")]
        refs = group.findall("{*}components/{*}component")
    if (root.get("unit") != "millimeter" or any("transform" in r.attrib for r in [item, *refs])
            or sorted(r.attrib["objectid"] for r in refs) != sorted(p.attrib["id"] for p in parts)
            or sorted(p.attrib["name"] for p in parts) != sorted(names)):
        raise ValueError("Expected the selected parts in assembly coordinates")
    for part in parts:
        name = part.attrib["name"]
        points = [tuple(float(p.attrib[k]) for k in "xyz")
                  for p in part.findall("{*}mesh/{*}vertices/{*}vertex")]
        triangles = [tuple(int(t.attrib[k]) for k in ("v1", "v2", "v3"))
                     for t in part.findall("{*}mesh/{*}triangles/{*}triangle")]
        if (part.get("type") != kind or not points or len(set(points)) != len(points)
                or not all(math.isfinite(x) for point in points for x in point)
                or {i for face in triangles for i in face} != set(range(len(points)))):
            raise ValueError(f"Invalid {kind} mesh for {name}")
        yield name, points, triangles


def difference(p, q):
    return tuple(x-y for x, y in zip(p, q))


def cross(a, b):
    x, y, z = a
    u, v, w = b
    return y*w-z*v, z*u-x*w, x*v-y*u


def topology(points, triangles, solid):
    # The link of each vertex should be a single cycle in a closed panel.
    # Each directed edge may occur only once, even across the new seams.
    links = [{} for _ in points]
    volumes = []
    for i, j, k in triangles:
        a, b, c = (points[v] for v in (i, j, k))
        area = cross(difference(b, a), difference(c, a))
        if not any(area):
            raise ValueError("Collapsed panel face")
        volumes.append(sum(x*y for x, y in zip(difference(a, points[0]), area)))
        for v, first, second in ((i, j, k), (j, k, i), (k, i, j)):
            if first in links[v]:
                raise ValueError("Duplicate directed edge in 3MF")
            links[v][first] = second
    boundary = sum(i not in links[j] for i, link in enumerate(links) for j in link)
    if not solid:
        if not boundary:
            raise ValueError("Expected an open fitted surface")
        return dict(boundaryEdges=boundary)
    volume = math.fsum(volumes) / 6
    if boundary or volume <= 0:
        raise ValueError("Unpaired edges or nonpositive volume in 3MF")
    visited = {0}
    stack = [0]
    while stack:
        for neighbor in links[stack.pop()]:
            if neighbor not in visited:
                visited.add(neighbor)
                stack.append(neighbor)
    if len(visited) != len(points):
        raise ValueError("Disconnected panel")
    for link in links:
        start = v = next(iter(link))
        while v in link:
            v = link.pop(v)
        if v != start or link:
            raise ValueError("Non-manifold vertex in 3MF")
    # A single rectangular skin and its back and rim enclose a genus-zero solid.
    if len(points) - len(triangles)/2 != 2:
        raise ValueError("Unexpected panel topology")
    return dict(boundaryEdges=0, volumeMm3=volume)


def offsets(points, faces, reference, thickness):
    # Derive pairings by topology. The rim triangle (b, a, A) links two
    # reference vertices to the backing vertex A directly across from a.
    # A measured triangle (a, b, c) then requires (B, A, C) on the back.
    front = {i for i, p in enumerate(points) if p in reference}
    back = set(range(len(points))) - front
    mate, left, right, pending = {}, {}, {}, []
    for i, j, k in faces:
        for a, b, c in ((i, j, k), (j, k, i), (k, i, j)):
            if a in front and b in front:
                if c in front:
                    left[a, b] = c
                else:
                    mate[b] = c
                    pending.append((b, a))
            elif a in back and b in back and c in back:
                right[a, b] = c
    seen = set()
    while pending:
        a, b = pending.pop()
        if (a, b) in seen or (a, b) not in left:
            continue
        seen.add((a, b))
        c = left[a, b]
        other = right.get((mate[b], mate[a]))
        if other is None or mate.setdefault(c, other) != other:
            raise ValueError("Backing triangles differ from the measured face")
        pending.extend([(c, b), (a, c)])
    if (len(front) != len(back) or mate.keys() != front or set(mate.values()) != back
            or len(left) != len(right)
            or any(right.get((mate[b], mate[a])) != mate[c] for (a, b), c in left.items())):
        raise ValueError("Expected matching faces with opposite winding")
    errors = [abs(math.dist(points[a], points[b]) - thickness) for a, b in mate.items()]
    # These fixtures are within 1 m of the origin, so a micron covers both
    # float32 rounding steps (native metres and exported millimetres).
    if max(errors) > .001:
        raise ValueError("Unexpected nominal offset in 3MF")
    return max(errors)


def inspect(blob, screen, names, original=None, thickness=None):
    solid = original is not None
    kind = "model" if solid else "surface"
    results, vertices = {}, {}
    rows = {row["name"]: row for row in screen["parts"]}
    for name, points, faces in objects(blob, names, kind):
        stats = topology(points, faces, solid)
        vertices[name] = set(points)
        row = rows[name]
        if (len(faces) != row["triangles"] or stats["boundaryEdges"] != row["boundary_edges"]
                or row["watertight"] != solid or not row["orientation_ok"]):
            raise ValueError(f"3MF disagrees with the native screen on {name}")
        if solid:
            if (row["components"] != 1 or set(row["issues"]) - {"overhang"}
                    or row["min_wall_mm"] is None or row["min_wall_mm"] < screen["wall_mm"]):
                raise ValueError(f"Panel failed its wall or integrity checks on {name}")
            if not original[name] <= vertices[name]:
                raise ValueError(f"Reference vertices changed on {name}")
            stats["retainedVertices"] = len(original[name])
            stats["maxOffsetErrorMm"] = offsets(points, faces, original[name], thickness)
        results[name] = dict(stats, triangles=len(faces), vertices=len(points))
    return results, vertices
