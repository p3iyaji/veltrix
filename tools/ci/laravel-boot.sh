#!/usr/bin/env bash
# Builds and boots one golden Laravel fixture with VELTRIX's generated Dockerfile and Compose
# files (E15-07; Discovery Spec §19, Catalogue Spec §17.1, Deployment Spec §12.1; owner
# decisions 2026-12-10).
#
# CI only: creating the app downloads and runs Composer and npm packages, so it happens in
# throwaway containers on a CI runner, never on a workstation.
#
# Usage: tools/ci/laravel-boot.sh <fixture>   (from the repository root, after
#        `cargo build -p veltrix-core --example laravel_boot --example smoke_boot --example audit_boot --example compat_boot --example level2_boot`)
set -euo pipefail

fx="$1"
work="${RUNNER_TEMP:-/tmp}/boot-$fx"
rid="20261210-120000-ab12cd3"
port=20417
boot="fixtures/$fx/boot.json"
expected="fixtures/$fx/expected.json"
images="fixtures/laravel/boot-images.json"

pinned() { jq -r --arg id "$1" '.[$id] | "\(.ref)@\(.index_digest)"' "$images"; }
composer_img="$(pinned catalogue:composer-2)"
node_img="$(pinned catalogue:node-24)"
skeleton="$(jq -r .skeleton "$boot")"
requires="$(jq -r '.require | join(" ")' "$boot")"
health="$(jq -r '.fields["processes.web"].health_check.path // "/up"' "$expected")"
frontend="$(jq -r '.fields["build.frontend.script"] // empty' "$expected")"

rm -rf "$work"
mkdir -p "$work/server"
rel="$work/server/releases/$rid/compose.yaml"
svc="$work/server/services/compose.yaml"

logs() {
  echo "::group::Container logs"
  [ -f "$rel" ] && docker compose -f "$rel" --profile workers logs --no-color || true
  [ -f "$svc" ] && docker compose -f "$svc" logs --no-color || true
  echo "::endgroup::"
}
trap logs ERR

echo "::group::Create the app ($skeleton)"
# PHP is pinned to the runtime's version; extensions are checked for real when the image
# installs from the lock on the runtime base.
docker run --rm -u "$(id -u):$(id -g)" -v "$work:/work" -w /work \
  -e COMPOSER_HOME=/tmp/composer -e SKELETON="$skeleton" -e REQUIRES="$requires" \
  "$composer_img" sh -ec '
    composer create-project --no-install --no-scripts --no-interaction "$SKELETON" app
    cd app
    composer config platform.php 8.4.0
    # This job tests the image and the boot, not the packages: the pipeline audit reports
    # advisories (as warnings). Composer 2.9 would refuse any version with one, which can block
    # every current release of a framework (spike S10 section 4.4; owner decision 2026-12-10).
    composer config audit.block-insecure false
    if [ -n "$REQUIRES" ]; then composer require --no-update $REQUIRES; fi
    composer update --no-interaction --no-progress --no-scripts --ignore-platform-req="ext-*"
  '
if [ -n "$frontend" ]; then
  docker run --rm -u "$(id -u):$(id -g)" -v "$work/app:/app" -w /app \
    -e npm_config_cache=/tmp/npm "$node_img" \
    npm install --package-lock-only --ignore-scripts --no-audit --no-fund
fi
echo "::endgroup::"

echo "::group::Level 1 lock checks on the locks Composer and npm just wrote (E19-01)"
# The engine's Composer content-hash must equal the one Composer wrote, and the fresh locks must
# be judged in sync with their manifests.
target/debug/examples/compat_boot "$work/app" schemas/catalogue/v1/examples/bundle > "$work/compat.json"
echo "::endgroup::"

