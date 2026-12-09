#!/usr/bin/env bash
# Tests `sherlockos-update check` in the Arch container, against releases of a fake signed
# repository served by file://, with a throwaway key: the index followed or refused, the plan made
# without touching pacman's own databases, and the guard of the kernels and their NVIDIA modules.
# `just test-update`, and the `scripts` job of the CI.
set -euo pipefail

# shellcheck source=distro/update/tests/setup.sh
. /repo/distro/update/tests/setup.sh

# As a system just installed: a mirrorlist of ours without a server, before any index is read.
install -d /etc/pacman.d/sherlockos-mirrors.d/0
echo '# No release followed yet.' >/etc/pacman.d/sherlockos-mirrors.d/0/sherlockos
ln -sfn sherlockos-mirrors.d/0 /etc/pacman.d/sherlockos-mirrors
check "no index to read yet: no release followed" test "$(status)" == 30
check "and says so" grep -q 'no release of \[sherlockos\] followed yet' "$root/out"
check "the state says it" test "$(state result)" == no-release
release repo-2026.01.01-1 sherlockos-hello-1.0 linux-1.0 nvidia-open-1.0
index repo-2026.01.01-1
check "a first check is up to date" test "$(status)" == 0
check "it follows the index into the mirrorlist" test "$(server)" == repo-2026.01.01-1
# shellcheck disable=SC2016 # $repo and $arch are pacman's variables.
check "and Arch's at the date the CI tested" grep -qxF \
    "Server = https://archive.archlinux.org/repos/$snapshot_date/\$repo/os/\$arch" /etc/pacman.d/sherlockos-mirrors/arch
check "both through one link" test -L /etc/pacman.d/sherlockos-mirrors
check "the folder of the install is gone" test ! -e /etc/pacman.d/sherlockos-mirrors.d/0
check "a time out of bounds in the settings is said and ignored" grep -q 'time=25:00 ignored' "$root/out"
pacman -Sy --noconfirm sherlockos-hello linux nvidia-open >/dev/null
sync_db="$(sha256sum /var/lib/pacman/sync/sherlockos.db)"

# Arch's security tracker: one advisory the update fixes, one it does not yet, one of a package
# the update does not touch, one that does not affect us.
export SHERLOCKOS_UPDATE_SECURITY="file://$root/all.json"
cat >"$root/all.json" <<'JSON'
[
  {"name": "AVG-1", "packages": ["sherlockos-hello"], "status": "Fixed", "severity": "High",
   "type": "arbitrary code execution", "affected": "1.0-1", "fixed": "1.1-1"},
  {"name": "AVG-2", "packages": ["sherlockos-hello"], "status": "Fixed", "severity": "Low",
   "type": "denial of service", "affected": "1.1-1", "fixed": "1.2-1"},
  {"name": "AVG-3", "packages": ["linux"], "status": "Fixed", "severity": "Critical",
   "type": "privilege escalation", "affected": "0.9-1", "fixed": "1.0-1"},
  {"name": "AVG-4", "packages": ["sherlockos-hello"], "status": "Not affected", "severity": "High",
   "type": "information disclosure", "affected": "1.0-1", "fixed": "1.1-1"},
  {"name": "AVG-5", "packages": ["sherlockos-hello"], "status": "Vulnerable", "severity": "Medium",
   "type": "unknown", "affected": "1.0-1", "fixed": null}
]
JSON
release repo-2026.01.02-1 sherlockos-hello-1.1 linux-1.0 nvidia-open-1.0
index repo-2026.01.02-1
check "a new release: an update is ready" test "$(status)" == 10
check "the plan names it" grep -q '^  sherlockos-hello 1.0-1 1.1-1$' "$root/out"
check "the state says it" test "$(state available)" == 1
check "the packages of [sherlockos] are listed" grep -qx sherlockos-hello /var/lib/sherlockos-update/ours
check "the advisory the update fixes is said, alone" \
    test "$(cat /var/lib/sherlockos-update/security)" == "sherlockos-hello AVG-1 High arbitrary code execution"
