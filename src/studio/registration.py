"""Render an existing studio model in the pixel coordinates of a supplied photo."""
import json
import math
import tempfile
from pathlib import Path

import bpy
from mathutils import Matrix


def render_registration(config_path, image_path, scene, dest, center, size, world, contact_sheet):
    config = json.loads(Path(config_path).read_text())
    index = config["reference"]
    if type(index) is not int or index < 1:
        raise ValueError("registration.reference is a 1-based reference number")
    img = bpy.data.images.load(str(Path(image_path).resolve()), check_existing=False)
    width, height = img.size
    bpy.data.images.remove(img)
    if min(width, height) < 1:
        raise ValueError("The supplied reference image has no pixels")
    right, up = world(config["right"]).normalized(), world(config["up"]).normalized()
    if min(right.length, up.length) < .99 or abs(right.dot(up)) > .001:
        raise ValueError("registration.right and up must be nonzero and perpendicular")
    outward = right.cross(up).normalized()
    anchor = world(config["world_anchor"])
    x, y = map(float, config["pixel_anchor"])
    scale = float(config["pixels_per_unit"])
    if not all(map(math.isfinite, (x, y, scale))) or scale <= 0:
        raise ValueError("Registration requires finite pixel coordinates and a positive scale")

    # Pixel centers use a top-left origin. The source rectangle determines the
    # view even when an asset falls outside the frame or has a different scale.
    focus = anchor + right * (((width - 1) / 2 - x) / scale) + up * ((y - (height - 1) / 2) / scale)
    focus += outward * (center - focus).dot(outward)
    camera = scene.camera
    camera.data.ortho_scale = max(width, height) / scale
    camera.rotation_euler = Matrix((right, up, outward)).transposed().to_euler()
    camera.location = focus + outward * size * 4

    reduction = min(1, 1200 / max(width, height))
    dims = [max(1, round(n * reduction)) for n in (width, height)]
    scene.render.resolution_x, scene.render.resolution_y = dims
    with tempfile.TemporaryDirectory(dir=dest) as temp:
        model_image = Path(temp) / "orthographic.png"
        scene.render.filepath = str(model_image)
        bpy.ops.render.render(write_still=True)
        panels = [(image_path, f"Supplied reference {index}"), (model_image, "GLB at declared orthographic registration")]
        contact_sheet(panels, dest / "registered.png", *dims)
    return {"reference": index, "reference_dimensions": [width, height],
            "world_anchor": config["world_anchor"], "pixel_anchor": [x, y],
            "right": config["right"], "up": config["up"], "pixels_per_unit": scale}
