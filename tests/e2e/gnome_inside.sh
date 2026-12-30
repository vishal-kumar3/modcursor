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
trap 'kill $SHELL_PID ${APP:-} ${WAYLAND_PID:-} ${XEV_PID:-} $DBUS_SESSION_BUS_PID 2>/dev/null' EXIT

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
run_stale_extension_check() {
  dbus-run-session -- bash -c '
    set -eu
    export XDG_SESSION_TYPE=wayland XDG_CURRENT_DESKTOP=GNOME
    gjs /root/stale_gnome_service.js >/root/stale-service.log 2>&1 &
    service=$!
    trap "kill $service 2>/dev/null || true" EXIT
    for _ in $(seq 100); do
      gdbus call --session --dest org.catcursor.Gnome --object-path /org/catcursor/Gnome \
        --method org.catcursor.Gnome.Ping >/dev/null 2>&1 && break
      sleep 0.1
    done
    set +e
    output=$(catcursor --backend gnome --replace-cursor 2>&1)
    status=$?
    set -e
    hidden=$(gdbus call --session --dest org.catcursor.Gnome --object-path /org/catcursor/Gnome \
      --method org.catcursor.Gnome.GetCursorHidden)
    printf "exit=%s\\n%s\\ncursor=%s\\n" "$status" "$output" "$hidden"
    [ "$status" -ne 0 ]
    printf "%s" "$output" | grep -q "does not match this catcursor version"
    printf "%s" "$output" | grep -q "log out and back in on Wayland"
    [ "$hidden" = "(false,)" ]
  ' >"$OUT/stale-extension.log" 2>&1
}
MODEL_ARGS=()
if [ -n "${MODEL:-}" ]; then MODEL_ARGS=(--model "$MODEL"); fi

check "stale GNOME extension reports mismatch and restores pointer" run_stale_extension_check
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

# Use Mutter's virtual seat device so events traverse the same compositor input
# path as a physical pointer, rather than XTest's Xwayland-only path.
XWAYLAND_PID=$(pgrep -n Xwayland || true)
XWAYLAND_AUTH=
XWAYLAND_DISPLAY=
if [ -n "$XWAYLAND_PID" ]; then
  mapfile -d '' -t XWAYLAND_ARGS <"/proc/$XWAYLAND_PID/cmdline"
  for i in "${!XWAYLAND_ARGS[@]}"; do
    if [[ "${XWAYLAND_ARGS[$i]}" =~ ^:[0-9]+$ ]]; then
      XWAYLAND_DISPLAY=${XWAYLAND_ARGS[$i]}
    fi
    if [ "${XWAYLAND_ARGS[$i]}" = "-auth" ]; then
      XWAYLAND_AUTH=${XWAYLAND_ARGS[$((i + 1))]}
    fi
  done
fi
export DISPLAY=${XWAYLAND_DISPLAY:-:0}
[ -z "$XWAYLAND_AUTH" ] || export XAUTHORITY="$XWAYLAND_AUTH"
probe_creation=$(js "try { $obj._probeDevice = imports.gi.Clutter.get_default_backend().get_default_seat().create_virtual_device(imports.gi.Clutter.InputDeviceType.POINTER_DEVICE); Boolean($obj._probeDevice); } catch (e) { 'ERROR: ' + String(e); }")
printf 'probe_creation=%s\n' "$probe_creation" >"$OUT/input-probe.log"
check "Mutter virtual pointer is created" eval 'echo "$probe_creation" | grep -q "(true, .true.)"'
probe_events=$(js "try { $obj._probeEvents = []; $obj._probeCaptured = global.stage.connect('captured-event', (stage, event) => { $obj._probeEvents.push(String(event.type())); return false; }); $obj._probeFilter = imports.gi.Clutter.Event.add_filter(global.stage, (event, actor) => { $obj._probeEvents.push('filter:' + String(event.type())); return false; }); Boolean($obj._probeCaptured && $obj._probeFilter); } catch (e) { 'ERROR: ' + String(e); }")
printf 'probe_events=%s\n' "$probe_events" >>"$OUT/input-probe.log"
check "event probes attach without consuming events" eval 'echo "$probe_events" | grep -q "(true, .true.)"'

