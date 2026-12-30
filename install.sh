#!/bin/sh
# User or prefix install for Debian 12 / Ubuntu / Arch.
set -eu

PREFIX="${PREFIX:-$HOME/.local}"
ROOT="$(CDPATH= cd -- "$(dirname "$0")" && pwd)"
BIN_SRC="${BIN_SRC:-$ROOT/target/release/catcursor}"

need_build=0
if [ ! -x "$BIN_SRC" ]; then
  need_build=1
fi

if [ "$need_build" -eq 1 ]; then
  if ! command -v cargo >/dev/null 2>&1; then
    echo "cargo not found. Install Rust (https://rustup.rs) or use the .deb package." >&2
    exit 1
  fi
  echo "Building catcursor..."
  (cd "$ROOT" && cargo build --release)
fi

install -d "$PREFIX/bin" \
  "$PREFIX/share/applications" \
  "$PREFIX/share/icons/hicolor/256x256/apps" \
  "$PREFIX/share/catcursor/shell" \
  "$PREFIX/share/catcursor/models" \
  "$PREFIX/share/gnome-shell/extensions"

install -m 755 "$BIN_SRC" "$PREFIX/bin/catcursor"
install -m 644 "$ROOT/share/applications/catcursor.desktop" "$PREFIX/share/applications/catcursor.desktop"
install -m 644 "$ROOT/share/icons/hicolor/256x256/apps/catcursor.png" "$PREFIX/share/icons/hicolor/256x256/apps/catcursor.png"
install -m 644 "$ROOT/share/shell/catcursor.bash" "$PREFIX/share/catcursor/shell/catcursor.bash"
install -m 644 "$ROOT/share/shell/catcursor.zsh" "$PREFIX/share/catcursor/shell/catcursor.zsh"
install -m 644 "$ROOT/share/shell/catcursor.fish" "$PREFIX/share/catcursor/shell/catcursor.fish"
cp -a "$ROOT/assets/models/voxel-chicken" "$ROOT/assets/models/fox" "$PREFIX/share/catcursor/models/"

install_ext() {
  src="$1"
  dest_base="$2"
  uuid="catcursor@desk"
  dest="$dest_base/$uuid"
  rm -rf "$dest"
  mkdir -p "$dest"
  cp -a "$src/." "$dest/"
  echo "Installed GNOME extension to $dest"
}

SHELL_VER=""
if command -v gnome-shell >/dev/null 2>&1; then
  SHELL_VER="$(gnome-shell --version | awk '{print $3}' | cut -d. -f1)"
fi

EXT_SRC="$ROOT/gnome/45/catcursor@desk"
if [ -n "$SHELL_VER" ] && [ "$SHELL_VER" -lt 45 ]; then
  EXT_SRC="$ROOT/gnome/43/catcursor@desk"
fi

# System prefix: also drop the extension where GNOME looks globally.
if [ "$PREFIX" = "/usr" ] || [ "$PREFIX" = "/usr/local" ]; then
  install_ext "$EXT_SRC" "$PREFIX/share/gnome-shell/extensions"
else
  install_ext "$EXT_SRC" "$HOME/.local/share/gnome-shell/extensions"
fi

echo
echo "Installed $PREFIX/bin/catcursor"
echo "Make sure $PREFIX/bin is on PATH."
echo
if [ -n "$SHELL_VER" ]; then
  echo "GNOME Shell $SHELL_VER detected."
  echo "Enable the overlay extension, then log out and back in on Wayland:"
  echo "  gnome-extensions enable catcursor@desk"
  echo
fi
echo "Run: catcursor"
echo "Optional shell hook: see README.md"
