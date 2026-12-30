# catcursor

A native desktop cat that follows the pointer. The default 2D cat, its animation, and sounds are original, inspired by the personality of bitan_builds' Cat cursor. This project does not use that project's assets, name, or code.

The Rust core is the only brain. X11 and (later) Windows draw with a winit overlay. **GNOME Wayland is first-class**: a GNOME Shell extension draws the cat in the shell chrome and reports `global.get_pointer()`, because normal Wayland clients cannot read the global pointer or stay click-through over every window.

## What it does

- Idle, walk, run, sit, lie down, sleep, wake
- Faces and leans toward the direction of travel, paw swipes on click, roll on scroll
- Scroll up and down nod the head; left, right and middle click swat; left-button drag shows a carry pose
- Gentle shake: purr and turn. Hard shake: spin and fall
- Meow on system volume change (PulseAudio or PipeWire-Pulse)
- Types along while you type (X11 only; it learns that a key was pressed, never which one)
- Hiss / judging look on terminal `command not found`
- Optional hide-the-real-pointer mode
- Tray icon where StatusNotifier works, plus CLI flags
- `catcursor react <event>` control socket for shell hooks and other tools

## Optional 3D model (Milestone 1)

The 2D cat remains the default. On Linux, opt in to the bundled voxel chicken with:

```sh
catcursor --model voxel-chicken
```

A skinned fox is also bundled (`catcursor --model fox`).

The 3D cat rests just to the right of the pointer, looking left at it, placed so that a left
click's peck strikes the pointer with its beak (the fox: its snout). While walking or running it
faces the way it moves. On X11 it moves to the left of the pointer, mirrored, near the right
screen edge; the GNOME extension path does not, so the model can go partly off screen there. With
`--replace-cursor` it sits on the hotspot instead. The 2D cat keeps its small down-right offset.

The 3D cat shrinks to 70 % while idle, sitting, lying, sleeping, typing and on a right click, and
grows back when it moves or reacts, easing over about 0.4 s. It shrinks towards the peck target,
so the beak keeps its aim.

The model renders offscreen through wgpu and uses the existing X11 shape-mask or GNOME PNG
overlay. A usable Vulkan or GL GPU adapter is required; software rendering such as Mesa
lavapipe is supported. If model loading or GPU initialization fails, catcursor exits with an
error instead of silently drawing the 2D cat. Omit `--model` to run the 2D renderer.

The package installs the models in `/usr/share/catcursor/models/`. Set
`CATCURSOR_MODELS_DIR` to use a different models directory; when set, only that directory is
searched. Every state has its own motion, and the model adds small 2D effects:

| State | What you see |
| --- | --- |
| idle, walk, sit, lie down | look-around, stride, plop, settle (no effect) |
| stretch | chicken reaches out with one leg back; fox play bow |
| run / sleep / wake | speed lines and dust / "zzz" / startled hop with "!" |
| left / right / middle click | impact star and cracks / swoosh / leap with landing ring |
| scroll up / down | one full cartwheel per notch with green / orange chevrons |
| meow / volume / load | howl with sound arcs / dance with equaliser bars / looking up (chicken, tapping a foot) or back (fox) with a thought bubble |
| hiss / confuse | red spikes and error tag / head tilting side to side with "?" |
| gentle / hard shake | pirouette with hearts and a ring underfoot / stagger and topple with spiral eyes and stars |
| `react roll` / drag / typing | barrel roll with a curved arrow / swinging with sweat drops / keyboard with sparks |

The keyboard's lit keys are random; they never reflect what you type. Walk/run playback follows
smoothed cursor speed, and the model turns to follow cursor movement.
Autostart and the tray icon continue to use the 2D cat. Model selection, importing, and
customization are not part of this milestone.

## Debian 12 (bookworm) — one command

Binary `.deb` (needs glibc 2.34 or newer), built by `./packaging/build-deb.sh`:

```sh
(cd dist && sha256sum -c SHA256SUMS)
sudo apt install ./dist/catcursor_0.1.0_amd64.deb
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

- Shell 42–44: `cp -a /usr/share/catcursor/gnome/43/catcursor@desk ~/.local/share/gnome-shell/extensions/`
- Shell 45+: `cp -a /usr/share/catcursor/gnome/45/catcursor@desk ~/.local/share/gnome-shell/extensions/`

Log out, log back in, then:

```sh
gnome-extensions enable catcursor@desk
catcursor
```

After upgrading catcursor, copy the extension again and log out and in, so the Shell and the binary stay in step. If catcursor reports a `GetPointer` D-Bus signature mismatch, the loaded extension is stale: reinstall catcursor if needed, copy the matching `gnome/43` or `gnome/45` extension as above, and log out and back in on Wayland.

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

On GNOME Wayland, enable `catcursor@desk` and log out/in as above.

## Usage

```sh
catcursor                      # run
catcursor --mute --scale 1.25
catcursor --replace-cursor     # hide the system pointer
catcursor --model voxel-chicken # opt into the bundled 3D model
catcursor --backend x11        # force X11 overlay
catcursor --backend gnome      # force GNOME Shell extension path

