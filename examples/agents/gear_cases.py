"""Independent drawings and a client-side spur pair layout for the MCP benchmark."""

import math


PINS = ["Input pin", "Output pin"]
FIXED = ["Base", *PINS]
GEARS = ["Driver", "Follower"]


def layout(winch):
    return [(0, 0), (30, 40) if winch else (60, 0)]


def seed(winch):
    centers = layout(winch)
    parts = []
    for name, (x, y) in zip(PINS, centers):
        shaft = dict(type="profile_extrusion", plane="xy", origin=[x, y, -6], distance=12,
                     tolerance=0.01, profile=dict(type="circle", radius=4))
        parts.append(dict(name=name, color="#526173", shape=shaft))
    (x, y), size = ((19, 25), [102, 110]) if winch else ((35, 0), [152, 104])
    foot = dict(type="profile_extrusion", plane="xy", origin=[x, y, -10], distance=4,
                tolerance=0.01, profile=dict(type="rectangle", size=size, radius=12))
    parts.append(dict(name="Base", color="#E7E2D6", shape=foot))
    return dict(version=1, unit="mm", name="Winch" if winch else "Pull toy", parts=parts)


def intent(scene, teeth, revise):
    a, b = teeth
    task = "Change the gears" if revise else "Fit gears"
    text = (f"{task} on these pins for a {b / a:g} to 1 reduction. Drive from this pin "
            f"with {a} teeth. Keep the base and both pins fixed. Use a 6 mm face, "
            "0.2 mm radial bore clearance and 0.2 mm circular backlash.")
    return dict(scene=scene["name"], part=PINS[0], pointM=[0, 0, 0.006], pointSource="pickedSurface",
                instruction=text, lockParts=FIXED, targets=GEARS)


def drawing(centers, teeth):
    # Check the exported side walls at every tip and root valley halfway up
    # the face. Their locations do not depend on the involute discretization.
    dx, dy = centers[1]
    bearing = math.atan2(dy, dx)
    checks = []
    for i, ((x, y), name, n) in enumerate(zip(centers, GEARS, teeth)):
        points = []
        for j in range(2 * n):
            angle = bearing + i * math.pi + j * math.pi / n
            radius = n + (2 if j % 2 == i else -2.5)  # module 2 mm in all drawings
            points.append([x + radius * math.cos(angle), y + radius * math.sin(angle), 0])
        checks.append(dict(name=name, points=points, unit="mm", tolerance=0.01))
    return checks


def control(call, centers, teeth, replace):
    a, b = teeth
    module = 2 * math.dist(*centers) / (a + b)
    calc = call("mech_spur_pair", dict(moduleMm=module, driverTeeth=a, drivenTeeth=b,
                driverRpm=60, inputTorqueNm=0.1, pressureAngleDeg=20))
    if not math.isclose(calc["centerDistanceMm"], math.dist(*centers)):
        raise ValueError("Calculator spacing does not match the pinned frame")
    steps = []
    bearing = math.atan2(centers[1][1], centers[1][0])
    for i, (name, count, center) in enumerate(zip(GEARS, teeth, centers)):
        # Allow 10 microns for chord and packing error. The old profile has
        # no lash parameter. Rotate it to give this layout its best chance.
        profile = call("profile_involute_gear", dict(teeth=count, module_mm=module,
                       bore_mm=8.42, origin_mm=[*center, -3]))
        sketch = profile["feature"]["resolved"]
        phase = bearing + i * (math.pi + math.pi / count)
        c, s = math.cos(phase), math.sin(phase)
        points = sketch["profile"]["points_mm"]
        sketch["profile"]["points_mm"] = [[c * x - s * y, s * x + c * y] for x, y in points]
        args = dict(name=name, sketch=sketch, distance_mm=6, tolerance_mm=0.005)
        steps.append(dict(op="extrude_profile", args=args, replace=replace))
    return steps


def cycle(centers, teeth):
    # One tooth pitch at 16 Hz, including both endpoints.
    a, b = teeth
    joints = [dict(id=key, kind="hinge", parts=[name], axis=[0, 0, 1], pivot=[x / 1000, y / 1000, 0])
              for key, name, (x, y) in zip(("input", "output"), GEARS, centers)]
    joints[0]["keys"] = [[0, 0], [1, 360 / a]]
    joints[1]["drive"] = dict(joint="input", ratio=-a / b)
    check = dict(kind="clearance", a=GEARS[:1], b=GEARS[1:], min=0.00005, probe=0.0005)
    return dict(name="One tooth interval", duration=1, fps=16, joints=joints, checks=[check])
