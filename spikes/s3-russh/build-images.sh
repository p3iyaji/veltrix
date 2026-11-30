#!/usr/bin/env bash
# Spike S3: generates throwaway test keys in <workdir>/keys and builds the OpenSSH server images.
# Usage: spikes/s3-russh/build-images.sh <workdir> [image...]
set -euo pipefail
W=${1:?workdir}; shift; S=$(cd "$(dirname "$0")" && pwd)
mkdir -p "$W/keys" "$W/ctx"
if [[ ! -f $W/keys/id_ed25519 ]]; then
  ssh-keygen -q -N '' -t ed25519      -f "$W/keys/id_ed25519"
  ssh-keygen -q -N '' -t ecdsa -b 256 -f "$W/keys/id_ecdsa256"
  ssh-keygen -q -N '' -t rsa -b 3072  -f "$W/keys/id_rsa3072"
  ssh-keygen -q -N '' -t rsa -b 2048  -f "$W/keys/id_rsa2048"
  cat "$W"/keys/id_*.pub > "$W/keys/authorized_keys"
fi
cp "$S"/servers/* "$W/keys/authorized_keys" "$W/ctx/"
ALL="s3-ubuntu2004 s3-ubuntu2204 s3-ubuntu2404 s3-ubuntu2604 s3-debian12 s3-debian13 s3-alma9 s3-alma9-future s3-alma10"
FAILED=0
for img in ${*:-$ALL}; do
  built=no
  case $img in
    s3-ubuntu2004) a=(--build-arg BASE=ubuntu:20.04 -f $W/ctx/Dockerfile.debian);;
    s3-ubuntu2204) a=(--build-arg BASE=ubuntu:22.04 -f $W/ctx/Dockerfile.debian);;
    s3-ubuntu2404) a=(--build-arg BASE=ubuntu:24.04 -f $W/ctx/Dockerfile.debian);;
    s3-ubuntu2604) a=(--build-arg BASE=ubuntu:26.04 -f $W/ctx/Dockerfile.debian);;
    s3-debian12)   a=(--build-arg BASE=debian:12 -f $W/ctx/Dockerfile.debian);;
    s3-debian13)   a=(--build-arg BASE=debian:13 -f $W/ctx/Dockerfile.debian);;
    s3-alma9)        a=(--build-arg BASE=almalinux:9 -f $W/ctx/Dockerfile.alma);;
    s3-alma9-future) a=(--build-arg BASE=almalinux:9 --build-arg POLICY=FUTURE -f $W/ctx/Dockerfile.alma);;
    s3-alma10)       a=(--build-arg BASE=almalinux:10 -f $W/ctx/Dockerfile.alma);;
  esac
  for try in 1 2 3; do   # distro mirrors fail transiently (seen with ubuntu:20.04)
    docker build -q "${a[@]}" -t "$img" "$W/ctx" >/dev/null && { echo "built $img"; built=yes; break; }
    echo "retry $img ($try)"; sleep 5
  done
  [[ $built == yes ]] || { echo "FAILED to build $img"; FAILED=1; }
done
exit $FAILED
