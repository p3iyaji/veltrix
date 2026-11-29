#!/usr/bin/env bash
# Applies the "do now" GitHub repository settings (docs/planning/repository-setup.md §2,
# threat model SR-18). Safe to re-run: every call sets a value rather than toggling it.
#
# Usage:
#   tools/github/apply-repo-settings.sh            # preview only: prints what would change
#   tools/github/apply-repo-settings.sh --apply    # applies the settings, then verifies them
#   REPO=owner/name tools/github/apply-repo-settings.sh --apply
#
# Needs: gh, logged in as a repository admin (uses gh's built-in --jq; no separate jq install).
set -euo pipefail

REPO="${REPO:-p3iyaji/veltrix}"
APPLY=false
[[ "${1:-}" == "--apply" ]] && APPLY=true

RULESET_NAME="main: no force push or deletion"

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

echo "Repository: $REPO  (mode: $($APPLY && echo apply || echo preview))"
echo

# 1. Private vulnerability reporting: the channel SECURITY.md promises.
run "enable private vulnerability reporting" \
  gh api -X PUT "repos/$REPO/private-vulnerability-reporting"

# 2. Dependabot alerts and security-update pull requests.
run "enable Dependabot alerts" \
  gh api -X PUT "repos/$REPO/vulnerability-alerts"
run "enable Dependabot security updates" \
  gh api -X PUT "repos/$REPO/automated-security-fixes"

# 3. Secret scanning, and push protection that blocks pushes containing secrets.
run "enable secret scanning and push protection" \
  gh api -X PATCH "repos/$REPO" --input - <<'JSON'
{"security_and_analysis": {
  "secret_scanning": {"status": "enabled"},
  "secret_scanning_push_protection": {"status": "enabled"}
}}
JSON

# 4. Default GITHUB_TOKEN is read-only, and workflows can't approve pull requests.
run "make the default workflow token read-only" \
  gh api -X PUT "repos/$REPO/actions/permissions/workflow" \
    -f default_workflow_permissions=read -F can_approve_pull_request_reviews=false

# 5. Workflows from any outside contributor wait for a maintainer's approval.
run "require approval for workflows from all outside contributors" \
  gh api -X PUT "repos/$REPO/actions/permissions/fork-pr-contributor-approval" \
    -f approval_policy=all_external_contributors

# 6. Ruleset on the default branch: no force pushes, no deletion, no bypass for anyone.
ruleset_body=$(cat <<JSON
{
  "name": "$RULESET_NAME",
  "target": "branch",
  "enforcement": "active",
  "bypass_actors": [],
  "conditions": {"ref_name": {"include": ["~DEFAULT_BRANCH"], "exclude": []}},
  "rules": [{"type": "deletion"}, {"type": "non_fast_forward"}]
}
JSON
)
existing_id=$(gh api "repos/$REPO/rulesets" \
  --jq ".[] | select(.name == \"$RULESET_NAME\") | .id" 2>/dev/null || true)
if [[ -n "$existing_id" ]]; then
  run "update ruleset '$RULESET_NAME' (id $existing_id)" \
    gh api -X PUT "repos/$REPO/rulesets/$existing_id" --input - <<<"$ruleset_body"
else
  run "create ruleset '$RULESET_NAME'" \
    gh api -X POST "repos/$REPO/rulesets" --input - <<<"$ruleset_body"
fi

$APPLY || { echo; echo "Preview only. Re-run with --apply to make these changes."; exit 0; }

# Verify by reading every setting back.
echo
echo "Verification:"
check() { # label, actual, expected
  if [[ "$2" == "$3" ]]; then echo "  ok    $1"; else echo "  FAIL  $1 (got '$2', expected '$3')"; FAILED=1; fi
}
FAILED=0
check "private vulnerability reporting" \
  "$(gh api "repos/$REPO/private-vulnerability-reporting" --jq .enabled)" "true"
check "Dependabot alerts" \
  "$(gh api "repos/$REPO/vulnerability-alerts" >/dev/null 2>&1 && echo on || echo off)" "on"
check "Dependabot security updates" \
  "$(gh api "repos/$REPO/automated-security-fixes" --jq .enabled)" "true"
check "secret scanning" \
  "$(gh api "repos/$REPO" --jq .security_and_analysis.secret_scanning.status)" "enabled"
check "push protection" \
  "$(gh api "repos/$REPO" --jq .security_and_analysis.secret_scanning_push_protection.status)" "enabled"
check "workflow token read-only" \
  "$(gh api "repos/$REPO/actions/permissions/workflow" --jq .default_workflow_permissions)" "read"
check "workflows can't approve PRs" \
  "$(gh api "repos/$REPO/actions/permissions/workflow" --jq .can_approve_pull_request_reviews)" "false"
check "outside-contributor workflow approval" \
  "$(gh api "repos/$REPO/actions/permissions/fork-pr-contributor-approval" --jq .approval_policy)" \
  "all_external_contributors"
check "main ruleset active" \
  "$(gh api "repos/$REPO/rulesets" --jq ".[] | select(.name == \"$RULESET_NAME\") | .enforcement")" "active"
exit "$FAILED"
