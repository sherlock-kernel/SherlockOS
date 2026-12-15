#!/usr/bin/env bash
# Tests sherlockos-login-keyring against a fake root (lot UX-04b): the two optional lines added
# to Arch's greetd service in their places and nothing else changed; run again, nothing; taken
# out, the file is the one of before, byte for byte; a file that names the module already, a
# file of another layout, a system without the module or without greetd left as they are; an
# administrator's own changes kept; the file's mode kept; and, where PAM's own library is at
# hand, the result read by it. `just test-update`, and the `scripts` job of the CI.
set -euo pipefail

here="$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)"
# shellcheck source=distro/packages/tests/fake-repo.sh
. "$here/../../../tests/fake-repo.sh"
tool="$here/../sherlockos-login-keyring"
migration="$here/../../../../update/migrations/0016-login-keyring"
root="$(mktemp -d)"
trap 'rm -rf "$root"' EXIT
export SHERLOCKOS_ROOT="$root"
pam="$root/etc/pam.d/greetd"
mkdir -p "$root/etc/pam.d" "$root/usr/lib/security"

# greetd's service as Arch's package ships it (greetd 0.10.3-2).
stock() {
    cat >"$pam" <<'PAM'
#%PAM-1.0

auth       required     pam_securetty.so
auth       requisite    pam_nologin.so
auth       include      system-local-login
account    include      system-local-login
session    include      system-local-login
PAM
    chmod 644 "$pam"
}
module() { : >"$root/usr/lib/security/pam_gnome_keyring.so"; }
# The lines that are not comments, their spaces squeezed.
lines() { grep -v '^#' "$pam" | grep . | tr -s ' '; }

stock
module
cp "$pam" "$root/before"
out=$(sh "$tool" apply)
check "applied, and said" grep -q 'opens with the session' <<<"$out"
check "status: applied" test "$(sh "$tool" status)" == applied
expected='auth required pam_securetty.so
auth requisite pam_nologin.so
auth include system-local-login
-auth optional pam_gnome_keyring.so
account include system-local-login
session include system-local-login
-session optional pam_gnome_keyring.so auto_start'
check "the two lines, each last of its kind, nothing else moved" test "$(lines)" == "$expected"
check "only optional lines were added" test "$(diff "$root/before" "$pam" | grep '^>' | grep -vc '^> #')" == 2
check "and both are optional and silent" test "$(diff "$root/before" "$pam" | grep -c '^> -[a-z]* *optional ')" == 2
check "each under a comment that names this program" test "$(grep -c '^# sherlockos-login-keyring' "$pam")" == 2
check "the file's mode is kept" test "$(stat -c %a "$pam")" == 644
check "nothing is left beside the file" test "$(find "$root/etc/pam.d" -type f | wc -l)" == 1

cp "$pam" "$root/applied"
out=$(sh "$tool" apply)
check "run again: nothing changes" cmp -s "$root/applied" "$pam"
check "and said" grep -q 'already there' <<<"$out"

sh "$tool" remove >/dev/null
check "removed: the file of before, byte for byte" cmp -s "$root/before" "$pam"
check "status: absent" test "$(sh "$tool" status)" == absent
out=$(sh "$tool" remove)
check "removed again: nothing, and said" grep -q 'nothing of this program' <<<"$out"
check "still the file of before" cmp -s "$root/before" "$pam"

# The migration is `apply`, through the program installed (here: the repository's).
export SHERLOCKOS_LOGIN_KEYRING="$tool"
out=$(sh "$migration")
check "the migration applies" cmp -s "$root/applied" "$pam"
sh "$migration" >/dev/null
check "the migration run again changes nothing" cmp -s "$root/applied" "$pam"
SHERLOCKOS_LOGIN_KEYRING="$root/missing" sh "$migration" >"$root/out"
check "without the program, the migration does nothing and is no error" grep -q 'not installed' "$root/out"