check "and counted in the state" test "$(state security)" == 1
check "pacman's own databases are not touched" test "$(sha256sum /var/lib/pacman/sync/sherlockos.db)" == "$sync_db"

release repo-2026.01.03-1 sherlockos-hello-1.1 linux-1.1 nvidia-open-1.0
index repo-2026.01.03-1
check "a kernel without its NVIDIA module is held back" test "$(status)" == 20
check "the reason is said" grep -q 'held: linux 1.1-1 without nvidia-open built for it' "$root/out"
check "the state says it" test "$(state result)" == held

release repo-2026.01.04-1 sherlockos-hello-1.1 linux-1.1 nvidia-open-1.1
index repo-2026.01.04-1
check "the kernel with its module is ready" test "$(status)" == 10

saved="$download/repo-current/sherlockos-index.asc"
cp "$saved" "$root/good-index.asc"
serial=20250101000000
index repo-2026.01.01-1
check "an index with an older serial is ignored" test "$(status)" == 10
check "and the mirrorlist stays" test "$(server)" == repo-2026.01.04-1

other="$(mktemp -d)"
serial=20270101000000
(make_key "$other" && index repo-2026.01.01-1 "$KEY_ID")
check "an index signed by another key is ignored" test "$(status)" == 10
check "and the mirrorlist stays" test "$(server)" == repo-2026.01.04-1

serial=20280101000000
index repo-2026.01.01-1 "$KEY_ID" 2026-11-27
check "an index whose Arch date is not one is ignored" test "$(status)" == 10
check "and the mirrorlists stay" test "$(server)" == repo-2026.01.04-1
check "the folders of older indexes are removed" \
    test "$(find /etc/pacman.d/sherlockos-mirrors.d -mindepth 1 -maxdepth 1 | wc -l)" == 1

rm "$saved"
check "no index: the machine stays on its release" test "$(status)" == 10
cp "$root/good-index.asc" "$saved"

touch /var/lib/pacman/db.lck
check "while pacman runs: busy" test "$(status)" == 75
rm /var/lib/pacman/db.lck
rm -rf "$other"

# As a system the installer wrote from a signed index (sherlockos-install-recipe --release-server
# --release-serial): the folder of that serial names its release, the serial is recorded.
release repo-2026.01.05-1 sherlockos-hello-1.1 linux-1.1 nvidia-open-1.1
index repo-2026.01.05-1
installed="$serial"
rm -rf /etc/pacman.d/sherlockos-mirrors.d
install -d "/etc/pacman.d/sherlockos-mirrors.d/$installed"
printf '# The release this system was installed from.\nServer = file://%s/repo-2026.01.05-1\n' "$download" \
    >"/etc/pacman.d/sherlockos-mirrors.d/$installed/sherlockos"
# shellcheck disable=SC2016 # $repo and $arch are pacman's variables.
printf 'Server = https://archive.archlinux.org/repos/%s/$repo/os/$arch\n' "$snapshot_date" \
    >"/etc/pacman.d/sherlockos-mirrors.d/$installed/arch"
ln -sfn "sherlockos-mirrors.d/$installed" /etc/pacman.d/sherlockos-mirrors
printf '%s\n' "$installed" >/var/lib/sherlockos-update/serial
check "installed from an index: its release is planned against" test "$(status)" == 10
check "  the installer's folder stays" grep -q '^# The release this system was installed from' \
    /etc/pacman.d/sherlockos-mirrors/sherlockos
check "  the serial stays" test "$(cat /var/lib/sherlockos-update/serial)" == "$installed"
serial=$((installed - 3))
index repo-2026.01.01-1
check "an index older than the one installed from is ignored" test "$(status)" == 10
check "  and the release installed stays" test "$(server)" == repo-2026.01.05-1
serial="$installed"
index repo-2026.01.04-1
check "a newer index: an update is ready" test "$(status)" == 10
check "  its release is followed" test "$(server)" == repo-2026.01.04-1
check "  the installer's folder is gone" test ! -e "/etc/pacman.d/sherlockos-mirrors.d/$installed"
checks_end
