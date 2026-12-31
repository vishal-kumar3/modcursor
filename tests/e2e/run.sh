#!/usr/bin/env bash
# Install the built .deb in a throwaway Debian container and run the X11 checks.
# Usage: ./packaging/build-deb.sh && ./tests/e2e/run.sh
# Screenshots and logs are copied to dist/e2e/.
set -euo pipefail
ROOT="$(cd "$(dirname "$0")/../.." && pwd)"
IMAGE=modcursor-e2e
NAME=modcursor-e2e-$$
DEB=$(ls "$ROOT"/dist/modcursor_*.deb | tail -1)

docker build -q -t "$IMAGE" - >/dev/null <<'EOF'
FROM debian:bookworm-slim
RUN apt-get update -qq && DEBIAN_FRONTEND=noninteractive apt-get install -y -qq --no-install-recommends \
    xvfb xauth xdotool x11-utils x11-xserver-utils imagemagick xcompmgr procps python3 \
    dbus dbus-x11 python3-dbus python3-gi pulseaudio pulseaudio-utils zsh fish desktop-file-utils \
    libvulkan1 mesa-vulkan-drivers libegl1 libgl1-mesa-dri >/dev/null
EOF

trap 'docker rm -f "$NAME" >/dev/null 2>&1 || true' EXIT
docker run -d --name "$NAME" "$IMAGE" sleep 900 >/dev/null
docker cp "$DEB" "$NAME:/tmp/modcursor.deb"
docker cp "$ROOT/tests/e2e/." "$NAME:/tmp/e2e-scripts"
docker exec "$NAME" sh -c 'apt-get update -qq && apt-get install -y -qq --no-install-recommends /tmp/modcursor.deb >/dev/null'

rc=0
docker exec "$NAME" bash /tmp/e2e-scripts/x11.sh || rc=1
docker exec -e MODEL=voxel-chicken -e OUT=/tmp/e2e/3d "$NAME" bash /tmp/e2e-scripts/x11.sh || rc=1
docker exec "$NAME" bash /tmp/e2e-scripts/model_errors.sh || rc=1
docker exec "$NAME" bash /tmp/e2e-scripts/integrations.sh || rc=1
rm -rf "$ROOT/dist/e2e"
docker cp "$NAME:/tmp/e2e" "$ROOT/dist/e2e"
exit $rc
