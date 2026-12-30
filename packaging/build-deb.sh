#!/bin/sh
# Build a Debian 12 compatible .deb. Prefer running this inside debian:bookworm
# so the binary links against glibc 2.36.
set -eu
ROOT="$(CDPATH= cd -- "$(dirname "$0")/.." && pwd)"
VERSION="$(awk -F'"' '/^version/ {print $2; exit}' "$ROOT/Cargo.toml")"
ARCH="${ARCH:-amd64}"
STAGE="$ROOT/dist/catcursor_${VERSION}_${ARCH}"
rm -rf "$STAGE"
mkdir -p "$STAGE/DEBIAN" \
  "$STAGE/usr/bin" \
  "$STAGE/usr/share/applications" \
  "$STAGE/usr/share/icons/hicolor/256x256/apps" \
  "$STAGE/usr/share/catcursor/shell" \
  "$STAGE/usr/share/catcursor/models" \
  "$STAGE/usr/share/gnome-shell/extensions" \
  "$STAGE/usr/share/doc/catcursor"

# Rebuild when cargo is present so a stale binary is never packaged.
if command -v cargo >/dev/null 2>&1; then
  (cd "$ROOT" && cargo build --release --locked)
fi

install -m 755 "$ROOT/target/release/catcursor" "$STAGE/usr/bin/catcursor"
install -m 644 "$ROOT/share/applications/catcursor.desktop" "$STAGE/usr/share/applications/"
install -m 644 "$ROOT/share/icons/hicolor/256x256/apps/catcursor.png" "$STAGE/usr/share/icons/hicolor/256x256/apps/"
install -m 644 "$ROOT/share/shell/"* "$STAGE/usr/share/catcursor/shell/"
# Ship both extension variants; the user copies the one for their Shell version.
mkdir -p "$STAGE/usr/share/catcursor/gnome/43" "$STAGE/usr/share/catcursor/gnome/45"
cp -a "$ROOT/gnome/43/catcursor@desk" "$STAGE/usr/share/catcursor/gnome/43/"
cp -a "$ROOT/gnome/45/catcursor@desk" "$STAGE/usr/share/catcursor/gnome/45/"
install -m 644 "$ROOT/README.md" "$STAGE/usr/share/doc/catcursor/README.md"
install -m 644 "$ROOT/LICENSE" "$STAGE/usr/share/doc/catcursor/copyright"
cp -a "$ROOT/assets/models/voxel-chicken" "$ROOT/assets/models/fox" "$STAGE/usr/share/catcursor/models/"
cat >> "$STAGE/usr/share/doc/catcursor/copyright" <<'EOF'

Files: usr/share/catcursor/models/voxel-chicken/*
Copyright: vinish.dev
License: CC-BY-4.0
 https://creativecommons.org/licenses/by/4.0/
Comment: "Voxel Chicken" by vinish.dev (https://vinish.dev/free-3d-models/), CC BY 4.0.
 This model is licensed separately from the repository MIT License. Catcursor renders the
 model with its own lighting and camera; the GLB model file is not modified.

Files: usr/share/catcursor/models/fox/*
Copyright: Quaternius
License: CC0-1.0
 https://creativecommons.org/publicdomain/zero/1.0/

EOF

cat > "$STAGE/DEBIAN/control" <<EOF
Package: catcursor
Version: $VERSION
Section: utils
Priority: optional
Architecture: $ARCH
Depends: libc6 (>= 2.34), libasound2t64 | libasound2, libx11-6, libx11-xcb1, libxcursor1, libxext6, libxfixes3, libxi6, libxkbcommon0, libxkbcommon-x11-0, libxrandr2, libxrender1, libegl1, libgl1, libwayland-client0, libwayland-cursor0, libwayland-egl1
Recommends: pulseaudio-utils | pipewire-pulse, gnome-shell, libvulkan1, mesa-vulkan-drivers, libgl1-mesa-dri
Maintainer: catcursor contributors
Description: Desktop cat that follows the pointer
 Original animated cat overlay for X11, plus a GNOME Shell extension
 for Wayland. Inspired by desktop cat-cursor toys; original art and sound.
EOF

cat > "$STAGE/DEBIAN/postinst" <<'EOF'
#!/bin/sh
set -e
# Leave extension enablement to the user; Wayland needs a logout anyway.
exit 0
EOF
chmod 755 "$STAGE/DEBIAN/postinst"

mkdir -p "$ROOT/dist"
dpkg-deb --root-owner-group --build "$STAGE" "$ROOT/dist/catcursor_${VERSION}_${ARCH}.deb"
(cd "$ROOT/dist" && sha256sum "catcursor_${VERSION}_${ARCH}.deb" > SHA256SUMS)
echo "Wrote $ROOT/dist/catcursor_${VERSION}_${ARCH}.deb"
