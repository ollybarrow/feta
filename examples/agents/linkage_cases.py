"""Fixed-frame drawings, an independent dead-centre check and a scalar MCP control."""

import math

import gear_cases
from gear_cases import FIXED, PINS

LINKS = ["Crank", "Rocker", "Rod", "Crank stud", "Rocker stud"]


def seed(winch):
    scene = gear_cases.seed(winch)
    for pin in scene["parts"][:2]:
        pin["shape"]["profile"]["radius"] = 3
    return scene


def intent(scene, swing, revise):
    # On the existing toy the top of the rocker has a 1.79 mm rim around the pivot.
    if revise:
        task = f"Make this rocker swing {swing} degrees per turn. Keep the frame and both pins fixed."
        part, pick = LINKS[1], [0.064, 0, 0.0015]
    else:
        task = (f"Drive a rocker from this pin with {swing} degrees of swing per turn. "
                "Keep the frame and both pins fixed.")
        part, pick = PINS[0], [0, 0, 0.006]
    return dict(scene=scene["name"], instruction=task, part=part, pointM=pick,
                pointSource="pickedSurface", lockParts=FIXED, targets=LINKS)


def lengths(d, swing):
    # The two dead centres put the end of the rocker at distances d +/- r
    # from the input pin (coupler length d). Solve for r given their angle.
    c = d / 2
    lo, hi = 0, c
    for _ in range(60):
        r = (lo + hi) / 2
        a, b = [math.acos((d*d + c*c - l*l) / (2*d*c)) for l in (d+r, d-r)]
        if math.degrees(a-b) < swing:
            lo = r
        else:
            hi = r
    return dict(groundMm=d, rockerMm=c, crankMm=r, couplerMm=d)


def angle(a, b):
    return math.atan2(b[1] - a[1], b[0] - a[0])


def rotate(point, bearing):
    x, y = point
    c, s = math.cos(bearing), math.sin(bearing)
    return [x*c - y*s, x*s + y*c]


def drawings(centers, dims):
    # Independent triangles at rest and at both reversals. Neither the native
    # plan nor the scalar pose calculator supplies any of these witness points.
    a, b = centers
    d, r, c = dims["groundMm"], dims["crankMm"], dims["rockerMm"]
    x = (d*d + (d-r)**2 - c*c) / (2*(d-r))
    rest = [r+x, math.sqrt(d*d - x*x)]
    yield 0, [a, b, rotate([r, 0], angle(a, b)), rotate(rest, angle(a, b))]
    for side in (1, -1):
        length = d + side*r
        x = (length**2 + d*d - c*c) / (2*d)
        y = math.sqrt(length**2 - x*x)
        t = math.atan2(y, x) / math.pi + (side < 0)
        end = rotate([x, y], angle(a, b))
        yield t, [a, b, [side*r*v/length for v in end], end]


def walls(points):
    # All six bores, both studs and both fixed pins. Sample each wall at
    # mid-height to check through holes as well as the axes of rotation.
    a, b, u, v = points

    def ring(center, radius, z=0):
        return [[center[0]+radius*math.cos(i*math.pi/8), center[1]+radius*math.sin(i*math.pi/8), z]
                for i in range(16)]

    samples = [ring(a, 3.21) + ring(u, 2.21), ring(b, 3.21) + ring(v, 2.21),
               ring(u, 2.21, 8) + ring(v, 2.21, 8), ring(u, 2), ring(v, 2), ring(a, 3), ring(b, 3)]
    return [dict(name=name, points=pts, unit="mm", tolerance=0.05)
            for name, pts in zip(LINKS + PINS, samples, strict=True)]


def extrusions(a, b, u, v, replace):
    def circle(center, radius):
        return dict(type="circle", center_mm=center, radius_mm=radius)

    def part(name, z, distance, profile, holes):
        args = dict(name=name, origin_mm=[0, 0, z], distance_mm=distance, profile=profile,
                    holes=holes, tolerance_mm=0.005)
        return dict(op="extrude_profile", args=args, replace=replace)

    for name, (p, q, z, radius) in zip(LINKS[:3], [(a, u, -1.5, 3.21), (b, v, -1.5, 3.21), (u, v, 6.5, 2.21)]):
        profile = dict(type="slot", center_mm=[(i+j)/2 for i, j in zip(p, q)],
                       length_mm=math.dist(p, q)+10, width_mm=10, angle_deg=math.degrees(angle(p, q)))
        yield part(name, z, 3, profile, [circle(p, radius), circle(q, 2.21)])
    for name, p in zip(LINKS[3:], (u, v)):
        yield part(name, -1.5, 11, circle(p, 2), [])


def control(call, centers, dims, replace, revision):
    a, b = centers
    poses = []
    for i in range(241):
        p = call("mech_four_bar", dict(dims, crankDeg=i*1.5, ifRevision=revision))
        poses.append([rotate([p[key+"XMm"], p[key+"YMm"]], angle(a, b)) for key in ("crank", "jointB")])
    u, v = poses[0]
    groups = [LINKS[::3], LINKS[1::3], [LINKS[2]]]
    joints = [dict(id=key, kind="hinge", parts=names, axis=[0, 0, 1], pivot=[x/1000, y/1000, 0], keys=[])
              for key, names, (x, y) in zip(("crank", "rocker", "rod"), groups, [a, b, u])]
    joints[2]["parent"] = "crank"

    def delta(start, end):
        return math.degrees(math.remainder(end - start, math.tau))

    for i, (p, q) in enumerate(poses):
        crank = i * 1.5
        values = [crank, delta(angle(b, v), angle(b, q)), delta(angle(u, v), angle(p, q)) - crank]
        for joint, deg in zip(joints, values):
            joint["keys"].append([i/120, deg])
    check = dict(kind="attachment", a=LINKS[2], b=LINKS[4], anchor=[v[0]/1000, v[1]/1000, 0], max=0.00005)
    motion = dict(name="Full turn", duration=2, fps=120, joints=joints, checks=[check])
    return list(extrusions(a, b, u, v, replace)), motion
