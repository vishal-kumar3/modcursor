# Feature: 3D Cat Model Renderer

State: **Approved (Milestone 1 only)**. Implementation not started.
Plan reviewed 2026-12-27. Everything under "Deferred" is still discussion, not approved.

## Approach

Add an **opt-in** 3D renderer, `modcursor --model voxel-chicken`, that returns the same
`tiny_skia::Pixmap` that `modcursor_core::render` returns. Everything around it stays as it is.

```text
Platform input -> CatBrain -> Frame { x, y, state, pose }          (unchanged)
                                |
          no --model: core::render        --model: ModelRenderer::render
                                |
                             Pixmap  -> X11 shape window | PNG -> GNOME actor   (unchanged)
```

- The GPU renders offscreen into a texture, which is read back to the CPU. There is no wgpu
  surface or swapchain, so X11 transparency keeps using XShape and GNOME keeps receiving PNGs.
- No change to `CatBrain` behaviour, IPC lines, the D-Bus interface, `platform/`, or either
  extension.
- Without `--model` the 2D cat behaves exactly as today. Replacing 2D as the default is a later
  decision.
- Once `--model` is given, any failure is reported and the process exits. It never draws the 2D
  cat instead.

## Approved scope: Milestone 1

In:

- The `voxel-chicken` package: load, validate, and render on X11 and GNOME.
- `Idle`, `Walk`, `Flap` node-transform animation (translation, rotation, scale; LINEAR).
- A 0.18 s cross-fade on clip or behavior-state change.
- Whole-model left/right yaw, `spin` and `roll` from `Frame.pose`.
- Packaging, attribution, tests.

Out (see "Deferred"): skinning, morph targets, a tabby model, model catalog, `model` CLI/IPC
commands, tray selection, import/export, user customization, animation editor, marketplace,
shadows, anti-aliasing, PBR lighting, Windows.

## Verified asset facts

Read from the GLB JSON and binary chunks of `assets/models/voxel-chicken/model.glb`
(42,728 bytes, SHA-256 `77a8d359…779f2c1`, currently untracked in git).

| Item | Fact |
| --- | --- |
| Container | glTF 2.0 binary; generator `glTF-Transform v4.5.1`; one JSON and one BIN chunk; no external URIs; no `extensionsUsed` |
| Scene | One scene, root node `Chicken`, no root transform |
| Hierarchy | `Chicken` -> `Body`, `Leg_L`, `Leg_R`; `Body` -> `Head`, `Wing_L`, `Wing_R` |
| Transforms | Rest pose is translation only (no rotation, scale, or `matrix`) |
| Skin | None. No `skins`, `JOINTS_0`, `WEIGHTS_0`, or morph targets |
| Geometry | 6 meshes, 1 indexed triangle primitive each, 232 triangles; `POSITION`, `NORMAL`, `TEXCOORD_0`; u16 indices; stride 32 |
| Bounds (rest) | x -0.12..0.12, y 0.00..0.51, z -0.21..0.21 |
| Orientation | Y up, feet at y = 0, **faces +Z** (head at +Z, tail at -Z); `Wing_L`/`Leg_L` at +X |
| Material | One, `Voxel`: base colour texture, metallic 0, roughness 0.85; `alphaMode` absent = **OPAQUE**; single-sided |
| Texture | Embedded 256x256 **indexed** PNG palette, no `tRNS`; sampler sets repeat only, no filters |
| Cameras, lights | None. The application must supply both |

| Clip | Duration | Keys per channel | Visible motion |
| --- | --- | --- | --- |
| `Idle` | 2.4 s | 59 | Body tilt, head peck and turn, slight wing movement, legs still |
| `Walk` | 0.6 s | 15 | Legs swing, body bob and roll, head thrust, wings |
| `Flap` | 0.5 s | 13 | Wings raise, body lifts 0.036, legs tucked |

