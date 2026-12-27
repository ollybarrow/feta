"""Dimensioned section drawings and independent reference geometry, in mm."""

from base64 import b64decode, b64encode
from io import BytesIO
from math import pi, sin

from PIL import Image, ImageOps

from fascia import vanes
from fascia.geometry import mesh
from stereo_survey import surface, VISOR

COLUMNS = 461
SECTIONS = 5


def reference(name, s, t):
    # Broaden both shoulders of the vanes and curl the visor near its lip.
    x, y, z = surface(name, s, t)
    shoulder = sin(2*pi*t)**2
    if name == VISOR:
        return [x, y - 2.5*t*shoulder, z]
    return [x, y, z + 3.5*shoulder]


def drawing(name, station, folder):
    s = station / (SECTIONS-1)
    # Each cut has a fixed world X. Across the image, the vanes run from
    # bottom to top and the visor runs from its mount towards the front.
    along, vertical = (2, 1) if name == VISOR else (1, 2)
    first, last = reference(name, s, 0), reference(name, s, 1)
    right, down = [0]*3, [0]*3
    right[along] = (last[along] - first[along]) / (COLUMNS-1)
    down[vertical] = -.025
    pad = 5
    origin = first.copy()
    origin[along] -= (pad + .5)*right[along]
    origin[vertical] += 2 if name == VISOR else 50
    height = 800 if name == VISOR else 2100
    image = Image.new("L", (COLUMNS + 2*pad, height), 255)
    for i in range(COLUMNS):
        point = reference(name, s, i/(COLUMNS-1))
        y = round((point[vertical] - origin[vertical]) / down[vertical])
        if not 0 < y < height-pad:
            raise ValueError("Clipped section drawing")
        image.paste(0, (pad+i, y, pad+i+1, height-pad))
    encoded = BytesIO()
    image.save(encoded, "PNG")
    raw = encoded.getvalue()
    (folder / f"{name}-{station}.png").write_bytes(raw)
    return dict(origin=origin, right=right, down=down, imageBase64=b64encode(raw).decode())


def sample(section, samples):
    """Control for fit_surface. Register evenly spaced upper-edge samples."""
    image = ImageOps.invert(Image.open(BytesIO(b64decode(section["imageBase64"]))))
    left, _, end, _ = image.getbbox()
    points = []
    for i in range(samples):
        x = left + round((end - left - 1)*i/(samples-1))
        y = image.crop((x, 0, x+1, image.height)).getbbox()[1]
        points.append([o + (x+.5)*r + y*d for o, r, d in
                       zip(section["origin"], section["right"], section["down"], strict=True)])
    return points


def witnesses(names):
    # Probe between section planes, away from both sets of input stations.
    return [dict(name=name, unit="mm", tolerance=.3, points=[
        reference(name, (i+.47)/19, (j+.43)/17)
        for i in range(19) for j in range(17)
    ]) for name in names]


def ideal():
    scene = vanes.seed()
    for part in scene["parts"]:
        name = part["name"]
        if name in vanes.VANES:
            rows = [[reference(name, i/32, j/96) for i in range(33)] for j in range(97)]
            part["shape"] = mesh(rows)
            if name.endswith("L"):
                part["shape"]["indices"].reverse()
    return scene
