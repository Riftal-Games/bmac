#!/usr/bin/env bash
# Starts the game of the profile named by BMAC_SMOKE_PROFILE through `bmac launch`, waits for proof that it
# rendered, takes a screenshot and stops the game. Without BMAC_SMOKE_PROFILE it prints SKIP and succeeds: CI has
# no game and no launch files.
#
#   BMAC_SMOKE_PROFILE  a profile id, as `bmac profiles list` prints it
#   BMAC_SMOKE_TIMEOUT  seconds to wait for the startup lines (default 90)
#
# bmac's output, the game's output and the screenshot go to a new folder under $TMPDIR, outside the repo. Its path
# is printed. The game's own output is never printed here: it may hold sign-in material.
set -euo pipefail
cd "$(dirname "$0")/.."

if [ -z "${BMAC_SMOKE_PROFILE:-}" ]; then
  echo "SKIP smoke-launch: BMAC_SMOKE_PROFILE not set"
  exit 0
fi
profile="$BMAC_SMOKE_PROFILE"
timeout="${BMAC_SMOKE_TIMEOUT:-90}"
case "$timeout" in
  '' | *[!0-9]*)
    echo "smoke-launch: BMAC_SMOKE_TIMEOUT must be a whole number of seconds, not '$timeout'" >&2
    exit 2
    ;;
esac

# The proof the real client prints once the game library has loaded and its GL context is up.
loaded='Loaded Minecraft library'
gl='OpenGL ES 3\.1'
# `bmac launch` kills the game 10 s after asking it to stop; this leaves room for the kill and bmac's own exit.
stop_limit=30
# The GL line comes before the first frame is on screen.
settle=3

# A debug bmac starts this program in place of the game, so a PASS then says nothing about the game.
if [ -n "${BMAC_GAME_CLIENT:-}" ]; then
  echo "smoke-launch: using the stand-in client from BMAC_GAME_CLIENT"
fi

cargo build -q -p launcher-cli
scripts/sign-dev.sh target/debug/bmac games.riftal.bmac.cli
bmac="$PWD/target/debug/bmac"

# --check prints its answer on stdout. Its stderr, from errors before any answer, can name data-folder paths.
check_status=0
answer="$("$bmac" launch "$profile" --check 2>/dev/null)" || check_status=$?
if [ "$answer" != "ready" ]; then
  reason="$(printf '%s\n' "$answer" | head -n 1)"
  echo "FAIL smoke-launch: profile $profile cannot start: ${reason:-no answer, exit $check_status}" >&2
  exit 1
fi

tmp="${TMPDIR:-/tmp}"
run="$(mktemp -d "${tmp%/}/bmac-smoke.XXXXXX")"
out="$run/stdout.log"
err="$run/stderr.log"
: >"$out"
: >"$err"
echo "smoke-launch: profile $profile, output in $run"

# A pid that has exited but not been reaped is a zombie, and `kill -0` still finds it.
alive() {
  local state
  state="$(ps -o stat= -p "$1" 2>/dev/null)" || return 1
  case "$state" in
    Z*) return 1 ;;
    *) return 0 ;;
  esac
}

# bmac prints this on stderr once the client has started, before the client's first line reaches stdout.
client_pid() {
  sed -n 's/^bmac: game started, pid \([0-9][0-9]*\)$/\1/p' "$err" | head -n 1
}

bmac_pid=""
bmac_status=""
# Asks `bmac launch` to stop the game and waits for it to exit, killing it after stop_limit seconds. Returns
# non-zero if it had to be killed or this run's client outlived it.
stop_game() {
  [ -n "$bmac_pid" ] || return 0
  local pid="$bmac_pid" client result=0
  bmac_pid=""
  client="$(client_pid)"
  kill -TERM "$pid" 2>/dev/null || true
  local start=$SECONDS
  while alive "$pid"; do
    if [ $((SECONDS - start)) -ge "$stop_limit" ]; then
      echo "smoke-launch: bmac launch did not exit ${stop_limit} s after SIGTERM; killing it" >&2 || true
      kill -KILL "$pid" 2>/dev/null || true
      result=1
      break
    fi
    sleep 0.5
  done
  bmac_status=0
  wait "$pid" || bmac_status=$?
  # A bmac launch ended by a signal it does not handle, such as a terminal's hangup, or killed above, leaves the
  # client running. `bmac stop` stops the game in bmac's running record, which is this run's only while the
  # client pid it printed is still alive; without that pid it might stop another bmac's game.
  if [ -n "$client" ] && alive "$client"; then
    echo "smoke-launch: the client, pid $client, outlived bmac launch; running bmac stop" >&2 || true
    "$bmac" stop >&2 || true
    result=1
  fi
  return "$result"
}

trap 'stop_game || true' EXIT
trap 'exit 129' HUP
trap 'exit 130' INT
trap 'exit 143' TERM

"$bmac" launch "$profile" >"$out" 2>"$err" &
bmac_pid=$!

# Only bmac's own lines: the game's output is never printed here.
fail() {
  echo "FAIL smoke-launch: $1" >&2
  echo "--- bmac's lines from $err" >&2
  grep '^bmac: ' "$err" >&2 || true
  exit 1
}

deadline=$((SECONDS + timeout))
until grep -qF "$loaded" "$out" && grep -q "$gl" "$out"; do
  if ! alive "$bmac_pid"; then
    status=0
    wait "$bmac_pid" || status=$?
    bmac_pid=""
    fail "bmac launch exited with $status before the game rendered"
  fi
  if [ "$SECONDS" -ge "$deadline" ]; then
    if ! stop_game; then
      fail "no '$loaded' and OpenGL ES 3.1 line within ${timeout} s, and bmac launch did not stop the game"
    fi
    fail "no '$loaded' and OpenGL ES 3.1 line within ${timeout} s; the game was stopped"
  fi
  sleep 0.5
done
client="$(client_pid)"
echo "smoke-launch: the game rendered (client pid ${client:-unknown})"

sleep "$settle"
shot="$run/screen.png"
if screencapture -x "$shot" 2>"$run/screencapture.err" && [ -s "$shot" ]; then
  echo "screenshot: $shot"
else
  echo "SKIP screenshot: screencapture failed (no Screen Recording permission?)"
fi

if ! stop_game; then
  fail "bmac launch did not stop the game"
fi
if [ "$bmac_status" -ne 0 ]; then
  fail "bmac launch exited with $bmac_status; a stopped game exits 0"
fi
if [ -z "$client" ]; then
  fail "bmac printed no client pid"
fi
if alive "$client"; then
  fail "the client, pid $client, is still running after bmac launch exited"
fi
echo "PASS smoke-launch: profile $profile rendered and stopped"
