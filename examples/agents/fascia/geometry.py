"""Build a wrapped front clip from stations in a flat design drawing (mm)."""
from math import cos, pi, sin


def point(x, y, z):
    # Sweep the face back towards the wheel arches. Positive Z faces the road.
    u = x / 1000
    return [1120*u - 190*u**3, y + 22*u*u, z - 170*u*u]


def mesh(rows, loop=False):
    """Triangulate between rows. An optional seam joins the last and first columns."""
    n = len(rows[0])
    faces = []
    for j in range(len(rows)-1):
        for i in range(n if loop else n-1):
            a, b = j*n+i, j*n+(i+1) % n
            faces.extend([a, b, b+n, a, b+n, a+n])
    return dict(type="mesh", positions=[p for row in rows for p in row], indices=faces)


def strip(left, right, profile, spans=40):
    """Extrude a section ordered from bottom to top around the nose."""
    return mesh([[point(left + (right-left)*i/spans, y, z) for i in range(spans+1)]
                 for y, z in profile])


def rim(x, y, w, h, radius, z, taper=0, square=False, spans=None):
    """Counterclockwise opening. Corresponding stations line up across bevels."""
    row = []
    for k, (sx, sy) in enumerate([(1, 1), (-1, 1), (-1, -1), (1, -1)]):
        for i in range(9):
            a = pi/2 * (k+i/8)
            dx, dy = cos(a), sin(a)
            f = radius/max(abs(dx), abs(dy)) if square else radius
            row.append([sx*(w-radius) + dx*f, sy*(h-radius) + dy*f])
        count = (spans or max(1, round(2*(w-radius)/28))) if sx == sy else 3
        for i in range(1, count):
            t = 1-2*i/count
            row.append([t*sx*(w-radius), sy*h] if sx == sy else [sx*w, t*sy*(h-radius)])
    return [point(x + dx*(1+taper*dy), y+dy, z) for dx, dy in row]


def surround(x, y, w, h, radius, steps, taper=0):
    """Closed paths swept through successive (outset, depth) pairs."""
    return mesh([rim(x, y, w+d, h+d, radius+d, z, taper) for d, z in steps], True)


def barrel(x, y, profile, n=36):
    """Surface of revolution from a sequence of (radius, depth) pairs."""
    row = [(cos(2*pi*i/n), sin(2*pi*i/n)) for i in range(n)]
    return mesh([[point(x+r*a, y+r*b, z) for a, b in row] for r, z in profile], True)


def plate(x, y, w, h, radius, z):
    """Flat centre with a radiused perimeter, curved in plan."""
    rows = []
    for i in range(-8, 9):
        t = pi/2 * (abs(i)-1)/7 if i else 0
        dx = w-radius + radius*cos(t)
        dy = h-radius + radius*sin(t)
        steps = max(4, round(w/12))
        rows.append([point(x + dx*(2*j/steps-1), y + (dy if i>0 else -dy if i<0 else 0), z)
                     for j in range(steps+1)])
    return mesh(rows)


def mirror(shape):
    """Reflect the outer duct, reversing winding to preserve the exterior."""
    return dict(type="mesh", positions=[[-x, y, z] for x, y, z in shape["positions"]],
                indices=shape["indices"][::-1])
