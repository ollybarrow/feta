"""Read back the Standard GLB and test its actual samples, joints and triangles."""
import json
import struct

import fcl
import numpy as np
from .drive import joints
from .solids import CY, HIP, FLIGHT

SAMPLES = 481


def require(ok, label):
    if not ok:
        raise ValueError(f"Mechanical audit failed: {label}")


def decode(kit, clip):
    size = struct.unpack_from("<I", clip, 12)[0]
    doc = json.loads(clip[20:20+size])
    nodes = doc["nodes"]
    animation, = doc["animations"]

    def data(index):
        a = doc["accessors"][index]
        view = doc["bufferViews"][a["bufferView"]]
        offset = 28+size+view.get("byteOffset", 0)+a.get("byteOffset", 0)
        dtype = {5123: "<u2", 5125: "<u4", 5126: "<f4"}[a["componentType"]]
        n = {"SCALAR": 1, "VEC3": 3, "VEC4": 4}[a["type"]]
        return np.frombuffer(clip, dtype, a["count"]*n, offset).reshape(-1, n)

    groups = {None: set(doc["scenes"][doc["scene"]]["nodes"])}
    specs = {name: (point, axis) for name, point, axis in joints()}
    values = {}
    transforms = {None: np.tile(np.eye(4), (SAMPLES, 1, 1))}
    for channel in animation["channels"]:
        target = channel["target"]
        groups[None].remove(target["node"])
        node = nodes[target["node"]]
        name = node["name"].removesuffix("_")
        point, axis = specs[name]
        center = np.array(point or (0, 0, 0))
        child, = node["children"]
        groups[name] = set(nodes[child]["children"])
        np.testing.assert_allclose(np.array(node["translation"])*1000, center, atol=.0001)
        np.testing.assert_allclose(np.array(nodes[child]["translation"])*1000, -center, atol=.0001)
        s = animation["samplers"][channel["sampler"]]
        np.testing.assert_allclose(data(s["input"]).ravel(), np.linspace(0, 4, SAMPLES), atol=1e-6)
        keys = data(s["output"]).astype(float)
        mat = transforms[None].copy()
        if point:
            require(target["path"] == "rotation", name)
            np.testing.assert_allclose(np.linalg.norm(keys, axis=1), 1, atol=1e-6)
            q = keys[:, :3] @ axis
            np.testing.assert_allclose(keys[:, :3], np.outer(q, axis), atol=1e-6)
            angle = values[name] = 2*np.unwrap(np.arctan2(q, keys[:, 3]))
            i, j = (1, 2) if axis[0] else (0, 1)
            mat[:, i, i] = mat[:, j, j] = np.cos(angle)
            mat[:, j, i] = np.sin(angle)
            mat[:, i, j] = -np.sin(angle)
            mat[:, :3, 3] = center-mat[:, :3, :3] @ center
        else:
            require(target["path"] == "translation", name)
            values[name] = keys[:, 1]*1000
            mat[:, :3, 3] = keys*1000
            np.testing.assert_allclose(keys[:, [0, 2]], 0, atol=1e-7)
        transforms[name] = mat
    require(values.keys() == specs.keys(), "missing motion")
    parts = {}
    for joint, members in groups.items():
        for index in members:
            node = nodes[index]
            prim, = doc["meshes"][node["mesh"]]["primitives"]
            vertices = data(prim["attributes"]["POSITION"]).astype(float)*1000
            faces = data(prim["indices"]).reshape(-1, 3)
            parts[node["name"]] = joint, vertices, faces
    require(len(kit.items) == len(parts) == len(doc["meshes"]), "part count")
    for item in kit.items:
        joint, vertices, faces = parts[item["name"]]
        require(joint == item["joint"] and len(faces) == len(item["world"].faces), item["name"])
        bounds = np.array([vertices.min(0), vertices.max(0)])
        np.testing.assert_allclose(bounds, item["world"].bounds, atol=.0001, rtol=0)
    return parts, values, transforms


