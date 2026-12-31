# Plan

Customizable animated cursor that follows the pointer, with support for different models.
Original art, animation, and sounds. Linux first, Windows later.

## Goals

- Transparent, borderless, always-on-top, click-through overlay
- Cat follows the real pointer across monitors
- Personality states: idle, walk, run, sit, lie down, sleep, wake, paw swipes, 8-way facing, spin and fall, purr and turn, stretch, meow, roll
- React to clicks, scroll, hard shake, system volume, and terminal `command not found`
- Low idle CPU, tray + CLI, autostart
- Full X11 support
- Full GNOME Wayland support via a Shell extension (Debian 12 / GNOME 43 first)
- Other Wayland compositors: XWayland best-effort with a clear failure message
- Cross-platform layout from day one so a Windows backend can land later

## Stack

Rust workspace:

- `modcursor-core`: state machine, poses, original tiny-skia drawing, WAV synthesis. No OS calls.
- `modcursor`: winit overlay, platform backends, tray, IPC, CLI, rodio playback.

See [ARCHITECTURE.md](ARCHITECTURE.md) for the layout, the X11 shape-mask present path, and the Windows roadmap.

## Milestones

1. Core brain + drawing + tests
2. Linux X11 overlay that follows the pointer
3. Input reactions, volume watch, tray, CLI, IPC
4. Shell hooks for bash, zsh, fish
5. README, install scripts, X11 proof recording
6. GNOME Shell extension (43 legacy + 45+ ESM) and Debian 12 `.deb`
7. Windows backend (later): layered window, `GetCursorPos`, `IAudioEndpointVolumeCallback`, named pipe, PowerShell `CommandNotFoundAction`

## Out of scope for this pass

- Copying any assets, names, or code from the original Cat cursor
- Publishing a website
- Full native Wayland global-pointer support on GNOME (protocol does not allow it)

## Planning

Feature discussions and approved feature plans live under [planning/](planning/).
Implementation status is maintained in [planning/STATUS.md](planning/STATUS.md).
