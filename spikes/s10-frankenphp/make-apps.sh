#!/usr/bin/env bash
# Spike S10: creates the four test apps under <workdir>/apps and resolves their lock files
# inside containers (no package scripts run on the host).
# Usage: spikes/s10-frankenphp/make-apps.sh <workdir>
set -euo pipefail
W=${1:?workdir}; S=$(cd "$(dirname "$0")" && pwd); A=$W/apps; mkdir -p "$A"

tool() { # php-version -> image with extensions + composer
  docker build -q --build-arg PHP="$1" --target composer-tool -t "s10-tool-php$1" -f "$S/Dockerfile.frankenphp" "$S/app-overlay" >/dev/null
  echo "s10-tool-php$1"
}

make() { # name laravel-constraint php extra-packages...
  local name=$1 ver=$2 php=$3; shift 3
  local d=$A/$name
  if [[ ! -f $d/composer.lock ]]; then
    rm -rf "$d"
    composer create-project --quiet --no-install --no-scripts --no-interaction "laravel/laravel:$ver" "$d"
    local img; img=$(tool "$php")
    local run=(docker run --rm -u "$(id -u):$(id -g)" -e COMPOSER_HOME=/tmp/composer -v "$d:/app" -w /app "$img")
    if (($#)); then "${run[@]}" composer require --no-install --no-scripts --no-interaction "$@" >/dev/null 2>&1; fi
    "${run[@]}" composer update --no-install --no-scripts --no-interaction >/dev/null 2>&1
  fi
  cp -R "$S/app-overlay/app/." "$d/app/"
  grep -q "Spike S10 probe" "$d/routes/web.php" || cat "$S/app-overlay/spike-routes.php" >> "$d/routes/web.php"
  grep -q "Spike S10 schedule" "$d/routes/console.php" || cat "$S/app-overlay/spike-schedule.php" >> "$d/routes/console.php"
  if [[ -f $d/package.json && ! -f $d/package-lock.json ]]; then
    docker run --rm -u "$(id -u):$(id -g)" -e npm_config_cache=/tmp/npm -v "$d:/app" -w /app node:24-alpine \
      npm install --package-lock-only --no-audit --no-fund >/dev/null 2>&1
  fi
  echo "$name: laravel $(python3 -c "import json;print([p['version'] for p in json.load(open('$d/composer.lock'))['packages'] if p['name']=='laravel/framework'][0])")"
}

want() { [[ -z "${APPS:-}" || " $APPS " == *" $1 "* ]]; }
want l13-mysql-redis   && make l13-mysql-redis   '^13.0' 8.5
want l12-pgsql-horizon && make l12-pgsql-horizon '^12.0' 8.4 laravel/horizon
want l11-sqlite        && make l11-sqlite        '^11.0' 8.3
want l13-api-octane    && make l13-api-octane    '^13.0' 8.5 laravel/octane
exit 0
