---
applyTo: "crates/**/*.rs,**/Cargo.toml"
---

# Rust rules

- `modcursor-core` has no OS calls or I/O. Put platform code behind the `Platform` trait in `crates/modcursor/src/platform/`.
- Check that a crate feature exists before enabling it, and commit `Cargo.lock` changes.
- Handle X11, D-Bus and subprocess errors. In the frame loop, report them through `Warnings` so they print without flooding the log.
- `parse_line` and the CLI reject invalid values with a message; never substitute a default.
- Test behaviour through `CatBrain::tick` with simulated time, not by setting private fields.
- X11 libraries are loaded at run time, so `ldd` will not reveal a new dependency. Update `Depends` in `packaging/build-deb.sh`.
