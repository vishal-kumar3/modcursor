# Implementation Status

Last updated: 2026-12-27

## Summary

The base application on `develop` (`67019e3`) used a 2D tiny-skia vector renderer. The approved
Milestone 1 adds an opt-in 3D voxel-chicken renderer while retaining 2D as the default.

The worktree is **not** clean: `PLAN.md`, `README.md`, and `REPO_MAP.md` have uncommitted
planning notes, and `assets/` and `planning/` are untracked. Preserve them.

## Active features

| Feature | State | Planning file | Implementation |
| --- | --- | --- | --- |
| 3D models: Milestone 1 (voxel chicken) | Approved, implemented and verified | [3d-cat-model-renderer](features/3d-cat-model-renderer.md) | `--model voxel-chicken` |
| 3D models: catalog, customization, import, marketplace | Discussion (deferred) | same file, "Deferred" | Not started |

## Checkpoint

**Current: Gates 1–7 passed.** GNOME 43/46/48 passed in both 2D and 3D after retrying the
container build with HTTPS apt sources. Existing user edits and untracked model/planning files
are preserved.
Baseline release binary: 6,355,584 bytes. Existing `.deb`: 1,988,776 bytes.
`cargo test --locked` passed (14 unit tests); `./tests/e2e/run.sh` passed (X11 and integrations,
0 failures).

| Gate | Meaning | State |
| --- | --- | --- |
| Plan review | Asset, license text, and code boundary checked | Done |
| 1 | wgpu builds and finds hardware and software adapters; size limit | Done |
| 2 | Loader and mapping unit tests | Done |
| 3 | Offscreen renders tested and visually inspected | Done |
| 4 | Installed package runs the model | Done |
| 5 | X11 runtime, both modes, and error paths | Done |
| 6 | GNOME 43/46/48 runtime, both modes | Done |
| 7 | Docs and final checks | Done |

## Verified in the review

- GLB: glTF 2.0, node-transform clips `Idle`, `Walk`, `Flap`; no skin, morph targets, cameras,
  or lights; one OPAQUE textured material; faces +Z with feet at y = 0.
- `manifest.json` resolves all 17 brain states without edits.
- License name, author, source, and credit agree across `LICENSE.txt`, package `README.md`, and
  GLB metadata. Checked against local files only.
- `cargo info`: wgpu 31.0.1 has MSRV 1.87 and the planned features. Not compiled.

## Gate 1 results

- wgpu 31.0.1 headless clear/readback spike compiled on Debian 12; clippy passed.
- Default Vulkan adapter: AMD Radeon Graphics (RADV RENOIR); readback passed.
- Forced `WGPU_BACKEND=vulkan` with the lavapipe ICD: llvmpipe Vulkan adapter; readback passed.
- Release binary: 6,355,072 bytes (below 20 MiB).
- wgpu 31 API adaptation: use `InstanceDescriptor::new_without_display_handle`, include its
  added fields, handle `Queue::submit`'s optional submission index, and unwrap fallible mapped
  ranges. These are implementation-level API differences, not scope deviations.

## Gate 2 results

- Added `State::ALL` and the manifest-driven GLB loader.
- Targeted loader tests pass for the shipped package, all 17 state mappings, fallback resolution,
  missing mapping/clip, fallback cycles, unsafe asset filenames, skin rejection, feet origin, and
  +Z head orientation. Core state tests pass.

## Gate 3 results

- Implemented node-transform sampling, looping, shortest-path quaternion interpolation,
  hierarchy matrices, clip switching with 0.12 s blending, and the headless offscreen renderer.
- The ignored GPU image test passed on RADV hardware and lavapipe. It covered all states,
  both yaws, spin angles, 0.5x/3x sizes, binary alpha, transparent borders, animation changes,
  and the destroyed-device error path.
- Visually inspected rendered Idle/Walk/Flap images facing both directions on the hardware
  adapter and lavapipe. Palette colors are correct; no clipping observed.

## Gates 4–5 results

- Built the `.deb` with the model files, attribution, and GPU runtime recommendations. Its
  checksum verified; the installed package ran `--model voxel-chicken` without an override path.
- `./tests/e2e/run.sh` passed in default 2D and opt-in 3D. The 3D CPU check was 5% on lavapipe;
  X11 click-through, pause, quit, scale, and cursor restoration after `SIGKILL` passed.
