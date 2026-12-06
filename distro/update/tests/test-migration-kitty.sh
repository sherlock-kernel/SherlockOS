#!/usr/bin/env bash
# Tests the migration 0014-kitty with pacman stood in for: kitty removed when pacman lists it as a
# dependency nothing requires; kept when installed explicitly or still required (not in that list);
# nothing done where it is not installed; a failing removal said, never an error. `just
# test-update`, and the `scripts` job of the CI.
set -euo pipefail

here="$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)"
# shellcheck source=distro/packages/tests/fake-repo.sh
. "$here/../../packages/tests/fake-repo.sh"
migration="$here/../migrations/0014-kitty"
root="$(mktemp -d)"
trap 'rm -rf "$root"' EXIT
export FAKE_LOG="$root/calls"
mkdir -p "$root/bin"
# FAKE_INSTALLED: kitty is installed; FAKE_ORPHANS: what `pacman -Qdtq` lists.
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

export FAKE_INSTALLED=1 FAKE_ORPHANS=$'kitty\nsome-lib\n'
: >"$FAKE_LOG"
sh "$migration" >"$root/out"
check "a dependency nothing requires: removed" grep -qx 'pacman -Rs --noconfirm kitty' "$FAKE_LOG"
check "and said" grep -q 'kitty removed' "$root/out"

# Explicitly installed (or still required): pacman does not list it.
export FAKE_ORPHANS=$'some-lib\n'
: >"$FAKE_LOG"
sh "$migration" >"$root/out"
check "installed on purpose: not removed" test "$(grep -c -- ' -R' "$FAKE_LOG")" == 0
check "and said" grep -q 'kitty stays' "$root/out"

# A name that only contains kitty is not kitty.
export FAKE_ORPHANS=$'kitty-terminfo\n'
: >"$FAKE_LOG"
sh "$migration" >/dev/null
check "another package's name: not removed" test "$(grep -c -- ' -R' "$FAKE_LOG")" == 0

unset FAKE_INSTALLED
export FAKE_ORPHANS=$'kitty\n'
: >"$FAKE_LOG"
sh "$migration" >/dev/null
check "not installed: nothing removed, run again without harm" test "$(grep -c -- ' -R' "$FAKE_LOG")" == 0

export FAKE_INSTALLED=1 FAKE_PACMAN_FAILS=1
sh "$migration" >"$root/out"
check "a failing removal is no error" grep -q 'could not be removed' "$root/out"

checks_end
