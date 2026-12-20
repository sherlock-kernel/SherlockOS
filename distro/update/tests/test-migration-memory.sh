#!/usr/bin/env bash
# Tests the migration 0020-memory on a throwaway folder standing for /, systemctl stood in for:
# systemd-oomd started when it was off, restarted when it ran (to read SherlockOS's settings), a
# mask of the administrator's left, nothing done before sherlockos-base is up to date or without
# systemd-oomd, nothing started in another root, a failing systemctl said, never an error. `just
# test-update`, and the `scripts` job of the CI.
set -euo pipefail

here="$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)"
# shellcheck source=distro/packages/tests/fake-repo.sh
. "$here/../../packages/tests/fake-repo.sh"
migration="$here/../migrations/0020-memory"
root="$(mktemp -d)"
trap 'rm -rf "$root"' EXIT
export SHERLOCKOS_ROOT="$root" FAKE_LOG="$root/calls"
mkdir -p "$root/bin"
# A systemctl that logs its calls; FAKE_OOMD_ACTIVE says whether oomd runs.
cat >"$root/bin/systemctl" <<'STUB'
#!/bin/sh
printf 'systemctl %s\n' "$*" >>"$FAKE_LOG"
case "$1" in
is-active) [ -n "${FAKE_OOMD_ACTIVE:-}" ] ;;
start | restart) [ -z "${FAKE_SYSTEMCTL_FAILS:-}" ] ;;
esac
STUB
chmod 755 "$root/bin/systemctl"
fake="$root/bin/systemctl"
settings="$root/usr/lib/systemd/oomd.conf.d/50-sherlockos.conf"
unit="$root/usr/lib/systemd/system/systemd-oomd.service"
mkdir -p "$(dirname "$settings")" "$(dirname "$unit")"

: >"$FAKE_LOG"
SHERLOCKOS_SYSTEMCTL="$fake" sh "$migration" >"$root/out"
check "sherlockos-base not up to date: nothing done" test ! -s "$FAKE_LOG"
check "and said" grep -q 'not up to date' "$root/out"

: >"$settings"
SHERLOCKOS_SYSTEMCTL="$fake" sh "$migration" >"$root/out"
check "no systemd-oomd: nothing done" test ! -s "$FAKE_LOG"

: >"$unit"
SHERLOCKOS_SYSTEMCTL="$fake" sh "$migration" >"$root/out"
check "off: the socket started" grep -qx 'systemctl start systemd-oomd.socket' "$FAKE_LOG"
check "off: the service started" grep -qx 'systemctl start systemd-oomd.service' "$FAKE_LOG"
check "and said" grep -q 'systemd-oomd: started' "$root/out"
check "the session's protections at the next login" grep -q 'next login' "$root/out"

: >"$FAKE_LOG"
FAKE_OOMD_ACTIVE=1 SHERLOCKOS_SYSTEMCTL="$fake" sh "$migration" >"$root/out"
check "running: restarted to read the settings" grep -qx 'systemctl restart systemd-oomd.service' "$FAKE_LOG"
check "run again: no error" grep -q 'systemd-oomd: restarted' "$root/out"

FAKE_SYSTEMCTL_FAILS=1 SHERLOCKOS_SYSTEMCTL="$fake" sh "$migration" >"$root/out"
check "a failing systemctl is no error" grep -q 'starts with the system' "$root/out"

mkdir -p "$root/etc/systemd/system"
ln -s /dev/null "$root/etc/systemd/system/systemd-oomd.service"
: >"$FAKE_LOG"
SHERLOCKOS_SYSTEMCTL="$fake" sh "$migration" >"$root/out"
check "masked: left off" test ! -s "$FAKE_LOG"
check "and said" grep -q 'masked' "$root/out"
rm "$root/etc/systemd/system/systemd-oomd.service"

PATH="$root/bin:$PATH" sh "$migration" >/dev/null
check "in another root, nothing started" test ! -s "$FAKE_LOG"

checks_end
