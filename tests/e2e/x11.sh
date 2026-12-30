#!/usr/bin/env bash
# End-to-end checks of an installed catcursor against a private Xvfb.
# Run inside a disposable container (see tests/e2e/run.sh): it uses display :99,
# starts and kills processes, and writes to $HOME.
# Needs: xvfb xdotool x11-utils x11-xserver-utils imagemagick xcompmgr procps python3.
set -u

OUT=${OUT:-/tmp/e2e}
mkdir -p "$OUT" /tmp/fb
export DISPLAY=:99 XDG_RUNTIME_DIR=/tmp/run HOME=/tmp/home
mkdir -p -m 700 "$XDG_RUNTIME_DIR" "$HOME"

FAILS=0
ok()   { echo "PASS  $1"; }
bad()  { echo "FAIL  $1"; FAILS=$((FAILS + 1)); }
check() { local name=$1; shift; if "$@" >/dev/null 2>&1; then ok "$name"; else bad "$name"; fi; }

# -noreset: otherwise the server forgets the cursor when the last client leaves.
Xvfb :99 -screen 0 1024x768x24 -br -noreset -nolisten tcp -fbdir /tmp/fb >/dev/null 2>&1 &
XVFB=$!
trap 'kill $XVFB ${APP:-} ${XEV:-} 2>/dev/null' EXIT
for _ in $(seq 50); do xdpyinfo >/dev/null 2>&1 && break; sleep 0.1; done

