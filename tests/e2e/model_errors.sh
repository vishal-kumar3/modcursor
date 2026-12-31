#!/usr/bin/env bash
# Fatal model/GPU startup failures must not hide the pointer or create app state.
set -u

OUT=${OUT:-/tmp/e2e/model-errors}
FIXTURES="$HOME/model-fixtures"
mkdir -p "$OUT" "$FIXTURES" /tmp/fb
export DISPLAY=:99 XDG_RUNTIME_DIR=/tmp/run HOME=${HOME:-/tmp/home}
mkdir -p -m 700 "$XDG_RUNTIME_DIR" "$HOME"

FAILS=0
ok()  { echo "PASS  $1"; }
bad() { echo "FAIL  $1"; FAILS=$((FAILS + 1)); }
no_window() { [ -z "$(xdotool search --name '^modcursor$' 2>/dev/null)" ]; }
no_socket() { [ ! -e "$XDG_RUNTIME_DIR/modcursor.sock" ]; }
lit() { convert xwd:/tmp/fb/Xvfb_screen0 -crop "8x8+$1+$2" +repage -format '%[fx:maxima]' info:; }
shows_pointer() {
  xdotool mousemove 900 80
  sleep 0.2
  [ "$(lit 898 78)" != 0 ]
}
failure() {
  local name=$1 expected=$2
  shift 2
  rm -f "$XDG_RUNTIME_DIR/modcursor.sock"
  if "$@" >"$OUT/$name.log" 2>&1; then
    bad "$name exits nonzero"
  elif grep -Fq "$expected" "$OUT/$name.log"; then
    ok "$name reports the cause"
  else
    bad "$name reports the cause"
    sed 's/^/  /' "$OUT/$name.log"
  fi
  if no_window && no_socket && shows_pointer; then
    ok "$name leaves no window/socket and keeps the pointer visible"
  else
    bad "$name leaves no window/socket and keeps the pointer visible"
  fi
}

Xvfb :99 -screen 0 1024x768x24 -br -noreset -nolisten tcp -fbdir /tmp/fb >/dev/null 2>&1 &
XVFB=$!
trap 'kill "$XVFB" 2>/dev/null || true' EXIT
for _ in $(seq 50); do xdpyinfo >/dev/null 2>&1 && break; sleep 0.1; done
xsetroot -cursor_name left_ptr

failure unknown-model "model directory" modcursor --replace-cursor --model unknown-model
failure unsafe-model "invalid model id" modcursor --replace-cursor --model ../x
failure missing-models "MODCURSOR_MODELS_DIR" env MODCURSOR_MODELS_DIR="$FIXTURES/missing" \
  modcursor --replace-cursor --model voxel-chicken

package=/usr/share/modcursor/models/voxel-chicken
rm -rf "$FIXTURES/truncated" "$FIXTURES/missing-clip" "$FIXTURES/missing-license"
mkdir -p "$FIXTURES/truncated" "$FIXTURES/missing-clip" "$FIXTURES/missing-license"
cp -a "$package" "$FIXTURES/truncated/voxel-chicken"
head -c 64 "$FIXTURES/truncated/voxel-chicken/model.glb" \
  >"$FIXTURES/truncated/voxel-chicken/model.glb.short"
mv "$FIXTURES/truncated/voxel-chicken/model.glb.short" "$FIXTURES/truncated/voxel-chicken/model.glb"
failure truncated-glb "parsing GLB" env MODCURSOR_MODELS_DIR="$FIXTURES/truncated" \
  modcursor --replace-cursor --model voxel-chicken

cp -a "$package" "$FIXTURES/missing-clip/voxel-chicken"
sed -i 's/"idle": "Idle"/"idle": "Missing"/' "$FIXTURES/missing-clip/voxel-chicken/manifest.json"
failure missing-clip "missing clip" env MODCURSOR_MODELS_DIR="$FIXTURES/missing-clip" \
  modcursor --replace-cursor --model voxel-chicken

cp -a "$package" "$FIXTURES/missing-license/voxel-chicken"
rm "$FIXTURES/missing-license/voxel-chicken/LICENSE.txt"
failure missing-license "file does not exist" env MODCURSOR_MODELS_DIR="$FIXTURES/missing-license" \
  modcursor --replace-cursor --model voxel-chicken

failure no-gpu "no usable headless" env WGPU_BACKEND=vulkan \
  VK_ICD_FILENAMES="$FIXTURES/no-vulkan-icd.json" \
  __EGL_VENDOR_LIBRARY_FILENAMES="$FIXTURES/no-egl-vendor.json" \
  modcursor --replace-cursor --model voxel-chicken

echo "failures: $FAILS"
[ "$FAILS" -eq 0 ]