export GDK_BACKEND=wayland
python3 /tmp/wayland_input_probe.py >"$OUT/wayland-client.log" 2>&1 &
WAYLAND_PID=$!
check "native Wayland client starts" wait_for \
  "grep -q READY '$OUT/wayland-client.log'"
# Shell 46+ starts in the overview, which would take the events until it has closed.
[ "$VARIANT" = 43 ] && main=imports.ui.main || main=Main
# hide() is ignored while the startup animation is still running, so repeat it.
check "overview is closed" wait_for \
  "js '$main.overview.hide(); true' >/dev/null; says '$main.overview.visible' false"
check "Mutter moves virtual pointer over Wayland window" says \
  "$obj._probeDevice.notify_absolute_motion(imports.gi.GLib.get_monotonic_time(), 500, 400); true" true
sleep 0.3
wayland_focus=$(js "global.display.focus_window ? global.display.focus_window.get_title() : 'none'")
js "$obj._probeDevice.notify_button(imports.gi.GLib.get_monotonic_time(), 1, imports.gi.Clutter.ButtonState.PRESSED); true" >/dev/null
sleep 0.15
wayland_held=$(js "Boolean(global.get_pointer()[2] & imports.gi.Clutter.ModifierType.BUTTON1_MASK)" | grep -q "'true'" && echo true || echo false)
wayland_state=$(field state)
js "$obj._probeDevice.notify_button(imports.gi.GLib.get_monotonic_time(), 1, imports.gi.Clutter.ButtonState.RELEASED); 'released'" >/dev/null
sleep 0.1
wayland_released=$(js "Boolean(global.get_pointer()[2] & imports.gi.Clutter.ModifierType.BUTTON1_MASK)" | grep -q "'true'" && echo true || echo false)
check "held-button state is observed over native Wayland" eval '[ "$wayland_held" = true ]'
check "held-button state clears after Wayland release" eval '[ "$wayland_released" = false ]'
check "Wayland click reaches the cat reaction" eval '[ "$wayland_state" = paw_left ]'

sleep 0.5
js "$obj._probeDevice.notify_button(imports.gi.GLib.get_monotonic_time(), 1, imports.gi.Clutter.ButtonState.PRESSED); true" >/dev/null
sleep 0.012
js "$obj._probeDevice.notify_button(imports.gi.GLib.get_monotonic_time(), 1, imports.gi.Clutter.ButtonState.RELEASED); true" >/dev/null
sleep 0.1
wayland_quick_state=$(field state)
check "sub-16-ms Wayland-window tap is latched" eval '[ "$wayland_quick_state" = paw_left ]'

sleep 0.5
js "$obj._probeDevice.notify_discrete_scroll(imports.gi.GLib.get_monotonic_time(), imports.gi.Clutter.ScrollDirection.UP, imports.gi.Clutter.ScrollSource.WHEEL); 'scrolled'" >/dev/null
sleep 0.2
wayland_scroll_state=$(field state)
wayland_scroll_events=$(js "$obj._probeEvents.join(',')")
check "Wayland client receives virtual-seat scroll" grep -q Scroll "$OUT/wayland-client.log"
check "Wayland app scroll is not reported to the Shell stage" \
  eval '! echo "$wayland_scroll_events" | grep -Eq "(^|,)(filter:)?8(,|$)"'
check "Wayland app scroll does not trigger a cat scroll reaction" \
  eval '[ "$wayland_scroll_state" != scroll_up ]'
js "$obj._probeDevice.notify_scroll_continuous(imports.gi.GLib.get_monotonic_time(), 0, -1, imports.gi.Clutter.ScrollSource.FINGER, imports.gi.Clutter.ScrollFinishFlags.NONE); 'scrolled'" >/dev/null
sleep 0.2

