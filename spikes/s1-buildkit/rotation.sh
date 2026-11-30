#!/usr/bin/env bash
# Spike S1, part 2: secret rotation vs BuildKit cache, and a missing secret without cache.
# Usage: spikes/s1-buildkit/rotation.sh <workdir>
set -uo pipefail
W=${1:?workdir}; D=$(cd "$(dirname "$0")" && pwd)/dockerfiles; BIN=$W/target/release/spike-s1-buildkit
umask 077
sha() { printf '%s' "$1" | shasum -a 256 | cut -d' ' -f1; }
in_image() { docker run --rm "$1" cat /token.sha; }
A="secret-A-$(openssl rand -hex 8)"; B="secret-B-$(openssl rand -hex 8)"

NOCACHE=1 $BIN grpc s1-missing-nocache "$D/secret.Dockerfile" native none

printf '%s' "$A" > "$W/token"; NOCACHE=1 $BIN grpc s1-rot "$D/secret.Dockerfile" native "file:$W/token" >/dev/null
printf '%s' "$B" > "$W/token"; $BIN grpc s1-rot "$D/secret.Dockerfile" native "file:$W/token" >/dev/null
got=$(in_image s1-rot)
echo "ROTATION plain-dockerfile: image has $([[ $got == $(sha "$A") ]] && echo 'OLD secret A (stale cache)' || ([[ $got == $(sha "$B") ]] && echo 'new secret B' || echo unknown))"

printf '%s' "$A" > "$W/token"; NOCACHE=1 BUILD_ARGS="VELTRIX_SECRET_VERSIONS=token:v1" $BIN grpc s1-rotv "$D/secret-versioned.Dockerfile" native "file:$W/token" >/dev/null
printf '%s' "$B" > "$W/token"; BUILD_ARGS="VELTRIX_SECRET_VERSIONS=token:v2" $BIN grpc s1-rotv "$D/secret-versioned.Dockerfile" native "file:$W/token" >/dev/null
got=$(in_image s1-rotv)
echo "ROTATION versioned-arg: image has $([[ $got == $(sha "$B") ]] && echo 'new secret B (cache busted)' || echo 'OLD or unknown')"
docker history --no-trunc s1-rotv | grep -c -e "$A" -e "$B" | sed 's/^/ROTATION secret values in history: /'
rm -f "$W/token"