- All seven model startup error cases reported the cause and left no window/socket or hidden
  pointer. E2E screenshots/logs were inspected.
- Initial GNOME E2E attempt: all 2D/3D checks passed for variants 43 and 46; the 48 image failed
  during apt setup before the test ran. This is an environment/setup failure, not an application
  test failure; retry with HTTPS before closing Gate 6.
- `APT_HTTPS=1 ./tests/e2e/gnome.sh 43 46 48` passed all runtime checks in 2D and 3D; inspected
  the model screenshots for all three variants.

## Final verification

- `cargo fmt --all -- --check`, `cargo clippy --locked --all-targets -- -D warnings`,
  `cargo test --locked -p modcursor`, and `cargo test --locked -p modcursor-core` passed.
- Both ignored headless GPU tests passed on the hardware adapter and forced lavapipe.
- Final `./tests/e2e/run.sh` passed the X11 suite in 2D and 3D, all seven requested-model error
  paths, and its integrations. The final-code package passed GNOME 43/46/48 runtime checks in
  both 2D and 3D.
- Rebuilt the final `.deb`; `sha256sum -c dist/SHA256SUMS` passed. The release binary is
  12,062,616 bytes (under the 20 MiB limit); the package is 3,815,600 bytes.
- No plan deviations. The wgpu 31 API adjustments recorded under Gate 1 are implementation-level
  adaptations.

## Completed (implementation)

- Rust workspace and core state machine; idle, movement, reaction, and inactivity states.
- 2D tiny-skia cat renderer.
- X11 overlay with click-through shaping; GNOME 43 and 45+ extensions.
- Tray, CLI, IPC, audio, shell hooks, autostart, Debian packaging.
- X11, integration, and GNOME E2E scripts.
- Voxel chicken GLB and license package loaded from the packaged model asset directory.

## Open items

- Owner to confirm before a release: the model's CC BY 4.0 grant at its source, what
  "Modifications" covers, and the provenance of `preview.png`.
- `preview.png` is much darker than the model's palette; not usable as a golden image.
- Owner visual approval of model size, angle, lighting, and the click-to-animation mapping.
- Platform follow-up: Windows backend; native Wayland pointer support outside GNOME; other
  compositors remain XWayland best-effort.

## Motion expansion

- Slow pointer movement enters `Walk` at 6 px/s instead of 20 px/s.
- `Walk` is held for 0.35 s of near-stationary movement before returning to `Idle`.
- Smoothed pointer velocity drives locomotion cadence, stride amplitude, and Walk/Run clip speed.
- The model turns with the filtered cursor movement vector using the model's forward-axis offset.
- Node-level procedural motion covers every brain state, including idle, locomotion, reactions,
  sleep/wake, sit/lie, stretch, meow, hiss, and confusion.

## Motion expansion verification

- `cargo test --locked -p modcursor-core` passed.
- Core speed/direction tests and model all-state motion/stride-scaling tests passed.
- Hardware Vulkan model rendering passed; packaged X11 2D and llvmpipe 3D E2E checks passed.
- The Debian package rebuilt successfully and `./tests/e2e/run.sh` passed with zero failures.
- GNOME 43/46/48 passed in 2D and 3D with zero failures.

## Next concrete action

Milestone 1 implementation and verification are complete. Before publishing, the owner must
confirm the model's source-page CC BY 4.0 grant, export provenance/modifications, preview
provenance, and visual approval. Deferred catalog, customization, import/export, marketplace,
and animation-editor work remains out of scope.

## Skinned fox

Added `assets/models/fox/` (CC0, provisional state mapping) and CPU skinning for one-skin meshes.
Core (27) and app (26) tests, the 3 headless GPU tests, clippy, fmt and `build-deb.sh` passed.
The `tests/e2e/` suites were not run.

## 3D animation overhaul (renderer)

Added root channels, manifest clip pieces and bone offsets, 2D effects and the fox's per-state
mapping. Unit and headless GPU tests, clippy and fmt pass; `tests/e2e/` was not run and live
motion is unreviewed. Open: the brain's `LOAD_TIME` (1.5 s) and hiss (1.3 s) are shorter than the
2.4 s and 1.6 s animations.