kill "$WAYLAND_PID" 2>/dev/null
WAYLAND_PID=
stdbuf -oL xev -name catcursor-input-probe -geometry 300x300+350+250 -event button \
  >"$OUT/input-client.log" 2>&1 &
XEV_PID=$!
check "Xwayland client window starts" wait_for \
  "xdotool search --name '^catcursor-input-probe$' >/dev/null"
xev_id=$(xdotool search --name '^catcursor-input-probe$' | head -1)
xdotool windowactivate --sync "$xev_id" || true
js "$obj._probeDevice.notify_absolute_motion(imports.gi.GLib.get_monotonic_time(), 500, 400); 'moved'" >/dev/null
sleep 0.3
wayland_focus_x11=$(js "global.display.focus_window ? global.display.focus_window.get_title() : 'none'")
js "$obj._probeDevice.notify_button(imports.gi.GLib.get_monotonic_time(), 1, imports.gi.Clutter.ButtonState.PRESSED); 'pressed'" >/dev/null
sleep 0.15
x11_held=$(js "Boolean(global.get_pointer()[2] & imports.gi.Clutter.ModifierType.BUTTON1_MASK)" | grep -q "'true'" && echo true || echo false)
x11_state=$(field state)
js "$obj._probeDevice.notify_button(imports.gi.GLib.get_monotonic_time(), 1, imports.gi.Clutter.ButtonState.RELEASED); 'released'" >/dev/null
sleep 0.1
x11_released=$(js "Boolean(global.get_pointer()[2] & imports.gi.Clutter.ModifierType.BUTTON1_MASK)" | grep -q "'true'" && echo true || echo false)
check "held-button state is observed over Xwayland" eval '[ "$x11_held" = true ]'
check "held-button state clears after Xwayland release" eval '[ "$x11_released" = false ]'
check "Xwayland click reaches the cat reaction" eval '[ "$x11_state" = paw_left ]'
sleep 0.5
js "$obj._probeDevice.notify_discrete_scroll(imports.gi.GLib.get_monotonic_time(), imports.gi.Clutter.ScrollDirection.DOWN, imports.gi.Clutter.ScrollSource.WHEEL); 'scrolled'" >/dev/null
sleep 0.2
x11_scroll_state=$(field state)
x11_scroll_events=$(js "$obj._probeEvents.join(',')")
check "Xwayland client receives virtual-seat wheel button" wait_for \
  "grep -q 'button 5' '$OUT/input-client.log'"
check "Xwayland app scroll is not reported to the Shell stage" \
  eval '! echo "$x11_scroll_events" | grep -Eq "(^|,)(filter:)?8(,|$)"'
check "Xwayland app scroll does not trigger a cat scroll reaction" \
  eval '[ "$x11_scroll_state" != scroll_down ]'
event_probe=$(js "$obj._probeEvents.join(',')")
display_signals=$(js "Object.getOwnPropertyNames(imports.gi.Meta.Display.prototype).filter(x => /event|button|scroll|pointer/i.test(x)).join(',')")
printf 'wayland_focus=%s\nwayland_held=%s\nwayland_released=%s\nwayland_state=%s\nwayland_quick_state=%s\nwayland_scroll_state=%s\nwayland_scroll_events=%s\nx11_focus=%s\nx11_held=%s\nx11_released=%s\nx11_state=%s\nx11_scroll_state=%s\nevents=%s\ndisplay_methods=%s\n' \
  "$wayland_focus" "$wayland_held" "$wayland_released" "$wayland_state" \
  "$wayland_quick_state" "$wayland_scroll_state" "$wayland_scroll_events" \
  "$wayland_focus_x11" "$x11_held" "$x11_released" "$x11_state" "$x11_scroll_state" "$event_probe" "$display_signals" \
  >>"$OUT/input-probe.log"
kill "$XEV_PID" 2>/dev/null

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
  echo "--- stale extension"; cat "$OUT/stale-extension.log"
fi
echo "failures: $FAILS"
[ "$FAILS" -eq 0 ]
