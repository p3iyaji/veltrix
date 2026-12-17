#!/usr/bin/env bash
# Builds and boots one golden Node.js fixture with VELTRIX's generated Dockerfile and Compose
# files (E16-07; Discovery Spec §19, Catalogue Spec §17.2, Deployment Spec §12.1; owner
# decisions 2026-12-10).
#
# The fixture is a small runnable app, but its committed lock file is hand-written for discovery,
# so a real one is made first, in a container, with install scripts off. CI only: making the
# lock file and building download packages, so it happens on a CI runner, never a workstation.
#
# Usage: tools/ci/node-boot.sh <fixture>   (from the repository root, after
#        `cargo build -p veltrix-core --example node_boot --example smoke_boot --example audit_boot --example level2_boot`)
set -euo pipefail

fx="$1"
work="${RUNNER_TEMP:-/tmp}/boot-$fx"
rid="20261210-120000-ab12cd3"
port=20420
expected="fixtures/$fx/expected.json"
images="fixtures/laravel/boot-images.json"

pinned() { jq -r --arg id "$1" '.[$id] | "\(.ref)@\(.index_digest)"' "$images"; }
node_img="$(pinned catalogue:node-24)"
pm="$(jq -r '.fields["package_managers.node"] // "npm"' "$expected")"
flavour="$(jq -r '.fields["package_managers.node.yarn"] // empty' "$expected")"
health="$(jq -r '.fields["processes.web"].health_check.path // "/"' "$expected")"

rm -rf "$work"
mkdir -p "$work/app" "$work/server"
rel="$work/server/releases/$rid/compose.yaml"
svc="$work/server/services/compose.yaml"

logs() {
  echo "::group::Container logs"
  [ -f "$rel" ] && docker compose -f "$rel" --profile workers logs --no-color || true
  [ -f "$svc" ] && docker compose -f "$svc" logs --no-color || true
  echo "::endgroup::"
}
trap logs ERR

echo "::group::Copy the app and make a real lock file ($pm${flavour:+ $flavour})"
tar -C "fixtures/$fx" --exclude=expected.json --exclude=boot.json -cf - . | tar -C "$work/app" -xf -
rm -f "$work/app/package-lock.json" "$work/app/pnpm-lock.yaml"
case "$pm/$flavour" in
  npm/*)        lock='npm install --package-lock-only --ignore-scripts --no-audit --no-fund' ;;
  pnpm/*)       lock='corepack pnpm install --lockfile-only --ignore-scripts' ;;
  yarn/berry)   lock='rm -f yarn.lock && touch yarn.lock && corepack yarn install --mode=update-lockfile' ;;
  yarn/*)       lock='rm -f yarn.lock && corepack yarn install --ignore-scripts --non-interactive && rm -rf node_modules' ;;
esac
docker run --rm -u "$(id -u):$(id -g)" -v "$work/app:/app" -w /app \
  -e HOME=/tmp -e COREPACK_HOME=/tmp/corepack -e COREPACK_ENABLE_DOWNLOAD_PROMPT=0 \
  -e npm_config_cache=/tmp/npm "$node_img" sh -ec "$lock"
echo "::endgroup::"

echo "::group::Vulnerability audit report (E18-08)"
# The proposed pipeline's audit command, its JSON read by the engine's parser. Findings don't
# fail this job; a report the parser can't read does.
case "$pm/$flavour" in
  npm/*)        audit='npm audit --omit=dev --json' ;;
  pnpm/*)       audit='corepack pnpm audit --prod --json' ;;
  yarn/berry)   audit='corepack yarn npm audit --environment production --json' ;;
  yarn/*)       audit='corepack yarn audit --groups dependencies --json' ;;
esac
docker run --rm -u "$(id -u):$(id -g)" -v "$work/app:/app" -v "$work:/out" -w /app \
  -e HOME=/tmp -e COREPACK_HOME=/tmp/corepack -e COREPACK_ENABLE_DOWNLOAD_PROMPT=0 \
  -e npm_config_cache=/tmp/npm "$node_img" sh -c "$audit > /out/audit.json || true"
target/debug/examples/audit_boot "$work/audit.json"
echo "::endgroup::"

echo "::group::Render the Dockerfile, Compose and env files"
mapfile -t out < <(target/debug/examples/node_boot "fixtures/$fx" "$work/app" "$work/server" "$rid" "$port")
kind="${out[0]}"
volumes="${out[1]}"
migrate="${out[2]}"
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

# Next.js's standalone image holds only the server: its migration CLI and worker scripts aren't
# in it, so release tasks and workers are booted for server apps only (a known limit, E16-07).
if [ "$kind" = server ] && [ "$migrate" != "[]" ]; then
  echo "::group::Release task: migrations (a one-off container from the new image)"
  mapfile -t cmd < <(jq -r '.[]' <<<"$migrate")
  docker compose -f "$rel" run --rm --no-deps web "${cmd[@]}"
  echo "::endgroup::"
fi

echo "::group::Start web and check $health"
docker compose -f "$rel" up -d --wait --wait-timeout 180 web
curl -fsS "http://127.0.0.1:$port$health"
echo
uid="$(docker compose -f "$rel" exec -T web id -u)"
[ "$uid" != 0 ] || { echo "web runs as root"; exit 1; }
echo "::endgroup::"

if [ "$kind" = server ] && docker compose -f "$rel" config --services --profile workers | grep -q '^worker-'; then
  echo "::group::Start workers; they must stay up for 30 s"
  docker compose -f "$rel" --profile workers up -d
  sleep 30
  for id in $(docker compose -f "$rel" --profile workers ps -aq); do
    read -r name status restarts < <(docker inspect -f '{{.Name}} {{.State.Status}} {{.RestartCount}}' "$id")
    echo "$name $status restarts=$restarts"
    [ "$status" = running ] && [ "$restarts" = 0 ] || { logs; exit 1; }
  done
  echo "::endgroup::"
fi

if [ "$(jq -r '.level2 // false' "fixtures/$fx/boot.json")" = true ]; then
  echo "::group::Compatibility Level 2 (E19-03)"
  # The engine's Level 2 on a fresh copy of the app (no vendor/ or node_modules/, as a worktree
  # at a commit): install, checks and tests from the proposed pipeline, then the production
  # image built and smoke-tested with the rollback check.
  mkdir -p "$work/l2"
  cp -a "$work/app" "$work/l2/app"
  rm -rf "$work/l2/app/node_modules"
  target/debug/examples/level2_boot "fixtures/$fx" "$work/l2/app" > "$work/level2.json"
  echo "::endgroup::"
fi

echo "$fx: built and booted"
