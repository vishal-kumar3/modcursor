# Repo map

Where to look. Design and data flow are in [ARCHITECTURE.md](ARCHITECTURE.md).

## Layout

| Path | Contents |
|---|---|
| `crates/modcursor-core/` | Pure logic: no OS calls, no I/O |
| `crates/modcursor/` | The `modcursor` binary: CLI, overlay, platform backends |
| `gnome/43/`, `gnome/45/` | GNOME Shell extensions (legacy imports / ESM for 45+) |
| `assets/models/<model-id>/` | GLB model packages, manifests, previews, licenses, and notes |
| `share/` | Desktop entry, icon, bash/zsh/fish/PowerShell hooks |
| `packaging/build-deb.sh` | Builds `dist/modcursor_<version>_<arch>.deb` and `dist/SHA256SUMS` |
| `packaging/windows/` | Windows zip build, per-user `install.ps1` / `uninstall.ps1` |
| `install.sh` | Build from source and install |
| `tests/e2e/` | Runtime tests of the built `.deb` in Docker |
| `.github/instructions/` | Rules for editing each area |
| `.github/skills/` | Step-by-step release and runtime-test procedures |
| `planning/` | Feature discussions, approved plans, and implementation status |
| `planning/features/` | Named feature planning documents |
| `docs/architecture-map/` | Interactive architecture map: JSON model, generator, UI; see its README |

## Source files

| File | Contents |
|---|---|
| `modcursor-core/src/brain.rs` | `CatBrain::tick`, `State`, reactions, lunge and ball state, poses, state tests |
| `modcursor-core/src/companion.rs` | How a pet with a body trails the pointer |
| `modcursor-core/src/settings.rs` | `Settings`: tunables, defaults, validation |
| `modcursor-core/src/shake.rs` | Slow and fast shake detection |
| `modcursor-core/src/draw.rs` | `render` (one frame), `render_icon`, `CANVAS`, shape drawing |
| `modcursor-core/src/sound.rs` | `wav_for`: synthesised sounds |
| `modcursor-core/examples/export_icon.rs` | Regenerates the PNG icon |
| `modcursor/src/main.rs` | Command dispatch |
| `modcursor/src/cli.rs` | clap definitions, `parse_scale`, shell hook help |
| `modcursor/src/config.rs` | Config file path, parsing, live reload, `config init` / `check` |
| `modcursor/src/config.toml` | Commented template written by `config init` |
| `modcursor/src/hooks.rs` | `hooks install` |
| `modcursor/src/overlay.rs` | Main loop: X11 window and GNOME frame push, 3D model and lunge placement, settings reload, event draining, `status` |
| `modcursor/src/model/asset.rs` | GLB and manifest validation, state-to-clip mapping |
| `modcursor/src/model/anim.rs` | Node-transform animation sampling, hierarchy and joint matrices |
| `modcursor/src/model/gpu.rs` | Headless offscreen wgpu pipeline and readback |
| `modcursor/src/model/mod.rs` | Optional model renderer and playback clock |
| `modcursor/src/model/root.rs` | Whole-body root channels per state, mirroring, scroll turns |
| `modcursor/src/model/effects.rs` | 2D effects drawn over the model frame |
| `modcursor/src/model/ball.rs` | Curling into a ball: bone tucks and mesh rounding |
| `modcursor/src/ipc.rs` | Local socket server/client, `parse_line` |
| `modcursor/src/platform/mod.rs` | `Platform` trait and backend selection |
| `modcursor/src/platform/linux.rs` | X11 (XInput2 buttons/scroll/key presses, XFixes, Shape), GNOME D-Bus client, volume watcher |
| `modcursor/src/platform/evdev_input.rs` | Key-press and wheel input from `/dev/input` for GNOME |
| `modcursor/src/platform/windows.rs`, `platform/windows/` | Layered window, Raw Input, volume watcher, cursor hiding |
| `modcursor/src/bin/modcursor-guard.rs` | Restores the Windows pointer if modcursor is killed |
| `modcursor/src/settings_ui/` | Settings window: `app.rs`, one file per tab, `store.rs` (save), `preview.rs`, `remote.rs` |
| `modcursor/src/tray.rs` | StatusNotifierItem menu (ksni) and the Windows notification icon |
| `modcursor/src/audio.rs` | rodio playback |
| `modcursor/src/autostart.rs` | XDG autostart entry or Windows Run key |

## Common changes

| To change | Edit |
|---|---|
| Add a state or reaction | `brain.rs` (`State`, `as_str`, `apply_event`, `pose`), `draw.rs` if it looks new, `ipc.rs` `parse_line` if it has a CLI name |
| Add a CLI command | `cli.rs`, `main.rs`, `ipc.rs` `parse_line`, tray entry in `tray.rs` if wanted, README |
| Change the GNOME D-Bus interface | both `extension.js` files and the client in `platform/linux.rs` |
| Add a runtime library | `Depends` in `packaging/build-deb.sh`, build notes in README |
| Add a setting | `settings.rs` (field, default, `validate`), `modcursor/src/config.toml`, its tab in `settings_ui/`, README |
| Change shell hooks | `share/shell/modcursor.{bash,zsh,fish}` |