Each clip has 8 channels (rotation on `Body`, `Head`, both wings, both legs; translation on
`Body`, `Head`), all LINEAR, all with identical first and last values (seamless loops). No
channel targets `Chicken`, so there is no root motion. `Flap` starts in a posed position, which
is why the cross-fade is in scope.

`preview.png` (512x512 RGBA) shows the model very dark, with black legs. The palette is white
body, orange legs and beak, red comb. **Do not use the preview as a colour reference or golden
image.** The application does not load it.

These close the earlier open questions: origin is at the feet, walking is in place, and `Flap`
maps as `manifest.json` already says.

## Exact state-to-clip mapping

`manifest.json` resolution for each `State::as_str()` name:
`animations[name]`, otherwise follow `fallback[name]` until an entry exists in `animations`.
A missing entry, a cycle, or a clip name absent from the GLB is a startup error.

| Brain state | Clip | Via |
| --- | --- | --- |
| `idle` | `Idle` | direct |
| `walk` | `Move` | direct |
| `run` | `Walk` with cursor-speed-scaled playback | direct |
| `flap` | `Flap` | manifest alias |
| `sit`, `lie_down`, `sleep` | `Rest` | direct |
| `paw_left`, `paw_right`, `paw_both` | `LeftClick`, `RightClick`, `MiddleClick` | direct |
| `spin_fall`, `purr_turn` | `ShakeHard`, `ShakeGentle` | direct |
| `scroll_up`, `scroll_down` | `ScrollUp`, `ScrollDown` | direct (pointer scroll) |
| `volume`, `load`, `drag` | `Volume`, `Load`, `Drag` | direct (`react volume`, `react load`, left-button drag) |
| `wake`, `roll`, `stretch`, `meow`, `hiss`, `confuse` | `Idle` plus procedural node motion | fallback |

- `flap` is a manifest alias, not a brain state. `modcursor react flap` still meows, as any
  unknown name does today.
- These are declared mappings in the data, not error recovery. Log the fallback states once at
  startup.
- Motion expansion for M1: the chicken asset has an authored clip for every brain state that has
  a named behaviour. Only the states that fall back to `Idle` (wake, roll, stretch, meow, hiss,
  confuse) get the procedural head, body, wing, and leg transforms; authored states skip that layer.
- Smoothed cursor velocity drives locomotion cadence, stride size, and Walk/Run clip playback;
  filtered velocity direction drives model facing.
- Whole-model spin, roll, and model-transform pitch remain independent of node animation.

## License and attribution

`LICENSE.txt`, the package `README.md`, and the GLB `asset.copyright` / `asset.extras` agree:
title "Voxel Chicken", author vinish.dev, source `https://vinish.dev/free-3d-models/`, CC BY 4.0.
`manifest.json` only points to `LICENSE.txt`. Required credit string:

```text
"Voxel Chicken" by vinish.dev (https://vinish.dev/free-3d-models/), CC BY 4.0
```

M1 obligations:

- Ship `LICENSE.txt` and the package `README.md` next to the GLB in the `.deb`.
- Append the credit, license URL `https://creativecommons.org/licenses/by/4.0/`, and a
  modification note to `/usr/share/doc/modcursor/copyright`, and add them to README "Credits".
- The README Credits sentence saying all art in the repository is original must be corrected.
- State that the repository's MIT license does not cover `assets/models/voxel-chicken/`.
- State that Modcursor renders the model with its own lighting and camera and does not alter the
  file. If the GLB is ever edited, say so in `LICENSE.txt`.

Not verifiable from the repository (owner to confirm before publishing a release):

- The source URL is a general listing page; nothing local proves this model is offered there
  under CC BY 4.0.
- Whether the `glTF-Transform` export changed the author's original. The "Modifications" text in
  `LICENSE.txt` does not actually say.
- Who made `preview.png` and under what terms.
- `LICENSE.txt` links to the legal code rather than including it, and has no separate copyright
  year or warranty-disclaimer notice from the author.

## Dependency decision

