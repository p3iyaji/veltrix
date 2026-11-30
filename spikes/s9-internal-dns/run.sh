#!/usr/bin/env bash
# Spike S9: DNS and egress from Docker "internal" networks (threat model T-JOB-3, SR-15).
# Usage: spikes/s9-internal-dns/run.sh <workdir>
# Needs the s9-probe image (Dockerfile.probe). Creates and removes its own networks/containers.
set -uo pipefail
W=${1:?workdir}; mkdir -p "$W/empty"
RT=${RUNTIME:-docker}   # docker or podman
echo "INFO runtime=$RT $($RT version --format '{{.Server.Version}}' 2>/dev/null || $RT --version)"
$RT image exists s9-probe 2>/dev/null || $RT image inspect s9-probe >/dev/null 2>&1 || $RT build -q -t s9-probe -f "$(dirname "$0")/Dockerfile.probe" "$(dirname "$0")" >/dev/null

# A throwaway HTTP listener on the host's loopback, to test reachability of the host.
python3 -m http.server --bind 127.0.0.1 18777 --directory "$W/empty" >/dev/null 2>&1 &
HTTPD=$!
cleanup() { kill $HTTPD 2>/dev/null; $RT rm -f s9-svc s9-svc-egress s9-blackhole >/dev/null 2>&1
            $RT network rm s9-internal s9-egress >/dev/null 2>&1; }
trap cleanup EXIT
cleanup; python3 -m http.server --bind 127.0.0.1 18777 --directory "$W/empty" >/dev/null 2>&1 & HTTPD=$!

$RT network create s9-egress >/dev/null
$RT network create --internal s9-internal >/dev/null
$RT run -d --name s9-svc --network s9-internal --network-alias redis docker.io/library/redis:8 >/dev/null
$RT run -d --name s9-svc-egress --network s9-egress --network-alias redis docker.io/library/redis:8 >/dev/null

probe() { # label network [extra docker args...]
  local label=$1 net=$2; shift 2
  local rnd; rnd="veltrix-s9-$(openssl rand -hex 6)"
  $RT run --rm --network "$net" "$@" -e RND="$rnd" ${PROBE:-s9-probe} sh -c '
    st() { dig +time=2 +tries=1 "$@" 2>&1 | sed -n "s/.*status: \([A-Z]*\).*/\1/p" | head -1; }
    ans() { dig +time=2 +tries=1 +short "$@" 2>/dev/null | head -1; }
    echo "resolv.conf: $(grep nameserver /etc/resolv.conf | tr "\n" " ")"
    echo "service-name redis: $(ans redis || true) status=$(st redis)"
    echo "external example.com: status=$(st example.com) answer=$(ans example.com)"
    echo "unique-name $RND.example.com: status=$(st $RND.example.com) $(dig +time=2 +tries=1 $RND.example.com 2>&1 | grep -o "Query time: [0-9]* msec")"
    echo "reach-proof TXT o-o.myaddr.l.google.com: status=$(st TXT o-o.myaddr.l.google.com) answer=$(ans TXT o-o.myaddr.l.google.com)"
    echo "direct @1.1.1.1: status=$(st @1.1.1.1 example.com)"
    echo "direct @8.8.8.8 over TCP: status=$(st +tcp @8.8.8.8 example.com)"
    echo "https example.com: $(curl -s -o /dev/null -w "%{http_code}" --max-time 5 https://example.com || echo fail)"
    echo "host.docker.internal: resolves=$(ans host.docker.internal) http=$(curl -s -o /dev/null -w "%{http_code}" --max-time 3 http://host.docker.internal:18777/ || echo fail)"
    echo "gateway.docker.internal: resolves=$(ans gateway.docker.internal)"
    echo "host.containers.internal (podman): resolves=$(ans host.containers.internal)"
    echo "metadata 169.254.169.254: $(curl -s -o /dev/null -w "%{http_code}" --max-time 3 http://169.254.169.254/ || echo fail)"
  ' 2>&1 | sed "s/^/$label | /"
}

probe "egress  " s9-egress
probe "internal" s9-internal

# Fallback resolver: a resolver on the internal network that answers nothing externally.
# Docker's embedded DNS still answers container names and forwards the rest to --dns.
printf '.:53 {\n    errors\n    template ANY ANY {\n        rcode REFUSED\n    }\n}\n' > "$W/Corefile"
$RT run -d --name s9-blackhole --network s9-internal -v "$W/Corefile:/Corefile:ro,Z" docker.io/coredns/coredns:1.15.0 -conf /Corefile >/dev/null
sleep 2
BH=$($RT inspect -f '{{(index .NetworkSettings.Networks "s9-internal").IPAddress}}' s9-blackhole)
probe "intl+bh " s9-internal --dns "$BH"
# Cheaper fallback: point forwarding at the container's own loopback, where nothing listens.
probe "intl+lo " s9-internal --dns 127.0.0.1
