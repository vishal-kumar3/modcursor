# Architecture

`catcursor` is a small always-on-top overlay. A shared core decides what the cat is doing. OS backends only answer platform questions: where is the pointer, did the volume change, hide the system cursor, talk to the tray.

## Layout

```
crates/catcursor-core/     OS-free brain, poses, drawing, sound synthesis
crates/catcursor/          binary: CLI, overlay loop, IPC, tray, audio out
  src/model/               optional GLB loader, animation sampler, offscreen wgpu renderer
  src/platform/            trait + linux (X11, Wayland probe) + windows stubs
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

`--model voxel-chicken` selects a Linux-only renderer; without it, the 2D tiny-skia cat is
unchanged. The model loader validates the manifest and embedded GLB, maps every brain state to
one of the asset's `Idle`, `Walk`, or `Flap` node-transform clips, and samples LINEAR keys with
a 0.12 s cross-fade. The 3D renderer runs wgpu headlessly, renders to a transparent
`Rgba8UnormSrgb` texture, then reads it back into the same `tiny_skia::Pixmap`/PNG boundary used
by the existing overlays. It does not create a surface or swapchain and does not change the
platform interface, X11 shape mask, GNOME extension, IPC, or D-Bus contract.

This milestone supports translation, rotation, and scale channels only; it rejects skinning,
morph targets, external buffers/images, and non-LINEAR clips. The renderer supplies its camera
and lighting without modifying the GLB. A missing asset, unsupported model, or unavailable GPU
is a fatal error when `--model` was requested—there is no 2D fallback. The package recommends
Vulkan and Mesa/EGL runtime libraries; software adapters such as lavapipe are valid. The tray
icon and autostart continue to use the 2D renderer.

2. **Tray backend.** The `ksni` crate talks StatusNotifier over D-Bus on its own thread and needs no GTK loop on the winit thread. A GTK/AppIndicator tray would. If no tray host is running the app logs it and carries on; the CLI does everything the menu does.

Sound playback is rodio. Volume watching shells out to `pactl subscribe`, which works for PulseAudio and PipeWire-Pulse without linking libpulse. Only a real change of the default sink's level or mute state counts, so the cat's own meow cannot retrigger it.

IPC uses `interprocess` local sockets: a Unix socket on Linux, a named pipe on Windows. The `catcursor` CLI subcommands are the clients.

X11 client libraries are loaded at run time by winit, so `ldd` does not list them. The `.deb` must declare them in `Depends` (see `packaging/build-deb.sh`).

## Core

`CatBrain::tick` takes pointer position, buttons, scroll, and external events, and returns a `Frame`: cat position, facing, pose, and optional sound cue.

Inactivity ladder (desktop-friendly, close to the web toy):

- still ~1.6 s → sit
- still ~4.0 s → lie down
- still ~6.5 s → sleep
- small move → wake / stretch
- large move → chase

Pointer speed selects walk vs run. The renderer mirrors the cat left or right and pitches it with the vertical movement. The cat chases with lag so it walks after the pointer; `--replace-cursor` puts the cat on the hotspot and hides the system pointer.

External events (`react`) are a stringly typed table so new hooks do not need a protocol bump:

| event | reaction |
| --- | --- |
| `command-not-found` | startled hiss, flattened ears, judging stare |
| `nonzero-exit` | confused head tilt and a short chirp |
| `meow` / `volume` | meow |
| `shake` | spin and fall |
| `purr` | purr and turn |
| `stretch`, `sleep`, `wake`, `roll` | the matching state |
| `paw-left`, `paw-right`, `paw-both` | paw swipe |

## Platform trait

`crates/catcursor/src/platform/mod.rs` is the source of truth. In short: `poll` (pointer, buttons, scroll), `set_cursor_hidden`, `present_png` and `hide_overlay` (shell-drawn backends), `after_present` (window shaping), `uses_shell_overlay`, `take_volume_changed` and `info`.

Linux X11 uses `x11rb`: `QueryPointer`, XI2 raw button press/release (scroll is buttons 4–7), XFixes hide/show cursor. RandR is unnecessary because root coordinates already span the X screen.

**GNOME Wayland is first-class.** A normal client cannot read the global pointer or keep a click-through always-on-top window over the shell. The GNOME backend therefore talks D-Bus to a Shell extension (`org.catcursor.Gnome`: `Ping`, `GetPointer`, `Present`, `Hide`, `SetCursorHidden`). The extension:

- reads `global.get_pointer()` (Shell 43) or `global.display.get_pointer()`
- draws the PNG frame the Rust core renders, as a top-chrome actor
- hides the cursor when `--replace-cursor` is set
- removes the cat and restores the cursor if the daemon's bus name vanishes (crash or kill)

Two extension trees ship because GNOME 45 switched to ESM: `gnome/43` for Debian 12 Shell 43, `gnome/45` for 45+. A change to one usually belongs in both, and the D-Bus interface must match `platform/linux.rs`.

Other Wayland compositors: there is no portable global pointer protocol. The backend tries XWayland (`DISPLAY` + `XQueryPointer`) and exits with a message naming KDE and wlroots limits if that fails.

Windows (stubs that compile): `GetCursorPos`, layered click-through window, `IAudioEndpointVolumeCallback`, a tray implementation, autostart via the Run key or a Startup shortcut, IPC via named pipe. PowerShell: `$ExecutionContext.InvokeCommand.CommandNotFoundAction`.

## Overlay window

One small winit window, not a fullscreen sheet. It moves to the cat each frame. That keeps idle CPU down: sleep redraws at a low rate, and only a ~160 px pixmap is uploaded.

Flags: no decorations, override-redirect, `WindowLevel::AlwaysOnTop`, tooltip window type. The window is deliberately opaque (no ARGB visual); the Shape mask provides the transparency, with or without a compositor.

## Control channel

Socket path: `$XDG_RUNTIME_DIR/catcursor.sock` on Linux (`/tmp/catcursor-<uid>.sock` without it) or `\\.\pipe\catcursor` on Windows. A second instance finds the socket answering and exits; a socket nobody answers is replaced.

Line protocol, one command per connection:

```
react command-not-found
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

`catcursor react …` never blocks the shell: hooks background it and discard errors if the overlay is not running.

## Windows roadmap

1. Implement `platform/windows.rs` with `GetCursorPos` and button state (`GetAsyncKeyState`).
2. Present with a layered window (`UpdateLayeredWindow`) or wgpu + `CompositeAlphaMode::PreMultiplied` if the adapter supports it.
3. Hide cursor with `ShowCursor` / `SetSystemCursor`.
4. Volume callback on the default render endpoint.
5. Named-pipe IPC (already abstracted).
6. Document and ship `Install-Module` / profile snippet for `CommandNotFoundAction`.
7. Autostart: `HKCU\...\Run` or Startup folder.

Until then the Windows module compiles and returns a clear "not implemented" error.
