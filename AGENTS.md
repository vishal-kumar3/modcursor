# Agent guide

`Modcursor` is a customizable animated cursor overlay with support for different models: a Rust workspace plus GNOME Shell extensions. Linux, plus an experimental Windows build that has not run on real Windows.

Start at [REPO_MAP.md](REPO_MAP.md). Design details are in [ARCHITECTURE.md](ARCHITECTURE.md), user behaviour in [README.md](README.md).

## Commands

```bash
cargo build --locked
cargo test --locked -p modcursor-core    # or -p modcursor
cargo clippy --locked --all-targets -- -D warnings
cargo fmt --all -- --check
./packaging/build-deb.sh                 # output in dist/
```

Building needs `pkg-config` and `libasound2-dev`.

## Rules

- Run the tests that cover what you changed. Format and clippy must stay clean.
- `modcursor-core` stays free of OS calls and I/O.
- Never leave the system pointer hidden: pause, quit, errors and a killed daemon must all restore it.
- Report failures to the user; do not silently fall back or ignore errors.
- A green build does not show that the overlay works. For runtime changes, run the matching suite in `tests/e2e/` (see the `runtime-testing` skill).
- Keep README, ARCHITECTURE.md and REPO_MAP.md in step with behaviour and layout.

Area rules are in `.github/instructions/`; procedures are in `.github/skills/`.
