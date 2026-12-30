# Blender 5.3.1 headless pipeline for catcursor rigs

Status key: **[V]** verified by running it here, **[U]** unverified.

Environment: Blender 5.3.1 at `/usr/local/bin/blender` (-> `/opt/blender/blender`), Python 3.13.13, Debian 12, 16 CPUs. `DISPLAY=:0` was set, but all runs used `-b`, so no display was needed. Scratch scripts and outputs live in the session files folder (`files/blender-research/`), not in the repo and not in `/tmp`.

Run form used everywhere:

```bash
blender -b --factory-startup --python script.py -- <args>
```

## Summary

| Step | Result |
|---|---|
| 1. Import FBX | [V] `bpy.ops.import_scene.fbx(filepath=...)`. TOMAS_RIG_1.fbx imported in 1.3 s. Objects: EMPTY + MESH only, 0 armatures, 0 actions. |
| 2. Create or use an armature | [V] Armature built in code (`armatures.new`, edit bones). [V] Rigify add-on enabled and cat metarig generated (see below). [U] Weighting a FBX mesh to a rig (`parent_set(type='ARMATURE_AUTO')` or data transfer). |
| 3. Keyed named actions via Python | [V] `arm.animation_data.action = bpy.data.actions.new(name)`, then `pose_bone.keyframe_insert("rotation_euler", frame=f)`. Two clips (`idle`, `walk`) were exported correctly. |
| 4. Export GLB with skin and named clips | [V] `bpy.ops.export_scene.gltf(... export_format='GLB', export_animations=True, export_animation_mode='ACTIONS', export_skins=True, export_yup=True)`. GLB 9 KB, 1 skin with 3 joints, animation names `['idle','walk']`. |
| 5. Headless render PNG | [V] `render.engine = 'BLENDER_EEVEE'` and `'CYCLES'` both render with no display. Frames shown in the renders were checked visually. |
| Sprite sheet | [U] Render frames in a loop, then stitch them. Not tested. |

## 1. FBX import

```python
bpy.ops.wm.read_factory_settings(use_empty=True)
bpy.ops.import_scene.fbx(filepath="assets/models/tom/TOMAS_RIG_1.fbx")
```

- [V] Works in 1.3 s. The file has no armature and no actions.
- [V] Skin weights: none (per the brief). A rigged mesh needs weights added before export. [U] how to add them.

## 2. Armature and Rigify

Rigify is bundled (`/opt/blender/5.3/scripts/addons_core/rigify`). It is disabled by default. [V] It works headless:

```python
import addon_utils
addon_utils.enable("rigify", default_set=True, persistent=False)   # returns module, not a tuple
bpy.ops.object.armature_cat_metarig_add()                          # [V] exists
bpy.ops.pose.rigify_generate()                                     # [V] exists, runs headless
```

- [V] Cat metarig: 174 bones. It generated a rig with 760 bones (object `rig`).
- [V] One console warning: `RIGIFY: empty tweak layer list on bone ORG-spine.004`. Not fatal.
- [V] Bundled metarigs under `rigify/metarigs/Animals/`: `cat.py`, `horse.py`, `wolf.py`, `bird.py`, `shark.py`. No separate spider or quadruped template.
- [U] Generated Rigify rig exported to GLB, and a mesh skinned to it.

Hand-built armature (what the test used):

```python
arm_data = bpy.data.armatures.new("CatArmature")
arm = bpy.data.objects.new("CatRig", arm_data)
bpy.context.collection.objects.link(arm)
bpy.context.view_layer.objects.active = arm
bpy.ops.object.mode_set(mode='EDIT')
eb = arm_data.edit_bones
root = eb.new("root"); root.head=(0,0,0); root.tail=(0,0,0.5)
spine = eb.new("spine"); spine.head=(0,0,0.5); spine.tail=(0,0,1.0); spine.parent=root
bpy.ops.object.mode_set(mode='OBJECT')
```

Skinning used a vertex group with weight 1.0 on every vertex and an `ARMATURE` modifier. [V] This is enough for the exporter to write a skin.

## 3. Keyed named actions

```python
arm.animation_data_create()
act = bpy.data.actions.new("walk")
arm.animation_data.action = act
pb = arm.pose.bones["spine"]
pb.rotation_mode = 'XYZ'
pb.rotation_euler = (0, 0.08, 0)
pb.keyframe_insert("rotation_euler", frame=12)
arm.animation_data.action = None
```

Set `scene.frame_start` / `frame_end` to match the clip. [V]

