# Asset and tool survey: rigged cat for modcursor

Checked: 2026-12-30. Sources are the primary pages or repo files cited per row. "Unverified" means I could not fetch the primary source, so the claim is not confirmed.

## (a) Rigged cat / quadruped characters

| Option | License (source) | Redistributable in an open-source package? | Notes | Status |
|---|---|---|---|---|
| Quaternius **Ultimate Animated Animal Pack** | CC0 (quaternius.com/packs/ultimateanimatedanimals.html) | Yes | 12 animals, animated, glTF/FBX/OBJ/Blend. Formats and CC0 confirmed. Whether a cat is in the pack is **unverified**; check the download before relying on it. | Verified license; contents unverified |
| Quaternius other animal/creature packs | CC0 per pack page (check each page) | Yes, if CC0 on the pack page | Pick a pack whose page shows CC0. | Pack-by-pack check needed |
| Rigify metarig `Animals/cat.py` (rig template, not a mesh) | GPL, from Blender source (COPYING: GPL) | Yes for the rig code; not a character | Generates a cat skeleton and controls on any mesh you supply. Lets you build a cat rig from a CC0 mesh. | Verified in blender/blender repo |
| Mixamo | Adobe FAQ: free for games/commercial use. Terms of Service not fetched. | **Not confirmed.** Do not bundle Mixamo files without reading the ToS | Humanoid only (Adobe FAQ: "auto-rigger and animation libraries are for bipedal humanoids only"). Not useful for a cat. | Verified: humanoid only |
| Daz 3D content | Daz EULA (daz3d.com/eula), section 1.0 "License Restrictions": content may not be provided "to others in any form or on any media" and may not be published "in any re-distributable form". | **No.** Cannot ship in the package | Also restricted for 3D works. | Verified: not redistributable |

## (b) Auto-rig / retarget / animate tools

| Tool | License / cost | CLI or scriptable? | Quadruped support | Status |
|---|---|---|---|---|
| **Blender + Rigify** (apt: `blender` 3.4.1 in bookworm) | Blender GPL (COPYING). Rigify is bundled. | **Yes.** `blender -b file.blend --python script.py` runs headless. | Yes: `metarigs/Animals/` has `cat.py`, `horse.py`, `wolf.py`, `bird.py`, `shark.py`. | Verified in source. Confirm the cat metarig exists in the bookworm 3.4 build. |
| Cascadeur | Free: non-commercial only, exports `.casc` only. Indie: exports FBX/DAE, commercial use under $100k/yr. Pro: unlimited commercial use, quadruped autoposing and retargeting. (cascadeur.com/plans) | GUI. Not headless. | Yes: "Quick rigging, AutoPosing and one-click retargeting for 4-legged animals, cats" (cascadeur.com). | Verified on the vendor site. GLB/glTF export on paid tiers unverified. |
| Mixamo | See (a). | Web only | No (humanoid only) | Not for a cat |
| AccuRIG (Reallusion) | Not verified: reallusion.com pages returned 404 | Unknown | Unknown | Unverified; do not rely on it |
| Auto-Rig Pro (Blender add-on, Blender Market) | Paid commercial add-on; Blender Market returned 403 | Via Blender Python | Unverified | Unverified |
| Rokoko Blender add-on (`Rokoko/rokoko-studio-live-blender`) | LGPL-3.0 (repo LICENSE.md). Requires a Rokoko Studio account to use the live mocap feed. | Blender add-on | Humanoid-focused mocap retarget | Not a rigger; mocap only |

**Pick for (b):** Blender + Rigify, run headless. It is the only option here that is scriptable, free, and has a cat template. It drives the build pipeline: generate the rig, bake named clips, export glTF.

## (c) glTF tools (CLI / npm / pip / apt)

| Tool | What it does | License | Install | Status |
|---|---|---|---|---|
| **glTF-Transform CLI** (`@gltf-transform/cli` 4.5.1) | `inspect`, `validate`, `optimize`, `meshopt`, `draco`, `prune`, `dedup`, `join`, `partition` | MIT (npm metadata, repo) | `npm install --global @gltf-transform/cli` | Verified: maintained (pushed 2026-12). Recommended for inspect and validate |
| **meshoptimizer / gltfpack** (`gltfpack` 1.3.0 on npm; native binaries on GitHub releases) | Optimizes mesh and animation for runtime, can compress with meshopt codecs | MIT (LICENSE.md) | `npm install -g gltfpack` (native binary recommended for large files) | Verified: pushed 2026-12 |
| **glTF-Validator** (`gltf-validator` 2.0.0-dev.3.10) | Spec-conformance validation, JSON report | Apache-2.0 (LICENSE) | `npm install -g gltf-validator` (npm version is a dev build) | Verified: Khronos repo active (pushed 2026-11). Also in glTF-Transform as `validate` |
| gltf-pipeline (`gltf-pipeline` 4.3.1) | glTF/GLB conversion, Draco | Apache-2.0 (README) | `npm install -g gltf-pipeline` | Verified: maintained. Mostly superseded by glTF-Transform |
| Assimp (`assimp-utils` 5.2.5 in bookworm) | Converts many formats (FBX, DAE, OBJ) to glTF; `assimp info` for inspection | BSD-style (LICENSE) | `sudo apt install assimp-utils` (system package; run only if you choose to) | Verified via `apt-cache policy` |
| FBX2glTF (`fbx2gltf` 0.9.7-p1 on npm) | FBX to glTF/GLB | BSD-3-Clause (README). GitHub reports NOASSERTION. | `npm install -g fbx2gltf` (wrapper) | Verified: repo not archived. Only needed if you have FBX input |
| pygltflib (pip 1.16.5) | Python glTF read/write for custom checks | MIT (not re-verified) | `pip install pygltflib` | Verified on PyPI index |

**Pick for (c):** glTF-Transform CLI (`inspect`, `validate`, `optimize`) plus gltfpack for shipping. Use glTF-Validator for conformance checks.

## Recommended path

1. **Character:** a CC0 cat or animal mesh (Quaternius CC0 pack; confirm the cat is in it). Do not use Mixamo or Daz.
2. **Rig:** Blender 3.4 from apt, headless, with the Rigify `cat` metarig, generated by a Python script in the repo.
3. **Clips:** author named clips as Blender actions, export glTF, then `gltf-transform validate` and `inspect`. Run `gltfpack` for the shipped build.
4. **Licenses in the package:** record the CC0 source and the Blender/Rigify GPL in the packaging notes.

## Open items

- AccuRIG, Auto-Rig Pro, and Mixamo ToS not verified. Do not rely on them without checking.
- Confirm the Quaternius animal pack includes a cat and that its glTF has the expected clip names.
- Confirm Rigify `cat` metarig in Blender 3.4 (bookworm) versus the upstream version.
- Cascadeur glTF export on paid tiers is not listed on the plans page.
