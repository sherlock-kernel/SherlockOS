#!/usr/bin/env bash
# Tests the migration 0013-timesyncd on a throwaway folder standing for /, systemctl stood in for:
# systemd-timesyncd enabled (in that root, not started) on a system installed before; run twice
# without harm; nothing done where the unit is not installed; a failing systemctl said, never an
# error. `just test-update`, and the `scripts` job of the CI.
set -euo pipefail

here="$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)"
# shellcheck source=distro/packages/tests/fake-repo.sh
. "$here/../../packages/tests/fake-repo.sh"
migration="$here/../migrations/0013-timesyncd"
root="$(mktemp -d)"
trap 'rm -rf "$root"' EXIT
export SHERLOCKOS_ROOT="$root" FAKE_LOG="$root/calls"
mkdir -p "$root/bin"
# A systemctl that links the unit as `systemctl enable` does, in the root it is given.
cat >"$root/bin/systemctl" <<'STUB'
#!/bin/sh
printf 'systemctl %s\n' "$*" >>"$FAKE_LOG"
[ -z "${FAKE_SYSTEMCTL_FAILS:-}" ] || exit 1
case "$1" in
--root=*)
	dir="${1#--root=}/etc/systemd/system/sysinit.target.wants"
	mkdir -p "$dir"
	ln -sf /usr/lib/systemd/system/systemd-timesyncd.service "$dir/systemd-timesyncd.service"
	;;
esac
STUB
chmod 755 "$root/bin/systemctl"
export PATH="$root/bin:$PATH"
unit="$root/usr/lib/systemd/system/systemd-timesyncd.service"
link="$root/etc/systemd/system/sysinit.target.wants/systemd-timesyncd.service"

mkdir -p "$(dirname "$unit")"
: >"$unit"
: >"$FAKE_LOG"
sh "$migration" >"$root/out"
check "a system installed before: the unit enabled" test -L "$link"
check "enabled in that root" grep -qx "systemctl --root=$root enable systemd-timesyncd.service" "$FAKE_LOG"
check "and said" grep -q 'enabled' "$root/out"
check "not started in another root" test "$(grep -c ' start ' "$FAKE_LOG")" == 0

sh "$migration" >/dev/null
check "run again: still enabled" test -L "$link"

rm -f "$link" "$unit"
: >"$FAKE_LOG"
sh "$migration" >/dev/null
check "the unit not installed: nothing done" test ! -s "$FAKE_LOG"

: >"$unit"
FAKE_SYSTEMCTL_FAILS=1 sh "$migration" >"$root/out"
check "systemctl failing is no error" grep -q 'could not be enabled' "$root/out"

checks_end