Add to `[target.'cfg(target_os = "linux")'.dependencies]` in `crates/modcursor/Cargo.toml`:

```toml
wgpu = { version = "31", default-features = false, features = ["std", "vulkan", "gles", "wgsl"] }
gltf = { version = "1.4", default-features = false, features = ["utils", "names"] }
glam = "0.30"
pollster = "0.4"
bytemuck = { version = "1", features = ["derive"] }
```

- Checked with `cargo info`: wgpu 31.0.1 declares MSRV 1.87 (local toolchain is 1.91), and the
  listed features exist. **Nothing has been compiled.**
- `gltf` without `import` avoids the `image` crate. Read `Gltf::from_slice(..).blob` and decode
  the palette PNG with the existing `png` dependency using `Transformations::EXPAND`.
- wgpu loads Vulkan or EGL at run time, so the 2D mode keeps starting without them. Add
  `Recommends: libvulkan1, mesa-vulkan-drivers, libegl1, libgl1-mesa-dri` in
  `packaging/build-deb.sh`; `Depends` stays unchanged because 3D is opt-in.
- Cost: a much larger dependency tree, longer LTO builds, and a GPU failure surface for a
  232-triangle model. A CPU rasterizer would avoid all of it. WGPU is kept because it is the
  project's stated direction for later models; Gate 1 is the point to revisit that.

## Rejected approaches

| Rejected | Why |
| --- | --- |
| wgpu surface / swapchain on the winit window | X11 overlay has no ARGB visual and may have no compositor; GNOME needs PNG anyway |
| Bevy, `rend3`, or another engine | Own loop and windowing; far larger than the need |
| Three.js / webview / external render process | Second runtime, new IPC, new crash and cursor cases |
| Blender pre-rendered sprite sheets | Loses live animation and the model-loading path this milestone exists to prove |
| Rendering inside the GNOME extensions | Two JS renderers and a D-Bus redesign |
| GPU code or file loading in `modcursor-core` | Breaks the no-I/O rule |
| `Renderer` trait, plugin system, scene graph, ECS | Two renderers need one `enum` |
| Skinning, morph targets, CUBICSPLINE now | No asset needs them; untestable |
| Editing the GLB or adding clips for missing states | Changes a licensed asset; not needed to prove the pipeline |
| Retrying or recreating a lost device | Exit cleanly in M1 |
| MSAA / semi-transparent shadow | X11 shape is 1-bit, so partial alpha becomes dark fringes |

## File map

| Path | Change |
| --- | --- |
| `crates/modcursor-core/src/brain.rs` | Add `State::ALL` only |
| `crates/modcursor/Cargo.toml`, `Cargo.lock` | Dependencies above |
| `crates/modcursor/src/main.rs` | `#[cfg(target_os = "linux")] mod model;` |
| `crates/modcursor/src/model/mod.rs` | create: `ModelRenderer`, playback clock, models directory |
| `crates/modcursor/src/model/asset.rs` | create: manifest, GLB validation, mapping (no GPU) |
| `crates/modcursor/src/model/anim.rs` | create: sampling, cross-fade, world matrices (no GPU) |
| `crates/modcursor/src/model/gpu.rs`, `shader.wgsl` | create: offscreen pipeline and readback |
| `crates/modcursor/src/cli.rs` | `--model <id>`, `RunOpts.model` |
| `crates/modcursor/src/overlay.rs` | Renderer selection, early init, error shutdown |
| `packaging/build-deb.sh`, `install.sh` | Install the package; attribution; `Recommends` |
| `tests/e2e/x11.sh`, `run.sh`, `gnome.sh`, `gnome_inside.sh` | 3D passes |
| `tests/e2e/model_errors.sh` | create: failure-path checks |
| `README.md`, `ARCHITECTURE.md`, `REPO_MAP.md` | Usage, design, credits, layout |
| `assets/models/voxel-chicken/` | Commit as is; no content change |

