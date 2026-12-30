# Fox

A skinned low-poly fox from Quaternius' "Ultimate Animated Animals" pack (July 2021), CC0 1.0.

- Model: `model.glb` (one mesh, one skin, 12 clips)
- Converter: `convert_fox.py path/to/glTF/Fox.gltf`
- Preview: `preview.png`
- License: `LICENSE.txt`

Clips: `Attack`, `Death`, `Eating`, `Gallop`, `Gallop_Jump`, `Idle`, `Idle_2`,
`Idle_2_HeadLow`, `Idle_HitReact1`, `Idle_HitReact2`, `Jump_ToIdle`, `Walk`.

`manifest.json` builds each state from these clips: clip pieces (sub-range, reversed, frozen),
body "root" curves and Neck, Head, Ear and Tail rotations. Feet follow IK bones, so leg bones
are never offset. `Idle_2` is unused.

The converter replaces the five flat material colours with a palette texture, and adds a
root node that scales, centres and lifts the fox so rotated poses stay in the canvas.
Geometry, skin and animations are unchanged.
