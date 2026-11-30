#!/usr/bin/env bash
# Applies the "do now" GitHub repository settings (repository-setup checklist §2,
# threat model SR-18). Safe to re-run: every call sets a value rather than toggling it.
#
# Usage:
#   tools/github/apply-repo-settings.sh            # preview only: prints what would change
#   tools/github/apply-repo-settings.sh --apply    # applies the settings, then verifies them
#   REPO=owner/name tools/github/apply-repo-settings.sh --apply
#
# Needs: gh, logged in as a repository admin (uses gh's built-in --jq; no separate jq install).
#
# Private repositories on a free personal account don't get private vulnerability
# reporting, secret scanning push protection or rulesets (GitHub returns 403/404). The
# script detects visibility and skips those, so re-run it after making the repo public.
set -euo pipefail

REPO="${REPO:-p3iyaji/veltrix}"
APPLY=false
[[ "${1:-}" == "--apply" ]] && APPLY=true

RULESET_NAME="main: no force push or deletion"
CHECKS_RULESET_NAME="main: pull requests with passing checks"
VISIBILITY=$(gh api "repos/$REPO" --jq .visibility)
PUBLIC=false
[[ "$VISIBILITY" == "public" ]] && PUBLIC=true

run() { # description, then the gh command
  local desc=$1; shift
  if $APPLY; then
    printf '• %s ... ' "$desc"
    "$@" >/dev/null
    echo "done"
  else
    printf '• would: %s\n    %s\n' "$desc" "$*"
  fi
}
skip() { printf '• skipped (repo is %s): %s\n' "$VISIBILITY" "$1"; }

echo "Repository: $REPO  ($VISIBILITY; mode: $($APPLY && echo apply || echo preview))"
echo

# 1. Private vulnerability reporting: the channel SECURITY.md promises. Public repos only.
if $PUBLIC; then
  run "enable private vulnerability reporting" \
    gh api -X PUT "repos/$REPO/private-vulnerability-reporting"
else
  skip "private vulnerability reporting (public repositories only)"
fi

# 2. Dependabot alerts and security-update pull requests (free on private repos too).
run "enable Dependabot alerts" \
  gh api -X PUT "repos/$REPO/vulnerability-alerts"
run "enable Dependabot security updates" \
  gh api -X PUT "repos/$REPO/automated-security-fixes"

# 3. Secret scanning and push protection. Free for public repos only.
if $PUBLIC; then
  run "enable secret scanning and push protection" \
    gh api -X PATCH "repos/$REPO" --input - <<'JSON'
{"security_and_analysis": {
  "secret_scanning": {"status": "enabled"},
  "secret_scanning_push_protection": {"status": "enabled"}
}}
JSON
else
  skip "secret scanning and push protection (paid for private repositories)"
fi

# 4. Default GITHUB_TOKEN is read-only, and workflows can't approve pull requests.
run "make the default workflow token read-only" \
  gh api -X PUT "repos/$REPO/actions/permissions/workflow" \
    -f default_workflow_permissions=read -F can_approve_pull_request_reviews=false

# 5. Workflows from outside contributors wait for approval. Private repos don't run
#    fork pull requests at all by default, so this setting only exists for public ones.
if $PUBLIC; then
  run "require approval for workflows from all outside contributors" \
    gh api -X PUT "repos/$REPO/actions/permissions/fork-pr-contributor-approval" \
      -f approval_policy=all_external_contributors
else
  skip "outside-contributor workflow approval (fork PRs don't run on private repos by default)"
fi

# Creates or updates a ruleset by name, so re-running never duplicates it.
upsert_ruleset() { # name, json body
  local name=$1 body=$2 id
  id=$(gh api "repos/$REPO/rulesets" --jq ".[] | select(.name == \"$name\") | .id" 2>/dev/null || true)
  if [[ -n "$id" ]]; then
    run "update ruleset '$name' (id $id)" \
      gh api -X PUT "repos/$REPO/rulesets/$id" --input - <<<"$body"
  else
    run "create ruleset '$name'" gh api -X POST "repos/$REPO/rulesets" --input - <<<"$body"
  fi
}

