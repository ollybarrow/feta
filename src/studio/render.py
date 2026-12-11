"""Blender's bundled Python: render a finished, self-contained GLB for visual review."""
import argparse
import json
import math
import runpy
import struct
import sys
from pathlib import Path

import blf
import bpy
import imbuf
import numpy as np
from mathutils import Matrix, Vector


def glb_metadata(path):
    with path.open("rb") as file:
        magic, version, size, length, chunk = struct.unpack("<4sIII4s", file.read(20))
        if (magic, version, size, chunk) != (b"glTF", 2, path.stat().st_size, b"JSON"):
            raise ValueError("Expected a binary glTF 2.0 model")
        data = json.loads(file.read(length))
    resources = data.get("buffers", []) + data.get("images", [])
    if any("uri" in item and not item["uri"].startswith("data:") for item in resources):
        raise ValueError("Model must embed buffers and images for portable delivery")
    return data


def world(value):
    x, y, z = value
    result = Vector((float(x), -float(z), float(y)))
    if not all(map(math.isfinite, result)):
        raise ValueError("Camera coordinates must be finite")
    return result


def mesh_points():
    count = triangles = 0
    points = []
    for instance in bpy.context.evaluated_depsgraph_get().object_instances:
        obj = instance.object
        if obj.type != "MESH" or obj.hide_render or not len(obj.data.vertices):
            continue
        mesh = obj.data
        vertices = np.empty(len(mesh.vertices) * 3, dtype=np.float32)
        mesh.vertices.foreach_get("co", vertices)
        transform = np.array(instance.matrix_world)
        points.append(vertices.reshape(-1, 3) @ transform[:3, :3].T + transform[:3, 3])
        mesh.calc_loop_triangles()
        triangles += len(mesh.loop_triangles)
        count += 1
    if not points:
        raise ValueError("No renderable meshes in GLB")
    return np.concatenate(points), count, triangles


def studio_lighting(scene, center, size, side, up, front):
    scene.world = bpy.data.worlds.new("Studio")
    scene.world.use_nodes = True
    nodes, links = scene.world.node_tree.nodes, scene.world.node_tree.links
    illumination = nodes.get("Background")
    illumination.inputs["Color"].default_value = (.69, .77, .89, 1)
    illumination.inputs["Strength"].default_value = .54
    backdrop = nodes.new("ShaderNodeBackground")
    backdrop.inputs["Color"].default_value = (.095, .12, .15, 1)
    mix = nodes.new("ShaderNodeMixShader")
    links.new(nodes.new("ShaderNodeLightPath").outputs["Is Camera Ray"], mix.inputs[0])
    links.new(illumination.outputs[0], mix.inputs[1])
    links.new(backdrop.outputs[0], mix.inputs[2])
    links.new(mix.outputs[0], nodes["World Output"].inputs["Surface"])
    for name, direction, width, power, color in [
        ("Key", side * .65 + front * .65 + up, .83, 53, (1, .93, .84)),
        ("Fill", side * .75 - front * .5 + up * .45, 1.05, 19, (.80, .89, 1)),
        ("Edge", -side * .65 - front * .72 + up * .95, .74, 76, (.90, .95, 1)),
    ]:
        data = bpy.data.lights.new(name, "AREA")
        data.shape, data.size, data.energy, data.color = "DISK", size * width, power * size**2, color
        light = bpy.data.objects.new(name, data)
        scene.collection.objects.link(light)
        light.location = center + size * direction
        light.rotation_euler = (-direction).to_track_quat("-Z", "Y").to_euler()


