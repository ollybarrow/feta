"""Render additional author-selected focal assemblies from frozen camera descriptors."""
import json
from pathlib import Path

import bpy
from mathutils import Matrix


def render_focals(spec, scene, dest, size, world, contact_sheet):
    views = json.loads(Path(spec).read_text())
    panels = []
    camera = scene.camera
    for index, view in enumerate(views, 1):
        focus = world(view["target"])
        toward = world(view["toward_camera"]).normalized()
        right = world(view["up"]).cross(toward).normalized()
        vertical = toward.cross(right).normalized()
        camera.data.ortho_scale = view["width"]
        camera.rotation_euler = Matrix((right, vertical, toward)).transposed().to_euler()
        camera.location = focus + toward * size * 4
        output = dest / f"focal-{index:02}.png"
        scene.render.filepath = str(output)
        bpy.ops.render.render(write_still=True)
        panels.append((output, view["label"]))
    contact_sheet(panels, dest / "focal.png", 800, 480)
    return views
