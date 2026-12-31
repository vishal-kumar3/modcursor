---
name: runtime-testing
description: Test the built modcursor .deb in Docker (X11, tray, volume, shell hooks, GNOME Shell). Use after changing runtime behaviour, packaging or the extensions.
---

# Runtime testing

Needs Docker and a `.deb` from `./packaging/build-deb.sh`. Both runners use throwaway containers and leave their images behind.

| Changed | Run |
|---|---|
| Overlay, X11 backend, IPC, CLI, tray, hooks, packaging | `./tests/e2e/run.sh` |
| GNOME extension or its D-Bus client | `./tests/e2e/gnome.sh 43 46 48` |

Logs and screenshots are written under `dist/e2e*/`. Look at the screenshots: passing checks do not prove the cat is drawn correctly.

## Known traps

- apt reports `Hash Sum mismatch`: rerun the GNOME suite with `APT_HTTPS=1`.
- Xvfb resets when its last client disconnects; use `-noreset`, and set a root cursor with `xsetroot`.
- fish runs `fish_postexec` only on a real terminal (`pty_shell.py`).

## Not covered

A real desktop session, real GPU drivers, multiple monitors, audible sound, arm64 and GNOME 45, 47 and 49. Say so when reporting results.