def collisions(kit, parts, transforms):
    names, objects, groups, centers, halves = [], [], [], [], []
    floor = np.inf
    for item in kit.items:
        if item["stock"] and not item["note"]:  # paint
            continue
        name = item["name"]
        group, vertices, faces = parts[name]
        model = fcl.BVHModel()
        model.beginModel(len(faces), len(vertices))
        model.addSubModel(vertices, faces)
        model.endModel()
        objects.append(fcl.CollisionObject(model))
        names.append(name)
        groups.append(group)
        low, high = vertices.min(0), vertices.max(0)
        centers.append((low+high)/2)
        halves.append((high-low)/2)
        if name.endswith(" leg"):
            heights = transforms[group][:, 1, :3] @ vertices.T + transforms[group][:, 1, 3:4]
            floor = min(floor, heights.min())
    require(floor > 1, "hoof too low")
    a, b = np.triu_indices(len(groups), 1)
    mask = [groups[i] != groups[j] for i, j in zip(a, b)]
    a, b = a[mask], b[mask]
    request = fcl.CollisionRequest(num_max_contacts=1)
    for index in range(SAMPLES):
        mats = np.array([transforms[g][index] for g in groups])
        rots, offsets = mats[:, :3, :3], mats[:, :3, 3]
        center = np.einsum("ijk,ik->ij", rots, centers)+offsets
        radii = np.einsum("ijk,ik->ij", np.abs(rots), halves)
        overlap = np.all(np.abs(center[a]-center[b]) <= radii[a]+radii[b], axis=1)
        for obj, rot, offset in zip(objects, rots, offsets):
            obj.setTransform(fcl.Transform(rot, offset))
        for i, j in zip(a[overlap], b[overlap]):
            if fcl.collide(objects[i], objects[j], request, fcl.CollisionResult()):
                raise ValueError(f"Sample {index}: {names[i]} touches {names[j]}")
    return dict(solids=len(groups), crossJointPairsPerPose=len(a), intersections=0,
                minHoofHeightMm=float(floor))


def audit(kit, clip):
    parts, q, transforms = decode(kit, clip)

    def pin(name):
        joint, v, _ = parts[name]
        point = (v.min(0)+v.max(0))/2
        return (transforms[joint][:, :3, :3] @ point+transforms[joint][:, :3, 3]).T

    cam = q["Cam"]
    for axle in ("Rear axle", "Front axle"):
        np.testing.assert_allclose(q[axle], -2*cam, atol=.00001)
    np.testing.assert_allclose(cam, np.linspace(0, 2*np.pi, SAMPLES), atol=.00001)
    x, y, _ = pin("Eccentric")
    require(np.max(abs(x-60)) < 12.6, "yoke slot end")
    residual = [y-CY-q["Lift"]]
    _, y, z = pin("Crosspin")
    spans = {}
    for side, sign in (("Near", 1), ("Far", -1)):
        flap = side+" flap"
        angle = q[flap]
        dy, dz = y-FLIGHT, z-sign*24
        residual.append(dy*np.cos(angle)+dz*np.sin(angle))
        radius = np.hypot(dy, dz)
        require(radius.min() > 23.4 and radius.max() < 27.5, flap+" slot end")
        spans[flap] = float(np.degrees(np.ptp(angle)))
        for end, axle in (("Rear", 0), ("Front", 120)):
            prefix = f"{side} {end}"
            leg = prefix+" leg"
            px, py, _ = pin(prefix+" crank")
            dx, dy = px-axle, HIP-py
            angle = np.arctan2(dx[0], dy[0])+q[leg]
            residual.append(dx*np.cos(angle)-dy*np.sin(angle))
            radius = np.hypot(dx, dy)
            require(radius.min() > 49.4 and radius.max() < 84.6, leg+" slot end")
            spans[leg] = float(np.degrees(np.ptp(angle)))
    error = float(np.max(np.abs(residual)))
    require(error < .001, "pin off slot centre")
    require(np.ptp(q["Lift"]) > 23.99 and min(spans.values()) > 29, "short travel")
    return dict(poses=SAMPLES, maxSlotErrorMm=error, travelDeg=spans,
                liftStrokeMm=float(np.ptp(q["Lift"])), camTurns=float(cam[-1]/(2*np.pi)),
                axleTurns=float(q["Rear axle"][-1]/(2*np.pi)), **collisions(kit, parts, transforms))
