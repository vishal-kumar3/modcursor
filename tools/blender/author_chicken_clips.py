"""Author every node-transform clip of the voxel chicken and re-export model.glb.

Run from the repository root:
    blender -b --factory-startup --python tools/blender/author_chicken_clips.py

Only the Body, Head, wing and leg nodes are animated. Whole-bird motion (yaw, roll,
barrel, tx, ty, scale) belongs to the renderer and is deliberately not baked in.
All values below are glTF node-local offsets from rest: seconds, degrees, model units.
The imported animations and node transforms are discarded, so reruns are repeatable.
"""

import math
from pathlib import Path

import bpy
from mathutils import Quaternion, Vector

MODEL = Path(__file__).resolve().parents[2] / "assets/models/voxel-chicken/model.glb"
FPS = 200  # every authored time is a whole frame
SMOOTH_STEP = 0.02  # sampling interval for eased curves (export is LINEAR)

# Blender coordinates, local to the parent.
REST = {
    "Chicken": (0.0, 0.0, 0.0),
    "Body": (0.0, 0.0, 0.15),
    "Head": (0.0, -0.09, 0.15),
    "Wing_L": (0.105, 0.0, 0.15),
    "Wing_R": (-0.105, 0.0, 0.15),
    "Leg_L": (0.045, -0.015, 0.15),
    "Leg_R": (-0.045, -0.015, 0.15),
}


class Curve:
    def __init__(self, function, times=(), eased=True):
        self.function = function
        self.times = set(times)
        self.eased = eased

    def __call__(self, t):
        return self.function(t)


def keys(*points):
    """Smoothstep between (time, value) keys; a third "snap" item makes that segment linear."""

    def value(t):
        if t <= points[0][0]:
            return points[0][1]
        for before, after in zip(points, points[1:]):
            if t <= after[0]:
                u = (t - before[0]) / (after[0] - before[0])
                if len(after) == 2:
                    u = u * u * (3.0 - 2.0 * u)
                return before[1] + (after[1] - before[1]) * u
        return points[-1][1]

    eased = any(len(b) == 2 and a[1] != b[1] for a, b in zip(points, points[1:]))
    return Curve(value, (p[0] for p in points), eased)


def held(value):
    return Curve(lambda t: value, eased=False)


def sine(amplitude, period, offset=0.0, phase=0.0):
    return Curve(lambda t: offset + amplitude * math.sin(math.tau * (t / period + phase)))


def mirrored(left):
    """Wing pair: the right wing lifts with negative rZ."""
    return {"Wing_L.rz": left, "Wing_R.rz": Curve(lambda t: -left(t), left.times, left.eased)}


def wings(*points):
    return mirrored(keys(*points))


def legs(*points):
    curve = keys(*points)
    return {"Leg_L.rx": curve, "Leg_R.rx": curve}


def idle():
    return {
        "Head.ry": keys((0, 0), (0.6, -22), (1.6, -22), (2.2, 22), (3.4, 22), (4.0, 0)),
        "Body.ty": sine(0.004, 2.0),
    }


def walk():
    return {
        "Leg_L.rx": sine(32, 1.0),
        "Leg_R.rx": sine(-32, 1.0),
        "Head.tz": sine(0.0125, 0.5, 0.0125, -0.25),
        "Body.ty": sine(0.0075, 0.5, 0.0075, -0.25),
    }


def run():
    return {
        "Body.rx": held(28),
        "Body.ty": sine(0.0175, 0.2, 0.0275, -0.25),
        "Head.rx": held(-24),
        "Leg_L.rx": sine(55, 0.4),
        "Leg_R.rx": sine(-55, 0.4),
        **mirrored(sine(15, 0.2, 60, -0.25)),
    }


def flap():
    # Not in the motion spec: keeps the previous optional clip's beat.
    return {
        **mirrored(sine(28, 0.25, 42)),
        "Body.ty": sine(0.0045, 0.25, 0.0045, -0.25),
    }


