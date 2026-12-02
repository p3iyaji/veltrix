#!/usr/bin/env bash
# E04-01 on Linux CI: another local user can't reach the engine's socket, and a peer running as
# a different UID (root, which bypasses file permissions) is disconnected by the peer check.
# Needs passwordless sudo (GitHub-hosted runners). Usage: ipc-other-user.sh <veltrix-engine>
set -euo pipefail
ENGINE=$(realpath "${1:?usage: ipc-other-user.sh <path to veltrix-engine>}")
H=$(mktemp -d /tmp/vx-ou.XXXXXX)
chmod 755 "$H"
OTHER=vxother$$
FAIL=0

cleanup() {
  # Stop the engine and wait for it: it writes its last files while shutting down.
  [[ -n "${EPID:-}" ]] && { kill "$EPID" 2>/dev/null; wait "$EPID" 2>/dev/null; } || true
  sudo userdel --remove "$OTHER" 2>/dev/null || true
  rm -rf "$H"
}
trap cleanup EXIT

# No runtime capability check at start-up (a debug build honours this): it would run
# containers and write probe folders while this test runs.
env -u XDG_RUNTIME_DIR HOME="$H" XDG_DATA_HOME="$H/data" XDG_STATE_HOME="$H/state" \
  VELTRIX_TEST_NO_RUNTIME_CHECK=1 "$ENGINE" serve 2>"$H/engine.err" &
EPID=$!
INFO="$H/data/veltrix/run/engine.json"
for _ in $(seq 1 100); do [[ -s "$INFO" ]] && break; sleep 0.1; done
EP=$(python3 -c 'import json,sys; print(json.load(open(sys.argv[1]))["endpoint"])' "$INFO")
echo "engine PID $EPID, endpoint $EP"

# Client probe: exit 2 = connect refused by permissions, 4 = connected then closed by the
# engine, 1 = connected and left open (a failure for any other user).
cat >"$H/probe.py" <<'PY'
import socket, sys
s = socket.socket(socket.AF_UNIX)
try:
    s.connect(sys.argv[1])
except PermissionError as e:
    print("DENIED", e); sys.exit(2)
s.settimeout(3)
try:
    data = s.recv(1)
except socket.timeout:
    print("OPEN"); sys.exit(1)
except OSError as e:
    print("CLOSED", e); sys.exit(4)
print("CLOSED" if data == b"" else "DATA"); sys.exit(4 if data == b"" else 1)
PY
chmod 644 "$H/probe.py"

sudo useradd --no-create-home --shell /usr/sbin/nologin "$OTHER"
check() { # name, expected exit, command...
  local name=$1 want=$2; shift 2
  set +e; out=$("$@" 2>&1); got=$?; set -e
  if [[ $got -eq $want ]]; then echo "PASS $name: $out"; else echo "FAIL $name: exit $got (want $want): $out"; FAIL=1; fi
}
check "other user can't connect" 2 sudo -u "$OTHER" python3 "$H/probe.py" "$EP"
check "other UID (root) is disconnected by the peer check" 4 sudo python3 "$H/probe.py" "$EP"
sleep 0.5
# The refusal goes to the engine log (E03-09): <XDG_STATE_HOME>/veltrix/logs/engine-*.log.
LOGS="$H/state/veltrix/logs"
if grep -qh "another user's process" "$LOGS"/engine-*.log 2>/dev/null; then
  echo "PASS engine logged the refusal: $(grep -h "another user's process" "$LOGS"/engine-*.log | head -1)"
else
  echo "FAIL engine did not log the refusal"; cat "$LOGS"/engine-*.log "$H/engine.err" 2>/dev/null; FAIL=1
fi
exit $FAIL
