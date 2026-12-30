"""Rebuild the voxel chicken animations from the model's canonical rest pose.

Run with: blender -b --factory-startup --python add_animation_clips.py

The GLB is imported as the source of mesh geometry, but neither its imported
animation data nor its node transforms are used as animation baselines. This
makes the export idempotent even when model.glb is the previous output.
Animation channels use LINEAR interpolation at 24 fps for the runtime loader.
"""

import math
import json
import os
import struct

import bpy


ASSET_DIR = os.path.dirname(os.path.abspath(__file__))
SOURCE = os.path.join(ASSET_DIR, "model.glb")
FPS = 24
MESH_NAMES = ("Body", "Head", "Wing_L", "Wing_R", "Leg_L", "Leg_R")

# Blender's Z-up coordinates after importing this Y-up glTF.
REST_LOCATIONS = {
    "Chicken": (0.0, 0.0, 0.0),
    "Body": (0.0, 0.0, 0.15),
    "Head": (0.0, -0.09, 0.15),
    "Wing_L": (0.105, 0.0, 0.15),
    "Wing_R": (-0.105, 0.0, 0.15),
    "Leg_L": (0.045, -0.015, 0.15),
    "Leg_R": (-0.045, -0.015, 0.15),
}

bpy.ops.wm.read_factory_settings(use_empty=True)
bpy.ops.import_scene.gltf(filepath=SOURCE)
bpy.context.scene.render.fps = FPS
bpy.context.preferences.edit.keyframe_new_interpolation_type = "LINEAR"

objects = {obj.name: obj for obj in bpy.context.scene.objects}
meshes = [objects[name] for name in MESH_NAMES]

# The previous export may contain NLA tracks and keyed, posed transforms.
# Discard all animation data before restoring the canonical node transforms.
for obj in bpy.context.scene.objects:
    obj.animation_data_clear()
for action in list(bpy.data.actions):
    bpy.data.actions.remove(action)

for name, location in REST_LOCATIONS.items():
    obj = objects[name]
    obj.location = location
    obj.rotation_mode = "XYZ"
    obj.rotation_euler = (0.0, 0.0, 0.0)
    obj.scale = (1.0, 1.0, 1.0)


def reset_all():
    for name in MESH_NAMES:
        obj = objects[name]
        obj.location = REST_LOCATIONS[name]
        obj.rotation_euler = (0.0, 0.0, 0.0)
        obj.scale = (1.0, 1.0, 1.0)


def add_rot(name, x=0.0, y=0.0, z=0.0):
    rot = objects[name].rotation_euler
    rot.x += math.radians(x)
    rot.y += math.radians(y)
    rot.z += math.radians(z)


def add_loc(name, x=0.0, y=0.0, z=0.0):
    loc = objects[name].location
    loc.x += x
    loc.y += y
    loc.z += z


def add_scale(name, x=1.0, y=1.0, z=1.0):
    scale = objects[name].scale
    scale.x *= x
    scale.y *= y
    scale.z *= z


def keyframe_all(frame):
    for obj in meshes:
        obj.keyframe_insert(data_path="location", frame=frame)
        obj.keyframe_insert(data_path="rotation_euler", frame=frame)
        obj.keyframe_insert(data_path="scale", frame=frame)


def action_fcurves(action):
    for layer in action.layers:
        for strip in layer.strips:
            for bag in strip.channelbags:
                yield from bag.fcurves


def set_linear(action):
    for fcurve in action_fcurves(action):
        for key in fcurve.keyframe_points:
            key.interpolation = "LINEAR"


def create_action(name, frames, pose):
    action = bpy.data.actions.new(name=name)
    action.use_fake_user = True
    for obj in meshes:
        obj.animation_data_create()
        obj.animation_data.action = action
    sample_frames = list(range(math.floor(frames) + 1))
    if frames > sample_frames[-1]:
        sample_frames.append(frames)
    for frame in sample_frames:
        reset_all()
        pose(frame / frames)
        keyframe_all(frame)
    reset_all()
    set_linear(action)
    return action