Not touched: `platform/*`, `ipc.rs`, `tray.rs` (icon stays the 2D cat), `autostart.rs`
(autostart stays 2D), `gnome/`, `draw.rs`.

## Steps, in order

Do not start a step until the previous gate passes. Snippets fix names and behaviour; they have
not been compiled.

### 0. Baseline

Record `git status`, release binary size (6,355,584 bytes in the existing `target/`, rebuild to
confirm), `.deb` size, and a passing `cargo test --locked` and `./tests/e2e/run.sh`. Keep the
user's uncommitted edits to `PLAN.md`, `README.md`, `REPO_MAP.md`, `assets/`, and `planning/`.

### 1. Dependency spike — `crates/modcursor/Cargo.toml`, `src/model/gpu.rs`

Add the dependencies. Create the headless device and read back one cleared texture, as an
`#[ignore]` test. Confirm the exact wgpu 31 descriptor, `PollType`, error-scope, and
device-lost signatures against the resolved crate source.

**Gate 1:** builds on Debian 12; clippy clean; adapter obtained on hardware and on lavapipe
(`VK_ICD_FILENAMES` pointing to the lvp ICD); release binary under 20 MB. If any fails, stop
and take the CPU-rasterizer question back to the user.

### 2. State list — `crates/modcursor-core/src/brain.rs`

```rust
impl State {
    pub const ALL: [State; 17] = [
        State::Idle, State::Walk, State::Run, State::Sit, State::LieDown, State::Sleep,
        State::Wake, State::PawLeft, State::PawRight, State::PawBoth, State::SpinFall,
        State::PurrTurn, State::Stretch, State::Meow, State::Roll, State::Hiss, State::Confuse,
    ];
}
```

### 3. Loader — `crates/modcursor/src/model/asset.rs`

```rust
#[derive(serde::Deserialize)]
#[serde(deny_unknown_fields)]
struct Manifest {
    id: String, name: String, species: String, version: u32,
    glb: String, license: String, preview: String, scale: f32,
    required_animations: Vec<String>, optional_animations: Vec<String>,
    animations: BTreeMap<String, String>, fallback: BTreeMap<String, String>,
}

pub struct Trs { pub t: Vec3, pub r: Quat, pub s: Vec3 }
pub struct Node { pub name: String, pub parent: Option<usize>, pub rest: Trs, pub mesh: Option<usize> }
pub enum Keys { Translation(Vec<Vec3>), Rotation(Vec<Quat>), Scale(Vec<Vec3>) }
pub struct Channel { pub node: usize, pub times: Vec<f32>, pub keys: Keys }
pub struct Clip { pub name: String, pub duration: f32, pub channels: Vec<Channel> }
pub struct Vertex { pub position: Vec3, pub normal: Vec3, pub uv: [f32; 2] }
pub struct Mesh { pub vertices: Vec<Vertex>, pub indices: Vec<u32> }
pub struct Texture { pub width: u32, pub height: u32, pub rgba: Vec<u8> }
pub struct Model {
    pub nodes: Vec<Node>, pub meshes: Vec<Mesh>, pub clips: Vec<Clip>,
    pub texture: Texture, pub scale: f32,
    pub state_clips: HashMap<&'static str, usize>,
}

pub fn load(dir: &Path) -> anyhow::Result<Model>;

fn resolve<'a>(m: &'a Manifest, name: &'a str) -> anyhow::Result<&'a str> {
    let mut key = name;
    for _ in 0..=m.fallback.len() {
        if let Some(clip) = m.animations.get(key) {
            return Ok(clip);
        }
        key = m.fallback.get(key).with_context(|| format!("no animation or fallback for '{key}'"))?;
    }
    bail!("fallback cycle at '{name}'")
}
```

Validate, with the file path in every error:

- `version == 1`; `id` equals the directory name; `scale` finite, 0.25..=4.0.
- `glb` and `license` are plain file names (no separators or `..`) and exist; GLB at most 8 MiB.
- Every `required_animations` name and every `State::ALL` name resolves; every referenced clip
  exists.
