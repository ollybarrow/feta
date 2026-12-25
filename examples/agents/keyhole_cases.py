"""Two mounting drawings and the client-built keyhole control."""

import math

import display_case

ANCHORS = ["Anchor left", "Anchor right"]
# Fixed seats (X,Y), head radius, shank radius, all millimetres.
DISPLAY = [(-40, 12, 4.5, 2), (40, 12, 4.5, 2)]
RACK = [(-71, 15, 4, 2), (67, 10, 4.75, 2.5)]
GAP = 0.2
OVERLAP = 1.5


def seed(call, drawing):
    if drawing == DISPLAY:
        scene = call("model_recipe", display_case.design())["scene"]
        scene["name"] = "Wall display"
    else:
        board = dict(type="profile_extrusion", origin=[0, 0, 0], plane="xy", distance=.003,
                     profile=dict(type="rectangle", size=[.204, .070], radius=.006), tolerance=.00001)
        scene = dict(version=1, name="Key rack", parts=[dict(name="Back", shape=board, color="#BE814D")])
        for i, x in enumerate([-.060, -.020, .020, .060]):
            peg = dict(type="lathe", origin=[x, -.019, .003], axis=[0, 0, 1], segments=64,
                       profile=[[0, 0], [0, .003], [.013, .003], [.013, .005], [.016, .005], [.016, 0]])
            scene["parts"].append(dict(name=f"Peg {i+1}", shape=peg, color="#E2B553"))
    for name, (x, y, head, shank) in zip(ANCHORS, drawing, strict=True):
        screw = dict(type="lathe", axis=[0, 0, -1], origin=[x/1000, y/1000, .0035], segments=96,
                     profile=[[-.003, 0], [-.003, head/1000], [0, head/1000],
                              [0, shank/1000], [.009, shank/1000], [.009, 0]])
        scene["parts"].append(dict(name=name, shape=screw, color="#8C9399"))
    return scene


def intent(scene, drop, previous):
    locked = [p["name"] for p in scene["parts"] if p["name"] != "Back"]
    instruction = (f"Change the drop on this back to {drop} mm." if previous else
                   f"Hang this back on the two wall screws with a {drop} mm drop.")
    instruction += " Allow 0.2 mm clearance and 1.5 mm head overlap. Keep everything else fixed."
    return dict(scene=scene["name"], part="Back", instruction=instruction, pointSource="pickedSurface",
                pointM=[0, 0, 0], lockParts=locked)


def settings(request, drop, previous):
    carry = [n for n in request["lockParts"] if n not in ANCHORS]
    args = dict(parts=[request["part"]], fromParts=ANCHORS, carry=carry, dropMm=drop,
                clearanceMm=GAP, minOverlapMm=OVERLAP)
    if previous:
        args.update(previous=dict(dropMm=previous, clearanceMm=GAP))
    return args


def control(call, drawing, config, allowance):
    # Reconstruct the approved stock and its existing bores. Reuse one sketch
    # per screw size. The nominal run uses zero chord allowance.
    drop = config["dropMm"]
    panel = config["parts"][0]
    if drawing == DISPLAY:
        profile = display_case.rect(160, 82, 8)
        holes = [dict(type="circle", center_mm=xy, radius_mm=2.2) for xy in display_case.POSTS.values()]
    else:
        profile, holes = display_case.rect(204, 70, 6), []
    sketches = {}
    for x, y, head, shank in drawing:
        if (head, shank) not in sketches:
            dims = dict(head_mm=2*(head+GAP+allowance), neck_mm=2*(shank+GAP+allowance), spacing_mm=drop)
            sketch = call("profile_keyhole", dims)["design"]["features"][0]
            sketches[head, shank] = sketch["profile"]["points_mm"]
        pts = [[x+u, y-drop+v] for u, v in sketches[head, shank]]
        holes.append(dict(type="polygon", points_mm=pts))
    args = dict(name=panel, origin_mm=[0, 0, 0], profile=profile, distance_mm=3, holes=holes, tolerance_mm=.01)
    moving = [panel, *config["carry"]]
    joints = [
        dict(id="approach", kind="slider", axis=[0, 0, 1], ease="smooth", keys=[[0, .010], [1, 0], [2, 0]]),
        dict(id="seat", kind="slider", parent="approach", parts=moving, axis=[0, 1, 0], ease="smooth",
             keys=[[0, drop/1000], [1, drop/1000], [2, 0]])]
    check = dict(kind="clearance", a=moving, b=ANCHORS, min=GAP/1000, probe=.0003)
    motion = dict(name="Hang", duration=2, fps=8, joints=joints, checks=[check])
    return dict(op="extrude_profile", replace=True, args=args), motion


def witnesses(drawing, drop, dy, dz):
    # Compare actual through walls with the ideal circles and straight
    # tangents, independently of the returned sketch and the fitted plan.
    points = []
    checks = []
    for name, (x, y, head, shank) in zip(ANCHORS, drawing, strict=True):
        screw = [[x+r*math.cos(i*math.pi/8), y+r*math.sin(i*math.pi/8), z]
                 for r, z in [(head, 5), (shank, 1.5)] for i in range(16)]
        checks.append(dict(name=name, points=screw, unit="mm", tolerance=.05))
        r, w = head + GAP, shank + GAP
        a = math.acos(w/r)
        for cy, radius, start, sweep in [(y-drop, r, math.pi-a, math.pi+2*a), (y, w, 0, math.pi)]:
            for i in range(32):
                t = start + (i + .5)*sweep/32
                points.append([x+radius*math.cos(t), cy+dy+radius*math.sin(t), 1.5+dz])
        rise = drop - math.sqrt(r*r-w*w)
        for side in (-w, w):
            points.extend([x+side, y+dy-rise*(i+.5)/8, 1.5+dz] for i in range(8))
    if drawing == DISPLAY:
        for x, y, z in display_case.checkpoints(160)[0]["points"]:
            points.append([x, y+dy, z+dz])
    return [dict(name="Back", points=points, unit="mm", tolerance=.05), *checks]