def sit():
    return {
        "Body.ty": keys((0, 0), (0.35, -0.085), (0.5, -0.075)),
        "Body.rx": keys((0, 0), (0.35, -22), (0.5, -20)),
        "Head.rx": keys((0, 0), (0.35, 14), (0.5, 14)),
    }


def lie_down():
    # Starts from Sit's held pose, which precedes it in the brain.
    return {
        "Body.ty": keys((0, -0.075), (1.7, -0.13), (2.0, -0.13)),
        "Body.rx": keys((0, -20), (0.4, 0)),
        "Body.rz": keys((0, 0), (0.4, 16), (0.8, -16), (1.2, 12), (1.6, 0), (2.0, 0)),
        "Head.rx": keys((0, 14), (0.4, 0), (1.7, 0), (2.0, 20)),
        **wings((0, 0), (0.3, 45), (1.4, 45), (2.0, 45)),
    }


def sleep():
    breath = Curve(lambda t: 0.5 - 0.5 * math.cos(math.tau * t / 3.0))
    return {
        "Body.ty": held(-0.13),
        "Head.ry": held(150),
        "Head.rx": held(20),
        "Head.ty": held(-0.03),
        "Head.tz": held(-0.05),
        "Body.sx": Curve(lambda t: 1.0 + 0.04 * breath(t)),
        "Body.sy": Curve(lambda t: 1.0 + 0.10 * breath(t)),
    }


def wake():
    def from_sleep(value, *after):
        return keys((0, value), (0.17, value), *after)

    splay = keys((0, 0), (0.17, 0), (0.25, 38, "snap"), (0.65, 38), (0.9, 0), (1.6, 0))
    return {
        "Leg_L.rz": splay,
        "Leg_R.rz": Curve(lambda t: -splay(t), splay.times, splay.eased),
        "Body.ty": from_sleep(-0.13, (0.25, 0, "snap"), (1.6, 0)),
        "Head.ry": from_sleep(
            150, (0.25, 0, "snap"), (0.45, 0), (0.6, 30), (0.8, -30),
            (1.0, 30), (1.2, -20), (1.6, 0),
        ),
        "Head.rx": from_sleep(20, (0.25, -20, "snap"), (0.6, 0)),
        "Head.ty": from_sleep(-0.03, (0.25, 0, "snap")),
        "Head.tz": from_sleep(-0.05, (0.25, 0, "snap")),
    }


def paw_left():
    return {
        "Body.rx": keys((0, 0), (0.05, -14), (0.12, 38, "snap"), (0.2, 38), (0.28, 20), (0.42, 0)),
        "Head.rx": keys((0, 0), (0.05, -25), (0.12, 48, "snap"), (0.2, 48), (0.28, 20), (0.42, 0)),
        "Body.ty": keys((0, 0), (0.05, 0), (0.12, -0.02, "snap"), (0.2, -0.02), (0.42, 0)),
        **wings((0, 0), (0.05, 0), (0.12, 20, "snap"), (0.2, 20), (0.42, 0)),
    }


def paw_right():
    return {
        "Wing_R.rz": keys((0, 0), (0.1, -140), (0.17, -60, "snap"), (0.25, -60), (0.42, 0)),
        "Wing_R.rx": keys((0, 0), (0.1, 0), (0.17, -60, "snap"), (0.25, -60), (0.42, 0)),
        "Body.rz": keys((0, 0), (0.1, -14), (0.17, 18, "snap"), (0.25, 18), (0.42, 0)),
    }


def paw_both():
    return {
        "Body.ty": keys((0, 0), (0.09, -0.05), (0.24, 0), (0.38, -0.04), (0.52, 0)),
        **wings((0, 0), (0.09, 15), (0.2, 165), (0.34, 165), (0.52, 0)),
        **legs((0, 0), (0.09, 0), (0.2, -70), (0.34, -70), (0.44, 0), (0.52, 0)),
    }


