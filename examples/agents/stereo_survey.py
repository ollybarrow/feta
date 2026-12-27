"""Create synthetic, isolated dot surveys for two independent assemblies."""

from base64 import b64encode
from io import BytesIO
from math import cos, radians, sin

from PIL import Image

import calibrate
import display_case
import intake_twist
from fascia import vanes
from fascia.geometry import point

PROFILE = dict(noseMm=7.35, twistMm=1.7)
VISOR = "Sun visor"
SIZE = 2048, 320


def visor(s, t, revised):
    # Both designs meet the front of the meter at y=36 mm.
    u = 2*s - 1
    crown = (1-u*u) if revised else 0
    reach = 23 + 12*crown
    return [74*u, 36 - t*(12 - 7*crown) - 2*t*t, 23.5 + reach*t]


def initialize(call, case):
    if case == "caldera":
        revision = call("load", dict(scene=vanes.seed(), ifRevision=0))["revision"]
        picked = point(769, 93, -6)  # Centre station on the old first right vane.
        intent = ("Match this intake vane and the other seven to their calibrated dot surveys. "
                  "Keep the lights, grille and all other parts fixed.")
        return revision, vanes.VANES, picked, intent, None

    design = display_case.design()
    design["scene"] = dict(version=1, name="Lumen meter", parts=[])
    grid = [[visor(i/4, j/4, False) for i in range(5)] for j in range(5)]
    args = dict(name=VISOR, unit="mm", grid=grid, tolerance=.3, flip=True)
    design["steps"].extend([dict(op="fit_surface", args=args),
                            display_case.style([VISOR], "#208883", .33)])
    # Replace the bare meter's overall size check to include its projecting visor.
    design["checks"][0]["args"]["expectedSize"][2] = 46.5
    revision = calibrate.apply(call, design, 0)["revision"]
    intent = ("Bend this sun visor to match the two calibrated views. "
              "Keep the display, case and mounting posts fixed.")
    return revision, [VISOR], visor(.5, .5, False), intent, design


def surface(name, s, t):
    if name == VISOR:
        return visor(s, t, True)
    return intake_twist.position(name, s, t, PROFILE)


def witnesses(names):
    # Evaluate the unrounded target between stations after the fit is committed.
    return [dict(name=name, unit="mm", tolerance=.3, points=[
        surface(name, (i+.47)/19, (j+.43)/17)
        for i in range(19) for j in range(17)
    ]) for name in names]


def image(name, eye, focal, centre, *, size=SIZE, angle=0, hidden=None):
    # Pinhole projections looking along -Z. Pixel (0, 0) is centred at (.5, .5).
    bitmap = Image.new("L", size, 255)
    c, s = cos(angle), sin(angle)
    for row in range(5):
        for col in range(5):
            if col == hidden:
                continue
            x, y, z = surface(name, col/4, row/4)
            scale = focal / (eye[2] - z)
            dx, dy = x-eye[0], y-eye[1]
            u = centre[0] + (c*dx+s*dy)*scale
            v = centre[1] + (s*dx-c*dy)*scale
            if not (6 < u < size[0]-6 and 6 < v < size[1]-6):
                raise ValueError("Survey marker outside the crop")
            for j in range(int(v)-5, int(v)+6):
                for i in range(int(u)-5, int(u)+6):
                    if (i+.5-u)**2 + (j+.5-v)**2 <= 25:
                        bitmap.putpixel((i, j), 0)
    encoded = BytesIO()
    bitmap.save(encoded, "PNG")
    return encoded.getvalue()


def capture(name, folder, label, offset, *, rise=0, roll=0, size=SIZE, hidden=None, order="columns"):
    # Each view is cropped to one part. The full sensor's principal point
    # can lie outside that crop. Calibration uses millimetres throughout.
    if name == VISOR:
        x, y, z, pitch = 0, 29, 40, 11
    else:
        x = -770 if name.endswith("L") else 770
        y, z, pitch = 107 + 37*(int(name.split()[2])-1), -120, 6
    eye = [x+offset, y+rise, z+1600]
    focal = 1600*pitch
    angle = radians(roll)
    c, s = cos(angle), sin(angle)
    principal = [size[0]/2 + pitch*(offset*c+rise*s), size[1]/2 + pitch*(offset*s-rise*c)]
    raw = image(name, eye, focal, principal, size=size, angle=angle, hidden=hidden)
    (folder / f"{name}-{label}.png").write_bytes(raw)
    marks = dict(rows=5, columns=5, order=order, imageBase64=b64encode(raw).decode("ascii"))
    up = [-s, c, 0] if roll else [0, 1, 0]
    return dict(eye=eye, target=[eye[0], eye[1], z], up=up,
                focalPx=focal, principalPx=principal, markers=marks)


def survey(name, folder):
    return [capture(name, folder, "left", -500), capture(name, folder, "right", 500)]
