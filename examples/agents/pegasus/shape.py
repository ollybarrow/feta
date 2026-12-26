"""Small named wooden blanks and turned fittings, all dimensions in mm."""
from math import cos, sin, pi, radians, dist, sqrt


def part(name, color, shape):
    return dict(name=name, color=color, unit="mm", shape=shape)


def plate(name, color, profile, origin, depth, holes=()):
    return part(name, color, dict(type="profile_extrusion", plane="xy", origin=origin,
                                  profile=profile, distance=depth, holes=holes, tolerance=.03))


def disc(name, color, x, y, z, radius, depth, bore=0):
    holes = [dict(type="circle", radius=bore)] if bore else []
    return plate(name, color, dict(type="circle", radius=radius), [x, y, z-depth/2], depth, holes)


def slab(name, color, points, z, depth, smooth=2):
    for _ in range(smooth):
        points = [[a + (b-a)*t for a, b in zip(p, q)]
                  for p, q in zip(points, points[1:] + points[:1]) for t in (.25, .75)]
    return plate(name, color, dict(type="polygon", points=points), [0, 0, z-depth/2], depth)


def oval(name, color, x, y, z, rx, ry, depth, angle=0):
    c, s = cos(radians(angle)), sin(radians(angle))
    pts = [(rx*cos(i*pi/20), ry*sin(i*pi/20)) for i in range(40)]
    return slab(name, color, [(x+c*a-s*b, y+s*a+c*b) for a, b in pts], z, depth, 0)


def turned(name, color, rings, start, end):
    # Each row runs counterclockwise looking back along the spindle.
    n = len(rings[0])
    vertices = [p for ring in rings for p in ring] + [start, end]
    k = len(vertices)-2
    indices = []
    for i in range(n):
        j = (i+1) % n
        indices.extend([k, j, i, k+1, k-n+i, k-n+j])
        for base in range(0, k-n, n):
            a, b = i+base, j+base
            indices.extend([a, b, b+n, a, b+n, a+n])
    return part(name, color, dict(type="mesh", positions=vertices, indices=indices))


def ball(name, color, x, y, z, rx, ry, rz):
    rings = []
    for j in range(1, 12):
        r, h = sin(j*pi/12), -cos(j*pi/12)
        rings.append([[x+rx*r*cos(i*pi/12), y+ry*r*sin(i*pi/12), z+rz*h] for i in range(24)])
    return turned(name, color, rings, [x, y, z-rz], [x, y, z+rz])


def taper(name, color, start, end, r1, r2):
    a, b, c = [(y-x)/dist(start, end) for x, y in zip(start, end)]
    length = sqrt(a*a+b*b)
    u = [-b/length, a/length, 0] if length else [1, 0, 0]
    v = [-c*u[1], c*u[0], a*u[1]-b*u[0]]
    rings = []
    for center, r in [(start, r1), (end, r2)]:
        rings.append([[o+r*(i*cos(t*pi/16)+j*sin(t*pi/16)) for o, i, j in zip(center, u, v)]
                      for t in range(32)])
    return turned(name, color, rings, start, end)
