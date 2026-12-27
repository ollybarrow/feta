"""Client-side control for a pair of parallel, horizontally offset cameras only."""

from base64 import b64decode
from io import BytesIO
import re

from PIL import Image


def dots(markers):
    with Image.open(BytesIO(b64decode(markers["imageBase64"]))) as bitmap:
        width = bitmap.width
        dark = {divmod(m.start(), width) for m in re.finditer(rb"\0", bitmap.tobytes())}
    centres = []
    while dark:
        group = [dark.pop()]
        for y, x in group:
            for adjacent in ((y-1, x), (y+1, x), (y, x-1), (y, x+1)):
                if adjacent in dark:
                    dark.remove(adjacent)
                    group.append(adjacent)
        centres.append([sum(values)/len(group) + .5 for values in zip(*group)])
    n = markers["rows"]
    if len(centres) != markers["columns"]*n:
        raise ValueError("Unexpected marker count in reference image")
    centres.sort(key=lambda yx: yx[1])
    return [p for i in range(0, len(centres), n) for p in sorted(centres[i:i+n])]


def triangulate(views):
    left, right = views
    x, y, z = left["eye"]
    width = right["eye"][0] - x
    a, b = left["principalPx"][0], right["principalPx"][0]
    c = left["principalPx"][1]
    grid = [[] for _ in range(left["markers"]["rows"])]
    tracks = zip(dots(left["markers"]), dots(right["markers"]), strict=True)
    for k, ((v, u), (q, p)) in enumerate(tracks):
        # Similar triangles give mm per pixel at the measured depth.
        scale = width / ((u-a)-(p-b))
        grid[k % len(grid)].append([x+(u-a)*scale, y+(c-(v+q)/2)*scale,
                                    z-left["focalPx"]*scale])
    return grid
