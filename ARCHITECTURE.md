# Architecture

`catcursor` is a small always-on-top overlay. A shared core decides what the cat is doing. OS backends only answer platform questions: where is the pointer, did the volume change, hide the system cursor, talk to the tray.

## Layout

```
crates/catcursor-core/     OS-free brain, poses, drawing, sound synthesis
crates/catcursor/          binary: CLI, overlay loop, IPC, tray, audio out
  src/model/               optional GLB loader, animation sampler, offscreen wgpu renderer
  src/platform/            trait + linux (X11, GNOME) + windows
  src/settings_ui/         the egui settings window (`catcursor settings`)
share/shell/               opt-in bash / zsh / fish hooks
share/applications/        desktop entry
```

## Why this stack

The user asked for Rust, winit, a shared core crate, and per-OS backends. That is the right split for a later Windows port.

Two deviations, both forced by the overlay itself:

1. **Present path.** `softbuffer` 0.4 still treats the X11 alpha channel as unused (`Xrgb`), so a transparent winit window painted with softbuffer is opaque. Many X11 sessions also run without a compositor, so ARGB windows would show a black square anyway. On X11 the app therefore:
   - draws the cat with tiny-skia into an RGBA pixmap
   - blits RGB through softbuffer
   - sets the X Shape **bounding** region to pixels whose alpha is above a threshold, so the desktop shows through around the cat
   - sets the X Shape **input** region empty, and also calls `set_cursor_hittest(false)`, so clicks pass through

   Wayland and Windows keep real per-pixel alpha as the target. The default 2D present path does not need wgpu; the optional model renderer uses a separate headless wgpu path, without changing presentation.

### Optional 3D model path

The overlay gives the brain a body (`set_body`, with the radius measured from the model), so the
core moves the pet itself (`companion.rs`): it rests `follow.gap` plus its radius behind the
pointer's direction of travel, turns aside to stay on screen, ignores moves under `follow.nudge`
while resting, and stops moving asleep. The screen area comes from the monitors on X11 and from
`GetScreen` (every 2 s) on GNOME. `Frame` then carries `aim` (the angle to the pointer, or the
heading when on top of it), `strike` (a left-click lunge) and `ball` (curl and roll angle).

`model_placement` in `overlay.rs` centres the window so that the body's middle is on the frame
position; with `--replace-cursor` the pet is pinned to the pointer and its beak goes there. During a
strike it blends towards the *peck point* (the beak anchor 0.16 s into `paw_left`) lying on the
clicked point. The renderer smooths `aim`, yaws and mirrors the model to it, pitches the body and
tilts the `Head` bone.

For a ball (`model/ball.rs`) the pose blends to the manifest's tucked bones, the triangles are
subdivided and pulled towards a sphere, and the result rolls about its own middle.

The window keeps its size; the renderer eases the drawn model and its effects between 1.0 and
`shrink.size` (`anim::ease_size`, 95 % in `shrink.seconds`; `State::shrinks` in the core picks the
states), scaling about the body's middle. The `paw_left` impact is drawn behind the model so it does
not hide the beak.

`--model voxel-chicken` (or `model` in the config file) selects the 3D renderer; without it, the 2D tiny-skia cat is
unchanged. The model loader validates the manifest and embedded GLB, maps every brain state to
the asset's authored clips, and samples LINEAR keys with a state cross-fade (0.06 s into click and
scroll states, 0.6 s into sleep, otherwise 0.18 s). Walk/run playback scales with the pet's
speed (0.6–1.25×). The 3D renderer runs wgpu headlessly, renders to a transparent
`Rgba8UnormSrgb` texture, then reads it back into the same `tiny_skia::Pixmap`/PNG boundary used
by the existing overlays. It does not create a surface or swapchain.

**Manifest animations.** A state maps to a clip name, or to an object: `clip` with optional `from`,
`to`, `hold_at` (freeze), `reverse` and `duration` in seconds, `then` (further pieces), `root`
(curve overrides) and `bones` (model-space `rx`/`ry`/`rz` curves in degrees added to the named
bones). A curve is a number, `[seconds, value]` keys, or `{"wave": [amplitude, period]}`.
Per-model `pivot_y`, `offset_y`, `anchors` (beak, eyes, head top) and `effects` (positions) are
optional; the defaults are the chicken's. An optional `ball` section has `bones` (per bone `rx`,
`ry`, `rz` in degrees, `move` in model units, `scale`) and `roundness` (0 to 1, default 0.75);
without bones the mesh is only rounded.

