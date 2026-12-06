#!/usr/bin/env bash
# Checks the Linux release packages (E10-03). Usage: check-linux.sh <dir> <public key file>
# <dir> holds exactly one .deb, one .rpm, one .AppImage, a SHA256SUMS file and its
# SHA256SUMS.asc signature, all signed with the key in <public key file> (the release key, or a
# throwaway key on pull requests, so this always runs).
#
# - signatures: SHA256SUMS verifies with the key and lists every package; the .rpm carries a
#   valid signature from the same key;
# - packages: .deb and .rpm depend on D-Bus (libdbus-1-3 / dbus-libs, for the vault's keychain
#   access) and install the polkit action; the AppImage has the engine and no polkit action;
# - install: the .deb installs, polkit knows the action, the installed app starts the installed
#   engine (tools/ci/desktop-smoke.sh), and it uninstalls; the AppImage's own copy passes the
#   same smoke test.
set -euo pipefail

dir="$(cd "${1:?usage: check-linux.sh <dir> <public key>}" && pwd)"
key="$(cd "$(dirname "${2:?usage: check-linux.sh <dir> <public key>}")" && pwd)/$(basename "$2")"
action=dev.veltrix.confirm-high-risk
policy="/usr/share/polkit-1/actions/$action.policy"
fail() { echo "::error::$*"; exit 1; }
one() { # pattern -> the single matching file
  local f=("$dir"/$1)
  [ "${#f[@]}" -eq 1 ] && [ -f "${f[0]}" ] || fail "expected one $1 in $dir"
  echo "${f[0]}"
}
deb="$(one '*.deb')"; rpm="$(one '*.rpm')"; appimage="$(one '*.AppImage')"
sums="$dir/SHA256SUMS"
[ -f "$sums" ] && [ -f "$sums.asc" ] || fail "SHA256SUMS or its signature is missing"

# Signatures, with a keyring holding only the given key.
gnupg="$(mktemp -d)"; trap 'rm -rf "$gnupg"' EXIT
gpg --homedir "$gnupg" --batch --quiet --import "$key"
gpg --homedir "$gnupg" --batch --verify "$sums.asc" "$sums" || fail "SHA256SUMS.asc doesn't verify with the key"
for f in "$deb" "$rpm" "$appimage"; do
  grep -q " $(basename "$f")\$" "$sums" || fail "SHA256SUMS doesn't list $(basename "$f")"
done
(cd "$dir" && sha256sum --check --strict SHA256SUMS) || fail "a package doesn't match SHA256SUMS"
rpmdb="$(mktemp -d)"
rpm --dbpath "$rpmdb" --import "$key"
checksig="$(rpm --dbpath "$rpmdb" --checksig "$rpm")"; echo "$checksig"
grep -qiE "signatures OK" <<<"$checksig" || fail "the .rpm's signature doesn't verify with the key"
kv="$(rpm --dbpath "$rpmdb" -Kv "$rpm")"
grep -qi "signature, key id.*: OK" <<<"$kv" || fail "the .rpm isn't signed with the key: $kv"
rm -rf "$rpmdb"
echo "ok: SHA256SUMS and the .rpm are signed with the key"

# What the packages contain and depend on. Each listing is read whole before it's searched:
# with pipefail, `lister | grep -q` fails when grep stops reading early (SIGPIPE).
has() { grep -qxF -- "$2" <<<"$1"; } # listing, exact line
deb_depends="$(dpkg-deb --field "$deb" Depends | tr ',' '\n' | sed -E 's/^ +//; s/ .*//')"
# dpkg-deb lists `./usr/...` or `usr/...` depending on how the .deb was made: make them absolute.
deb_files="$(dpkg-deb --contents "$deb" | awk '{print $NF}' | sed -E 's|^\./||; s|^/?|/|')"
rpm_requires="$(rpm -qpR "$rpm" 2>/dev/null | sed -E 's/ .*//')"
rpm_files="$(rpm -qpl "$rpm" 2>/dev/null)"
has "$deb_depends" libdbus-1-3 || fail ".deb doesn't depend on libdbus-1-3; it depends on: $(echo $deb_depends)"
has "$deb_files" "$policy" || fail ".deb doesn't install $policy; it installs: $(grep -E 'polkit|/usr/bin' <<<"$deb_files" | tr '\n' ' ')"
has "$deb_files" /usr/bin/veltrix-engine || fail ".deb doesn't install the engine; /usr/bin has: $(grep /usr/bin <<<"$deb_files" | tr '\n' ' ')"
has "$rpm_requires" dbus-libs || fail ".rpm doesn't depend on dbus-libs; it requires: $(echo $rpm_requires)"
has "$rpm_files" "$policy" || fail ".rpm doesn't install $policy; it installs: $(grep -E 'polkit|/usr/bin' <<<"$rpm_files" | tr '\n' ' ')"
has "$rpm_files" /usr/bin/veltrix-engine || fail ".rpm doesn't install the engine; /usr/bin has: $(grep /usr/bin <<<"$rpm_files" | tr '\n' ' ')"
extract="$(mktemp -d)"
(cd "$extract" && "$appimage" --appimage-extract >/dev/null)
[ -x "$extract/squashfs-root/usr/bin/veltrix-engine" ] || fail "the AppImage doesn't contain the engine"
[ -z "$(find "$extract/squashfs-root" -name "$action.policy")" ] || fail "the AppImage contains the polkit action (it can't install it)"
echo "ok: dependencies and contents"

# Install the .deb and smoke-test what it installed.
sudo apt-get install -y --no-install-recommends "$deb" >/dev/null
[ -f "$policy" ] || fail "the installed .deb didn't put the polkit action in place"
xmllint --noout "$policy" || fail "the installed polkit action isn't valid XML"
if pkaction --action-id "$action" --verbose >/tmp/pkaction.txt 2>&1; then
  grep -q "implicit active:.*auth_self$" /tmp/pkaction.txt || fail "polkit's action doesn't ask for the user's own password each time"
  echo "ok: polkit knows $action (active sessions: auth_self)"
else
  fail "polkit doesn't know $action: $(cat /tmp/pkaction.txt)"
fi
tools/ci/desktop-smoke.sh /usr/bin/veltrix-desktop
sudo apt-get remove -y "$(dpkg-deb --field "$deb" Package)" >/dev/null
[ ! -e "$policy" ] || fail "removing the package left the polkit action behind"
echo "ok: the .deb installs, runs and uninstalls"

# The AppImage's own copy of the app starts its own engine. AppRun sets up the AppImage's
# environment (WebKit finds its helper processes relative to it), so the app is started
# through it, as the AppImage would.
SMOKE_APP_NAME=veltrix-desktop tools/ci/desktop-smoke.sh "$extract/squashfs-root/AppRun"
rm -rf "$extract"
echo "ok: the AppImage's app starts its engine"
