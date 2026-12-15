#!/usr/bin/env bash
# Tests the migration 0015-polkit-agent with pacman stood in for: KDE's agent removed when pacman
# lists it as a dependency nothing requires and SherlockOS's own agent is installed; kept when
# installed explicitly or still required (not in that list), or when ours is missing; nothing done
# where it is not installed; a failing removal said, never an error. `just test-update`, and the
# `scripts` job of the CI.
set -euo pipefail

here="$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)"
# shellcheck source=distro/packages/tests/fake-repo.sh
. "$here/../../packages/tests/fake-repo.sh"
migration="$here/../migrations/0015-polkit-agent"
root="$(mktemp -d)"
trap 'rm -rf "$root"' EXIT
export FAKE_LOG="$root/calls"
mkdir -p "$root/bin"
# FAKE_INSTALLED: KDE's agent is installed; FAKE_ORPHANS: what `pacman -Qdtq` lists.
cat >"$root/bin/pacman" <<'STUB'
#!/bin/sh
printf 'pacman %s\n' "$*" >>"$FAKE_LOG"
case "$1" in
-Q) [ -n "${FAKE_INSTALLED:-}" ] ;;
-Qdtq) printf '%s' "${FAKE_ORPHANS:-}" ;;
-Rs) [ -z "${FAKE_PACMAN_FAILS:-}" ] ;;
esac
STUB
chmod 755 "$root/bin/pacman"
export PATH="$root/bin:$PATH"
# SherlockOS's agent, installed.
printf '#!/bin/sh\n' >"$root/sherlockos-auth"
chmod 755 "$root/sherlockos-auth"
export SHERLOCKOS_AUTH="$root/sherlockos-auth"

export FAKE_INSTALLED=1 FAKE_ORPHANS=$'polkit-kde-agent\nsome-lib\n'
: >"$FAKE_LOG"
sh "$migration" >"$root/out"
check "a dependency nothing requires: removed" grep -qx 'pacman -Rs --noconfirm polkit-kde-agent' "$FAKE_LOG"
check "and said" grep -q 'polkit-kde-agent removed' "$root/out"

# Explicitly installed, or required by a Plasma session: pacman does not list it.
export FAKE_ORPHANS=$'some-lib\n'
: >"$FAKE_LOG"
sh "$migration" >"$root/out"
check "installed on purpose or still needed: not removed" test "$(grep -c -- ' -R' "$FAKE_LOG")" == 0
check "and said" grep -q 'polkit-kde-agent stays: installed on purpose' "$root/out"

# A name that only contains the package's is not it.
export FAKE_ORPHANS=$'polkit-kde-agent-git\n'
: >"$FAKE_LOG"
sh "$migration" >/dev/null
check "another package's name: not removed" test "$(grep -c -- ' -R' "$FAKE_LOG")" == 0

# Without SherlockOS's agent, the session would have none: KDE's stays.
export FAKE_ORPHANS=$'polkit-kde-agent\n' SHERLOCKOS_AUTH="$root/missing"
: >"$FAKE_LOG"
sh "$migration" >"$root/out"
check "ours missing: not removed" test "$(grep -c -- ' -R' "$FAKE_LOG")" == 0
check "and said" grep -q 'is not installed' "$root/out"
export SHERLOCKOS_AUTH="$root/sherlockos-auth"

unset FAKE_INSTALLED
: >"$FAKE_LOG"
sh "$migration" >/dev/null
check "not installed: nothing removed, run again without harm" test "$(grep -c -- ' -R' "$FAKE_LOG")" == 0

export FAKE_INSTALLED=1 FAKE_PACMAN_FAILS=1
sh "$migration" >"$root/out"
check "a failing removal is no error" grep -q 'could not be removed' "$root/out"

checks_end