def wave(u, cycles=1.0, phase=0.0):
    return math.sin(2.0 * math.pi * cycles * u + phase)


def bump(u):
    """A smooth one-shot envelope with zero position and velocity at both ends."""
    return math.sin(math.pi * u) ** 2


def ease(u):
    """Cubic smoothstep, with zero velocity at either endpoint."""
    return u * u * (3.0 - 2.0 * u)


def lean_to_sit(amount):
    add_loc("Body", z=-0.025 * amount)
    add_rot("Body", x=8.0 * amount)
    add_rot("Head", x=-17.0 * amount)
    add_rot("Leg_L", x=-23.0 * amount)
    add_rot("Leg_R", x=-23.0 * amount)
    add_rot("Wing_L", y=-9.0 * amount)
    add_rot("Wing_R", y=9.0 * amount)


def lie_pose(amount):
    add_loc("Body", z=-0.043 * amount)
    add_rot("Body", x=16.0 * amount)
    add_rot("Head", x=21.0 * amount)
    add_rot("Leg_L", x=-18.0 * amount)
    add_rot("Leg_R", x=-18.0 * amount)
    add_rot("Wing_L", y=-7.0 * amount)
    add_rot("Wing_R", y=7.0 * amount)


def idle(u):
    breath = wave(u)
    add_loc("Body", z=0.0035 * breath)
    add_rot("Head", z=2.8 * wave(u))
    add_rot("Wing_L", y=-2.0 * breath)
    add_rot("Wing_R", y=2.0 * breath)


def walk(u):
    stride = wave(u)
    bounce = 0.5 - 0.5 * math.cos(4.0 * math.pi * u)
    add_loc("Body", z=0.008 * bounce)
    add_rot("Body", x=2.5 * stride)
    add_rot("Leg_L", x=29.0 * stride)
    add_rot("Leg_R", x=-29.0 * stride)
    add_rot("Wing_L", y=-8.0 * stride)
    add_rot("Wing_R", y=8.0 * stride)
    add_rot("Head", x=-3.0 + 1.5 * stride)


def run(u):
    stride = wave(u, cycles=2.0)
    bounce = 0.5 - 0.5 * math.cos(4.0 * math.pi * u)
    add_loc("Body", z=0.014 * bounce)
    add_rot("Body", x=4.0 * stride)
    add_rot("Leg_L", x=41.0 * stride)
    add_rot("Leg_R", x=-41.0 * stride)
    add_rot("Wing_L", y=-13.0 * stride)
    add_rot("Wing_R", y=13.0 * stride)
    add_rot("Head", x=-7.0 + 2.5 * stride)


def flap(u):
    beat = wave(u, cycles=2.0)
    # Opposite Y rotations raise both wings away from the torso in front view.
    add_rot("Wing_L", y=-42.0 - 28.0 * beat)
    add_rot("Wing_R", y=42.0 + 28.0 * beat)
    add_loc("Body", z=0.009 * (0.5 + 0.5 * wave(u, cycles=2.0, phase=-math.pi / 2)))


def sit(u):
    lean_to_sit(ease(u))


def lie_down(u):
    lie_pose(ease(u))


def rest(u):
    breath = wave(u)
    lie_pose(1.0)
    add_loc("Body", z=0.003 * breath)
    add_rot("Body", x=0.8 * breath)
    add_scale("Body", z=1.0 + 0.008 * breath)
    add_rot("Head", x=2.0 * breath)
    add_rot("Wing_L", y=-1.5 * breath)
    add_rot("Wing_R", y=1.5 * breath)
    add_rot("Leg_L", x=0.8 * breath)
    add_rot("Leg_R", x=0.8 * breath)


def wake(u):
    remaining = 1.0 - ease(u)
    lie_pose(remaining)
    add_loc("Body", z=0.003 * remaining * wave(u))
    add_rot("Head", x=5.0 * bump(u))


def left_click(u):
    gesture = bump(u)
    add_rot("Wing_L", y=-66.0 * gesture)
    add_rot("Head", x=-9.0 * gesture, z=-4.0 * gesture)
    add_loc("Body", z=0.008 * gesture)