- Reject rather than ignore: `extensionsRequired`, external URIs, skins, morph targets or
  `weights` channels, non-LINEAR samplers, non-triangle primitives, missing normals or UVs,
  `alphaMode` other than OPAQUE, a missing base colour texture, non-increasing key times.
- Cameras and lights in a file are not used. Document this; the current asset has none.

**Gate 2:** unit tests for steps 2–3 pass.

### 4. Animation — `crates/modcursor/src/model/anim.rs`

```rust
pub fn sample(model: &Model, clip: usize, time: f32) -> Vec<Trs>;   // loops; rest pose for untargeted nodes; slerp rotations
pub fn blend(from: &[Trs], to: &[Trs], k: f32) -> Vec<Trs>;
pub fn world_matrices(nodes: &[Node], local: &[Trs]) -> Vec<Mat4>;  // parent chain, any node order
```

**Skinning seam (do not implement):** clips already drive nodes, and `world_matrices` returns
every node. A later skinned model adds `Mesh::skin: Option<Skin { joints, inverse_bind }>` and
computes joint matrices from that same output. The loader stops rejecting `skins` then.

### 5. Renderer — `src/model/mod.rs`, `gpu.rs`, `shader.wgsl`

```rust
pub struct ModelRenderer { /* Model, Gpu, clip, time, blend pose, last pose */ }
impl ModelRenderer {
    pub fn load(id: &str) -> anyhow::Result<Self>;
    pub fn render(&mut self, frame: &Frame, scale: f32, dt: f32) -> anyhow::Result<Pixmap>;
}
```

- `id` must match `[a-z0-9-]+`. Models directory: `$MODCURSOR_MODELS_DIR` if set (only that);
  otherwise `<exe dir>/../share/modcursor/models`. The not-found error names the path and the
  variable.
- Clock: clamp `dt` to 0.1; restart time only when the **clip** changes (so `sit` -> `sleep`
  keeps idling and `walk` -> `run` keeps phase); cross-fade from the last drawn pose over 0.18 s.
- Size: `round(CANVAS * scale)`, as the 2D renderer. Recreate targets only when it changes.
- Transform vertices and normals on the CPU each frame (232 triangles) into one vertex buffer
  and draw once:

  ```text
  clip = ortho * view * Rz(-(pose.spin + pose.roll)) * Rx(+15 deg) * Ry(yaw) * T(-pivot) * node_world * position
  yaw  = -60 deg if pose.facing.cos() < 0 else +60 deg      (model faces +Z; 3/4 view toward travel)
  pivot = (0, 0.255, 0); ortho half-extent = 0.42 / manifest.scale; view = translate(0, 0, -2)
  ```

  Use `glam::Mat4::orthographic_rh` (depth 0..1), back-face culling, CCW front, `Depth32Float`.
  Over every keyframe of all three clips at both yaws, the farthest vertex is 0.306 from the
  pivot on screen, so no `spin`/`roll` angle can clip at half-extent 0.42 (`scale` 1.0).
- Colour: texture and target `Rgba8UnormSrgb`, nearest filtering, repeat wrap, clear
  `(0,0,0,0)`, **no MSAA, no blending**. Alpha is therefore exactly 0 or 255, so straight and
  premultiplied alpha are identical for both XShape and PNG.

  ```wgsl
  struct VIn { @location(0) pos: vec3<f32>, @location(1) normal: vec3<f32>, @location(2) uv: vec2<f32> }
  struct VOut { @builtin(position) pos: vec4<f32>, @location(0) normal: vec3<f32>, @location(1) uv: vec2<f32> }
  @group(0) @binding(0) var tex: texture_2d<f32>;
  @group(0) @binding(1) var smp: sampler;
  @vertex fn vs(v: VIn) -> VOut { return VOut(vec4(v.pos, 1.0), v.normal, v.uv); }
  @fragment fn fs(i: VOut) -> @location(0) vec4<f32> {
      let light = normalize(vec3(0.35, 0.6, 0.72));
      let k = 0.55 + 0.55 * max(dot(normalize(i.normal), light), 0.0);
      return vec4(textureSample(tex, smp, i.uv).rgb * k, 1.0);
  }
  ```

