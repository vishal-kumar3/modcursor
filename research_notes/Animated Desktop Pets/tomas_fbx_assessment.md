# TOMAS_RIG_1.fbx assessment

File: `assets/models/tom/TOMAS_RIG_1.fbx` (untracked, not gitignored; 4,071,292 bytes).

## 1. What the file is

**Verified (header strings):**
- Kaydara FBX binary. Header/version fields are present.
- `Creator`, `Original|ApplicationName`, and `LastSaved|ApplicationName` all read
  `xxxxxxx (stable FBX IO)`, version `5.3.0`. That is Blender's FBX exporter with its
  vendor/name fields anonymised. So the file was last written by Blender 5.x's FBX export.
- `Title`, `Subject`, `Author`, `Keywords`, `Revision`, `Comment` are empty.
- Object names: `body_geo`, `body_geoBase`, ~100 `body_proxy_N_geo`, `tomas_brow_geo`, and
  control nodes such as `hip_bend_control`, `L_arm_ik_parent_head`, `L_hip_backPsd_1_locator`.
- Deformer/Skin/Cluster/Pose/AnimationStack/AnimationCurve/Video/Texture object-type tokens
  have zero occurrences in the file's raw bytes.

**Unverified:**
- The "Daz/Genesis" origin is an inference from the naming pattern (`body_geo`/`Base`,
  `_proxy`, `_control`, `_loc`, `Psd` pose-space locators). No Daz, Renderosity, or Sketchfab
  identifier appears in the file, and the creator is not identifiable from the file alone.
- The `tomas` name may refer to a character name, a model name, or the file creator. Unknown.
- Which store, creator, and licence this came from must come from the owner's purchase or
  download record.

## 2. Redistribution

**Verified:** the Daz 3D EULA (fetched from `https://www.daz3d.com/eula`, undated page
snapshot) says, in summary:
- The licence is non-exclusive, non-transferable, and "for use solely by User".
- "User does not have the right to provide the Content to others in any form or on any media."
- User "shall not give, sell, rent, lease, sublicense, or otherwise transfer or distribute any
  Content on a temporary or permanent basis without the prior written consent of DAZ."
- Publishing is allowed for 2D renders/animations only. The EULA forbids publishing "any ...
  software applications, data or any other product from which any Content ... can be separately
  exported, extracted or de-compiled into any re-distributable form or format."
- Derived 3D works are allowed only under conditions, including that they require DAZ content
  to function and can be taken down on DAZ's request.

**Conclusion:** if this mesh and rig came from a Daz store item, shipping it in the repo or in
the `.deb` would breach the EULA. That applies even though the repo is MIT. The FBX is raw
mesh and rig data, not a render, so the 2D-output exception does not help.

**Unverified / owner must check:**
- Whether the actual source is Daz at all.
- Whether a different store (Renderosity, Sketchfab, CGTrader, Turbosquid) applies. Each has
  its own licence.
- Any Daz "free" or "CC" licence attached to the specific product page.
- Whether a purchase or licence record exists for the file.

This is not legal advice. The owner must confirm the source licence before any distribution.

## 3. Usability for modcursor

**Verified (from the earlier Blender inspection and the byte scan):**
- No armature object, no skin weights (`body_geo` has no vertex groups), no shape keys
  reported, no actions or animations, no embedded images or textures.
- `body_geo`: 8,237 verts, 16,410 tris. Single material `Default_Material` with no textures.
- 148 EMPTY objects used as control nodes. They are not bound to the mesh.

**Consequences (verified by the above):**
- The mesh is static and unbound. Moving the 148 empties would not deform the body. The
  pipeline's node-transform clips would move the empties, not the surface.
- Driving skeletal animation or a Walk/Idle cycle needs a bound skeleton plus weights, or a
  per-mesh rigid-part rig (one object per body part, parented to bones). Neither exists in this
  file.
- No textures: the model would render with a flat material. Texture data would have to come
  from the original source or be re-authored.
- The pipeline (per `crates/modcursor/src/model/asset.rs`) accepts only binary GLB with
  node-transform clips. No skinning or morphs. So even with weights, this FBX cannot run
  as-is.

**Estimated GLB size (unverified estimate):**
- Vertex data: around 32 bytes per vertex (position, normal, UV). Body alone is about 264 KB.
- Indices: about 12 bytes per triangle. Body alone is about 197 KB.
- Whole scene with about 100 proxy meshes and textures stripped: likely about 1 to 2 MB.
  Well under the 8 MiB cap. The real figure needs a Blender export test.
- Cleanup needed: delete or hide `body_proxy_*` meshes (clothing or fit proxies; purpose
  unverified), delete the 148 control empties, apply transforms, and remove unused materials.
  Those are the main size and complexity wins.

**What would make it usable:**
1. Re-export from the source tool (Daz Studio or other) with the armature, skin weights, and
   the intended pose or animation, using FBX or GLB export with "Export skeleton" or bake
   options. Clean up proxies and textures at source.
2. Or retarget the animations to a cat rig in Blender (a cat model with its own bones), then
   export GLB with skinning and the clips.
3. Either way, the pipeline needs skinning support first. The current loader does not
   support it, so this asset is blocked on a loader change as well.

## 4. Recommendation

**Do not ship it. Do not commit it.**

- Licence: the Daz EULA prohibits redistribution, and the source is unconfirmed. This blocks
  shipping regardless of technical quality.
- Usability: it is a static, unbound mesh with no textures and no animation. It needs a
  re-export or retarget, and the loader needs skinning support.

Practical path:
- Keep the file locally, outside git, for personal experiments only, if the owner has a licence.
- Find a redistributable model (CC0 or CC-BY with clear attribution, or a commissioned one), or
  re-export a properly licensed cat rig with skin and clips.
- If the owner wants this character specifically, add a user-supplied model path to the app so
  users load their own files, and do not bundle the file.
- Remove `assets/models/tom/` from the working tree before any commit, or add it to
  `.gitignore`. Pick one and record the decision.

## Verified vs unverified summary

| Statement | Status |
|---|---|
| Blender stable FBX IO 5.3.0 is the writer; author/title fields empty | Verified (strings) |
| No Deformer/Skin/Cluster/Pose/AnimationStack/Texture tokens in the bytes | Verified (byte count) |
| No armature, skin, animations, textures; 148 empties; body_geo 8,237 v / 16,410 t | Verified (earlier Blender inspection) |
| Daz/Genesis origin | Unverified inference from names |
| Daz EULA forbids redistribution of Content | Verified (fetched EULA text, undated) |
| Actual source store and licence of this file | Unverified, owner must confirm |
| GLB size about 1–2 MB after cleanup | Unverified estimate |
| Current loader cannot run skinned clips | Verified from the earlier asset.rs review in the task brief |
