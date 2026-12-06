#!/usr/bin/env bash
# Starts the desktop app with a throwaway home and checks (Engine Spec §3.3, backlog E03-03):
#   1. it starts the engine sidecar, which publishes engine.json and keeps running;
#   2. the engine outlives the app;
#   3. a second app start reuses that engine instead of starting another.
# Usage: desktop-smoke.sh <path to veltrix-desktop>   (veltrix-engine must be next to it)
set -euo pipefail

app="$1"
# Debug builds keep the vault key in a file in the throwaway home, not the runner's keychain.
export VELTRIX_TEST_KEYSTORE=file
# Under /tmp: the engine socket path must stay within macOS's 103 bytes.
home="$(mktemp -d /tmp/vx-smoke.XXXXXX)"
prefix=()
case "$(uname -s)" in
  Darwin)
    export HOME="$home"
    info="$home/Library/Application Support/dev.veltrix/run/engine.json" ;;
  Linux)
    export HOME="$home" XDG_DATA_HOME="$home/data" XDG_STATE_HOME="$home/state"
    unset XDG_RUNTIME_DIR
    info="$home/data/veltrix/run/engine.json"
    prefix=(xvfb-run -a) ;;
  MINGW*|MSYS*|CYGWIN*)
    LOCALAPPDATA="$(cygpath -w "$home")"
    export LOCALAPPDATA
    info="$home/Veltrix/run/engine.json"
    app="$app.exe" ;;
  *) echo "unsupported OS: $(uname -s)" >&2; exit 2 ;;
esac

is_windows() { [[ "$app" == *.exe ]]; }

alive() { # pid
  if is_windows; then
    tasklist //FI "PID eq $1" //NH | grep -qw "$1"
  else
    kill -0 "$1" 2>/dev/null
  fi
}

# The app's process name, to stop it: the executable's own name, unless a launcher starts it
# (an AppImage's AppRun), when the caller names the process in SMOKE_APP_NAME.
app_name="${SMOKE_APP_NAME:-$(basename "$app")}"

stop_app() {
  if is_windows; then
    taskkill //F //IM "$app_name" >/dev/null 2>&1 || true
  else
    pkill -x "$app_name" || true  # by name: -f would also match this script's own command line
  fi
  sleep 2
}

engine_pid() { sed -n 's/.*"pid": \([0-9]*\),.*/\1/p' "$info"; }

wait_for_info() {
  for _ in $(seq 1 120); do
    if [[ -f "$info" ]] && grep -q '"endpoint"' "$info"; then return 0; fi
    sleep 0.5
  done
  echo "FAIL: the app didn't start the engine within 60 s" >&2
  return 1
}

cleanup() {
  stop_app
  if [[ -f "$info" ]]; then
    pid="$(engine_pid || true)"
    if [[ -n "${pid:-}" ]]; then
      if is_windows; then taskkill //F //PID "$pid" >/dev/null 2>&1 || true; else kill "$pid" 2>/dev/null || true; fi
    fi
  fi
  rm -rf "$home" 2>/dev/null || true
}
trap cleanup EXIT

${prefix[@]+"${prefix[@]}"} "$app" &
wait_for_info
first="$(engine_pid)"
alive "$first" || { echo "FAIL: engine $first isn't running" >&2; exit 1; }
echo "ok: the app started engine $first"

stop_app
alive "$first" || { echo "FAIL: engine $first stopped with the app" >&2; exit 1; }
echo "ok: engine $first outlived the app"

${prefix[@]+"${prefix[@]}"} "$app" &
sleep 5
second="$(engine_pid)"
[[ "$second" == "$first" ]] || { echo "FAIL: a second engine ($second) was started" >&2; exit 1; }
alive "$first" || { echo "FAIL: engine $first isn't running" >&2; exit 1; }
echo "ok: the second app start reused engine $first"