def stretch():
    # A side-on bird stretch: long body, neck reaching forward, one leg extended behind.
    def reach(value, rest=0.0):
        return keys((0, rest), (0.7, value), (1.6, value), (2.2, rest))

    return {
        "Body.rx": reach(24),
        "Body.sz": reach(1.25, 1.0),
        "Head.ty": reach(-0.02),
        "Head.tz": reach(0.07),
        "Head.rx": reach(-24),
        "Leg_R.rx": reach(80),
        "Wing_L.rx": reach(55),
        "Wing_R.rx": reach(55),
        **wings((0, 0), (0.7, 38), (1.6, 38), (2.2, 0)),
    }


def meow():
    return {
        "Body.rx": keys((0, 0), (0.15, -18), (0.8, -18), (1.1, 0)),
        "Head.rx": keys(
            (0, 0), (0.15, -48), (0.26, -33), (0.37, -48), (0.48, -33),
            (0.59, -48), (0.7, -33), (0.8, -48), (1.1, 0),
        ),
        **wings((0, 0), (0.15, 20), (0.8, 20), (1.1, 0)),
    }


def volume():
    # A dance: hips slide while one wing at a time points straight up.
    def slide(amplitude):
        return keys(
            (0, 0), (0.125, amplitude), (0.375, -amplitude), (0.625, amplitude),
            (0.875, -amplitude), (1.0, 0),
        )

    def wing(sign, when_positive, when_negative):
        return keys(
            (0, 0), (0.125, sign * when_positive), (0.375, sign * when_negative),
            (0.625, sign * when_positive), (0.875, sign * when_negative), (1.0, 0),
        )

    return {
        "Body.tx": slide(0.055),
        "Head.rz": slide(10),
        "Wing_L.rz": wing(1, 0, 155),
        "Wing_R.rz": wing(-1, 155, 0),
        "Leg_L.rz": keys((0, 0), (0.125, 0), (0.375, 30), (0.625, 0), (0.875, 30), (1.0, 0)),
        "Leg_R.rz": keys((0, 0), (0.125, -30), (0.375, 0), (0.625, -30), (0.875, 0), (1.0, 0)),
    }


def roll():
    # Legs kick while the renderer's barrel curve passes 120-240 degrees.
    start, end = 0.39, 0.565

    def kick(sign):
        def value(t):
            return sign * 15 * math.sin(math.tau * 8 * (t - start)) if start < t < end else 0.0

        return Curve(value, (start, end, 1.0))

    return {
        "Leg_L.rx": kick(1),
        "Leg_R.rx": kick(-1),
        **wings((0, 0), (0.15, 0), (0.3, 100), (0.7, 100), (0.85, 0)),
    }


def hiss():
    shiver = [(0, 0), (0.04, 0), (0.12, 105, "snap")]
    shiver += [(0.12 + 0.05 * i, 88 if i % 2 else 105, "snap") for i in range(1, 24)]
    shiver += [(1.3, 105, "snap"), (1.6, 0)]

    def flare(value):
        return keys((0, 0), (0.04, 0), (0.12, value, "snap"), (1.3, value), (1.6, 0))

    return {
        "Body.ty": flare(-0.045),
        "Body.rx": flare(20),
        "Head.ty": flare(-0.03),
        "Head.tz": flare(0.04),
        "Head.rx": flare(10),
        **wings(*shiver),
    }


def confuse():
    # Front-on shrug while the head tilts from one side to the other.
    return {
        "Head.rz": keys((0, 0), (0.15, -38), (0.45, -38), (0.6, 38), (0.9, 38), (1.2, 0)),
        "Head.ty": keys((0, 0), (0.15, 0.025), (0.9, 0.025), (1.2, 0)),
        **wings((0, 0), (0.15, 55), (0.9, 55), (1.2, 0)),
    }


def scroll():
    def tuck(value):
        return keys((0, 0), (0.08, value), (0.73, value), (0.83, 0))

    return {
        "Body.ty": tuck(-0.05),
        "Head.rx": tuck(25),
        "Leg_L.rx": tuck(-35),
        "Leg_R.rx": tuck(-35),
    }


