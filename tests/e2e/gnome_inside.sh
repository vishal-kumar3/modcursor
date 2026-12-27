#!/usr/bin/env bash
# Load the packaged extension in a real headless GNOME Shell and drive it with
# the packaged binary. Run as root inside a disposable container
# (see tests/e2e/gnome.sh). Argument: GNOME Shell version, 43, 46 or 48.
set -u

VARIANT=$1
OUT=${OUT:-/tmp/e2e}
mkdir -p "$OUT" /run/dbus
mkdir -p -m 1777 /tmp/.X11-unix
export XDG_RUNTIME_DIR=/tmp/run HOME=/tmp/home XDG_CURRENT_DESKTOP=GNOME XDG_SESSION_TYPE=wayland
export LIBGL_ALWAYS_SOFTWARE=1
mkdir -p -m 700 "$XDG_RUNTIME_DIR" "$HOME/.local/share/gnome-shell/extensions"
[ "$VARIANT" = 43 ] && EXT_DIR=43 || EXT_DIR=45
cp -a "/usr/share/catcursor/gnome/$EXT_DIR/catcursor@desk" "$HOME/.local/share/gnome-shell/extensions/"
dbus-uuidgen --ensure
dbus-daemon --system --fork
# The Shell needs logind, which a container does not run.
python3 -m dbusmock --system --template logind >"$OUT/logind.log" 2>&1 &
sleep 1
eval "$(dbus-launch --sh-syntax)"

FAILS=0
ok()   { echo "PASS  $1"; }
bad()  { echo "FAIL  $1"; FAILS=$((FAILS + 1)); }
check() { local name=$1; shift; if "$@" >/dev/null 2>&1; then ok "$name"; else bad "$name"; fi; }
wait_for() { for _ in $(seq 100); do eval "$1" >/dev/null 2>&1 && return 0; sleep 0.2; done; return 1; }

gsettings set org.gnome.shell enabled-extensions "['catcursor@desk']"
gsettings set org.gnome.shell welcome-dialog-last-shown-version 999
# --unsafe-mode lets the checks inspect the Shell through Eval.
gnome-shell --headless --unsafe-mode --virtual-monitor 1024x768 >"$OUT/shell.log" 2>&1 &
SHELL_PID=$!
trap 'kill $SHELL_PID ${APP:-} $DBUS_SESSION_BUS_PID 2>/dev/null' EXIT

call() {
  gdbus call --session --dest org.catcursor.Gnome --object-path /org/catcursor/Gnome \
    --method "org.catcursor.Gnome.$1" "${@:2}"
}
# Evaluate JavaScript inside the Shell and print the result.
js() {
  gdbus call --session --dest org.gnome.Shell --object-path /org/gnome/Shell \
    --method org.gnome.Shell.Eval "$1" 2>/dev/null
}
if [ "$VARIANT" = 43 ]; then
  obj='imports.ui.main.extensionManager.lookup("catcursor@desk").stateObj'
else
  obj='Main.extensionManager.lookup("catcursor@desk").stateObj'
fi
says()    { js "$1" | grep -qF "(true, '$2')"; }
visible() { says "Boolean($obj._actor && $obj._actor.visible)" "$1"; }
hidden()  { says "Boolean($obj._hidden)" "$1"; }
field()   { catcursor status 2>/dev/null | tr ' ' '\n' | sed -n "s/^$1=//p"; }
MODEL_ARGS=()
if [ -n "${MODEL:-}" ]; then MODEL_ARGS=(--model "$MODEL"); fi

check "extension owns its D-Bus name" wait_for 'call Ping'
if [ "$FAILS" -ne 0 ]; then
  grep -iE -A8 'catcursor|JS ERROR' "$OUT/shell.log" | head -60
  exit 1
fi
catcursor --mute --replace-cursor "${MODEL_ARGS[@]}" >"$OUT/daemon.log" 2>&1 &
APP=$!
check "daemon connects with the gnome backend" wait_for 'catcursor status && grep -q "backend gnome" "$OUT/daemon.log"'
check "pointer is read through the Shell" call GetPointer
check "cat actor is shown" wait_for 'visible true'
check "cat frame reaches the screen" wait_for "says '$obj._actor.width > 0' true"
check "system pointer is hidden" wait_for 'hidden true'
sleep 1
js "
  const file = imports.gi.Gio.File.new_for_path('$OUT/gnome-$VARIANT.png');
  const stream = file.replace(null, false, 0, null);
  const shot = new imports.gi.Shell.Screenshot();
  shot.screenshot(false, stream, (o, res) => { o.screenshot_finish(res); stream.close(null); });
  'ok'" >"$OUT/eval.log"
sleep 2

catcursor pause >/dev/null
check "pause hides the cat" wait_for 'visible false'
check "pause restores the pointer" wait_for 'hidden false'
catcursor resume >/dev/null
check "resume shows the cat" wait_for 'visible true'
check "resume hides the pointer" wait_for 'hidden true'

catcursor react command-not-found >/dev/null; sleep 0.2
check "reaction reaches the daemon" [ "$(field state)" = hiss ]

kill -KILL "$APP"; wait "$APP" 2>/dev/null
check "killed daemon: cat is removed" wait_for 'visible false'
check "killed daemon: pointer is restored" wait_for 'hidden false'

catcursor --mute --replace-cursor "${MODEL_ARGS[@]}" >>"$OUT/daemon.log" 2>&1 &
APP=$!
check "daemon reconnects" wait_for 'catcursor status && visible true'
catcursor quit >/dev/null; wait "$APP"
APP=
check "quit removes the cat" wait_for 'visible false'
check "quit restores the pointer" wait_for 'hidden false'

check "no JavaScript errors from the extension" \
  eval '! grep -E "JS ERROR|catcursor.*(failed|Error)" "$OUT/shell.log"'
if [ "$FAILS" -ne 0 ]; then
  echo "--- shell log"; grep -iE -B2 -A8 'catcursor|JS ERROR' "$OUT/shell.log" | head -60
  echo "--- daemon log"; grep -v '^ALSA' "$OUT/daemon.log"
fi
echo "failures: $FAILS"
[ "$FAILS" -eq 0 ]