- Readback: rows are padded to `COPY_BYTES_PER_ROW_ALIGNMENT` (256); strip the padding. Wait
  with a 2 s timeout, never indefinitely.
- Adapter: backends `VULKAN | GL`, `LowPower`, no surface. A software adapter is allowed. Log
  `renderer 3d <id> (<adapter>, <backend>)`.
- Errors: wrap resource and pipeline creation in validation and out-of-memory error scopes.
  Set an uncaptured-error handler and a device-lost callback that store the message (the default
  uncaptured handler panics); `render` returns `Err` if one is stored. Map failures and
  timeouts are `Err` too.

**Gate 3:** ignored GPU tests pass, and a person or agent has looked at rendered PNGs of every
clip facing both ways. Colours must match the palette, and nothing may be clipped.

### 6. CLI — `crates/modcursor/src/cli.rs`

```rust
/// Draw a 3D model instead of the 2D cat, e.g. voxel-chicken
#[arg(long, global = true)]
pub model: Option<String>,
```

Add `pub model: Option<String>` to `RunOpts` and copy it in `run_opts`.

### 7. Wiring — `crates/modcursor/src/overlay.rs`

```rust
enum CatRenderer {
    Vector,
    #[cfg(target_os = "linux")]
    Model(Box<crate::model::ModelRenderer>),
}
impl CatRenderer {
    fn render(&mut self, frame: &Frame, scale: f32, dt: f32) -> Result<Pixmap>;
}
```

- In `run`, build it **after** `platform::open` and **before** `ipc::spawn_server`, the tray, and
  `set_cursor_hidden`. An init failure then leaves no socket, window, or hidden pointer. On a
  non-Linux build, `--model` is an error.
- Pass it to both loops and replace both `render(&frame, brain.scale)` calls.
- X11: render before `set_visible(true)`. On error, restore the pointer, set `self.error`, and
  `event_loop.exit()`.
- GNOME: on error, `hide_overlay()` and `set_cursor_hidden(false)` (report their failures
  through `Warnings`), then return the render error. `run` still removes the socket.
- Do not send render errors to `Warnings`; they are fatal, and there is no 2D branch.

### 8. Packaging — `packaging/build-deb.sh`, `install.sh`

Copy `assets/models/voxel-chicken` to `share/modcursor/models/voxel-chicken` (`/usr` in the
`.deb`, `$PREFIX` in `install.sh`), append the attribution to the `.deb` copyright file, and add
`Recommends`.

**Gate 4:** installed package runs `--model voxel-chicken` without `MODCURSOR_MODELS_DIR`.

### 9. Runtime tests — `tests/e2e/`

- `x11.sh`: `start()` adds `${MODEL:+--model "$MODEL"}`. Add one check that `SIGKILL` under
  `--replace-cursor` brings the pointer back. Existing follow, click-through, pause, scale,
  quit, and pointer checks run in both modes.
- `run.sh`: add `libvulkan1 mesa-vulkan-drivers` to the image; run `x11.sh` a second time with
  `MODEL=voxel-chicken` and `OUT=/tmp/e2e/3d`; then run `model_errors.sh`.
- `model_errors.sh`: for each of unknown id, `../x` id, missing models directory, truncated GLB,
  missing clip, missing license, and no usable GPU: nonzero exit, a message naming the cause,
  no `modcursor` window, no socket, pointer visible with `--replace-cursor`. Simulate no GPU
  with `VK_ICD_FILENAMES` and `__EGL_VENDOR_LIBRARY_FILENAMES` set to a nonexistent path, and
  confirm that this really yields no adapter.