# control a running cat
catcursor status               # ok state=sit paused=false sound=true scale=1.00
catcursor pause
catcursor resume
catcursor toggle
catcursor quit
catcursor sound on             # or: off, toggle
catcursor scale 1.5            # 0.5 to 3.0
catcursor react command-not-found
catcursor react meow

catcursor autostart enable     # or: disable
catcursor --version
```

Only one instance runs at a time; a second one exits with a message. Invalid `scale` or `sound` values are rejected. With `--replace-cursor`, the system pointer comes back while the cat is paused and when it quits.

Reaction names: `command-not-found`, `nonzero-exit`, `meow`, `volume`, `load`, `shake`, `purr`, `stretch`, `sleep`, `wake`, `roll`, `paw-left`, `paw-right`, `paw-both` (`flap` alias), `typing`. Unknown names meow. `typing` lasts 1.2 s after the last one, and unlike the others it neither interrupts another reaction nor resumes a paused cat.

### Typing reaction and privacy

On the X11 backend the cat types along while keys are pressed anywhere. catcursor receives XInput2 raw key events and discards each one unread: it keeps only "a key was pressed", at most four times a second. It never records, logs, writes to disk or sends which key, what text, or how you type.

Under XWayland (KDE, wlroots, or `--backend x11`), only keys typed into X11 applications can be expected to register.

#### GNOME Wayland: typing and wheel scroll

The Shell extension cannot see keys or wheel events in other applications, so catcursor reads them from `/dev/input`. That needs membership of the `input` group:

```sh
sudo usermod -aG input $USER    # then log out and back in
```

Without it, catcursor prints one warning and runs with these two reactions off. Be aware that the group grants **every program running as you** access to all input devices, including what you type, not only catcursor. Undo it with `sudo gpasswd -d $USER input`.

What catcursor itself does with that access:

- Opens only keyboards (devices with the letter keys A to Z) and devices with a scroll wheel. Touchpads, touchscreens, tablets and other devices that report a position are never opened.
- Uses only key presses and vertical wheel movement. A key code is checked only to exclude mouse buttons, then discarded. Which key, what text or what sequence you typed is never stored, logged, written or sent, and it never asks which keys are held down.
- Keeps only "a key was pressed" (reported at most once per 250 ms) and how far the wheel turned.

Touchpad scrolling is not read, so it does not trigger the scroll reaction over applications. The wheel direction is the physical one: the "natural scrolling" setting does not apply.

Idle CPU stays low: the overlay is a small window (or a small Shell actor), sleep ticks at ~12 Hz, and the pixmap is only ~160 px.

## Shell hooks (opt-in)

These never slow the shell: they background `catcursor react` and ignore errors if the overlay is not running. They still print the normal `command not found` text and call any existing distro handler (Ubuntu `command-not-found`).

```sh
# bash, in ~/.bashrc
source /usr/share/catcursor/shell/catcursor.bash
# or ~/.local/share/catcursor/shell/catcursor.bash

# zsh
source /usr/share/catcursor/shell/catcursor.zsh

# fish
source /usr/share/catcursor/shell/catcursor.fish
```

Optional: `export CATCURSOR_HOOK_EXIT=1` to also react to any non-zero exit.

Windows later: PowerShell `$ExecutionContext.InvokeCommand.CommandNotFoundAction` can call `catcursor react command-not-found`.

## Session support

| Session | Status |
| --- | --- |
| X11 (any WM) | Full: global pointer, click-through, always-on-top, hide cursor, typing reaction, multi-monitor root coords |
| GNOME Wayland (43+) | Shell extension draws the cat, reads pointer position and held buttons, and hides the cursor. Button taps are sampled every 8 ms; very short taps can be missed. Typing and wheel scroll in applications need the [`input` group](#gnome-wayland-typing-and-wheel-scroll); touchpad scrolling in applications is not observed. |
| KDE Wayland | Best-effort via XWayland `XQueryPointer`. Native Wayland clients often cannot query the global pointer. If the cat stays stuck, use an X11 session or run with `DISPLAY` set and XWayland working |
| wlroots (Sway, Hyprland) | Best-effort via XWayland. layer-shell is not required for the X11 overlay path. Some compositors restrict XWayland pointer queries |

If GNOME Wayland starts without the extension, `catcursor` exits with a message telling you to enable it and log out/in.

## Autostart

```sh
catcursor autostart enable
```

On GNOME Wayland the extension must already be enabled. The desktop file starts `catcursor run`.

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

- Linux only. The Windows backend is a stub.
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

Catcursor renders the bundled GLB with its own camera and lighting and does not alter the model
file. See `assets/models/voxel-chicken/LICENSE.txt` and the package README for asset details.
The model's source-page license grant and export provenance still need owner confirmation before
publishing a release.
