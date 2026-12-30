"""Render key poses of the voxel chicken and a contact sheet of them.

    blender -b --factory-startup --python tools/blender/render_chicken_poses.py -- OUTPUT_DIR

The bird keeps the spec's default yaw of 45 degrees; other root channels are not applied.
"""

import json
import math
import struct
import sys
from pathlib import Path

import bpy
import numpy
from mathutils import Quaternion, Vector

MODEL = Path(__file__).resolve().parents[2] / "assets/models/voxel-chicken/model.glb"
FPS = 200
SIZE = 320
COLUMNS = 4
POSES = [
    ("paw_left_0.12", "LeftClick", 0.12),
    ("shake_hard_1.50", "ShakeHard", 1.5),
    ("shake_gentle_1.50", "ShakeGentle", 1.5),
    ("idle_1.00", "Idle", 1.0),
    ("rest_1.50", "Rest", 1.5),
    ("typing_0.12", "Typing", 0.12),
    ("left_click_0.28", "LeftClick", 0.28),
    ("roll_0.50", "Roll", 0.5),
]


def main():
    output = Path(sys.argv[sys.argv.index("--") + 1])
    output.mkdir(parents=True, exist_ok=True)
    bpy.ops.wm.read_factory_settings(use_empty=True)
    scene = bpy.context.scene
    scene.render.fps = FPS
    bpy.ops.import_scene.gltf(filepath=str(MODEL))
    objects = {obj.name: obj for obj in scene.objects}
    # The importer leaves the objects posed by the first clip, so read rest from the file.
    data = MODEL.read_bytes()
    document = json.loads(data[20:20 + struct.unpack_from("<I", data, 12)[0]])
    rest = {}
    for node in document["nodes"]:
        x, y, z = node.get("translation", (0, 0, 0))
        rest[node["name"]] = (Vector((x, -z, y)), Quaternion(), Vector((1, 1, 1)))

    # The renderer pitches the model by 15 degrees; tilt the camera instead.
    pitch = math.radians(15)
    camera = bpy.data.objects.new("camera", bpy.data.cameras.new("camera"))
    camera.data.type = "ORTHO"
    camera.data.ortho_scale = 160 / 190.5
    camera.rotation_euler = (math.pi / 2 - pitch, 0, 0)
    camera.location = Vector((0, -math.cos(pitch), math.sin(pitch))) * 3 + Vector((0, 0, 0.255))
    sun = bpy.data.objects.new("sun", bpy.data.lights.new("sun", "SUN"))
    sun.data.energy = 2.5
    sun.rotation_euler = (math.radians(45), 0, math.radians(-30))
    world = bpy.data.worlds.new("world")
    world.use_nodes = True
    background = world.node_tree.nodes["Background"]
    background.inputs["Color"].default_value = (0.18, 0.22, 0.3, 1)
    background.inputs["Strength"].default_value = 1.5
    scene.collection.objects.link(camera)
    scene.collection.objects.link(sun)
    scene.camera = camera
    scene.world = world
    scene.render.engine = "CYCLES"
    scene.cycles.samples = 16
    scene.render.resolution_x = scene.render.resolution_y = SIZE
    scene.view_settings.view_transform = "Standard"

    rows = math.ceil(len(POSES) / COLUMNS)
    sheet = numpy.zeros((rows * SIZE, COLUMNS * SIZE, 4), dtype=numpy.float32)
    for index, (label, clip, time) in enumerate(POSES):
        action = bpy.data.actions[clip]
        for name, obj in objects.items():
            obj.animation_data_clear()
            obj.location, obj.rotation_quaternion, obj.scale = rest[name]
            slot = next((s for s in action.slots if s.name_display == name), None)
            if slot:
                data = obj.animation_data_create()
                data.action = action
                data.action_slot = slot
        root = objects["Chicken"]
        root.rotation_mode = "QUATERNION"
        root.rotation_quaternion = Quaternion((0, 0, 1), math.radians(45))
        scene.frame_set(round(time * FPS))
        scene.render.filepath = str(output / f"{label}.png")
        bpy.ops.render.render(write_still=True)

        image = bpy.data.images.load(scene.render.filepath)
        pixels = numpy.empty(SIZE * SIZE * 4, dtype=numpy.float32)
        image.pixels.foreach_get(pixels)
        # Blender images start at the bottom row.
        row = rows - 1 - index // COLUMNS
        column = index % COLUMNS
        sheet[row * SIZE:(row + 1) * SIZE, column * SIZE:(column + 1) * SIZE] = pixels.reshape(
            SIZE, SIZE, 4
        )

    contact = bpy.data.images.new("contact", COLUMNS * SIZE, rows * SIZE, alpha=True)
    contact.pixels.foreach_set(sheet.ravel())
    contact.filepath_raw = str(output / "contact_sheet.png")
    contact.file_format = "PNG"
    contact.save()


main()
