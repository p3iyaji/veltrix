#!/usr/bin/env bash
# Checks a macOS release bundle (E10-01). Usage: check-macos.sh <path to VELTRIX.app> <signed: true|false>
#
# Always: the engine sidecar is inside, next to the app's executable, and every executable
# has a valid signature with the hardened runtime (notarisation requires it).
# Signed builds: Developer ID (not ad hoc), notarisation ticket stapled, and Gatekeeper
# accepts the app as it would on a user's Mac.
set -euo pipefail

app="${1:?usage: check-macos.sh <app> <signed>}"
signed="${2:?usage: check-macos.sh <app> <signed>}"
macos="$app/Contents/MacOS"

fail() { echo "::error::$*"; exit 1; }

[ -x "$macos/veltrix-desktop" ] || [ -x "$macos/VELTRIX" ] || fail "no app executable in $macos"
[ -x "$macos/veltrix-engine" ] || fail "the engine sidecar isn't in $macos"

codesign --verify --deep --strict --verbose=2 "$app" || fail "the signature doesn't verify"

for exe in "$macos"/*; do
  info="$(codesign -dvv "$exe" 2>&1)"
  grep -q "flags=.*runtime" <<<"$info" || fail "$(basename "$exe") isn't signed with the hardened runtime"
  if [ "$signed" = "true" ]; then
    grep -q "^Authority=Developer ID Application:" <<<"$info" || fail "$(basename "$exe") isn't signed with Developer ID"
    grep -q "^TeamIdentifier=not set" <<<"$info" && fail "$(basename "$exe") has no team identifier"
  fi
done

if [ "$signed" = "true" ]; then
  xcrun stapler validate "$app" || fail "no notarisation ticket is stapled"
  spctl --assess --type execute --verbose=4 "$app" || fail "Gatekeeper rejects the app"
  echo "Signed with Developer ID, notarised, stapled, and accepted by Gatekeeper."
else
  echo "Ad-hoc signed with the hardened runtime; not notarised (no release secrets)."
fi
