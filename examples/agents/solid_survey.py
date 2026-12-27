"""Filled section references and off-grid checks for both faces, in mm."""

from base64 import b64encode
from io import BytesIO

from PIL import Image

from fascia import vanes
from stereo_survey import surface, VISOR

COLUMNS = 231
STATIONS = 5
PITCH = .025


def faces(name, s, t):
    x, y, z = surface(name, s, t)
    if name == VISOR:
        # Level out at the lip to avoid an acute lower corner.
        drop = 36 - surface(name, s, 1)[1]
        y = 36 - drop * (t + t*t*(1-t))
        return [x, y, z], [x, y + 5 - 3*t, z]
    # Give the rear recess broad lands at the edges and fill it in at
    # the outboard end. All depths here are axial, not normal offsets.
    base = surface(name, s, 0)[2] - 10
    rise = surface(name, s, .5)[2] - 22 - 6*s - base
    rear = base + rise * (1-s*s) * (4*t*(1-t))**4
    return [x, y, z], [x, y, rear]


def drawing(name, station, folder):
    s = station / (STATIONS - 1)
    visor = name == VISOR
    along, vertical = (2, 1) if visor else (1, 2)
    start, end = surface(name, s, 0), surface(name, s, 1)
    right, down = [0]*3, [0]*3
    right[along] = (end[along] - start[along]) / (COLUMNS - 1)
    down[vertical] = -PITCH
    pad = 5
    origin = start.copy()
    origin[along] -= (pad + .5)*right[along]
    origin[vertical] += 6 if visor else 48
    height = 900 if visor else 2400
    image = Image.new("L", (COLUMNS + 2*pad, height), 255)
    for i in range(COLUMNS):
        pair = faces(name, s, i / (COLUMNS - 1))
        top, bottom = sorted(round((origin[vertical] - p[vertical])/PITCH) for p in pair)
        if not 0 < top < bottom < height:
            raise ValueError("Empty or clipped section")
        image.paste(0, (pad+i, top, pad+i+1, bottom))
    encoded = BytesIO()
    image.save(encoded, "PNG")
    raw = encoded.getvalue()
    (folder / f"{name}-{station}.png").write_bytes(raw)
    return dict(origin=origin, right=right, down=down, imageBase64=b64encode(raw).decode())


def witnesses(names, face):
    # Probe between station planes and pixel columns. Neither face's
    # verification points are supplied to the fitting operation.
    return [dict(name=name, unit="mm", tolerance=.3, points=[
        faces(name, (i+.47)/19, (j+.43)/17)[face]
        for i in range(19) for j in range(17)
    ]) for name in names]


def ideal():
    """Dense capped reference for the right intake camera comparison."""
    scene = vanes.seed()
    for part in scene["parts"]:
        name = part["name"]
        if name not in vanes.VANES:
            continue
        rings = []
        for i in range(33):
            front, back = zip(*(faces(name, i/32, j/96) for j in range(97)))
            ring = [*front, *reversed(back)]
            # Up the front, down the back winds towards negative world X.
            rings.append(ring[::-1] if name.endswith(" R") else ring)
        part["shape"] = dict(type="section_loft", sections=rings)
    return scene