def right_click(u):
    gesture = bump(u)
    add_rot("Wing_R", y=66.0 * gesture)
    add_rot("Head", x=-9.0 * gesture, z=4.0 * gesture)
    add_loc("Body", z=0.008 * gesture)


def middle_click(u):
    gesture = bump(u)
    add_rot("Wing_L", y=-54.0 * gesture)
    add_rot("Wing_R", y=54.0 * gesture)
    add_rot("Head", x=-12.0 * gesture)
    add_loc("Body", z=0.012 * gesture)


def scroll_up(u):
    gesture = bump(u)
    add_rot("Head", x=-28.0 * gesture)
    add_rot("Wing_L", y=-25.0 * gesture)
    add_rot("Wing_R", y=25.0 * gesture)
    add_loc("Body", z=0.007 * gesture)


def scroll_down(u):
    gesture = bump(u)
    add_rot("Head", x=28.0 * gesture)
    add_rot("Wing_L", y=25.0 * gesture)
    add_rot("Wing_R", y=-25.0 * gesture)
    add_loc("Body", z=-0.007 * gesture)


def load(u):
    excitement = bump(u)
    hop = math.sin(2.0 * math.pi * u) ** 2
    add_loc("Body", z=0.018 * hop)
    add_rot("Head", z=22.0 * excitement, x=-8.0 * excitement)
    add_rot("Wing_L", y=-24.0 * excitement)
    add_rot("Wing_R", y=24.0 * excitement)
    add_rot("Leg_L", x=16.0 * excitement)
    add_rot("Leg_R", x=-16.0 * excitement)


def volume(u):
    gesture = bump(u)
    trill = wave(u, cycles=2.0)
    add_rot("Head", x=-19.0 * gesture + 5.0 * gesture * trill)
    add_rot("Head", z=9.0 * gesture * trill)
    add_rot("Wing_L", y=-19.0 * gesture)
    add_rot("Wing_R", y=19.0 * gesture)
    add_loc("Body", z=0.009 * gesture)


def shake_gentle(u):
    sway = wave(u)
    add_rot("Body", z=8.0 * sway)
    add_rot("Head", z=-13.0 * sway)
    add_rot("Wing_L", y=-8.0 * sway)
    add_rot("Wing_R", y=8.0 * sway)


def shake_hard(u):
    shake = wave(u, cycles=2.0)
    add_rot("Body", z=15.0 * shake)
    add_rot("Head", z=-22.0 * shake)
    add_loc("Body", z=0.010 * wave(u, cycles=2.0, phase=-math.pi / 2))
    add_rot("Wing_L", y=-30.0 * shake)
    add_rot("Wing_R", y=30.0 * shake)
    add_rot("Leg_L", x=14.0 * shake)
    add_rot("Leg_R", x=-14.0 * shake)


def drag(u):
    sway = wave(u)
    add_loc("Body", z=-0.018)
    add_rot("Body", x=7.0)
    add_rot("Head", x=-8.0, z=9.0 * sway)
    add_rot("Wing_L", y=-17.0 + 5.0 * sway)
    add_rot("Wing_R", y=17.0 - 5.0 * sway)
    add_rot("Leg_L", x=-8.0 + 9.0 * sway)
    add_rot("Leg_R", x=-8.0 - 9.0 * sway)


def stretch(u):
    gesture = bump(u)
    slow_sway = wave(u, cycles=0.5)
    add_loc("Body", z=-0.014 * gesture)
    add_rot("Body", x=10.0 * gesture)
    add_rot("Head", x=-22.0 * gesture + 3.0 * gesture * slow_sway)
    add_rot("Wing_L", y=-58.0 * gesture)
    add_rot("Wing_R", y=58.0 * gesture)
    add_rot("Leg_L", x=-25.0 * gesture)
    add_rot("Leg_R", x=-25.0 * gesture)