def load():
    def settle(value):
        return keys((0, 0), (0.2, value), (2.2, value), (2.4, 0))

    tap = [(0, 0)]
    for i in range(6):
        tap += [(0.4 * i + 0.3, -65), (0.4 * i + 0.37, 0, "snap"), (0.4 * i + 0.4, 0)]
    return {
        "Body.rx": settle(-18),
        "Head.rx": settle(-28),
        "Head.rz": settle(18),
        "Leg_R.rx": keys(*tap),
    }


def drag():
    return {
        **mirrored(held(120)),
        "Leg_L.rx": sine(25, 0.45),
        "Leg_R.rx": sine(-25, 0.45),
    }


def purr_turn():
    envelope = keys((0, 0), (0.1, 1), (2.2, 1), (2.4, 0))
    # Puffed up and content: a round ball with the head snuggled to one side.
    def puff(value, rest=0.0):
        return keys((0, rest), (0.2, value), (2.2, value), (2.4, rest))

    return {
        "Head.rz": puff(26),
        "Head.ty": puff(-0.035),
        "Body.sx": puff(1.35, 1.0),
        "Body.sz": puff(1.15, 1.0),
        **wings((0, 0), (0.2, 28), (2.2, 28), (2.4, 0)),
        "Body.ty": Curve(
            lambda t: 0.015 * envelope(t) * math.sin(math.pi * t / 0.6) ** 2,
            envelope.times,
        ),
    }


def spin_fall():
    def twitch(low, high):
        points = [(0, 0)]
        for start, strength in ((1.05, 1.0), (1.55, 0.7), (2.0, 0.4)):
            points += [
                (start, 0), (start + 0.05, high * strength, "snap"),
                (start + 0.12, low * strength), (start + 0.2, 0),
            ]
        return keys(*points, (3.2, 0))

    def wing(sign, first, second):
        return keys(
            (0, 0), (0.09, sign * first), (0.22, sign * second), (0.35, sign * first),
            (0.55, sign * first), (0.8, sign * 50), (2.6, sign * 50), (3.05, 0), (3.2, 0),
        )

    return {
        "Wing_L.rz": wing(1, 80, 10),
        "Wing_R.rz": wing(-1, 10, 80),
        "Head.rz": keys((0, 0), (0.55, 0), (0.8, -12), (2.6, -12), (3.05, 0)),
        "Head.ry": keys((0, 0), (3.05, 0), (3.09, 15), (3.15, -15), (3.2, 0)),
        "Leg_L.rx": twitch(-20, 20),
        "Leg_R.rx": twitch(15, -25),
    }


def typing():
    # The left wing strikes at 0.12 s and the right at 0.24 s (= 0 s).
    return {
        # Hunched over the keyboard with both wings reaching forward.
        "Body.ty": held(-0.05),
        "Body.rx": held(34),
        "Head.rx": held(12),
        "Head.ry": keys((0, -8), (0.07, -8), (0.12, 8, "snap"), (0.19, 8), (0.24, -8, "snap")),
        "Wing_L.rx": keys((0, -105), (0.07, -105), (0.12, -55, "snap"), (0.19, -105), (0.24, -105)),
        "Wing_R.rx": keys((0, -55), (0.07, -105), (0.19, -105), (0.24, -55, "snap")),
        "Wing_L.rz": held(14),
        "Wing_R.rz": held(-14),
    }


CLIPS = [
    ("Idle", 4.0, idle),
    ("Move", 1.0, walk),
    ("Walk", 0.4, run),
    ("Flap", 0.5, flap),
    ("Sit", 0.5, sit),
    ("LieDown", 2.0, lie_down),
    ("Rest", 3.0, sleep),
    ("Wake", 1.6, wake),
    ("LeftClick", 0.42, paw_left),
    ("RightClick", 0.42, paw_right),
    ("MiddleClick", 0.52, paw_both),
    ("ShakeHard", 3.2, spin_fall),
    ("ShakeGentle", 2.4, purr_turn),
    ("ScrollUp", 0.83, scroll),
    ("ScrollDown", 0.83, scroll),
    ("Volume", 1.0, volume),
    ("Load", 2.4, load),
    ("Drag", 0.9, drag),
    ("Stretch", 2.2, stretch),
    ("Meow", 1.1, meow),
    ("Roll", 1.0, roll),
    ("Hiss", 1.6, hiss),
    ("Confuse", 1.2, confuse),
    ("Typing", 0.24, typing),
]


