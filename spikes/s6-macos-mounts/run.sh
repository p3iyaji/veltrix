#!/usr/bin/env bash
# Spike S6: install/build timings for a run worktree on macOS: bind mount vs volume.
# Usage: spikes/s6-macos-mounts/run.sh <workdir> <laravel-app-dir> [runs]
# Images: s10-tool-php8.5 (PHP + Composer, from spike S10) and node:24-alpine.
set -uo pipefail
W=${1:?workdir}; SRC=${2:?laravel app}; RUNS=${3:-3}; S=$(cd "$(dirname "$0")" && pwd)
mkdir -p "$W/wt"
PHPIMG=s10-tool-php8.5; NODEIMG=node:24-alpine
HOSTINFO=$( (sw_vers -productVersion 2>/dev/null && sysctl -n machdep.cpu.brand_string 2>/dev/null) || (uname -sr; grep -m1 'model name' /proc/cpuinfo | cut -d: -f2) )
echo "INFO runtime=$(docker version --format '{{.Server.Platform.Name}} {{.Server.Version}}') host=$(echo $HOSTINFO | tr '\n' ' ')"

# Worktrees: the Laravel app (without vendor/node_modules) and a Next.js dependency set.
rm -rf "$W/wt/laravel" "$W/wt/next"
rsync -a --exclude vendor --exclude node_modules --exclude public/build "$SRC/" "$W/wt/laravel/"
mkdir -p "$W/wt/next" && cp "$S/next-package.json" "$W/wt/next/package.json"
docker run --rm -u "$(id -u):$(id -g)" -e npm_config_cache=/tmp/npm -v "$W/wt/next:/w" -w /w $NODEIMG \
  npm install --package-lock-only --no-audit --no-fund >/dev/null 2>&1
echo "INFO laravel files=$(find "$W/wt/laravel" -type f | wc -l | tr -d ' ')"

# On native Linux there is no file-sharing layer: containers must run as the host user, or files
# they write into the bind-mounted worktree belong to root (or the image's user) and can't be
# cleaned up. VM-based runtimes map ownership, so this only applies on Linux.
if [[ $(uname -s) == Linux ]]; then
  USERARGS="-u $(id -u):$(id -g) -e HOME=/tmp"
  own() { docker run --rm -v "$1:/v" alpine:3.22 chown "$(id -u):$(id -g)" /v; }
else
  USERARGS=""; own() { :; }
fi

# Warm package caches once (all modes then measure file-system cost, not downloads).
for v in s6-composer-cache s6-npm-cache; do docker volume create $v >/dev/null; own $v; done
docker run --rm $USERARGS -v "$W/wt/laravel:/w:ro" -v s6-composer-cache:/cache -e COMPOSER_CACHE_DIR=/cache $PHPIMG \
  sh -c 'cp -r /w /tmp/a && cd /tmp/a && composer install -q --no-interaction --no-scripts' >/dev/null 2>&1
for app in laravel next; do
  docker run --rm $USERARGS -v "$W/wt/$app:/w:ro" -v s6-npm-cache:/cache -e npm_config_cache=/cache $NODEIMG \
    sh -c 'cp -r /w /tmp/a && cd /tmp/a && npm ci --no-audit --no-fund' >/dev/null 2>&1
done

now() { python3 -c 'import time;print(time.time())'; }
median() { sort -n | awk '{a[NR]=$1} END{print a[int((NR+1)/2)]}'; }

COMPOSER="composer install -q --no-interaction --no-scripts --prefer-dist"
NPM="npm ci --no-audit --no-fund --prefer-offline"

# mount args per mode; $1=mode $2=app $3=dep dir (vendor|node_modules) $4=volume name
mounts() {
  case $1 in
    bind)   echo "-v $W/wt/$2:/workspace";;
    hybrid) echo "-v $W/wt/$2:/workspace -v $4:/workspace/$3";;
    volume) echo "-v $4:/workspace";;
  esac
}

measure() { # label mode app image depdir cachevol cacheenv cmd
  local label=$1 mode=$2 app=$3 img=$4 dep=$5 cvol=$6 cenv=$7; shift 7
  local times=() copies=()
  for i in $(seq 1 "$RUNS"); do
    local vol="s6-$app-$mode-$i"; docker volume rm -f "$vol" >/dev/null 2>&1; docker volume create "$vol" >/dev/null; own "$vol"
    rm -rf "$W/wt/$app/$dep" "$W/wt/$app/public/build"
    local c0 c1=0
    if [[ $mode == volume ]]; then   # copy the worktree into the volume (counted separately)
      c0=$(now); tar -C "$W/wt/$app" -cf - . | docker run --rm -i $USERARGS -v "$vol:/w" alpine:3.22 tar -C /w -xf - ; c1=$(python3 -c "print($(now)-$c0)")
    fi
    local t0; t0=$(now)
    docker run --rm $USERARGS $(mounts $mode $app $dep $vol) -v "$cvol:/cache" -e "$cenv=/cache" -w /workspace "$img" sh -c "$*" >/dev/null 2>&1 \
      || echo "WARN $label run $i failed"
    local t; t=$(python3 -c "print($(now)-$t0)")
    times+=("$t"); copies+=("$c1")
    [[ $mode == volume ]] || rm -rf "$W/wt/$app/$dep"
    docker volume rm -f "$vol" >/dev/null 2>&1
  done
  local tm cm; tm=$(printf '%s\n' "${times[@]}" | median); cm=$(printf '%s\n' "${copies[@]}" | median)
  printf 'RESULT %-28s %-7s install=%6.1fs copy=%5.1fs total=%6.1fs\n' "$label" "$mode" "$tm" "$cm" "$(python3 -c "print($tm+$cm)")"
}

for mode in bind hybrid volume; do
  measure "laravel composer install" $mode laravel $PHPIMG vendor s6-composer-cache COMPOSER_CACHE_DIR "$COMPOSER"
  measure "laravel npm ci + build"   $mode laravel $NODEIMG node_modules s6-npm-cache npm_config_cache "$NPM && npm run build"
  measure "next npm ci"              $mode next    $NODEIMG node_modules s6-npm-cache npm_config_cache "$NPM"
done
# Native macOS baseline (no container): --ignore-scripts so no package code runs on the host;
# the first run warms its own cache in <workdir>.
if command -v npm >/dev/null; then
  ts=(); for i in $(seq 1 "$RUNS"); do rm -rf "$W/wt/next/node_modules"; t0=$(now)
    (cd "$W/wt/next" && npm_config_cache="$W/npm-native-cache" npm ci --ignore-scripts --no-audit --no-fund --prefer-offline >/dev/null 2>&1); ts+=("$(python3 -c "print($(now)-$t0)")"); done
  printf 'RESULT %-28s %-7s install=%6.1fs\n' "next npm ci" native "$(printf '%s\n' "${ts[@]}" | median)"
  rm -rf "$W/wt/next/node_modules"
fi
