#!/bin/sh
# Build a Debian 12 compatible .deb. Prefer running this inside debian:bookworm
# so the binary links against glibc 2.36.
set -eu
ROOT="$(CDPATH= cd -- "$(dirname "$0")/.." && pwd)"
VERSION="$(awk -F'"' '/^version/ {print $2; exit}' "$ROOT/Cargo.toml")"
ARCH="${ARCH:-amd64}"
STAGE="$ROOT/dist/modcursor_${VERSION}_${ARCH}"
rm -rf "$STAGE"
mkdir -p "$STAGE/DEBIAN" \
  "$STAGE/usr/bin" \
  "$STAGE/usr/share/applications" \
  "$STAGE/usr/share/icons/hicolor/256x256/apps" \
  "$STAGE/usr/share/modcursor/shell" \
  "$STAGE/usr/share/modcursor/models" \
  "$STAGE/usr/share/gnome-shell/extensions" \
  "$STAGE/usr/share/doc/modcursor"

# Rebuild when cargo is present so a stale binary is never packaged.
if command -v cargo >/dev/null 2>&1; then
  (cd "$ROOT" && cargo build --release --locked)
fi

install -m 755 "$ROOT/target/release/modcursor" "$STAGE/usr/bin/modcursor"
install -m 644 "$ROOT/share/applications/modcursor.desktop" "$STAGE/usr/share/applications/"
install -m 644 "$ROOT/share/icons/hicolor/256x256/apps/modcursor.png" "$STAGE/usr/share/icons/hicolor/256x256/apps/"
install -m 644 "$ROOT/share/shell/"* "$STAGE/usr/share/modcursor/shell/"
# Ship both extension variants; the user copies the one for their Shell version.
mkdir -p "$STAGE/usr/share/modcursor/gnome/43" "$STAGE/usr/share/modcursor/gnome/45"
cp -a "$ROOT/gnome/43/modcursor@desk" "$STAGE/usr/share/modcursor/gnome/43/"
cp -a "$ROOT/gnome/45/modcursor@desk" "$STAGE/usr/share/modcursor/gnome/45/"
install -m 644 "$ROOT/README.md" "$STAGE/usr/share/doc/modcursor/README.md"
install -m 644 "$ROOT/LICENSE" "$STAGE/usr/share/doc/modcursor/copyright"
cp -a "$ROOT/assets/models/voxel-chicken" "$ROOT/assets/models/fox" "$STAGE/usr/share/modcursor/models/"
cat >> "$STAGE/usr/share/doc/modcursor/copyright" <<'EOF'

Files: usr/share/modcursor/models/voxel-chicken/*
Copyright: vinish.dev
License: CC-BY-4.0
 https://creativecommons.org/licenses/by/4.0/
Comment: "Voxel Chicken" by vinish.dev (https://vinish.dev/free-3d-models/), CC BY 4.0.
 This model is licensed separately from the repository MIT License. Modcursor renders the
 model with its own lighting and camera; the GLB model file is not modified.

Files: usr/share/modcursor/models/fox/*
Copyright: Quaternius
License: CC0-1.0
 https://creativecommons.org/publicdomain/zero/1.0/

EOF

cat > "$STAGE/DEBIAN/control" <<EOF
Package: modcursor
Version: $VERSION
Section: utils
Priority: optional
Architecture: $ARCH
Depends: libc6 (>= 2.34), libasound2t64 | libasound2, libx11-6, libx11-xcb1, libxcursor1, libxext6, libxfixes3, libxi6, libxkbcommon0, libxkbcommon-x11-0, libxrandr2, libxrender1, libegl1, libgl1, libwayland-client0, libwayland-cursor0, libwayland-egl1
Recommends: pulseaudio-utils | pipewire-pulse, gnome-shell, libvulkan1, mesa-vulkan-drivers, libgl1-mesa-dri
Maintainer: modcursor contributors
Description: Customizable animated cursor that follows the pointer
 Animated cursor overlay for X11, plus a GNOME Shell extension
 for Wayland. Includes support for different 2D and 3D models.
EOF

cat > "$STAGE/DEBIAN/postinst" <<'EOF'
#!/bin/sh
set -e
# Leave extension enablement to the user; Wayland needs a logout anyway.
exit 0
EOF
chmod 755 "$STAGE/DEBIAN/postinst"

mkdir -p "$ROOT/dist"
dpkg-deb --root-owner-group --build "$STAGE" "$ROOT/dist/modcursor_${VERSION}_${ARCH}.deb"
(cd "$ROOT/dist" && sha256sum "modcursor_${VERSION}_${ARCH}.deb" > SHA256SUMS)
echo "Wrote $ROOT/dist/modcursor_${VERSION}_${ARCH}.deb"
