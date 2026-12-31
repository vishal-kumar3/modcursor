# Modcursor

A customizable animated cursor overlay that follows the pointer, with support for different 2D and 3D models. The included 2D cat, its animation, and sounds are original, inspired by the personality of bitan_builds' Cat cursor. This project does not use that project's assets, name, or code.

The Rust core is the only brain. X11 draws with a winit overlay and [Windows](#windows-experimental) with a layered window. **GNOME Wayland is first-class**: a GNOME Shell extension draws the selected model in the shell chrome and reports `global.get_pointer()`, because normal Wayland clients cannot read the global pointer or stay click-through over every window.

## What it does

- Idle, walk, run, sit, lie down, sleep, wake
- Faces and leans toward the direction of travel, paw swipes on click, roll on scroll
- Scroll up and down nod the head; left, right and middle click swat; left-button drag shows a carry pose
- Slow shake: love (purr and turn). Fast shake: dizzy (spin and fall)
- A 3D pet faces the pointer, trails it with a gap, lunges its beak at left clicks and curls into a ball on scroll
- Meow on system volume change (PulseAudio or PipeWire-Pulse)
- Types along while you type (X11, or GNOME with the [`input` group](#gnome-wayland-typing-and-wheel-scroll); it learns that a key was pressed, never which one)
- Hiss on terminal `command not found`, a puzzled look when a command fails
- Optional hide-the-real-pointer mode
- [Settings window](#settings-window) and [config file](#configuration), both applied live
- Tray icon where StatusNotifier works, plus CLI flags
- `modcursor react <event>` control socket for shell hooks and other tools

## Optional 3D model (Milestone 1)

The 2D cat remains the default. Opt in to the bundled voxel chicken with:

```sh
modcursor --model voxel-chicken
```

A skinned fox is also bundled (`modcursor --model fox`).

The 3D pet faces the pointer and trails behind it, along the way the pointer came, leaving a gap.
Small pointer moves only turn it, and it tries another side of the pointer to stay on screen. A left
click makes it lunge so that its beak (the fox: its snout) strikes the clicked point, then return.
Scrolling curls it into a ball that rolls backwards (up) or forwards (down). With
`--replace-cursor` its beak sits on the pointer instead. The 2D cat keeps its small down-right
offset.

The 3D cat shrinks to 70 % while idle, sitting, lying, sleeping, typing and on a right click, and
grows back when it moves or reacts, easing over about 0.4 s. The gap, speeds, turning, lunge, ball
and shrinking are [configurable](#configuration).

The model renders offscreen through wgpu and uses the same overlay as the 2D cat. A usable
Vulkan, GL or (Windows) DirectX 12 adapter is required; software rendering such as Mesa
lavapipe is supported. If model loading or GPU initialization fails, modcursor exits with an
error instead of silently drawing the 2D cat. Omit `--model` to run the 2D renderer.

The package installs the models in `/usr/share/modcursor/models/`. Set
`MODCURSOR_MODELS_DIR` to use a different models directory; when set, only that directory is
searched. Every state has its own motion, and the model adds small 2D effects:

| State | What you see |
| --- | --- |
| idle, walk, sit, lie down | look-around, stride, plop, settle (no effect) |
| stretch | chicken reaches out with one leg back; fox play bow |
| run / sleep / wake | speed lines and dust / "zzz" / startled hop with "!" |
| left / right / middle click | impact star and cracks / swoosh / leap with landing ring |
| scroll up / down | curls into a ball, one turn backwards / forwards per notch (no effect) |
| meow / volume / load | howl with sound arcs / dance with equaliser bars / looking up (chicken, tapping a foot) or back (fox) with a thought bubble |
| hiss / confuse | red spikes and error tag / head tilting side to side with "?" |
| slow / fast shake | pirouette with hearts and a ring underfoot / stagger and topple with spiral eyes and stars |
| `react roll` / drag / typing | barrel roll with a curved arrow / swinging with sweat drops / keyboard with sparks |

The keyboard's lit keys are random; they never reflect what you type. Walk/run playback follows
the pet's speed. The tray icon stays the 2D cat. Set `model` in the config file to use a model by
default, including at autostart. Add your own model by importing its folder in the
[settings window](#settings-window).

## Windows (experimental)

Windows 10 or 11, 64-bit. **It has not been run on real Windows yet**: it was cross-built on Linux
and smoke-tested under Wine (2D cat, settings window and command line).

Build the zip on Linux (needs `cargo-zigbuild` with zig, or `gcc-mingw-w64-x86-64`, and the
`x86_64-pc-windows-gnu` Rust target):

```sh
./packaging/windows/build-zip.sh   # dist/modcursor_<version>_windows_x86_64.zip
```

Unzip it on Windows, then install for the current user and start it:

```powershell
powershell -ExecutionPolicy Bypass -File install.ps1
modcursor                   # in a new terminal, or use the Start menu
modcursor hooks install     # PowerShell reactions
modcursor autostart enable
```

`uninstall.ps1` removes it and keeps your settings. The config file is
`%APPDATA%\modcursor\config.toml`; warnings from a run without a console go to
`%LOCALAPPDATA%\modcursor\modcursor.log`. The tray menu has the same entries as on Linux.

With the pointer hidden, `modcursor-guard.exe` watches the cat and restores the pointer even if
it is killed. Killing both at once leaves the pointer hidden until modcursor next starts or you
sign out. Typing reactions read only that a key event happened, never which key.

## Debian 12 (bookworm) — one command

Binary `.deb` (needs glibc 2.34 or newer), built by `./packaging/build-deb.sh`:

```sh
(cd dist && sha256sum -c SHA256SUMS)
sudo apt install ./dist/modcursor_0.1.0_amd64.deb
```

Volume reactions need `pactl` (`pulseaudio-utils`), which `apt` installs as a recommended package.
The package also recommends Vulkan and Mesa/EGL runtime libraries for optional 3D rendering.

If you are building from source on Debian 12:

```sh
sudo apt install -y build-essential pkg-config libasound2-dev curl
curl --proto '=https' --tlsv1.2 -sSf https://sh.rustup.rs | sh
. "$HOME/.cargo/env"
cargo build --release
./install.sh
```

Debian 12's distro `rustc` is too old. Use rustup.

### GNOME Wayland on Debian 12 (required)

GNOME Shell 43 cannot load the overlay from a normal window. Install the matching extension, enable it, then **log out and back in** (Wayland cannot reload extensions in place):

`./install.sh` already copies the right variant (`gnome/43` on Shell 42–44, `gnome/45` on Shell 45+). After installing or upgrading the `.deb`, copy the matching variant yourself:

```sh
mkdir -p ~/.local/share/gnome-shell/extensions
```

Run the command for your Shell version:

- Shell 42–44: `cp -a /usr/share/modcursor/gnome/43/modcursor@desk ~/.local/share/gnome-shell/extensions/`
- Shell 45+: `cp -a /usr/share/modcursor/gnome/45/modcursor@desk ~/.local/share/gnome-shell/extensions/`

Log out, log back in, then:

```sh
gnome-extensions enable modcursor@desk
modcursor
```

After upgrading modcursor, copy the extension again and log out and in, so the Shell and the binary stay in step. This version needs the extension's new `GetScreen` method; with an older one modcursor warns that the extension is out of date. If it warns that, or reports a `GetPointer` D-Bus signature mismatch, the loaded extension is stale: reinstall modcursor if needed, copy the matching `gnome/43` or `gnome/45` extension as above, and log out and back in on Wayland.

## Ubuntu / Debian (newer) and Arch

Ubuntu 24.04+ / Debian testing:

```sh
sudo apt install -y build-essential pkg-config libasound2-dev
cargo build --release && ./install.sh
```

Arch:

```sh
sudo pacman -S --needed base-devel alsa-lib libx11 libxcursor libxi libxrandr libxkbcommon-x11
cargo build --release && ./install.sh
```

On GNOME Wayland, enable `modcursor@desk` and log out/in as above.

## Usage

```sh
modcursor                      # run
modcursor --mute --scale 1.25
modcursor --replace-cursor     # hide the system pointer
modcursor --model voxel-chicken # opt into the bundled 3D model
modcursor --model none         # 2D cat, whatever the config says
modcursor --backend x11        # force X11 overlay
modcursor --backend gnome      # force GNOME Shell extension path

# control a running cat
modcursor status               # ok state=sit paused=false sound=true scale=1.00
modcursor pause
modcursor resume
modcursor toggle
modcursor quit
modcursor sound on             # or: off, toggle
modcursor scale 1.5            # 0.5 to 3.0
modcursor react command-not-found
modcursor react meow
modcursor react nonzero-exit 2 # a command ended with exit code 2

modcursor settings             # the settings window
modcursor config init          # write a commented config file
modcursor config path          # where it is
modcursor config check         # report mistakes in it
modcursor hooks install        # terminal reactions for bash, zsh and fish

modcursor autostart enable     # or: disable
modcursor --version
```

Only one instance runs at a time; a second one exits with a message. Invalid `scale` or `sound` values are rejected. With `--replace-cursor`, the system pointer comes back while the cat is paused and when it quits.

Reaction names: `command-not-found`, `nonzero-exit`, `meow`, `volume`, `load`, `shake`, `purr`, `stretch`, `sleep`, `wake`, `roll`, `paw-left`, `paw-right`, `paw-both` (`flap` alias), `typing`. Names under `[custom]` in the config file play the animation given there; other unknown names meow. `typing` lasts 1.2 s after the last one, and unlike the others it neither interrupts another reaction nor resumes a paused cat.

### Typing reaction and privacy

On the X11 backend the cat types along while keys are pressed anywhere. modcursor receives XInput2 raw key events and discards each one unread: it keeps only "a key was pressed", at most four times a second. It never records, logs, writes to disk or sends which key, what text, or how you type.

Under XWayland (KDE, wlroots, or `--backend x11`), only keys typed into X11 applications can be expected to register.

#### GNOME Wayland: typing and wheel scroll

The Shell extension cannot see keys or wheel events in other applications, so modcursor reads them from `/dev/input`. That needs membership of the `input` group:

```sh
sudo usermod -aG input $USER    # then log out and back in
```

Without it, modcursor prints one warning and runs with these two reactions off. Be aware that the group grants **every program running as you** access to all input devices, including what you type, not only modcursor. Undo it with `sudo gpasswd -d $USER input`.

What modcursor itself does with that access:

- Opens only keyboards (devices with the letter keys A to Z) and devices with a scroll wheel. Touchpads, touchscreens, tablets and other devices that report a position are never opened.
- Uses only key presses and vertical wheel movement. A key code is checked only to exclude mouse buttons, then discarded. Which key, what text or what sequence you typed is never stored, logged, written or sent, and it never asks which keys are held down.
- Keeps only "a key was pressed" (reported at most once per 250 ms) and how far the wheel turned.

Touchpad scrolling is not read, so it does not trigger the scroll reaction over applications. The wheel direction is the physical one: the "natural scrolling" setting does not apply.

Idle CPU stays low: the overlay is a small window (or a small Shell actor), sleep ticks at ~12 Hz, and the pixmap is only ~160 px.

## Settings window

`modcursor settings`, "Settings…" in the tray menu, or the app menu entry's "Settings" action.

| Tab | What you can change |
| --- | --- |
| General | pet (with previews), size, sound and volume, pointer hiding, start at login, model import |
| Behaviour | following, facing, movement, resting, shrinking, clicks, scrolling, shaking, ignored exit codes |
| Events | which animation each event plays, custom events, a test button |
| Animations | duration, sound and effects per animation, with a live preview |

Save writes the config file, keeping your comments, and the running cat picks it up at once.

**Importing a model** takes a folder holding `manifest.json` and its GLB (see `assets/models/fox`
for an example). It is checked, then copied to `models/` beside the config file.

## Configuration

The file is `$XDG_CONFIG_HOME/modcursor/config.toml` (`~/.config/modcursor/config.toml`), or the
path in `MODCURSOR_CONFIG`. `modcursor config init` writes it with every setting commented (see
[the template](crates/modcursor/src/config.toml)); it never overwrites a file. It covers the model,
scale, sound and volume, pointer hiding, which animation each event plays, custom events,
durations, sounds, effects, following, facing, idle times, clicks, scrolling, shaking and ignored exit codes.

Saved changes, including `model`, apply to the running cat. Command line flags
win over the file. A file with mistakes stops modcursor at start; during a run it prints the error
and keeps the previous settings.

## Shell hooks (opt-in)

`modcursor hooks install` sets them up for whichever of bash, zsh and fish are installed: it writes
the hooks to `$XDG_DATA_HOME/modcursor/shell` (`~/.local/share/...`) and sources them from the
shell's startup file, unless that already sources one. `sh` and `dash` have no hooks. Open a new
terminal afterwards. To do it by hand, source a hook as below.

These never slow the shell: they background `modcursor react` and ignore errors if the overlay is not running. They still print the normal `command not found` text and call any existing distro handler (Ubuntu `command-not-found`).

```sh
# bash, in ~/.bashrc
source /usr/share/modcursor/shell/modcursor.bash
# or ~/.local/share/modcursor/shell/modcursor.bash

# zsh
source /usr/share/modcursor/shell/modcursor.zsh

# fish
source /usr/share/modcursor/shell/modcursor.fish
```

Failing commands also react by default, except exit codes 127 (not found, which has its own
reaction), 130 (Ctrl+C), 141 (broken pipe) and 148 (Ctrl+Z); change the list with
`terminal.ignore_exit_codes`. `export MODCURSOR_HOOK_EXIT=0` reports unknown commands only.

On Windows, `modcursor hooks install` sets up Windows PowerShell and PowerShell 7 instead;
Command Prompt has no hook.

## Session support

| Session | Status |
| --- | --- |
| X11 (any WM) | Full: global pointer, click-through, always-on-top, hide cursor, typing reaction, multi-monitor root coords |
| GNOME Wayland (43+) | Shell extension draws the cat, reads pointer position and held buttons, and hides the cursor. Button taps are sampled every 8 ms; very short taps can be missed. Typing and wheel scroll in applications need the [`input` group](#gnome-wayland-typing-and-wheel-scroll); touchpad scrolling in applications is not observed. |
| KDE Wayland | Best-effort via XWayland `XQueryPointer`. Native Wayland clients often cannot query the global pointer. If the cat stays stuck, use an X11 session or run with `DISPLAY` set and XWayland working |
| wlroots (Sway, Hyprland) | Best-effort via XWayland. layer-shell is not required for the X11 overlay path. Some compositors restrict XWayland pointer queries |

If GNOME Wayland starts without the extension, `modcursor` exits with a message telling you to enable it and log out/in.

## Autostart

```sh
modcursor autostart enable
```

On GNOME Wayland the extension must already be enabled. The desktop file starts `modcursor run`.

## Development

| Document | Contents |
| --- | --- |
| [REPO_MAP.md](REPO_MAP.md) | Where everything lives and which file to change |
| [ARCHITECTURE.md](ARCHITECTURE.md) | Design, platform backends, control protocol |
| [docs/architecture-map/](docs/architecture-map/README.md) | Interactive architecture map with code citations |
| [AGENTS.md](AGENTS.md) | Rules and commands for coding agents and contributors |
| [PLAN.md](PLAN.md) | Goals and milestones |

```sh
cargo fmt --all -- --check
cargo clippy --workspace --all-targets -- -D warnings
cargo test --workspace
./packaging/build-deb.sh    # release build, .deb and SHA256SUMS in dist/
./tests/e2e/run.sh          # test the .deb on X11 (needs Docker)
./tests/e2e/gnome.sh        # test the GNOME extensions (needs Docker)
```

Build the `.deb` on Debian 12 (or a bookworm chroot) to keep the glibc requirement low.

## Known limits

- Windows is untested on real hardware, including 3D models, tray, volume and typing reactions, pointer hiding, hooks and the installer. There is no MSI installer.
- The packaged binary is built for `amd64`.
- On GNOME Wayland, Mutter only sends extension events for the Shell stage. Held-button masks remain globally readable and are sampled every 8 ms, but taps shorter than that interval can be missed. Application-window scrolling bypasses extension event hooks; a mouse wheel is still seen through `/dev/input` (see above), a touchpad is not.
- When facing left, the cat's eyes look away from the pointer.

## Credits

Inspired by the *behaviour* of bitan_builds' Cat cursor. The default 2D sprites, drawing, and
sounds are original. The fox model is by [Quaternius](https://www.patreon.com/quaternius), CC0 1.0
(see `assets/models/fox/LICENSE.txt`). The repository MIT License does not cover the separately
licensed chicken model:

> "Voxel Chicken" by vinish.dev (https://vinish.dev/free-3d-models/), licensed under
> [CC BY 4.0](https://creativecommons.org/licenses/by/4.0/).

Modcursor renders the bundled GLB with its own camera and lighting and does not alter the model
file. See `assets/models/voxel-chicken/LICENSE.txt` and the package README for asset details.
The model's source-page license grant and export provenance still need owner confirmation before
publishing a release.