# 6. Ruleset on the default branch: no force pushes, no deletion, no bypass for anyone.
# 7. Separate ruleset: changes reach main only through a pull request whose CI and
#    security checks passed. Checks must come from GitHub Actions (app 15368), so a
#    status posted by anything else can't satisfy them. No approval is required while
#    there is a single maintainer (GitHub doesn't let you approve your own PR).
#    Keep the check names in sync with the job names in .github/workflows/.
if $PUBLIC; then
  upsert_ruleset "$RULESET_NAME" "$(cat <<JSON
{
  "name": "$RULESET_NAME",
  "target": "branch",
  "enforcement": "active",
  "bypass_actors": [],
  "conditions": {"ref_name": {"include": ["~DEFAULT_BRANCH"], "exclude": []}},
  "rules": [{"type": "deletion"}, {"type": "non_fast_forward"}]
}
JSON
)"

  checks=""
  for c in "Engine (ubuntu-24.04)" "Engine (macos-15)" "Engine (windows-2025)" \
           "Desktop UI (ubuntu-24.04)" "Desktop UI (macos-15)" "Desktop UI (windows-2025)" \
           "Desktop app (ubuntu-24.04)" "Desktop app (macos-15)" "Desktop app (windows-2025)" \
           "Schemas and DDL" "Fuzz IPC framing" "IPC contract" \
           "cargo-deny (advisories, licences, bans, sources)" "cargo-vet" "pnpm audit" \
           "Dependency review"; do
    checks+="${checks:+,}{\"context\": \"$c\", \"integration_id\": 15368}"
  done
  upsert_ruleset "$CHECKS_RULESET_NAME" "$(cat <<JSON
{
  "name": "$CHECKS_RULESET_NAME",
  "target": "branch",
  "enforcement": "active",
  "bypass_actors": [],
  "conditions": {"ref_name": {"include": ["~DEFAULT_BRANCH"], "exclude": []}},
  "rules": [
    {"type": "pull_request", "parameters": {
      "required_approving_review_count": 0,
      "dismiss_stale_reviews_on_push": true,
      "require_code_owner_review": false,
      "require_last_push_approval": false,
      "required_review_thread_resolution": true}},
    {"type": "required_status_checks", "parameters": {
      "strict_required_status_checks_policy": false,
      "do_not_enforce_on_create": false,
      "required_status_checks": [$checks]}}
  ]
}
JSON
)"
else
  skip "rulesets for main (need GitHub Pro for private repositories)"
fi

$APPLY || { echo; echo "Preview only. Re-run with --apply to make these changes."; exit 0; }

# Verify by reading every applied setting back.
echo
echo "Verification:"
FAILED=0
check() { # label, actual, expected
  if [[ "$2" == "$3" ]]; then echo "  ok    $1"; else echo "  FAIL  $1 (got '$2', expected '$3')"; FAILED=1; fi
}
check "Dependabot alerts" \
  "$(gh api "repos/$REPO/vulnerability-alerts" >/dev/null 2>&1 && echo on || echo off)" "on"
check "Dependabot security updates" \
  "$(gh api "repos/$REPO/automated-security-fixes" --jq .enabled)" "true"
check "workflow token read-only" \
  "$(gh api "repos/$REPO/actions/permissions/workflow" --jq .default_workflow_permissions)" "read"
check "workflows can't approve PRs" \
  "$(gh api "repos/$REPO/actions/permissions/workflow" --jq .can_approve_pull_request_reviews)" "false"
if $PUBLIC; then
  check "private vulnerability reporting" \
    "$(gh api "repos/$REPO/private-vulnerability-reporting" --jq .enabled)" "true"
  check "secret scanning" \
    "$(gh api "repos/$REPO" --jq .security_and_analysis.secret_scanning.status)" "enabled"
  check "push protection" \
    "$(gh api "repos/$REPO" --jq .security_and_analysis.secret_scanning_push_protection.status)" "enabled"
  check "outside-contributor workflow approval" \
    "$(gh api "repos/$REPO/actions/permissions/fork-pr-contributor-approval" --jq .approval_policy)" \
    "all_external_contributors"
  check "main ruleset active" \
    "$(gh api "repos/$REPO/rulesets" --jq ".[] | select(.name == \"$RULESET_NAME\") | .enforcement")" "active"
  check "main required-checks ruleset active" \
    "$(gh api "repos/$REPO/rulesets" --jq ".[] | select(.name == \"$CHECKS_RULESET_NAME\") | .enforcement")" "active"
fi
exit "$FAILED"
