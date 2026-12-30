# Voxel Chicken

This model package contains a voxel-style chicken and embedded glTF animations:

- `Idle`
- `Walk`
- `Flap`
- `Rest`
- `Move`
- `Sit`
- `LieDown`
- `Wake`
- `LeftClick`
- `RightClick`
- `MiddleClick`
- `ScrollUp`
- `ScrollDown`
- `Load`
- `Volume`
- `ShakeGentle`
- `ShakeHard`
- `Drag`
- `Stretch`
- `Meow`
- `Roll`
- `Hiss`
- `Confuse`
- `Typing`

Every catcursor state maps directly to its named clip in `manifest.json`; no behavior uses a
fallback. Walk uses `Move`, run uses `Walk`, sleep uses the breathing `Rest` loop, and wake,
sit and lie down each have dedicated clips. The rest pose of `LieDown` matches the first frame
of `Rest`.

Animation channels use LINEAR interpolation. Clips move only the body, head, wing and leg
nodes; turning, rolling and jumping the whole bird is left to the renderer. Sit and lie down
hold their final poses, while wake starts from the sleeping pose and returns to the upright rest
pose. Regenerate `model.glb` from the repository root with
`blender -b --factory-startup --python tools/blender/author_chicken_clips.py`.
`add_animation_clips.py` and `model.blend` hold the previous clips; running that script would
overwrite the current ones. `render_animation_previews.py` recreates all frame previews plus
front and side views under `previews/`.

## Asset

- Model: `model.glb`
- Editable source: `model.blend`
- Animation generator: `tools/blender/author_chicken_clips.py`
- Preview: `preview.png`
- License: `LICENSE.txt`

## Attribution

"Voxel Chicken" by vinish.dev (https://vinish.dev/free-3d-models/), CC BY 4.0
