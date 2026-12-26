---
name: build-release
description: Build and verify the catcursor release .deb. Use when asked to build, package or release catcursor.
---

# Build a release

1. `cargo fmt --all -- --check`
2. `cargo clippy --locked --all-targets -- -D warnings`
3. Run tests for the changed crates: `cargo test --locked -p <crate>`.
4. `./packaging/build-deb.sh` writes `dist/catcursor_<version>_<arch>.deb` and `dist/SHA256SUMS`.
5. `(cd dist && sha256sum -c SHA256SUMS)`
6. Install and exercise the package with the `runtime-testing` skill. A package that builds can still fail to start on a clean system.

For a new version, change `version` in the workspace `Cargo.toml`, then rebuild so `Cargo.lock` follows.

Do not publish, tag or commit unless asked.
