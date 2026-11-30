#!/usr/bin/env bash
# Spike S3 runner: starts throwaway OpenSSH servers in Docker and probes them with russh.
# Usage: spikes/s3-russh/run.sh <workdir>
#   <workdir> holds keys/ (throwaway test keys + authorized_keys), the 2 GB test file and
#   the harness binary at target/release/spike-s3-russh. Images s3-* must already be built
#   (see servers/). Nothing here touches real servers.
set -euo pipefail
W=${1:?workdir}
BIN=$W/target/release/spike-s3-russh
KEYS=$W/keys
BIG=$W/big.bin
NET=s3net
# Override with e.g. SERVERS="s3-debian13 s3-alma10" to run a subset.
read -r -a SERVERS <<<"${SERVERS:-s3-ubuntu2004 s3-ubuntu2204 s3-ubuntu2404 s3-ubuntu2604 s3-debian12 s3-debian13 s3-alma9 s3-alma9-future s3-alma10}"

# 2 GiB of incompressible data, created once.
if [[ ! -f $BIG ]]; then
  head -c $(( ${BIG_MB:-2048} * 1024 * 1024 )) /dev/urandom > "$BIG"
fi
BIG_SHA=$(shasum -a 256 "$BIG" | cut -d' ' -f1)

docker network inspect $NET >/dev/null 2>&1 || docker network create $NET >/dev/null
cleanup() { docker rm -f "${SERVERS[@]}" s3-jump-target >/dev/null 2>&1 || true; }
trap cleanup EXIT
cleanup

for s in "${SERVERS[@]}"; do
  docker run -d --name "$s" --network $NET -p 127.0.0.1::22 "$s" >/dev/null
done
# Target reachable only on the internal network, for the ProxyJump test.
docker run -d --name s3-jump-target --hostname jump-target --network $NET s3-debian12 >/dev/null
sleep 3

port() { docker port "$1" 22/tcp | head -1 | sed 's/.*://'; }

for s in "${SERVERS[@]}"; do
  p=$(port "$s")
  ver=$(docker exec "$s" sh -c 'rpm -q openssh-server 2>/dev/null || dpkg-query -W openssh-server' | awk '{print $NF}')
  echo "INFO $s openssh=$ver port=$p"
  docker exec "$s" sh -c 'for f in /etc/ssh/ssh_host_*_key.pub; do ssh-keygen -lf "$f"; done' |
    awk -v s="$s" '{print "HOSTKEY " s " " $4 " " $2 " bits=" $1}'
  "$BIN" probe "$s" "127.0.0.1:$p" "$KEYS" "$BIG" "$BIG_SHA" || true
  # Baseline: OpenSSH client, same file, same server (throwaway servers: no host-key check).
  t0=$(python3 -c 'import time; print(time.time())')
  out=$(ssh -q -i "$KEYS/id_ed25519" -p "$p" -o BatchMode=yes -o StrictHostKeyChecking=no \
        -o UserKnownHostsFile=/dev/null deploy@127.0.0.1 sha256sum < "$BIG")
  t1=$(python3 -c 'import time; print(time.time())')
  BIG="$BIG" python3 - "$s" "$t0" "$t1" "$out" "$BIG_SHA" <<'PY'
import sys, os
s, t0, t1, out, sha = sys.argv[1], float(sys.argv[2]), float(sys.argv[3]), sys.argv[4], sys.argv[5]
mb = os.path.getsize(os.environ["BIG"]) / (t1 - t0) / 1e6
print(f"RESULT {s} baseline-openssh-cli INFO {mb:.0f} MB/s ({t1-t0:.1f} s) hash_match={out.split()[0] == sha}")
PY
done

"$BIN" jump s3-jump "127.0.0.1:$(port s3-ubuntu2404)" jump-target 22 "$KEYS" || true
