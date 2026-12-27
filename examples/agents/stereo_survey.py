"""Create synthetic, isolated dot surveys for two independent assemblies."""

from base64 import b64encode
from io import BytesIO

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


def image(name, eye, focal, centre):
    # Pinhole projections looking along -Z. Pixel (0, 0) is centred at (.5, .5).
    bitmap = Image.new("L", SIZE, 255)
    for row in range(5):
        for col in range(5):
            x, y, z = surface(name, col/4, row/4)
            scale = focal / (eye[2] - z)
            u = centre[0] + (x-eye[0])*scale
            v = centre[1] - (y-eye[1])*scale
            if not (6 < u < SIZE[0]-6 and 6 < v < SIZE[1]-6):
                raise ValueError("Survey marker outside the crop")
            for j in range(int(v)-5, int(v)+6):
                for i in range(int(u)-5, int(u)+6):
                    if (i+.5-u)**2 + (j+.5-v)**2 <= 25:
                        bitmap.putpixel((i, j), 0)
    encoded = BytesIO()
    bitmap.save(encoded, "PNG")
    return encoded.getvalue()


def survey(name, folder):
    # Each view is cropped to one part. The full sensor's principal point
    # can lie outside that crop. Calibration uses millimetres throughout.
    if name == VISOR:
        x, y, z, pitch = 0, 29, 40, 11
    else:
        x = -770 if name.endswith("L") else 770
        y, z, pitch = 107 + 37*(int(name.split()[2])-1), -120, 6
    views = []
    for label, offset in [("left", -500), ("right", 500)]:
        eye = [x+offset, y, z+1600]
        principal = [SIZE[0]/2 + pitch*offset, SIZE[1]/2]
        focal = 1600*pitch
        raw = image(name, eye, focal, principal)
        (folder / f"{name}-{label}.png").write_bytes(raw)
        marks = dict(rows=5, columns=5, order="columns", imageBase64=b64encode(raw).decode("ascii"))
        views.append(dict(eye=eye, target=[eye[0], y, z], up=[0, 1, 0],
                          focalPx=focal, principalPx=principal, markers=marks))
    return views