**Blender 5.x API change (verified):** `action.fcurves` is gone (`hasattr` is False). Actions are slotted. Read F-curves through the strip's channelbag:

```python
st = act.layers[0].strips[0]
fcurves = st.channelbags[0].fcurves        # [V] returned 3 for a 3-channel key
```

## 4. GLB export with skin and named clips

```python
bpy.ops.export_scene.gltf(
    filepath=out_path,
    export_format='GLB',
    use_selection=True,                # select the armature and its meshes
    export_animations=True,
    export_animation_mode='ACTIONS',   # one glTF animation per action
    export_skins=True,
    export_yup=True,
    export_apply=False,
)
```

Verified in 5.3.1:

- [V] All options above are present on the operator.
- [V] `export_animation_mode` enum: `ACTIONS`, `ACTIVE_ACTIONS`, `BROADCAST`, `NLA_TRACKS`, `SCENE`.
- [V] `ACTIONS` exported every action in the file, not just the assigned one. The file had two actions, and the exporter wrote both as named animations: `['idle','walk']`.
- [V] Output: 1 skin, 3 joints, 9 KB for a 3-bone rig with 24 frames. Animation targets are node TRS (`translation`, `rotation`, `scale`) on the joint nodes.
- [V] Exported rotation samplers hold one key per frame (24 keys for a 1..24 clip). Blender samples the clip. Export size will grow with clip length and bone count.
- [U] Export by `export_animation_mode='NLA_TRACKS'` or `'SCENE'`.
- [U] `export_yup` axis mapping checked against the runtime loader. Only the default (`True`) was tested.
- [U] Animation names longer than the glTF name limit or with duplicate names.

## 5. Headless render

```python
scene = bpy.context.scene
scene.render.engine = 'CYCLES'            # or 'BLENDER_EEVEE'
scene.render.resolution_x = scene.render.resolution_y = 256
scene.render.film_transparent = True
scene.render.image_settings.file_format = 'PNG'
scene.cycles.device = 'CPU'               # Cycles only
scene.cycles.samples = 8                  # Cycles only
scene.frame_set(12)
scene.render.filepath = "out/idle_f12.png"
bpy.ops.render.render(write_still=True)
```

- [V] `BLENDER_EEVEE` renders headless. Two 256x256 frames took about 2.5 s. [V] No GPU and no display needed.
- [V] `CYCLES` with `device='CPU'` renders headless. Two frames took about 1.8 s.
- Engine ids: `'BLENDER_EEVEE'`, not `'EEVEE'`. Setting `'EEVEE'` raises `TypeError`. [V]
- [V] Both engines were run on the re-imported GLB (`bpy.ops.import_scene.gltf`), with the clip set through `arm.animation_data.action`. The posed rig appeared in the frames.
- [U] Sprite sheet: loop `frame_set` over a clip, write one PNG per frame, then combine. Check whether PIL or ImageMagick (`montage`) is available before choosing one.

Note: a camera and sun light had to be created in the script. Nothing was framed or tuned, so the framing in the test images is rough.

## Other API notes for script authors

- Use `bpy.ops.wm.read_factory_settings(use_empty=True)` to start from a clean scene. [V]
- `addon_utils.enable()` returns the module. A tuple unpack raises `TypeError`. [V]
- Export and import use the `gltf` ops from `export_scene` and `import_scene`. [V]
- Bpy is Python 3.13 in this build. [V]

## Unverified or not tested

- [U] Automatic skin weights for a mesh that has none (`ARMATURE_AUTO`). Needed for the TOMAS FBX, which has no weights.
- [U] Rigify-generated rig exported to GLB (the rig is about 760 bones, far too many for the runtime loader, so probably not the target).
- [U] Sprite sheet assembly.
- [U] Whether the catcursor runtime loader (node TRS animation, no skinning) can play a GLB with a skin. The loader must support skins before the output of this pipeline is usable.

## Repro scripts

Session files folder: `/home/vishal/.copilot/session-state/b6e78c30-f1e9-4b35-84f6-2fc3a03cfe7b/files/blender-research/`

- `author_export.py`: builds the armature and mesh, keys two clips, exports `cat_test.glb`, prints GLB checks.
- `render_glb.py`: re-imports the GLB and renders `idle` and `walk`. Argument `EEVEE` must be `BLENDER_EEVEE`.
- `rigify_fbx_probe.py`: Rigify enable and generate, plus FBX import timing.
- `api_probe.py`: action and slot API check.