**Root channels** (`model/root.rs`) move the whole model: `yaw`, `roll`, `barrel`, `pitch`, `tx`,
`ty`, `scale`, `scale_y`, composed as
`T · Rz(roll) · S · Rx(15°) · Ry(yaw) · Rz(barrel) · Rx(pitch) · T(-pivot)`. The chicken's curves
are built in and read the brain's `state_time`; they are not smoothed, only cross-faded on state
change. Yaw follows the smoothed `aim` (plus the turns that belong to `purr_turn`, `wake`,
`lie_down` and `paw_right`), and aiming left mirrors the rendered image. While curled into a ball,
the channels other than yaw fade out. The ball turns once per scroll notch
(`scroll.turns_per_second`, faster up to the maximum when notches queue, at most three queued).

**Effects** (`model/effects.rs`) are opaque, unantialiased tiny-skia shapes drawn after the GPU
readback (the `paw_left` impact underneath the model), so they survive the binary X11 shape mask. They depend only on state, state time,
facing and projected anchors.

Clips may use translation, rotation, and scale channels. Skinned meshes are accepted with
`JOINTS_0` (u8/u16), normalized f32 `WEIGHTS_0`, one skin per mesh, an inverseBindMatrices
accessor, and joints in the scene. Each frame a joint matrix is `world(joint) * inverseBind`,
and vertices are blended on the CPU, where node transforms are already applied; the shader is
the same for rigid and skinned models. Morph targets, other vertex attributes, external
buffers/images, and non-LINEAR clips are rejected. `--model fox` is the skinned example. The
renderer supplies its camera and lighting without modifying the GLB. A missing asset, unsupported model, or unavailable GPU
is a fatal error when `--model` was requested—there is no 2D fallback. The package recommends
Vulkan and Mesa/EGL runtime libraries; software adapters such as lavapipe are valid. The tray
icon and autostart continue to use the 2D renderer.

2. **Tray backend.** The `ksni` crate talks StatusNotifier over D-Bus on its own thread and needs no GTK loop on the winit thread. A GTK/AppIndicator tray would. If no tray host is running the app logs it and carries on; the CLI does everything the menu does.

Sound playback is rodio. Volume watching shells out to `pactl subscribe`, which works for PulseAudio and PipeWire-Pulse without linking libpulse. Only a real change of the default sink's level or mute state counts, so the cat's own meow cannot retrigger it.

IPC uses `interprocess` local sockets: a Unix socket on Linux, a named pipe on Windows. The `catcursor` CLI subcommands are the clients.

X11 client libraries are loaded at run time by winit, so `ldd` does not list them. The `.deb` must declare them in `Depends` (see `packaging/build-deb.sh`).

## Core

`CatBrain::tick` takes pointer position, buttons, scroll, and external events, and returns a `Frame`: cat position, facing, pose, and optional sound cue (plus `aim`, `strike` and `ball` for a pet with a body).

Tunables are in `Settings` (`settings.rs`): the core defines and validates them, the binary
(`config.rs`) finds and parses the TOML file, checks it every 500 ms and applies changes, keeping
command line flags and unchanged run-time `scale`/`sound` choices. A changed `model` is loaded in
place; if that fails the previous one stays.

Models are searched in `CATCURSOR_MODELS_DIR` (exclusively, when set), else `models/` beside the
config file (imports), `../share/catcursor/models` and `models/` beside the executable.

A shake (`shake.rs`) is at least `shake.reversals` direction changes within the window. From
`shake.fast_speed` it is fast (`spin_fall`); otherwise it is slow (`purr_turn`) and waits
`shake.decide_seconds` in case it turns fast.

Inactivity ladder (desktop-friendly, close to the web toy; default times):

- still ~1.6 s → sit
- still ~4.0 s → lie down
- still ~6.5 s → sleep
- small move → wake / stretch
- large move → chase

