#!/usr/bin/env bash
# Spike S1 runner. Usage: spikes/s1-buildkit/run.sh <workdir>
# <workdir>/target/release/spike-s1-buildkit must exist. Uses only local throwaway images.
set -uo pipefail
W=${1:?workdir}
D=$(cd "$(dirname "$0")" && pwd)/dockerfiles
BIN=$W/target/release/spike-s1-buildkit

# A canary secret, unique per run; it must never appear in an image.
CANARY="veltrix-canary-$(openssl rand -hex 16)"
umask 077
printf '%s' "$CANARY" > "$W/token"
SHA=$(printf '%s' "$CANARY" | shasum -a 256 | cut -d' ' -f1)
B64=$(printf '%s' "$CANARY" | base64)
NATIVE=$(docker version --format '{{.Server.Arch}}'); CROSS=$([[ $NATIVE == amd64 ]] && echo arm64 || echo amd64)
echo "INFO native=$NATIVE cross=$CROSS runtime=$(docker version --format '{{.Server.Platform.Name}} {{.Server.Version}} api {{.Server.APIVersion}}') host=$(uname -m)"

verify() { # tag expected-arch
  local tag=$1 want=$2 arch sha leak hist
  arch=$(docker run --rm --platform "linux/$want" "$tag" cat /arch 2>/dev/null)
  sha=$(docker run --rm --platform "linux/$want" "$tag" cat /token.sha 2>/dev/null)
  leak=$(docker save "$tag" | LC_ALL=C grep -a -c -e "$CANARY" -e "$B64")
  hist=$(docker history --no-trunc "$tag" | grep -c -e "$CANARY" -e "$B64")
  local ok=PASS
  [[ "$sha" == "$SHA" && $leak -eq 0 && $hist -eq 0 ]] || ok=FAIL
  case "$want/$arch" in amd64/x86_64|arm64/aarch64) ;; *) ok=FAIL ;; esac
  echo "VERIFY $tag $ok arch=$arch secret_seen_in_build=$([[ $sha == "$SHA" ]] && echo yes || echo no) canary_in_image_tar=$leak canary_in_history=$hist"
}

docker rmi -f s1-classic-plain s1-classic-plain-cross s1-classic-secret s1-grpc-file \
  s1-grpc-file-cross s1-grpc-env s1-grpc-missing s1-grpc-fail s1-classic-fail >/dev/null 2>&1

# Classic /build route (progress stream)
$BIN classic s1-classic-plain       "$D/plain.Dockerfile"  native
$BIN classic s1-classic-plain-cross "$D/plain.Dockerfile"  linux/$CROSS
echo "VERIFY s1-classic-plain-cross arch=$(docker run --rm --platform linux/$CROSS s1-classic-plain-cross cat /arch)"
$BIN classic s1-classic-secret      "$D/secret.Dockerfile" native        # expected to fail: no secrets provider
$BIN classic s1-classic-fail        "$D/fail.Dockerfile"   native

# gRPC route (secrets)
$BIN grpc s1-grpc-file       "$D/secret.Dockerfile" native      "file:$W/token" && verify s1-grpc-file $NATIVE
$BIN grpc s1-grpc-file-cross "$D/secret.Dockerfile" linux/$CROSS "file:$W/token" && verify s1-grpc-file-cross $CROSS
SPIKE_TOKEN="$CANARY" $BIN grpc s1-grpc-env "$D/secret.Dockerfile" native "env:SPIKE_TOKEN" && verify s1-grpc-env $NATIVE
$BIN grpc s1-grpc-missing    "$D/secret.Dockerfile" native      none          # expected to fail
$BIN grpc s1-grpc-fail       "$D/fail.Dockerfile"   native      none          # expected to fail

# CLI fallback: docker buildx with the secret only in the child's environment
start=$(date +%s)
out=$(SPIKE_TOKEN="$CANARY" docker buildx build --load -q -t s1-cli-env --platform linux/$CROSS \
      --secret id=token,env=SPIKE_TOKEN -f "$D/secret.Dockerfile" "$D" 2>&1) && \
  echo "RESULT cli s1-cli-env OK id=$out time=$(( $(date +%s) - start ))s" && verify s1-cli-env $CROSS || echo "RESULT cli s1-cli-env ERR $out"
progress=$(SPIKE_TOKEN="$CANARY" docker buildx build --load --progress=rawjson -t s1-cli-env2 \
      --secret id=token,env=SPIKE_TOKEN -f "$D/secret.Dockerfile" --no-cache "$D" 2>&1 | wc -l | tr -d ' ')
echo "RESULT cli s1-cli-progress INFO rawjson_progress_lines=$progress"
rm -f "$W/token"
