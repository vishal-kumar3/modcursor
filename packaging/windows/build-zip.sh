#!/bin/sh
# Cross-build the Windows zip on Linux. Needs cargo-zigbuild or the mingw-w64 linker.
set -eu
ROOT="$(CDPATH= cd -- "$(dirname "$0")/../.." && pwd)"
VERSION="$(awk -F'"' '/^version/ {print $2; exit}' "$ROOT/Cargo.toml")"
TARGET=x86_64-pc-windows-gnu
NAME="modcursor_${VERSION}_windows_x86_64"
STAGE="$ROOT/dist/$NAME"
BUILT="${CARGO_TARGET_DIR:-$ROOT/target}/$TARGET/release"

command -v zip >/dev/null 2>&1 || { echo "zip not found" >&2; exit 1; }

if cargo zigbuild --help >/dev/null 2>&1; then
  build=zigbuild
elif command -v x86_64-w64-mingw32-gcc >/dev/null 2>&1; then
  build=build
else
  echo "Install cargo-zigbuild (and zig), or gcc-mingw-w64-x86-64." >&2
  exit 1
fi
(cd "$ROOT" && cargo "$build" --release --locked --target "$TARGET")

rm -rf "$STAGE" "$ROOT/dist/$NAME.zip"
mkdir -p "$STAGE/models" "$STAGE/shell"
cp "$BUILT/modcursor.exe" "$BUILT/modcursor-guard.exe" "$STAGE/"
cp "$ROOT/packaging/windows/install.ps1" "$ROOT/packaging/windows/uninstall.ps1" "$STAGE/"
cp "$ROOT/share/shell/modcursor.ps1" "$STAGE/shell/"
cp "$ROOT/README.md" "$ROOT/LICENSE" "$STAGE/"
# Each model directory carries its own LICENSE.txt.
cp -R "$ROOT/assets/models/fox" "$ROOT/assets/models/voxel-chicken" "$STAGE/models/"
rm -rf "$STAGE/models/voxel-chicken/previews"

(cd "$ROOT/dist" && zip -qr "$NAME.zip" "$NAME" && sha256sum "$NAME.zip" > "$NAME.zip.sha256")
echo "Wrote $ROOT/dist/$NAME.zip"