# What the administrator changed stays: a line of his own, a comment, another order.
cat >"$pam" <<'PAM'
#%PAM-1.0
# Changed here.
auth       requisite    pam_nologin.so
auth       include      system-local-login
auth       optional     pam_exec.so /usr/local/bin/hello
account    include      system-local-login
session    include      system-local-login
session    optional     pam_exec.so /usr/local/bin/hello
#session   optional     pam_gnome_keyring.so auto_start
PAM
cp "$pam" "$root/before"
sh "$tool" apply >/dev/null
check "a file changed here: its lines all kept, in their order" \
    test "$(grep -v 'sherlockos-login-keyring' "$pam" | grep -v '^-[a-z]* *optional *pam_gnome_keyring')" == "$(cat "$root/before")"
check "ours after his last auth line" test "$(lines | grep -A1 'auth optional pam_exec' | tail -n 1)" == '-auth optional pam_gnome_keyring.so'
check "ours after his last session line" test "$(lines | tail -n 1)" == '-session optional pam_gnome_keyring.so auto_start'
sh "$tool" remove >/dev/null
check "and removed, his file again" cmp -s "$root/before" "$pam"

# Set by hand already (the wiki's lines): left as it is.
stock
printf 'session    optional     pam_gnome_keyring.so auto_start\n' >>"$pam"
cp "$pam" "$root/before"
out=$(sh "$tool" apply)
check "the module named already: left, and said" grep -q 'names pam_gnome_keyring already' <<<"$out"
check "not touched" cmp -s "$root/before" "$pam"
check "status: by-hand" test "$(sh "$tool" status)" == by-hand
sh "$tool" remove >/dev/null
check "remove takes nothing of his" cmp -s "$root/before" "$pam"

# One of our lines edited by hand afterwards: `remove` takes our comment, not his line.
stock
sh "$tool" apply >/dev/null
sed -i 's|^-session   optional     pam_gnome_keyring.so auto_start|session    optional     pam_exec.so /usr/local/bin/hello|' "$pam"
sh "$tool" remove >/dev/null
check "a line of ours he rewrote is kept" grep -q 'pam_exec.so /usr/local/bin/hello' "$pam"
check "and nothing names this program any more" test "$(grep -c 'sherlockos-login-keyring' "$pam")" == 0

# A layout this program does not know: no session line.
printf '#%%PAM-1.0\nauth include system-local-login\naccount include system-local-login\n' >"$pam"
cp "$pam" "$root/before"
out=$(sh "$tool" apply)
check "no session line: left, and said" grep -q 'no auth or no session line' <<<"$out"
check "not touched" cmp -s "$root/before" "$pam"

# Without the module, without greetd: nothing, never an error.
stock
cp "$pam" "$root/before"
rm "$root/usr/lib/security/pam_gnome_keyring.so"
out=$(sh "$tool" apply)
check "no module: nothing to do, and said" grep -q 'is not installed' <<<"$out"
check "not touched" cmp -s "$root/before" "$pam"
module
rm "$pam"
out=$(sh "$tool" apply)
check "no greetd service: nothing to do, and said" grep -q "no $pam" <<<"$out"
check "and none made" test ! -e "$pam"
check "status: no-service" test "$(sh "$tool" status)" == no-service
check "an unknown command is refused" bash -c "! sh '$tool' destroy 2>/dev/null"

# PAM's own reading of the result, where pamtester's stand-in can be built: every line of the
# file loads as a known kind with a module path. Read here as libpam reads a line.
stock
sh "$tool" apply >/dev/null
bad=$(grep -v '^[[:space:]]*#' "$pam" | grep . | awk '
    { kind = $1; sub(/^-/, "", kind) }
    kind !~ /^(auth|account|password|session)$/ || NF < 3 { print }
    $2 !~ /^(required|requisite|sufficient|optional|include|substack|\[.*\])$/ { print }')
check "every line is a kind, a control and a module" test -z "$bad"

checks_end