def transform(node, curves, t):
    def get(channel, default=0.0):
        curve = curves.get(f"{node}.{channel}")
        return curve(t) if curve else default

    rest = Vector(REST[node])
    # glTF (x, y, z) offsets are Blender (x, -z, y).
    location = rest + Vector((get("tx"), -get("tz"), get("ty")))
    # Likewise glTF rY turns about Blender Z and glTF rZ about Blender -Y.
    rotation = (
        Quaternion((0, 0, 1), math.radians(get("ry")))
        @ Quaternion((0, -1, 0), math.radians(get("rz")))
        @ Quaternion((1, 0, 0), math.radians(get("rx")))
    )
    # Scale has no sign, so only the Y and Z axes swap.
    scale = Vector((get("sx", 1.0), get("sz", 1.0), get("sy", 1.0)))
    return {"location": location, "rotation_quaternion": rotation, "scale": scale}


def sample_frames(duration, curves):
    end = round(duration * FPS)
    frames = {0, end}
    for curve in curves:
        frames.update(round(t * FPS) for t in curve.times if 0 <= t <= duration)
    if any(curve.eased for curve in curves):
        frames.update(range(0, end, round(SMOOTH_STEP * FPS)))
    return sorted(frames)


def create_action(objects, name, duration, curves):
    action = bpy.data.actions.new(name)
    action.use_fake_user = True
    nodes = sorted({channel.split(".")[0] for channel in curves})
    paths = {"t": "location", "r": "rotation_quaternion", "s": "scale"}
    for node in nodes:
        obj = objects[node]
        data = obj.animation_data_create()
        data.action = action
        data.action_slot = action.slots.new("OBJECT", node)
        for kind, path in paths.items():
            own = [c for key, c in curves.items() if key.startswith(f"{node}.{kind}")]
            if not own:
                continue
            previous = None
            for frame in sample_frames(duration, own):
                value = transform(node, curves, frame / FPS)[path]
                if path == "rotation_quaternion":
                    if previous is not None:
                        value.make_compatible(previous)
                    previous = value
                setattr(obj, path, value)
                obj.keyframe_insert(path, frame=frame)
        track = data.nla_tracks.new()
        track.name = name
        strip = track.strips.new(name, 0, action)
        strip.action_slot = data.action_slot
        data.action = None
        # Unevaluated tracks still export, without posing the exported rest transforms.
        data.use_nla = False
    for layer in action.layers:
        for strip in layer.strips:
            for bag in strip.channelbags:
                for fcurve in bag.fcurves:
                    for point in fcurve.keyframe_points:
                        point.interpolation = "LINEAR"


def reset(objects):
    for name in REST:
        for path, value in transform(name, {}, 0.0).items():
            setattr(objects[name], path, value)


def main():
    bpy.ops.wm.read_factory_settings(use_empty=True)
    bpy.context.scene.render.fps = FPS
    bpy.ops.import_scene.gltf(filepath=str(MODEL))
    objects = {obj.name: obj for obj in bpy.context.scene.objects}
    for obj in objects.values():
        obj.animation_data_clear()
        obj.rotation_mode = "QUATERNION"
    for action in list(bpy.data.actions):
        bpy.data.actions.remove(action)

    for name, duration, pose in CLIPS:
        create_action(objects, name, duration, pose())
    reset(objects)

    bpy.ops.export_scene.gltf(
        filepath=str(MODEL),
        export_format="GLB",
        export_animations=True,
        export_animation_mode="ACTIONS",
        export_yup=True,
        # Keep the authored keys, including poses held constant away from rest.
        export_force_sampling=False,
        export_optimize_animation_size=False,
    )


main()
