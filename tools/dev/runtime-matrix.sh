#!/usr/bin/env bash
# E08-10: runs the engine's real-runtime tests (image pulls, builds with secrets (S1), job
# containers, run workspaces (S6), DNS isolation and containment (S9), the capability check,
# the orphan sweep, the artefact store) against one container runtime, and prints a summary.
#
# Usage: tools/dev/runtime-matrix.sh <endpoint> [label]
#   e.g. tools/dev/runtime-matrix.sh "unix://$HOME/.colima/default/docker.sock" colima
#
# Test folders go under $HOME, as VELTRIX's own data folder does: VM runtimes (Colima, Rancher
# Desktop, Podman machine) share only the home folder by default.
set -euo pipefail
EP=${1:?usage: runtime-matrix.sh <endpoint> [label]}
LABEL=${2:-runtime}
ROOT=$(cd "$(dirname "$0")/../.." && pwd)
TMP="$HOME/.veltrix-test-tmp"
OUT="$TMP/matrix-$LABEL.log"
mkdir -p "$TMP"
cd "$ROOT"
set +e
TMPDIR="$TMP" VELTRIX_TEST_RUNTIME="$EP" cargo test -p veltrix-core --lib -- --nocapture \
  --test-threads 2 runtime:: artefacts:: >"$OUT" 2>&1
code=$?
set -e
echo "== $LABEL ($EP)"
grep -E "^runtime: " "$OUT" | head -1 || true
grep -E "^[a-z_]+ +(passed|failed|not_run|info) " "$OUT" | head -20 || true
grep -E "^test .*a_real.* (ok|FAILED)$" "$OUT" || true
grep -E "^test result" "$OUT" | tail -1
echo "full log: $OUT"
exit $code