def meow(u):
    gesture = bump(u)
    chirp = gesture * wave(u, cycles=2.0)
    add_rot("Head", x=-31.0 * gesture + 8.0 * chirp)
    add_rot("Head", z=8.0 * gesture)
    add_loc("Body", z=0.010 * gesture)
    add_rot("Wing_L", y=-21.0 * gesture)
    add_rot("Wing_R", y=21.0 * gesture)


def roll(u):
    gesture = bump(u)
    tumble = wave(u, cycles=1.0)
    # The application rotates Body itself during roll; keep Body unanimated.
    add_rot("Head", x=19.0 * gesture * tumble, z=23.0 * gesture * tumble)
    add_rot("Wing_L", y=-48.0 * gesture + 12.0 * gesture * tumble)
    add_rot("Wing_R", y=48.0 * gesture - 12.0 * gesture * tumble)
    add_rot("Leg_L", x=32.0 * gesture * tumble)
    add_rot("Leg_R", x=-32.0 * gesture * tumble)


def hiss(u):
    gesture = bump(u)
    add_loc("Body", z=-0.021 * gesture)
    add_rot("Body", x=9.0 * gesture)
    add_rot("Head", x=-25.0 * gesture)
    add_rot("Wing_L", y=-62.0 * gesture)
    add_rot("Wing_R", y=62.0 * gesture)
    add_rot("Leg_L", x=14.0 * gesture)
    add_rot("Leg_R", x=14.0 * gesture)


def confuse(u):
    gesture = bump(u)
    tilt = wave(u, cycles=1.5)
    add_rot("Head", z=27.0 * gesture * tilt, x=-7.0 * gesture)
    add_rot("Wing_L", y=-17.0 * gesture * (1.0 + 0.45 * tilt))
    add_rot("Wing_R", y=10.0 * gesture * (1.0 - 0.3 * tilt))
    add_loc("Body", z=0.006 * gesture)


# Frame count is the closest whole-frame sample count. The exported glTF
# sampler times are retimed uniformly below to preserve exact requested clip
# durations where they do not land on an integer frame.
clips = [
    ("Idle", 48, idle),          # 2.0 s, loop
    ("Move", 24, walk),          # 1.0 s, loop
    ("Walk", 16, run),           # 2/3 s, loop
    ("Flap", 12, flap),          # 0.5 s, loop
    ("Sit", 19, sit),            # 0.8 s, held end pose
    ("LieDown", 48, lie_down),   # 2.0 s, held end pose
    ("Rest", 48, rest),          # 2.0 s, slow-breathing loop
    ("Wake", 38, wake),          # 1.6 s, one-shot to upright rest
    ("LeftClick", 10, left_click),
    ("RightClick", 10, right_click),
    ("MiddleClick", 13, middle_click),
    ("ShakeHard", 24, shake_hard),      # 1.0 s, loop
    ("ShakeGentle", 36, shake_gentle),  # 1.5 s, loop
    ("ScrollUp", 20, scroll_up),
    ("ScrollDown", 20, scroll_down),
    ("Volume", 24, volume),             # 1.0 s, one-shot
    ("Load", 36, load),                 # 1.5 s, one-shot
    ("Drag", 36, drag),                 # 1.5 s, loop
    ("Stretch", 53, stretch),           # 2.2 s, one-shot
    ("Meow", 26, meow),                 # 1.1 s, one-shot
    ("Roll", 24, roll),                 # 1.0 s, one-shot
    ("Hiss", 31, hiss),                 # 1.3 s, one-shot
    ("Confuse", 29, confuse),           # 1.2 s, one-shot
]


TARGET_DURATIONS = {
    "Sit": 0.8,
    "LieDown": 2.0,
    "Wake": 1.6,
    "LeftClick": 10.0 / FPS,
    "RightClick": 10.0 / FPS,
    "MiddleClick": 13.0 / FPS,
    "ShakeHard": 1.0,
    "ScrollUp": 20.0 / FPS,
    "ScrollDown": 20.0 / FPS,
    "Volume": 1.0,
    "Load": 1.5,
    "Stretch": 2.2,
    "Meow": 1.1,
    "Roll": 1.0,
    "Hiss": 1.3,
    "Confuse": 1.2,
}


