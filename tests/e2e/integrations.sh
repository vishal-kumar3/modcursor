#!/usr/bin/env bash
# Tray menu, volume reactions, shell hooks and the desktop entry, using the
# installed package. Run inside a disposable container (see tests/e2e/run.sh).
set -u

OUT=${OUT:-/tmp/e2e}
HERE=$(dirname "$0")
mkdir -p "$OUT"
export DISPLAY=:98 XDG_RUNTIME_DIR=/tmp/run2 HOME=/tmp/home2
mkdir -p -m 700 "$XDG_RUNTIME_DIR" "$HOME"

FAILS=0
ok()   { echo "PASS  $1"; }
bad()  { echo "FAIL  $1"; FAILS=$((FAILS + 1)); }
check() { local name=$1; shift; if "$@" >/dev/null 2>&1; then ok "$name"; else bad "$name"; fi; }
field() { modcursor status 2>/dev/null | tr ' ' '\n' | sed -n "s/^$1=//p"; }
is()    { [ "$(field "$1")" = "$2" ]; }
wait_for() { for _ in $(seq 30); do eval "$1" && return 0; sleep 0.1; done; return 1; }

Xvfb :98 -screen 0 800x600x24 -nolisten tcp >/dev/null 2>&1 &
XVFB=$!
eval "$(dbus-launch --sh-syntax)"
pulseaudio -D --exit-idle-time=-1 >"$OUT/pulse.log" 2>&1
trap 'kill $XVFB ${APP:-} ${HOST:-} $DBUS_SESSION_BUS_PID 2>/dev/null; pulseaudio -k 2>/dev/null' EXIT
sleep 1
pactl load-module module-null-sink sink_name=test >/dev/null
pactl set-default-sink test
pactl set-sink-volume test 50%

python3 "$HERE/tray_host.py" >"$OUT/tray.log" 2>&1 &
HOST=$!
wait_for '[ -e /tmp/tray-ready ]'

modcursor --mute >"$OUT/integrations-daemon.log" 2>&1 &
APP=$!
check "daemon starts" wait_for 'modcursor status >/dev/null 2>&1'
sleep 1.5

check "tray icon registers" grep -q registered "$OUT/tray.log"
click() { echo "$1" >/tmp/tray-cmd; sleep 0.6; }
click "Pause / resume"
check "tray menu pauses" is paused true
click "Pause / resume"
check "tray menu resumes" is paused false
click "Toggle sound"
check "tray menu toggles sound" is sound true
modcursor sound off >/dev/null

sleep 3
head -c 40000 /dev/zero | paplay --raw
sleep 0.4
check "playing audio alone does not meow" eval '! is state volume'
pactl set-sink-volume test 30%
check "volume change meows" wait_for 'is state volume'
sleep 3
pactl set-sink-mute test 1
check "mute change meows" wait_for 'is state volume'
modcursor pause >/dev/null; sleep 0.3
pactl set-sink-mute test 0; sleep 0.8
check "volume change does not wake a paused cat" is paused true
modcursor resume >/dev/null

click "Quit"
check "tray menu quits" wait_for '! kill -0 $APP 2>/dev/null'
APP=

# Shell hooks, against a fake modcursor that records its arguments.
mkdir -p /tmp/fake
printf '#!/bin/sh\necho "$*" >>/tmp/fake/calls\n' >/tmp/fake/modcursor
chmod +x /tmp/fake/modcursor
hooks=/usr/share/modcursor/shell
# Type commands into an interactive shell, recording what the hook sent.
drive() {
  local input=$1; shift
  : >/tmp/fake/calls
  PATH="/tmp/fake:$PATH" \
    timeout 30 python3 "$HERE/pty_shell.py" "$input" "$@" -i >"$OUT/shell.log" 2>&1
}
sent() { grep -qx "react $1" /tmp/fake/calls; }
count() { grep -c . /tmp/fake/calls; }

for shell in bash zsh fish; do
  case $shell in
    bash) args=(bash --norc --noprofile) ;;
    zsh)  args=(zsh -f) ;;
    fish) args=(fish --no-config) ;;
  esac
  drive "source $hooks/modcursor.$shell
no-such-command-xyz" "${args[@]}"
  check "$shell: unknown command reacts" sent command-not-found
  cat "$OUT/shell.log" >"$OUT/shell-$shell.log"
  check "$shell: usual error is still printed" grep -qiE 'not found|unknown command' "$OUT/shell-$shell.log"
  drive "source $hooks/modcursor.$shell
false

true" "${args[@]}"
  check "$shell: failing command reacts with its code" sent "nonzero-exit 1"
  check "$shell: an empty Enter does not repeat it" [ "$(count)" = 1 ]
  check "$shell: hook raises no errors" eval '! grep -qiE "read-only|syntax error" "$OUT/shell.log"'
done

check "desktop entry is valid" desktop-file-validate /usr/share/applications/modcursor.desktop
check "desktop icon is installed" [ -f /usr/share/icons/hicolor/256x256/apps/modcursor.png ]

echo "daemon log:"; grep -v '^ALSA' "$OUT/integrations-daemon.log" | sed 's/^/  /'
echo "failures: $FAILS"
[ "$FAILS" -eq 0 ]
