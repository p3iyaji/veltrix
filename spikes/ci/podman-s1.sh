#!/usr/bin/env bash
# Spike S1 on Podman: BuildKit-style secret mounts with `podman build --secret id=…,env=…`,
# the secret only in the build child's environment; leak scan of the result.
# Usage: spikes/ci/podman-s1.sh <workdir>
set -uo pipefail
W=${1:?workdir}; mkdir -p "$W"; D=$(cd "$(dirname "$0")/../s1-buildkit/dockerfiles" && pwd)
echo "INFO runtime=$(podman --version)"
CANARY="veltrix-canary-$(openssl rand -hex 16)"; SHA=$(printf '%s' "$CANARY" | sha256sum | cut -d' ' -f1); B64=$(printf '%s' "$CANARY" | base64)
sed 's#^FROM alpine#FROM docker.io/library/alpine#' "$D/secret.Dockerfile" > "$W/secret.Dockerfile"
if out=$(SPIKE_TOKEN="$CANARY" podman build -q --secret id=token,env=SPIKE_TOKEN -t s1-podman -f "$W/secret.Dockerfile" "$D" 2>&1); then
  echo "RESULT podman build-with-env-secret OK id=$out"
  got=$(podman run --rm s1-podman cat /token.sha)
  leak=$(podman save s1-podman | LC_ALL=C grep -a -c -e "$CANARY" -e "$B64")
  hist=$(podman history --no-trunc s1-podman | grep -c -e "$CANARY" -e "$B64")
  echo "VERIFY s1-podman $([[ $got == "$SHA" && $leak -eq 0 && $hist -eq 0 ]] && echo PASS || echo FAIL) secret_seen_in_build=$([[ $got == "$SHA" ]] && echo yes || echo no) canary_in_image_tar=$leak canary_in_history=$hist"
else
  echo "RESULT podman build-with-env-secret ERR $(echo "$out" | tail -3 | tr '\n' ' ')"
fi
# Secret file variant (older Podman lacks env= sources)
umask 077; printf '%s' "$CANARY" > "$W/token"
if out=$(podman build -q --secret id=token,src="$W/token" -t s1-podman-file -f "$W/secret.Dockerfile" "$D" 2>&1); then
  got=$(podman run --rm s1-podman-file cat /token.sha)
  echo "VERIFY s1-podman-file-secret $([[ $got == "$SHA" ]] && echo PASS || echo FAIL)"
else
  echo "RESULT podman build-with-file-secret ERR $(echo "$out" | tail -2 | tr '\n' ' ')"
fi
rm -f "$W/token"