- `gnome.sh` / `gnome_inside.sh`: add the Vulkan packages; run 43, 46, 48 once in 2D and once
  with `MODEL`, keeping pause, `SIGKILL`, quit, and pointer checks.

**Gate 5:** X11 suite passes in both modes, plus error checks; CPU check stays under the existing
25% on lavapipe. **Gate 6:** GNOME suite passes in both modes. Look at the screenshots.

### 10. Docs and final checks — `README.md`, `ARCHITECTURE.md`, `REPO_MAP.md`, `planning/STATUS.md`

Document `--model`, GPU packages, failure behaviour, limits, and credits. Replace README "3D
model direction" wording that promises skeletal animation now and replacement of the 2D cat.
Note that autostart and the tray icon remain 2D. Then run format, clippy, `cargo test --locked`,
and `./packaging/build-deb.sh`.

**Gate 7:** all checks pass and STATUS lists what was not covered.

## Required verification

| Level | Where | Checks |
| --- | --- | --- |
| Unit, no GPU | `asset.rs` | Shipped package loads; each `State::ALL` resolves per the table; missing mapping, cycle, absent clip, path traversal, and a skinned fixture are errors; feet at y = 0 and head at +Z |
| Unit, no GPU | `anim.rs` | Loop wrap; interpolation between keys; shortest-path rotation; child follows parent; blend endpoints |
| Integration, GPU (`#[ignore]`) | `model/mod.rs` | Via `CatBrain::tick` frames: alpha only 0/255; non-empty; no opaque border pixel across all states, spin angles, scales 0.5 and 3.0; `Walk` pixels change over time; left differs from right; after `device.destroy()`, `render` returns `Err` |
| Runtime | `tests/e2e/` | Step 9 |

Run GPU tests with `cargo test --locked -p modcursor -- --ignored`, once on hardware and once on
lavapipe.

## Behaviour and fallback matrix

No row substitutes the 2D cat for a requested model.

| Situation | Behaviour |
| --- | --- |
| No `--model` | 2D cat, as today (not a fallback) |
| Invalid or unknown id; missing models directory, manifest, GLB, or license | Exit 1 with path, before socket, window, or cursor hiding |
| Corrupt or unsupported asset; unresolved state; missing clip | Same |
| Missing `preview.png` | No effect; not loaded at run time |
| State mapped through manifest `fallback` | Declared clip plays; listed once in the log |
| No adapter, device request, shader, or pipeline failure | Exit 1 during startup; message suggests running without `--model` |
| Only a software adapter | Runs in 3D; adapter is logged |
| Device lost, uncaptured error, out of memory, readback failure or timeout | Hide cat, restore pointer, remove socket, exit 1; no retry. While paused, noticed on resume |
| PNG encode or `Present` failure | Exit with error, as today. Process exit restores the pointer (GNOME bus watch) |
| XShape or softbuffer failure | Unchanged: warned once |
| Pointer following | Unchanged: canvas centre at `Frame.x/y`; follow offset and `--replace-cursor` as today |
| Click-through | Unchanged: empty XShape input region; `affectsInputRegion: false` on GNOME |
| Transparency | Binary alpha; XShape bounding mask on X11, RGBA PNG on GNOME |
| Pause | No rendering; cat hidden; pointer restored |
| Quit | Pointer restored; overlay and socket removed |
| Panic, driver crash, `SIGKILL` | X server drops the XFixes hide when the client disconnects; GNOME extension restores when the bus name vanishes |
| Driver hangs inside a call | The app cannot recover itself; pointer stays hidden until the process is killed. Known limit |

## Stop immediately if

- Restoring the pointer or click-through regresses in either mode.
- M1 would need a change to `CatBrain` behaviour, IPC, D-Bus, `platform/`, or the extensions.
- The asset needs editing, or its license cannot be confirmed before a release.
- A gate fails and the only way through is a 2D fallback or a skipped check.