def set_exact_clip_durations(filepath):
    with open(filepath, "rb") as glb_file:
        raw = glb_file.read()
    magic, version, declared_length = struct.unpack_from("<4sII", raw, 0)
    if magic != b"glTF" or version != 2 or declared_length != len(raw):
        raise RuntimeError("Blender exported an invalid GLB header")

    chunks = []
    offset = 12
    while offset < len(raw):
        size, kind = struct.unpack_from("<I4s", raw, offset)
        offset += 8
        chunks.append([kind, bytearray(raw[offset:offset + size])])
        offset += size
    json_chunk = next((data for kind, data in chunks if kind == b"JSON"), None)
    bin_chunk = next((data for kind, data in chunks if kind == b"BIN\x00"), None)
    if json_chunk is None or bin_chunk is None:
        raise RuntimeError("Blender exported a GLB without JSON and BIN chunks")
    document = json.loads(json_chunk)
    scaled_accessors = {}

    for animation in document.get("animations", []):
        target_duration = TARGET_DURATIONS.get(animation.get("name"))
        if target_duration is None:
            continue
        for sampler in animation["samplers"]:
            accessor_index = sampler["input"]
            previous = scaled_accessors.get(accessor_index)
            if previous is not None:
                if not math.isclose(previous, target_duration, rel_tol=1e-6):
                    raise RuntimeError("Animation clips unexpectedly share a time accessor")
                continue
            accessor = document["accessors"][accessor_index]
            view = document["bufferViews"][accessor["bufferView"]]
            if accessor["componentType"] != 5126 or accessor["type"] != "SCALAR":
                raise RuntimeError(f"Unexpected time accessor in {animation['name']}")
            start = view.get("byteOffset", 0) + accessor.get("byteOffset", 0)
            count = accessor["count"]
            times = [
                struct.unpack_from("<f", bin_chunk, start + index * 4)[0]
                for index in range(count)
            ]
            old_duration = times[-1]
            if old_duration <= 0.0:
                raise RuntimeError(f"Invalid duration for {animation['name']}")
            factor = target_duration / old_duration
            scaled_accessors[accessor_index] = target_duration
            for index, value in enumerate(times):
                struct.pack_into("<f", bin_chunk, start + index * 4, value * factor)
            accessor["min"] = [times[0] * factor]
            accessor["max"] = [target_duration]

    for index, (kind, data) in enumerate(chunks):
        if kind == b"JSON":
            encoded = bytearray(
                json.dumps(document, separators=(",", ":"), ensure_ascii=False).encode("utf-8")
            )
            encoded.extend(b" " * (-len(encoded) % 4))
            chunks[index][1] = encoded

    result = bytearray(struct.pack("<4sII", b"glTF", 2, 0))
    for kind, data in chunks:
        result.extend(struct.pack("<I4s", len(data), kind))
        result.extend(data)
    struct.pack_into("<I", result, 8, len(result))
    with open(filepath, "wb") as glb_file:
        glb_file.write(result)


for name, frames, pose in clips:
    create_action(name, frames, pose)

reset_all()
for obj in meshes:
    obj.animation_data_clear()
    anim = obj.animation_data_create()
    for name, _, _ in clips:
        action = bpy.data.actions[name]
        track = anim.nla_tracks.new()
        track.name = name
        strip = track.strips.new(name, 0, action)
        strip.name = name
    anim.action = None

bpy.context.scene.frame_start = 0
bpy.context.scene.frame_end = 48
bpy.context.preferences.filepaths.save_version = 0
bpy.ops.wm.save_as_mainfile(filepath=os.path.join(ASSET_DIR, "model.blend"))
bpy.ops.export_scene.gltf(
    filepath=SOURCE,
    export_format="GLB",
    export_animations=True,
    export_animation_mode="NLA_TRACKS",
    export_force_sampling=True,
)
set_exact_clip_durations(SOURCE)

print("Created animation clips:", ", ".join(name for name, _, _ in clips))