def contact_sheet(panels, output, width, height):
    band = 32
    columns = min(2, len(panels))
    rows = (len(panels) + columns - 1) // columns
    canvas = np.full((rows * (height + band), columns * width, 4), .10, dtype=np.float32)
    canvas[:, :, 3] = 1
    labels = []
    for i, (path, label) in enumerate(panels):
        source = bpy.data.images.load(str(path))
        source.scale(width, height)
        rgba = np.empty(width * height * 4, dtype=np.float32)
        source.pixels.foreach_get(rgba)
        x, y = i % columns * width, (rows - 1 - i // columns) * (height + band)
        canvas[y:y+height, x:x+width] = rgba.reshape(height, width, 4)
        labels.append((x + 12, y + height + 8, label))
        bpy.data.images.remove(source)
    result = bpy.data.images.new("Contact sheet", canvas.shape[1], canvas.shape[0], float_buffer=True)
    result.pixels.foreach_set(canvas.flatten())
    result.file_format, result.filepath_raw = "PNG", str(output)
    result.save()
    buffer = imbuf.load(result.filepath_raw)
    with blf.bind_imbuf(0, buffer):
        blf.size(0, 19)
        blf.color(0, 1, 1, 1, 1)
        for x, y, label in labels:
            blf.position(0, x, y, 0)
            blf.draw_buffer(0, label)
    imbuf.write(buffer, filepath=result.filepath_raw)


def main(model, dest, camera_file=None, registration=None, focal=None):
    dest = Path(dest).resolve()
    dest.mkdir(parents=True, exist_ok=True)
    meta = glb_metadata(Path(model))
    config = json.loads(Path(camera_file).read_text()) if camera_file else {}
    front = world(config.get("front", [0, 0, 1])).normalized()
    up = world(config.get("up", [0, 1, 0])).normalized()
    if min(front.length, up.length) < .99 or abs(front.dot(up)) > .01:
        raise ValueError("Camera front and up must be nonzero and perpendicular")
    side = up.cross(front).normalized()
    hero = (front * .7 + side * .92 + up * .42).normalized()
    bpy.ops.wm.read_factory_settings(use_empty=True)
    bpy.ops.import_scene.gltf(filepath=str(Path(model).resolve()))
    for obj in bpy.context.scene.objects:
        if obj.type == "LIGHT":
            obj.hide_render = True
    pts, meshes, triangles = mesh_points()
    lo, hi = pts.min(axis=0), pts.max(axis=0)
    center, size = Vector((lo+hi)*.5), float(max(hi-lo))
    if not math.isfinite(size) or size <= 1e-8:
        raise ValueError("Model bounds are empty or nonfinite")
    scene = bpy.context.scene
    scene.render.engine = "CYCLES"
    scene.cycles.samples, scene.cycles.use_denoising = 14, True
    scene.render.resolution_x, scene.render.resolution_y = 1280, 768
    scene.render.resolution_percentage = 100
    scene.render.image_settings.file_format, scene.render.image_settings.color_mode = "PNG", "RGB"
    studio_lighting(scene, center, size, side, up, front)
    lens = bpy.data.cameras.new("Inspection")
    camera = bpy.data.objects.new("Inspection camera", lens)
    scene.collection.objects.link(camera)
    scene.camera, lens.type = camera, "ORTHO"
    lens.clip_start, lens.clip_end = size * .0001, size * 12
    detail = config.get("detail", {})
    directions = {"front": front, "side": side, "hero": hero}
    cameras = {}
    for name in ("hero", "side", "front", "detail"):
        toward = directions[detail.get("view", "hero") if name == "detail" else name]
        right = up.cross(toward).normalized()
        vertical = toward.cross(right).normalized()
        xs, ys = pts @ np.asarray(right), pts @ np.asarray(vertical)
        focus = center + right * ((xs.min()+xs.max())/2-center.dot(right))
        focus += vertical * ((ys.min()+ys.max())/2-center.dot(vertical))
        width = float(max(np.ptp(xs), np.ptp(ys)*5/3) * 1.11)
        if name == "detail":
            focus = world(detail["target"]) if "target" in detail else center + front * float(np.ptp(pts @ np.asarray(front))) * .32
            width = float(detail.get("width", size * .42))
        if not math.isfinite(width) or width <= 0:
            raise ValueError("Camera framing width must be finite and positive")
        lens.ortho_scale, camera.location = width, focus + toward * size * 4
        camera.rotation_euler = Matrix([right, vertical, toward]).transposed().to_euler()
        scene.render.filepath = str(dest / (name + ".png"))
        bpy.ops.render.render(write_still=True)
        cameras[name] = {"width": width, "target_gltf": [focus.x, focus.z, -focus.y],
                         "toward_camera_gltf": [toward.x, toward.z, -toward.y]}
    panels = [(dest / (name + ".png"), label) for name, label in
              [("hero", "Three-quarter"), ("side", "Side"), ("front", "Front"), ("detail", "Detail")]]
    contact_sheet(panels, dest / "board.png", 640, 384)
    if focal:
        helper = runpy.run_path(str(Path(__file__).with_name("focal.py")))
        cameras["focal_views"] = helper["render_focals"](focal, scene, dest, size, world, contact_sheet)
    if registration:
        helper = runpy.run_path(str(Path(__file__).with_name("registration.py")))
        cameras["registered"] = helper["render_registration"](
            *registration, scene, dest, center, size, world, contact_sheet)
    stats = {"mesh_objects": meshes, "triangles": triangles, "materials": len(meta.get("materials", [])),
             "embedded_images": len(meta.get("images", [])), "cameras": cameras}
    (dest / "inspection.json").write_text(json.dumps(stats, indent=2) + "\n")


parser = argparse.ArgumentParser()
parser.add_argument("model")
parser.add_argument("dest")
parser.add_argument("camera_file", nargs="?")
parser.add_argument("--focal", metavar="FROZEN_VIEWS_JSON")
parser.add_argument("--registration", nargs=2, metavar=("CAMERA_JSON", "REFERENCE_IMAGE"))
main(**vars(parser.parse_args(sys.argv[sys.argv.index("--") + 1:])))
