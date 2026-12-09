#!/usr/bin/env bash
# Tests sherlockos-login-screens against a fake state folder (lot G-04): the session's
# displays.conf kept whole and readable by everyone, written again in place, and anything the
# compositor does not write refused without touching what was kept: a foreign line, a control
# character, a NUL byte, more than 64 KiB, nothing at all. `just test-update`, and the `scripts`
# job of the CI.
set -euo pipefail

here="$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)"
script="$here/../sherlockos-login-screens"
root="$(mktemp -d)"
trap 'rm -rf "$root"' EXIT
export SHERLOCKOS_STATE="$root/state"
fail() { printf 'test-login-screens: %s\n' "$*" >&2; exit 1; }
kept="$root/state/displays.conf"

# The author's desktop, as the compositor writes it.
desktop='# The screens met, one group each, written by the compositor (ADR 0025).

[screen]
make = ACR
model = HA240Y
serial = 2183143325
mode = 1920x1080@74.973
scale = 1
position = 0,0
transform = normal
enabled = true

[screen]
make = APP
model = Cinema
serial = 2A62736TUFZ
mode = 1680x1050@59.883
scale = 1.25
position = 1920,0
transform = flipped-90
enabled = false
projection = extend
'
printf '%s' "$desktop" | sh "$script" || fail "the compositor's file refused"
[[ "$(cat "$kept")" == "$(printf '%s' "$desktop")" ]] || fail "not kept whole"
[[ "$(stat -c %a "$kept")" == 644 ]] || fail "not readable by greetd's user"
[[ -z "$(find "$root/state" -name '.displays.conf.*')" ]] || fail "a temporary file left"

# Moved in Control Room: written again in place.
moved=${desktop/position = 0,0/position = 1680,0}
moved=${moved/position = 1920,0/position = 0,0}
printf '%s' "$moved" | sh "$script" || fail "the second file refused"
grep -q '^position = 1680,0$' "$kept" || fail "not written again"

# Refused, and what was kept stays.
refuse() {
	# shellcheck disable=SC2059 # the escapes of each case are the point
	if printf "$1" | sh "$script" 2>/dev/null; then fail "accepted: $2"; fi
	grep -q '^position = 1680,0$' "$kept" || fail "changed by: $2"
	[[ -z "$(find "$root/state" -name '.displays.conf.*')" ]] || fail "left a file: $2"
}
refuse '[screen]\nmake = ACR\nexec = /bin/sh\n' "an unknown key"
refuse '[screen]\nmake = ACR\nposition = 0,0; rm -rf /\n' "a position with more"
refuse '[screen]\nmake = A\033[2JCR\n' "a control character"
refuse '[screen]\nmake = A\000CR\n' "a NUL byte"
refuse '[screen]\nmode = 1920x1080@60\r\n' "a carriage return"
refuse '' "nothing"
refuse '# a comment alone\n' "no screen"
refuse 'root:x:0:0::/root:/bin/bash\n' "another file"
if head -c 70000 /dev/zero | tr '\000' '#' | sh "$script" 2>/dev/null; then
	fail "more than 64 KiB accepted"
fi
grep -q '^position = 1680,0$' "$kept" || fail "changed by a large file"

# A name of the EDID outside ASCII, as the compositor keeps it.
printf '[screen]\nmake = DEL\nmodel = Bildschirm \303\274\nserial = \nenabled = true\n' | sh "$script" ||
	fail "a name outside ASCII refused"
echo "test-login-screens: ok"