Speed selects walk vs run and controls locomotion cadence: smoothed pointer speed for the 2D cat,
the pet's own speed for a 3D model. The 2D cat's facing follows the cursor's filtered movement
vector, and it chases with lag so it walks after the pointer. `--replace-cursor` puts the cat (a 3D
model's beak) on the hotspot and hides the system pointer.

External events (`react`) are a stringly typed table so new hooks do not need a protocol bump.
`[reactions]` can remap or disable (`none`) the command, volume and shake events, and `[custom]`
adds names or overrides these. Defaults:

| event | reaction |
| --- | --- |
| `command-not-found` | startled hiss, flattened ears, judging stare |
| `nonzero-exit [code]` | confused head tilt and a short chirp; codes in `terminal.ignore_exit_codes` do nothing |
| `meow` | meow |
| `volume` | volume chirp (`Volume` clip and meow sound) |
| `load` | loading animation (`Load` clip, no sound) |
| `shake` | spin and fall |
| `purr` | purr and turn |
| `stretch`, `sleep`, `wake`, `roll` | the matching state |
| `paw-left`, `paw-right`, `paw-both` / `flap` | paw swipe (`LeftClick`, `RightClick`, `MiddleClick` / `Flap` on the model) |
| `typing` | alternating paws (`typing` state, looping, no sound) |

`typing` differs from the other events because it repeats while keys are pressed. It is ignored while
paused, during a busy reaction, a roll or a drag (lying down is the exception), and it does not use
the other events' 0.25 s cooldown. The state ends 1.2 s after the last event. Anything else,
including pointer movement, can interrupt it.

Pointer input also drives states without a react name: scroll up/down enter `scroll_up`/`scroll_down`
(0.83 s nod, or a ball for a 3D model), and holding the left button while moving more than 24 px
enters `drag` until release. These mappings and values are settings.

## Platform trait

`crates/catcursor/src/platform/mod.rs` is the source of truth. In short: `poll` (pointer, buttons, scroll), `set_cursor_hidden`, `screen`, `present` and `hide_overlay` (backends that draw the overlay themselves: GNOME and Windows), `after_present` (window shaping), `uses_shell_overlay`, `take_volume_changed`, `take_typed` (default: never), `check_input` (input failures for the overlay's `Warnings`) and `info`.

**Typing and privacy.** The X11 backend adds `XI_RawKeyPress` to its XInput2 selection. The listener
thread matches the event type, discards the event without reading it, and sets one atomic flag.
`take_typed` returns at most one `true` per 250 ms and drops presses inside that window, and the
overlay turns it into `react typing`. No keycode, keysym, text, count or timing history is kept,
logged, written or sent. If the XInput2 connection is lost, a warning is printed and the cat keeps
running without click, scroll and typing reactions. Under XWayland, the server only sees keys that
the compositor delivers to X11 clients.

**GNOME input (`platform/evdev_input.rs`).** The extension cannot see keys or wheel events in other
applications, so the GNOME backend reads `/dev/input/event*`. This needs nothing from the D-Bus
interface, and X11 does not use this path.

Privacy guarantees:

- Capabilities are read from sysfs first. Only keyboards (all of `KEY_A`..`KEY_Z`) and devices with
  `REL_WHEEL` are opened; anything with an X/Y or multitouch position axis is never opened.
- Only `EV_KEY` value 1 from a keyboard and `REL_WHEEL`/`REL_WHEEL_HI_RES` are used. A key code is
  compared with `BTN_MISC` to exclude buttons and then dropped, and the read buffer is zeroed.
- Nothing else is kept: one atomic "a key was pressed" flag (reported at most once per 250 ms) and
  a wheel total. No key or sequence is stored, logged, written or sent. Key state is never queried,
  and devices are not grabbed.

A scanner thread rescans every 2 s for hot-plugged devices, with one blocking reader thread per
device. Without permission (the `input` group) a single warning names the fix and the cat runs on;
catcursor never elevates privileges. Raw events are read with `std`, so no crate is needed and, unlike
the `evdev` crate, nothing resynchronises held-key state. One notch is 1.0, positive up; natural
scrolling is not applied. The Shell also reports wheel events over its own chrome, so its scroll
value is ignored for 100 ms after an evdev wheel event, and otherwise kept (it covers touchpads).

Linux X11 uses `x11rb`: `QueryPointer`, XI2 raw button and smooth-scroll valuator events (with wheel-button scroll fallback), XFixes hide/show cursor. Button presses are latched until the brain polls them so taps shorter than one frame are not lost. RandR is unnecessary because root coordinates already span the X screen.

**GNOME Wayland is first-class.** A normal client cannot read the global pointer or keep a click-through always-on-top window over the shell. The GNOME backend therefore talks D-Bus to a Shell extension (`org.catcursor.Gnome`: `Ping`, `GetPointer`, `GetScreen`, `Present`, `Hide`, `SetCursorHidden`). The extension:

- reads `global.get_pointer()` (Shell 43) or `global.display.get_pointer()`
- samples global pointer position and held-button masks; an 8 ms timer latches observed button rises, while captured Shell-stage events also latch presses and scroll
- does not receive application-window button or scroll events on the Shell stage, and Clutter event filters have the same stage-only scope. Held-button masks remain globally readable, but taps shorter than the sampling interval can still be missed; application-window scrolling cannot be observed by this extension (the daemon reads a mouse wheel through evdev instead).
- draws the PNG frame the Rust core renders, as a top-chrome actor
- hides the cursor when `--replace-cursor` is set; on 45+ it also inhibits seat unfocus, because Mutter otherwise takes pointer focus from windows while the cursor is invisible and they get no clicks or scrolls
- removes the cat and restores the cursor if the daemon's bus name vanishes (crash or kill)

Two extension trees ship because GNOME 45 switched to ESM: `gnome/43` for Debian 12 Shell 43, `gnome/45` for 45+. A change to one usually belongs in both, and the D-Bus interface must match `platform/linux.rs`.

Other Wayland compositors: there is no portable global pointer protocol. The backend tries XWayland (`DISPLAY` + `XQueryPointer`) and exits with a message naming KDE and wlroots limits if that fails.

**Windows** (`platform/windows/`) draws a layered, click-through, topmost window with
`UpdateLayeredWindow` (per-pixel alpha), is per-monitor DPI aware, reads the pointer with
`GetCursorPos`, and buttons, wheel and typing through Raw Input. For keyboards only the raw input
header is read, so no key code is seen. A thread polls the default output's level and mute. The
cursor is hidden by replacing the system cursors, which outlives the process, so before hiding it
starts `catcursor-guard.exe`, which waits for catcursor to end and reloads the cursors. If the guard
cannot start, or cursors cannot be reloaded, the pointer is never hidden. The tray
(`Shell_NotifyIcon`), autostart (`HKCU` Run key) and PowerShell hooks live beside their Linux
counterparts.

## Overlay window

One small winit window, not a fullscreen sheet. It moves to the cat each frame. That keeps idle CPU down: sleep redraws at a low rate, and only a ~160 px pixmap is uploaded.

Flags: no decorations, override-redirect, `WindowLevel::AlwaysOnTop`, tooltip window type. The window is deliberately opaque (no ARGB visual); the Shape mask provides the transparency, with or without a compositor.

## Control channel

Socket path: `$XDG_RUNTIME_DIR/catcursor.sock` on Linux (`/tmp/catcursor-<uid>.sock` without it) or `\\.\pipe\catcursor-<user>` on Windows. A second instance finds the socket answering and exits; a socket nobody answers is replaced.

Line protocol, one command per connection:

```
react command-not-found
react nonzero-exit 2
pause
resume
toggle
sound on
sound off
sound toggle
scale 1.25
status
quit
```

Replies are `ok`, `ok state=… paused=… sound=… scale=…` for `status`, or `error <reason>`. The CLI exits nonzero on `error`.

`catcursor react …` never blocks the shell: hooks background it and discard errors if the overlay is not running. `catcursor hooks install` (`hooks.rs`) writes the hooks, embedded in the binary, and sources them from the bash, zsh and fish startup files. `catcursor config` and `hooks` do not use the socket.

## Settings window

`catcursor settings` (`settings_ui/`) is an egui window in its own process; the tray spawns it. It
shares no state with the overlay: it edits the config file with `toml_edit`, so comments survive and
the overlay's live reload applies the change, and it uses the control socket for status, pause and
test reactions. Previews render with the same `ModelRenderer` as the overlay, off the UI thread.
