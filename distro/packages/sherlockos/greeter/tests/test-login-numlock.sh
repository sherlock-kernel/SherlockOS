#!/usr/bin/env bash
# Tests sherlockos-login-numlock against a fake state folder (lot D-80b): `on` and `off` kept,
# readable by everyone, written again in place; anything else refused without touching what was
# kept. `just test-update`, and the `scripts` job of the CI.
set -euo pipefail

here="$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)"
script="$here/../sherlockos-login-numlock"
root="$(mktemp -d)"
trap 'rm -rf "$root"' EXIT
export SHERLOCKOS_STATE="$root/state"
fail() { printf 'test-login-numlock: %s\n' "$*" >&2; exit 1; }
kept="$root/state/numlock"

sh "$script" on || fail "on refused"
[[ "$(cat "$kept")" == on ]] || fail "on not kept"
[[ "$(stat -c %a "$kept")" == 644 ]] || fail "not readable by greetd's user"
sh "$script" off || fail "off refused"
[[ "$(cat "$kept")" == off ]] || fail "off not written again"

refuse() {
	if sh "$script" "$@" 2>/dev/null; then fail "accepted: $*"; fi
	[[ "$(cat "$kept")" == off ]] || fail "changed by: $*"
	[[ -z "$(find "$root/state" -name '.numlock.*')" ]] || fail "left a file: $*"
}
refuse
refuse auto
refuse "on; rm -rf /"
refuse on off
refuse ""

echo "test-login-numlock: ok"
