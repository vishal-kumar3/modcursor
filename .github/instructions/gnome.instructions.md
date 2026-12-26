---
applyTo: "gnome/**,crates/catcursor/src/platform/linux.rs"
---

# GNOME extension rules

- `gnome/43` uses `imports.*`; `gnome/45` uses ES modules and covers Shell 45 to 49. Apply behaviour changes to both.
- The D-Bus interface `org.catcursor.Gnome` must match in both extensions and in `platform/linux.rs`.
- Shell APIs change between releases. Branch on the version (for example `St.ImageContent.set_data` takes a Cogl context from 48).
- Cursor visibility inhibitors are counted: one inhibit for each uninhibit.
- Restore the cursor and hide the cat in `disable()` and when the daemon's bus name vanishes.
- A syntax check is not enough. Run `tests/e2e/gnome.sh` to load the extension in a real Shell.