start() {
  local model_args=()
  if [ -n "${MODEL:-}" ]; then model_args=(--model "$MODEL"); fi
  catcursor --mute "${model_args[@]}" "$@" >"$OUT/daemon.log" 2>&1 &
  APP=$!
  for _ in $(seq 50); do
    catcursor status >/dev/null 2>&1 && [ -n "$(cat_window)" ] && return 0
    sleep 0.1
  done
  return 1
}
cat_window() { xdotool search --name '^catcursor$' 2>/dev/null | head -1; }
status()     { catcursor status 2>/dev/null; }
field()      { status | tr ' ' '\n' | sed -n "s/^$1=//p"; }
is()         { [ "$(field "$1")" = "$2" ]; }
geom()       { xwininfo -id "$(cat_window)" | awk -F: -v k="$1" '$1 ~ k {gsub(/ /,"",$2); print $2}'; }
mapped()     { [ "$(geom 'Map State')" = IsViewable ]; }
shot()       { convert xwd:/tmp/fb/Xvfb_screen0 "$OUT/$1.png"; }
# Brightest value (0..1) of the 8x8 square at x,y; the background is black.
lit()        { convert xwd:/tmp/fb/Xvfb_screen0 -crop "8x8+$1+$2" +repage -format '%[fx:maxima]' info:; }
near() {
  local x y w
  x=$(geom 'Absolute upper-left X'); y=$(geom 'Absolute upper-left Y'); w=$(geom 'Width')
  local dx=$((x + w / 2 - $1)) dy=$((y + w / 2 - $2))
  # A 3D pet stops short of the pointer on the side it came from, never on it.
  if [ -n "${MODEL:-}" ]; then
    local d2=$((dx * dx + dy * dy))
    [ $d2 -ge $((55 * 55)) ] && [ $d2 -le $((100 * 100)) ]
    return
  fi
  [ ${dx#-} -le 60 ] && [ ${dy#-} -le 60 ]
}
# Freeze the daemon, jump the pointer away from the cat and look for its sprite.
pointer_visible() {
  kill -STOP "$APP"
  xdotool mousemove 900 80
  sleep 0.3
  local v; v=$(lit 898 78)
  kill -CONT "$APP"
  xdotool mousemove 500 400
  sleep 1
  [ "$v" != 0 ]
}
cpu_percent() {
  local a b
  a=$(awk '{print $14 + $15}' "/proc/$APP/stat"); sleep 5
  b=$(awk '{print $14 + $15}' "/proc/$APP/stat")
  echo $(( (b - a) * 100 / (5 * $(getconf CLK_TCK)) ))
}

# A bare X server draws no root cursor until a client sets one.
xsetroot -cursor_name left_ptr
shows_pointer() { xdotool mousemove 500 400; sleep 0.3; [ "$(lit 498 398)" != 0 ]; }
check "test can see the system pointer" shows_pointer

xdotool mousemove 200 200
check "starts and creates its window" start
check "status reports state" eval 'status | grep -Eq "^ok state=[a-z_]+ paused=false sound=false scale=1.00$"'

xdotool mousemove 500 400; sleep 2.5
check "cat follows the pointer" near 500 400
shot follow
xdotool mousemove 150 600; sleep 2.5
check "cat follows to a second position" near 150 600
xdotool mousemove 500 400; sleep 2.5
check "overlay is shaped, not a solid box" eval \
  '[ "$(lit $(geom "Absolute upper-left X") $(geom "Absolute upper-left Y"))" = 0 ]'

second=$(catcursor --mute 2>&1); rc=$?
check "second instance is refused" eval '[ $rc -ne 0 ] && echo "$second" | grep -q "already running"'
check "first instance keeps its socket" status

check "CLI rejects scale 9" eval '! catcursor scale 9'
check "CLI rejects sound loud" eval '! catcursor sound loud'
raw() {
  python3 - "$1" <<'PY'
import os, socket, sys
s = socket.socket(socket.AF_UNIX)
s.connect(os.environ["XDG_RUNTIME_DIR"] + "/catcursor.sock")
s.sendall((sys.argv[1] + "\n").encode())
print(s.recv(200).decode(), end="")
PY
}
check "socket rejects a bad scale" eval 'raw "scale 9" | grep -q "^error invalid scale"'
check "socket rejects a bad sound value" eval 'raw "sound loud" | grep -q "^error invalid sound"'
check "rejected values change nothing" eval 'is scale 1.00 && is sound false'

react() { sleep 0.4; catcursor react "$1" >/dev/null; sleep 0.15; is state "$2"; }
check "react command-not-found hisses" react command-not-found hiss
check "react nonzero-exit is confused" react nonzero-exit confuse
check "react roll rolls" react roll roll

# Click-through: a window under the cat must receive the click.
sleep 2
xev -geometry 300x300+350+250 -event button >"$OUT/xev.log" 2>&1 &
XEV=$!
sleep 1
xdotool windowraise "$(cat_window)"
xdotool mousemove 505 405; sleep 2
xdotool mousedown 1; sleep 0.25
clicked=$(field state)
xdotool mouseup 1; sleep 0.3
check "click passes through the cat" grep -q ButtonPress "$OUT/xev.log"
check "left click is seen (XI2): state=$clicked" eval '[ "$clicked" = paw_left ]'
sleep 1.5
xdotool mousedown 3; sleep 0.25; clicked=$(field state); xdotool mouseup 3
check "right click is seen: state=$clicked" eval '[ "$clicked" = paw_right ]'
sleep 0.8
xdotool click --delay 0 1; sleep 0.15; clicked=$(field state)
check "sub-frame click is latched: state=$clicked" eval '[ "$clicked" = paw_left ]'
sleep 0.8
xdotool click 4; sleep 0.15; clicked=$(field state)
check "wheel-up is seen: state=$clicked" eval '[ "$clicked" = scroll_up ]'
sleep 0.8
xdotool click 5; sleep 0.15; clicked=$(field state)
check "wheel-down is seen: state=$clicked" eval '[ "$clicked" = scroll_down ]'
kill $XEV 2>/dev/null

sleep 2
pct=$(cpu_percent)
check "CPU use is modest: ${pct}% of one core" [ "$pct" -lt 25 ]

xcompmgr >/dev/null 2>&1 &
COMP=$!
sleep 1.5
shot composited
check "cat is drawn under a compositor" eval \
  '[ "$(convert "$OUT/composited.png" -crop "128x128+$(($(geom "Absolute upper-left X") + 16))+$(($(geom "Absolute upper-left Y") + 16))" +repage -format "%[fx:mean>0.02]" info:)" = 1 ]'
kill $COMP; sleep 0.5

catcursor scale 2 >/dev/null; sleep 1
check "scale 2 resizes the window" eval '[ "$(geom Width)" = 320 ]'
catcursor scale 1 >/dev/null
catcursor sound on >/dev/null; sleep 0.2
check "sound on" is sound true
catcursor sound toggle >/dev/null; sleep 0.2
check "sound toggle" is sound false

catcursor pause >/dev/null; sleep 0.5
check "pause" is paused true
check "paused cat is hidden" eval '! mapped'
catcursor toggle >/dev/null; sleep 0.5
check "toggle resumes" is paused false
check "resumed cat is shown" mapped

check "quit is accepted" catcursor quit
wait "$APP"; rc=$?
check "daemon exits 0" [ $rc -eq 0 ]
check "socket is removed on exit" [ ! -e "$XDG_RUNTIME_DIR/catcursor.sock" ]
check "client fails when not running" eval '! catcursor status'

# Pointer hiding with --replace-cursor.
check "starts with --replace-cursor" start --replace-cursor
check "pointer is hidden while running" eval '! pointer_visible'
catcursor pause >/dev/null; sleep 0.5
check "pointer returns while paused" pointer_visible
catcursor resume >/dev/null; sleep 0.5
check "pointer is hidden again after resume" eval '! pointer_visible'
catcursor quit >/dev/null; wait "$APP"
APP=
check "pointer returns after quit" shows_pointer

# A killed X11 client must release XFixes cursor hiding in either renderer mode.
check "starts replace-cursor for SIGKILL" start --replace-cursor
check "pointer hides before SIGKILL" eval '! pointer_visible'
kill -KILL "$APP"; wait "$APP" 2>/dev/null
APP=
check "pointer returns after SIGKILL" shows_pointer

check "starts paused" start --paused
check "--paused is reported" is paused true
kill -KILL "$APP"; wait "$APP" 2>/dev/null
check "restarts over a stale socket" start
catcursor quit >/dev/null; wait "$APP"
APP=

settings_window() { xdotool search --name '^catcursor settings$' 2>/dev/null | head -1; }
catcursor settings >"$OUT/settings.log" 2>&1 &
SETTINGS=$!
for _ in $(seq 100); do [ -n "$(settings_window)" ] && break; sleep 0.1; done
sleep 4
shot settings
check "settings window opens" eval 'kill -0 $SETTINGS && [ -n "$(settings_window)" ]'
check "settings window is drawn" eval \
  '[ "$(convert "$OUT/settings.png" -format "%[fx:mean>0.05]" info:)" = 1 ]'
kill "$SETTINGS"; wait "$SETTINGS" 2>/dev/null

entry="$HOME/.config/autostart/catcursor.desktop"
catcursor autostart enable >/dev/null
check "autostart enable writes an entry" grep -q '^Exec=/.*catcursor run$' "$entry"
catcursor autostart disable >/dev/null
check "autostart disable removes it" [ ! -e "$entry" ]

echo "daemon log:"; grep -v '^ALSA' "$OUT/daemon.log" | sed 's/^/  /'
echo "failures: $FAILS"
[ "$FAILS" -eq 0 ]
