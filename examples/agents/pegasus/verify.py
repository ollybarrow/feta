"""Read the Standard GLB independently and measure its actual hinge poses."""

from cmath import phase, rect
import json
from math import degrees, isfinite, tau
import struct


def tracks(blob):
    magic, version, size, length, kind = struct.unpack_from("<4sIII4s", blob)
    if (magic, version, size, kind) != (b"glTF", 2, len(blob), b"JSON"):
        raise ValueError("Expected Feta Standard GLB")
    doc = json.loads(blob[20:20+length])
    binary = memoryview(blob)[28+length:]

    def floats(index):
        a = doc["accessors"][index]
        v = doc["bufferViews"][a["bufferView"]]
        start = v.get("byteOffset", 0) + a.get("byteOffset", 0)
        n = {"SCALAR": 1, "VEC3": 3, "VEC4": 4}[a["type"]]
        if a["componentType"] != 5126 or v.get("byteStride", 4*n) != 4*n:
            raise ValueError("Expected contiguous float data")
        rows = list(struct.iter_unpack(f"<{n}f", binary[start:start+a["count"]*4*n]))
        if len(rows) != a["count"] or not all(isfinite(x) for row in rows for x in row):
            raise ValueError("Invalid animation data")
        return rows

    nodes = doc["nodes"]
    parents = {child: i for i, node in enumerate(nodes) for child in node.get("children", [])}
    names = {node["name"]: i for i, node in enumerate(nodes) if "mesh" in node}
    animation, = doc["animations"]
    times = []
    rotations = {}
    for channel in animation["channels"]:
        sampler = animation["samplers"][channel["sampler"]]
        frame_times = [t for t, in floats(sampler["input"])]
        if channel["target"]["path"] != "rotation" or (times and times != frame_times):
            raise ValueError("Expected a common set of hinge samples")
        times = frame_times
        rotations[channel["target"]["node"]] = floats(sampler["output"])
    if len(times) < 241 or times[0] != 0 or times[-1] != 2 or any(a >= b for a, b in zip(times, times[1:])):
        raise ValueError("Incomplete two-second cycle")

    def project(name, wing=False):
        # The legs and gears move in XY. For the wings use ZY, reversing
        # positive rotation about X. In either plane p' = rotation*p + offset.
        i = names[name]
        u, axis, sign = (2, 0, -1) if wing else (0, 2, 1)

        def point(v):
            return 1000*complex(v[u], v[1])

        mesh = doc["meshes"][nodes[i]["mesh"]]
        points = {point(v) for p in mesh["primitives"] for v in floats(p["attributes"]["POSITION"])}
        poses = [(1, 0)] * len(times)
        while True:
            node = nodes[i]
            if "matrix" in node or node.get("scale", [1]*3) != [1]*3:
                raise ValueError(f"Nonrigid or matrix transform on {name}")
            offset = point(node.get("translation", [0]*3))
            keys = rotations.get(i, [node.get("rotation", [0, 0, 0, 1])]*len(times))
            for k, (q, (r, t)) in enumerate(zip(keys, poses, strict=True)):
                spin = complex(q[3], sign*q[axis])**2
                if abs(abs(spin)-1) > 1e-6 or abs(q[u])+abs(q[1]) > 1e-6:
                    raise ValueError(f"Unexpected hinge axis on {name}")
                spin /= abs(spin)
                poses[k] = (spin*r, spin*t+offset)
            if i not in parents:
                break
            i = parents[i]
        if i not in doc["scenes"][doc["scene"]]["nodes"]:
            raise ValueError(f"Disconnected mesh {name}")
        return points, poses

    return times, project


def span(samples):
    return max(samples) - min(samples)


def verify(blob: bytes) -> dict:
    times, project = tracks(blob)
    loop = []

    def sample(name, wing=False):
        points, poses = project(name, wing)
        (a, b), (c, d) = poses[0], poses[-1]
        loop.append(max(abs(a*p+b-c*p-d) for p in points))
        return points, poses

    def turns(name, expected):
        points, poses = sample(name)
        rotations = [r for r, _ in poses]
        total = sum(phase(b/a) for a, b in zip(rotations, rotations[1:]))/tau
        drift = max(abs(r-rect(1, tau*expected*t/2)) for t, r in zip(times, rotations))
        if abs(total-expected) > 1e-5 or drift > 1e-5:
            raise ValueError(f"Wrong speed or direction on {name}")
        return total, points, poses

    wheels = {}
    hips = []
    knees = []
    lift = []
    floors = []
    hooves = []
    for leg in ("Near front", "Near rear", "Far front", "Far rear"):
        wheels[leg], tyre, poses = turns(leg+" tyre", -2)
        floors.extend(min((r*p+t).imag for p in tyre) for r, t in poses)
        hoof, ankles = sample(leg+" hoof")
        bottom = [min((r*p+t).imag for p in hoof) for r, t in ankles]
        hooves.append(min(bottom))
        lift.append(span(bottom))
        _, poses = sample(leg+" thigh")
        hips.append([degrees(phase(r)) for r, _ in poses])
        knees.append(span([degrees(phase(a/b)) for (a, _), (b, _) in zip(ankles, poses)]))
    if min(knees) < 40:
        raise ValueError("Expected four flexing knees")
    if max(map(abs, floors)) > .05 or min(hooves) < 0 or min(lift) < 5:
        raise ValueError(f"Check ground contact and hoof lift {min(hooves)}, {min(lift)}")
    if min(map(span, hips)) < 40 or any(max(abs(a+b), abs(a+c), abs(a-d)) > .01
                                      for a, b, c, d in zip(*hips)):
        raise ValueError("Expected opposing diagonal pairs")

    tips = []
    angles = []
    for side in ("Near", "Far"):
        feathers, poses = sample(side+" plume 0", True)
        tips.append([max((r*p+t).imag for p in feathers) for r, t in poses])
        angles.append([degrees(phase(r)) for r, _ in poses])
    if any(abs(a+b) > .01 for a, b in zip(*angles)):
        raise ValueError("Expected mirrored flap angles")
    mismatch = max(abs(a-b) for a, b in zip(*tips))
    if mismatch > .05 or min(map(span, tips)) < 70:
        raise ValueError("Expected both wingtips to rise together")

    # Check the exported rod against the centre of its moving stud.
    stud, rocker = sample("Rocker stud")
    _, rod = sample("Rod")
    centre = sum(stud)/len(stud)
    error = max(abs(a*centre+b-c*centre-d) for (a, b), (c, d) in zip(rocker, rod))
    driver, _, _ = turns("Driver", -2)
    follower, _, _ = turns("Follower", 1)
    if max(error, max(loop)) > .05:
        raise ValueError(f"Failed linkage or cycle closure {error}, {max(loop)}")
    return dict(samples=len(times), wheelTurns=wheels, driverTurns=driver, followerTurns=follower,
                maxTyreFloorErrorMm=max(map(abs, floors)), minHoofClearanceMm=min(hooves),
                minHoofLiftMm=min(lift), minHipSwingDeg=min(map(span, hips)),
                minKneeFlexDeg=min(knees), wingSwingDeg=min(map(span, angles)),
                wingLiftMm=min(map(span, tips)), wingMismatchMm=mismatch,
                rodErrorMm=error, loopErrorMm=max(loop))
