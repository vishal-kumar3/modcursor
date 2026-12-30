#!/usr/bin/env bash
# Run the GNOME Shell extension checks in throwaway containers.
# Usage: ./packaging/build-deb.sh && ./tests/e2e/gnome.sh [43|46|48]...
# 43 uses Debian bookworm, 46 Ubuntu 24.04, 48 Debian trixie. 46 and 48 both
# run the gnome/45 extension, on either side of the GNOME 48 API change.
# Each image is roughly 1 GB. Set APT_HTTPS=1 if apt reports "Hash Sum
# mismatch" over plain HTTP.
set -euo pipefail
ROOT="$(cd "$(dirname "$0")/../.." && pwd)"
DEB=$(ls "$ROOT"/dist/catcursor_*.deb | tail -1)
[ $# -gt 0 ] || set -- 43 46 48

rc=0
for variant in "$@"; do
  case $variant in
    43) base=debian:bookworm-slim ;;
    46) base=ubuntu:24.04 ;;
    48) base=debian:trixie-slim ;;
    *) echo "unknown variant $variant" >&2; exit 2 ;;
  esac
  image=catcursor-e2e-gnome$variant
  name=$image-$$
  docker build -q -t "$image" - >/dev/null <<EOF
FROM $base
RUN echo 'Acquire::Retries "5"; Acquire::http::Pipeline-Depth "0";' >/etc/apt/apt.conf.d/80retry && \
    if [ -n "${APT_HTTPS:-}" ]; then apt-get update -qq && apt-get install -y -qq ca-certificates >/dev/null && \
      sed -i 's#http://#https://#g' /etc/apt/sources.list.d/*.sources && apt-get clean; fi && \
    apt-get update -qq && DEBIAN_FRONTEND=noninteractive apt-get install -y -qq --no-install-recommends \
    gnome-shell gjs dbus dbus-x11 x11-utils xdotool python3-gi gir1.2-gtk-3.0 libglib2.0-bin gsettings-desktop-schemas libgl1-mesa-dri libegl-mesa0 \
    pipewire xwayland procps python3-dbusmock libvulkan1 mesa-vulkan-drivers libegl1 libgl1-mesa-dri >/dev/null
EOF
  docker run -d --name "$name" "$image" sleep 600 >/dev/null
  docker cp "$DEB" "$name:/tmp/catcursor.deb"
  docker cp "$ROOT/tests/e2e/gnome_inside.sh" "$name:/tmp/gnome_inside.sh"
  docker cp "$ROOT/tests/e2e/wayland_input_probe.py" "$name:/tmp/wayland_input_probe.py"
  docker cp "$ROOT/tests/e2e/stale_gnome_service.js" "$name:/root/stale_gnome_service.js"
  echo "== GNOME extension $variant on $base"
  docker exec "$name" sh -c 'apt-get update -qq && apt-get install -y -qq --no-install-recommends /tmp/catcursor.deb >/dev/null' &&
    docker exec "$name" bash /tmp/gnome_inside.sh "$variant" || rc=1
  docker exec -e MODEL=voxel-chicken -e OUT=/tmp/e2e/3d "$name" \
    bash /tmp/gnome_inside.sh "$variant" || rc=1
  mkdir -p "$ROOT/dist/e2e-gnome$variant"
  docker cp "$name:/tmp/e2e/." "$ROOT/dist/e2e-gnome$variant" || true
  docker rm -f "$name" >/dev/null
done
exit $rc
