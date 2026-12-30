import math
import os
import shutil

import bpy
from mathutils import Vector


ASSET_DIR = os.path.dirname(os.path.abspath(__file__))
MODEL = os.path.join(ASSET_DIR, "model.glb")
OUTPUT_DIR = os.path.join(ASSET_DIR, "previews")
ALL_CLIPS = (
    "Idle",
    "Move",
    "Walk",
    "Flap",
    "Sit",
    "LieDown",
    "Rest",
    "Wake",
    "LeftClick",
    "RightClick",
    "MiddleClick",
    "ShakeHard",
    "ShakeGentle",
    "ScrollUp",
    "ScrollDown",
    "Volume",
    "Load",
    "Drag",
    "Stretch",
    "Meow",
    "Roll",
    "Hiss",
    "Confuse",
)
requested_clips = os.environ.get("CATCURSOR_PREVIEW_CLIPS")
CLIPS = tuple(requested_clips.split(",")) if requested_clips else ALL_CLIPS
if any(name not in ALL_CLIPS for name in CLIPS):
    raise ValueError(f"Unknown requested clip(s): {requested_clips}")
LOOP_PHASES = {
    "Idle": 0.25,
    "Move": 0.25,
    "Walk": 0.125,
    "Flap": 0.125,
    "Rest": 0.25,
    "ShakeHard": 0.125,
    "ShakeGentle": 0.25,
    "Drag": 0.25,
}
MESH_NAMES = {"Body", "Head", "Wing_L", "Wing_R", "Leg_L", "Leg_R"}

if not requested_clips and os.path.isdir(OUTPUT_DIR):
    shutil.rmtree(OUTPUT_DIR)
os.makedirs(OUTPUT_DIR, exist_ok=True)

bpy.ops.wm.read_factory_settings(use_empty=True)
bpy.ops.import_scene.gltf(filepath=MODEL)

scene = bpy.context.scene
scene.render.engine = "BLENDER_EEVEE"
scene.render.resolution_x = 320
scene.render.resolution_y = 320
scene.render.resolution_percentage = 100
scene.render.image_settings.file_format = "PNG"
scene.render.film_transparent = True
scene.render.filepath = os.path.join(OUTPUT_DIR, "frame")
camera = scene.objects.get("Camera")
if camera is None:
    camera_data = bpy.data.cameras.new("Preview Camera")
    camera = bpy.data.objects.new("Camera", camera_data)
    scene.collection.objects.link(camera)
scene.camera = camera
camera.data.type = "ORTHO"
camera.data.ortho_scale = 0.84
camera.data.lens = 55
camera.data.clip_start = 0.01
camera.data.clip_end = 10.0

world = bpy.data.worlds.new("Preview World")
scene.world = world
world.use_nodes = True
world.node_tree.nodes["Background"].inputs["Color"].default_value = (0.08, 0.10, 0.16, 1.0)
world.node_tree.nodes["Background"].inputs["Strength"].default_value = 0.5

mesh_objects = [
    obj for obj in bpy.context.scene.objects
    if obj.type == "MESH" and obj.name in MESH_NAMES
]
rest_transforms = {
    obj.name: (
        obj.location.copy(),
        obj.rotation_mode,
        obj.rotation_euler.copy(),
        obj.rotation_quaternion.copy(),
        obj.scale.copy(),
    )
    for obj in mesh_objects
}


def reset_mesh_animation(obj):
    obj.animation_data_clear()
    location, rotation_mode, rotation_euler, rotation_quaternion, scale = rest_transforms[obj.name]
    obj.location = location
    obj.rotation_mode = rotation_mode
    obj.rotation_euler = rotation_euler
    obj.rotation_quaternion = rotation_quaternion
    obj.scale = scale


def assign_action(obj, action):
    obj.animation_data_create()
    obj.animation_data.action = action
    slots = getattr(action, "slots", None)
    if slots:
        # The glTF importer stores each object's tracks in its own action slot.
        slot = next((slot for slot in slots if slot.name_display == obj.name), None)
        if slot is None:
            obj.animation_data_clear()
            return
        obj.animation_data.action_slot = slot

camera.location = (0.0, -2.0, 0.255)
target = (0.0, 0.0, 0.255)
camera.rotation_euler = (math.pi / 2.0, 0.0, 0.0)

sun_data = bpy.data.lights.new("Preview Sun", "SUN")
sun_data.energy = 3.0
sun = bpy.data.objects.new("Preview Sun", sun_data)
sun.rotation_euler = (0.9, 0.0, 0.6)
scene.collection.objects.link(sun)

view_dir = os.path.join(OUTPUT_DIR, "views")
os.makedirs(view_dir, exist_ok=True)

def render_view(filename, location, look_at=target):
    camera.location = location
    direction = Vector(look_at) - camera.location
    camera.rotation_euler = direction.to_track_quat("-Z", "Y").to_euler()
    scene.frame_set(0)
    scene.render.filepath = os.path.join(view_dir, filename)
    bpy.ops.render.render(write_still=True)


render_view("front.png", (0.0, -2.0, 0.255))
render_view("side.png", (2.0, 0.0, 0.255))

for action_name in CLIPS:
    action = bpy.data.actions.get(action_name)
    if action is None:
        raise RuntimeError(f"Missing animation action: {action_name}")

    frames_dir = os.path.join(OUTPUT_DIR, action_name)
    if requested_clips and os.path.isdir(frames_dir):
        shutil.rmtree(frames_dir)
    os.makedirs(frames_dir, exist_ok=True)
    for obj in mesh_objects:
        reset_mesh_animation(obj)
        assign_action(obj, action)
    scene.frame_set(0)

    camera.location = (0.0, -2.0, 0.255)
    camera.rotation_euler = (Vector(target) - camera.location).to_track_quat("-Z", "Y").to_euler()
    first, last = action.frame_range
    frame_values = list(range(math.floor(first), math.floor(last) + 1))
    if not frame_values or frame_values[0] != first:
        frame_values.insert(0, first)
    if last > frame_values[-1]:
        frame_values.append(last)

    for index, frame in enumerate(frame_values):
        whole = math.floor(frame)
        scene.frame_set(whole, subframe=frame - whole)
        scene.render.filepath = os.path.join(frames_dir, f"{index:03d}.png")
        bpy.ops.render.render(write_still=True)

    # A side-on peak/representative view makes leg and wing pivot problems
    # visible even when the front view hides depth motion.
    sample = first + (last - first) * LOOP_PHASES.get(action_name, 0.5)
    whole = math.floor(sample)
    scene.frame_set(whole, subframe=sample - whole)
    camera.location = (2.0, 0.0, 0.255)
    camera.rotation_euler = (Vector(target) - camera.location).to_track_quat("-Z", "Y").to_euler()
    scene.render.filepath = os.path.join(view_dir, f"{action_name}_side.png")
    bpy.ops.render.render(write_still=True)

    for obj in mesh_objects:
        reset_mesh_animation(obj)
    print("Rendered:", action_name)

print(f"Rendered front, side, and {len(CLIPS)} animation clip(s) to {OUTPUT_DIR}")
