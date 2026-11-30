#!/usr/bin/env bash
# Spike S10 runner: builds each variant, starts it with Compose, probes it, tears it down.
# Usage: spikes/s10-frankenphp/run.sh <workdir> [variant...]
set -uo pipefail
W=${1:?workdir}; shift; S=$(cd "$(dirname "$0")" && pwd)
KEY="base64:$(openssl rand -base64 32)"
ALL=(A-fp85 A-apache85 A-fp86 B-fp84 C-fp83 D-fp85)
VARIANTS=("${@:-${ALL[@]}}")

r() { echo "RESULT $V $1 $2 $3"; }   # check status detail

for i in "${!VARIANTS[@]}"; do
  V=${VARIANTS[$i]}; PORT=$((18080 + i)); ASSETS=1; WORKER="php artisan queue:work --sleep=1 --tries=1"
  MIGRATE="php artisan migrate --force"; DF=Dockerfile.frankenphp
  case $V in
    A-fp85)     APP=l13-mysql-redis;   PHP=8.5; PROF="mysql redis";;
    A-apache85) APP=l13-mysql-redis;   PHP=8.5; PROF="mysql redis"; DF=Dockerfile.apache;;
    A-fp86)     APP=l13-mysql-redis;   PHP=8.6; PROF="mysql redis";;
    B-fp84)     APP=l12-pgsql-horizon; PHP=8.4; PROF="pgsql redis"; WORKER="php artisan horizon";;
    C-fp83)     APP=l11-sqlite;        PHP=8.3; PROF="";;
    D-fp85)     APP=l13-api-octane;    PHP=8.5; PROF=""; ASSETS=0;;
  esac
  D=$W/apps/$APP; ENVF=$W/$V.env; IMAGE="s10-$(echo "$V" | tr 'A-Z' 'a-z')"
  {
    echo "APP_NAME=Spike"; echo "APP_ENV=production"; echo "APP_DEBUG=false"; echo "APP_KEY=$KEY"
    echo "APP_URL=https://app.example.test"; echo "LOG_CHANNEL=stderr"; echo "LOG_LEVEL=warning"
    case $PROF in
      *mysql*) printf 'DB_CONNECTION=mysql\nDB_HOST=mysql\nDB_PORT=3306\nDB_DATABASE=app\nDB_USERNAME=app\nDB_PASSWORD=spike\n';;
      *pgsql*) printf 'DB_CONNECTION=pgsql\nDB_HOST=pgsql\nDB_PORT=5432\nDB_DATABASE=app\nDB_USERNAME=app\nDB_PASSWORD=spike\n';;
      *) printf 'DB_CONNECTION=sqlite\nDB_DATABASE=/app/storage/db/database.sqlite\n';;
    esac
    if [[ $PROF == *redis* ]]; then
      printf 'REDIS_HOST=redis\nREDIS_CLIENT=phpredis\nCACHE_STORE=redis\nSESSION_DRIVER=redis\nQUEUE_CONNECTION=redis\n'
    else
      printf 'CACHE_STORE=database\nSESSION_DRIVER=database\nQUEUE_CONNECTION=database\n'
    fi
  } > "$ENVF"
  [[ $PROF == "" ]] && MIGRATE="touch /app/storage/db/database.sqlite && php artisan migrate --force"

  t0=$(date +%s)
  if ! docker build -q --build-arg PHP=$PHP --build-arg ASSETS=$ASSETS -f "$S/$DF" -t "$IMAGE" "$D" > "$W/$V.build.log" 2>&1; then
    r build FAIL "$(tail -3 "$W/$V.build.log" | tr '\n' ' ' | cut -c1-300)"; continue
  fi
  r build PASS "$(( $(date +%s) - t0 ))s size=$(docker image inspect -f '{{.Size}}' "$IMAGE" | awk '{printf "%.0fMB", $1/1e6}')"

  export APP="s10-$(echo "$V" | tr 'A-Z' 'a-z')" IMAGE ENVFILE=$ENVF PORT WORKER_CMD="$WORKER" MIGRATE_SH="$MIGRATE"
  dc() { docker compose -f "$S/compose.yml" $(for p in $PROF; do printf -- '--profile %s ' "$p"; done) "$@"; }
  dc down -v >/dev/null 2>&1
  for p in $PROF; do dc up -d --wait "$p" >/dev/null 2>&1; done
  if ! dc up -d web worker >/dev/null 2>"$W/$V.up.log"; then r up FAIL "$(tail -2 "$W/$V.up.log" | tr '\n' ' ')"; dc logs migrate | tail -5; dc down -v >/dev/null 2>&1; continue; fi
  B="http://127.0.0.1:$PORT"
  for _ in $(seq 1 60); do [[ $(curl -s -o /dev/null -w '%{http_code}' $B/up) == 200 ]] && break; sleep 1; done
  code=$(curl -s -o /dev/null -w '%{http_code}' $B/up); r health $([[ $code == 200 ]] && echo PASS || echo FAIL) "/up=$code"
  r info INFO "$(curl -s $B/spike/info)"
  r db    $(curl -s $B/spike/db    | grep -q '"ok":true' && echo PASS || echo FAIL) "$(curl -s $B/spike/db)"
  r cache $(curl -s $B/spike/cache | grep -q '"ok":true' && echo PASS || echo FAIL) "$(curl -s $B/spike/cache)"
  J=$W/$V.jar; rm -f "$J"; curl -s -c "$J" -b "$J" $B/spike/session >/dev/null; s2=$(curl -s -c "$J" -b "$J" $B/spike/session)
  r session $(echo "$s2" | grep -q '"n":2' && echo PASS || echo FAIL) "$s2"
  id=$(curl -s $B/spike/queue | sed -E 's/.*"id":"([^"]+)".*/\1/'); done_=false
  for _ in $(seq 1 20); do curl -s $B/spike/queue/$id | grep -q '"done":true' && { done_=true; break; }; sleep 1; done
  r queue-worker $($done_ && echo PASS || echo FAIL) "worker='$WORKER_CMD' processed=$done_"
  dc run --rm --no-deps worker php artisan schedule:run >/dev/null 2>&1
  r scheduler $(curl -s $B/spike/schedule | grep -q '"ran":"20' && echo PASS || echo FAIL) "$(curl -s $B/spike/schedule)"
  if [[ $ASSETS == 1 ]]; then
    css=$(curl -s $B/build/manifest.json | grep -oE '"file": *"[^"]+\.css"' | head -1 | sed -E 's/.*"([^"]+)"$/\1/')
    ct=$(curl -s -o /dev/null -w '%{http_code} %{content_type}' "$B/build/$css")
    r static-asset $([[ $ct == "200 text/css"* ]] && echo PASS || echo FAIL) "build/$css -> $ct"
  fi
  head -c 1048576 /dev/urandom > "$W/up1m"; head -c 5242880 /dev/urandom > "$W/up5m"
  u1=$(curl -s -F "f=@$W/up1m" $B/spike/upload); u5=$(curl -s -o /dev/null -w '%{http_code}' -F "f=@$W/up5m" $B/spike/upload)
  r upload-1MB $(echo "$u1" | grep -q "$(shasum -a 256 "$W/up1m" | cut -c1-64)" && echo PASS || echo FAIL) "sha matches"
  r upload-5MB INFO "http=$u5 (php.ini-production limits: upload 2M, post 8M)"
  r proxy-https INFO "$(curl -s -H 'X-Forwarded-Proto: https' -H 'X-Forwarded-For: 203.0.113.9' $B/spike/info | grep -oE '"url":"[^"]*"|"secure":[a-z]+|"client_ip":"[^"]*"' | tr '\n' ' ')"
  r not-found $([[ $(curl -s -o /dev/null -w '%{http_code}' $B/no-such-page) == 404 ]] && echo PASS || echo FAIL) "404 for unknown route"
  t1=$(python3 -c 'import time;print(time.time())')
  seq 1 500 | xargs -P 10 -I{} curl -s -o /dev/null -w '%{http_code}\n' $B/spike/db > "$W/$V.load" 2>/dev/null
  t2=$(python3 -c 'import time;print(time.time())')
  ok=$(grep -c '^200$' "$W/$V.load")
  r load INFO "500 x /spike/db at concurrency 10: ok=$ok in $(python3 -c "print(round($t2-$t1,1))")s ($(python3 -c "print(round(500/($t2-$t1)))") req/s)"
  r memory INFO "web=$(docker stats --no-stream --format '{{.MemUsage}}' "$(dc ps -q web)" | cut -d/ -f1)"
  errs=$(dc logs web worker 2>&1 | grep -ciE 'exception|fatal|\bERROR\b')
  r log-errors $([[ $errs == 0 ]] && echo PASS || echo FAIL) "error lines in web+worker logs: $errs"
  [[ $errs != 0 ]] && dc logs web worker 2>&1 | grep -iE 'exception|fatal|\bERROR\b' | head -3 | cut -c1-250 | sed "s/^/  LOG /"
  dc down -v >/dev/null 2>&1
done