## Remaining unknowns

- Whether wgpu 31 with these features compiles and runs here; EGL surfaceless behaviour inside
  the headless GNOME containers; CPU cost on lavapipe at 60 Hz.
- The license points listed above.
- Visual choices to confirm after Gate 3: apparent size, 60 degree yaw, 15 degree elevation,
  lighting, and whether left/right clicks should also use `Flap` (a manifest-only change).
- Real GPU drivers (notably NVIDIA and hybrid laptops), multiple monitors, arm64, and GNOME 45,
  47, 49 are not covered by the automated suites.

---

## Deferred (discussion, not approved)

Kept from the earlier discussion. None of this is part of Milestone 1.

### Long-term goals

Replace the 2D cat with smooth, licensed 3D animal models: several selectable models, named and
blended animations, runtime selection, and full end-user control over model and animation data
(not only fixed variations). Targets: X11, GNOME Wayland, later Windows and other Wayland.

### Later milestones

- **B, catalog:** multiple packages; discovery; `modcursor models`, `modcursor model <id>`;
  `model <id>` IPC; tray selection and previews.
- **C, animation control:** list, preview, and seek clips; loop, speed, blend, start/end;
  state remapping; random variants; disabling animations or effects; versioned user
  configuration.
- **D, visual customization:** scale, camera, offset, rotation, chase lag, facing, movement
  pitch, shadow; colour and material variants; textures and blend shapes; safe ranges; reset to
  defaults.
- **E, authoring and import:** documented Blender pipeline; asset validation tool; local import
  and export; schema and size limits; no executable code or network resources.
- **Also:** model store or marketplace; installing and removing packages.

### Packages and animation design

- One package per species or character, with its own rig and clips; do not force animals into
  the cat skeleton. A package may hold visual variants. Layout: `manifest.json`, `model.glb`,
  `preview.png`, `LICENSE.txt`, `README.md`, optional `thumbnails/`. Data only, never scripts.
- `CatBrain` state names are the shared contract; clip names may be model-specific
  (`"walk": "Walk_Quadruped"`). Example: `paw_left` can be a paw swipe, a stomp, or a wing flap.
- Possible optional manifest data: `camera { distance, pitch, yaw }`, blend shapes,
  customization metadata.
- Keep separate: fixed model data, manifest mappings, user settings, and session state.
- Later detailed animal models (a tabby is the first candidate) use skeletal animation.

### Authoring guidance (Blender, current stable, version pinned by the project)

- Block out, model low-polygon, rig, auto-weight then paint; one action or NLA track per
  behaviour; keep the `.blend` source.
- Origin between the feet on the floor, **forward +Z** in the exported glTF, documented height
  range; preview rendered with the application's camera.
- Animate movement in place; seamless idle and walk loops; reactions short, returning to neutral.
- Export one `.glb` with embedded textures (1024x1024 initially), actions, skinning and shape
  keys; apply transforms; remove cameras and lights; under about 100k triangles.

| Behaviour | Style |
| --- | --- |
| `idle` | 2–5 s breathing, subtle head or body motion |
| `walk` / `run` | 0.6–1.2 s loop / faster with forward lean |
| `sit`, `lie_down` | Entry clip, then resting loop |
| `sleep` / `wake` | Slow breathing / 1–2 s exit from rest |
| `paw_left`, `paw_right`, `paw_both` | Fast limb reaction, clean return |
| `spin_fall`, `roll` | Exaggerated full body, no camera animation |
| `purr_turn`, `stretch`, `meow`, `hiss`, `confuse` | Species-appropriate; sound stays separate |

### Sourcing and asset rules

- Options: commission, license a redistributable model, create it, or use CC0 and animate it.
- Do not copy or reverse-engineer assets from Cat Cursor or other commercial products. A store
  purchase does not imply redistribution rights.
- Record per model: creator, source URL, license, attribution, redistribution, modification and
  derivative-animation permission, texture source, export date and tool version.