echo "::group::Vulnerability audit reports (E18-08)"
# The proposed pipeline's audit commands, their JSON read by the engine's parser. Findings don't
# fail this job; a report the parser can't read does. `--locked` reads composer.lock, since
# vendor/ isn't installed here.
docker run --rm -u "$(id -u):$(id -g)" -v "$work/app:/app" -v "$work:/out" -w /app \
  -e COMPOSER_HOME=/tmp/composer "$composer_img" \
  sh -c 'composer audit --no-interaction --locked --format=json > /out/audit-composer.json || true'
reports="$work/audit-composer.json"
if [ -n "$frontend" ]; then
  docker run --rm -u "$(id -u):$(id -g)" -v "$work/app:/app" -v "$work:/out" -w /app \
    -e npm_config_cache=/tmp/npm "$node_img" \
    sh -c 'npm audit --omit=dev --json > /out/audit-frontend.json || true'
  reports="$reports $work/audit-frontend.json"
fi
target/debug/examples/audit_boot $reports
echo "::endgroup::"

echo "::group::Render the Dockerfile, Compose and env files"
volumes="$(target/debug/examples/laravel_boot "fixtures/$fx" "$work/app" "$work/server" "$rid" "$port")"
cat "$work/app/Dockerfile"
echo "::endgroup::"

echo "::group::Build the image"
docker build --build-arg VELTRIX_REVISION=ci -t "veltrix.local/golden:$rid" "$work/app"
echo "::endgroup::"

echo "::group::Image smoke test (E18-06)"
# The engine's own smoke test of the built image: throw-away services, migrations, web health.
target/debug/examples/smoke_boot "fixtures/$fx" "veltrix.local/golden:$rid"
echo "::endgroup::"

echo "::group::Start the services"
docker network create golden-ci
for v in $volumes; do docker volume create "$v" >/dev/null; done
if ! grep -q '^services: {}' "$svc"; then
  docker compose -f "$svc" up -d --wait --wait-timeout 180
fi
echo "::endgroup::"

echo "::group::Release task: migrations (a one-off container from the new image)"
docker compose -f "$rel" run --rm --no-deps web php artisan migrate --force
echo "::endgroup::"

echo "::group::Start web and check $health"
docker compose -f "$rel" up -d --wait --wait-timeout 180 web
curl -fsS "http://127.0.0.1:$port$health"
echo
if [ -n "$frontend" ]; then
  # The welcome page needs the built assets' manifest.
  curl -fsS -o /dev/null "http://127.0.0.1:$port/"
fi
uid="$(docker compose -f "$rel" exec -T web id -u)"
[ "$uid" = 10001 ] || { echo "web runs as UID $uid, not 10001"; exit 1; }
echo "::endgroup::"

echo "::group::Start workers and the scheduler; they must stay up for 30 s"
docker compose -f "$rel" --profile workers up -d
sleep 30
bad=0
for id in $(docker compose -f "$rel" --profile workers ps -aq); do
  read -r name status restarts < <(docker inspect -f '{{.Name}} {{.State.Status}} {{.RestartCount}}' "$id")
  echo "$name $status restarts=$restarts"
  if [ "$status" != running ] || [ "$restarts" != 0 ]; then bad=1; fi
done
[ "$bad" = 0 ] || { logs; exit 1; }
echo "::endgroup::"

if [ "$(jq -r '.level2 // false' "$boot")" = true ]; then
  echo "::group::Compatibility Level 2 (E19-03)"
  # The engine's Level 2 on a fresh copy of the app (no vendor/ or node_modules/, as a worktree
  # at a commit): install, checks and tests from the proposed pipeline, then the production
  # image built and smoke-tested with the rollback check.
  mkdir -p "$work/l2"
  cp -a "$work/app" "$work/l2/app"
  rm -rf "$work/l2/app/vendor" "$work/l2/app/node_modules" "$work/l2/app/public/build"
  target/debug/examples/level2_boot "fixtures/$fx" "$work/l2/app" > "$work/level2.json"
  echo "::endgroup::"
fi

echo "$fx: built and booted"
