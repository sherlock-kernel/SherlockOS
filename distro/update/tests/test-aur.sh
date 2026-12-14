#!/usr/bin/env bash
# Tests the AUR's part of sherlockos-update (sherlockos-update-aur, ADR 0067) in the Arch container,
# as a user: a fake RPC server on the loopback, the bases' git repositories by file://, pacman's
# foreign packages stood in for, vercmp the real one. The check: nothing asked without foreign
# packages; an update, a package up to date, a name the AUR does not know, a -debug package left
# out, yay seen; a hundred names a request; not asked again too soon; the diff since the installed
# version, the recipe first, cut when too long, the whole recipe when the version is not in the
# history; a new host; the maintainer changed, against what was seen first and against root's
# approvals; an orphan, a package flagged; offline, 429 and an answer that cannot be read keeping
# the last list; fields that cannot be read left out; refused as root.
# `just test-update`, and the `scripts` job of the CI.
set -euo pipefail

repo=/repo
# shellcheck source=distro/arch/setup.sh
. "$repo/distro/arch/setup.sh"
arch_setup git jq python >/dev/null

root="$(mktemp -d)"
chmod 755 "$root"
# Not in /repo: a worktree's .git names a folder the container does not have.
cd "$root"
server=""
trap '[[ -z "$server" ]] || kill "$server" 2>/dev/null; rm -rf "$root"' EXIT
not() {
    ! "$@" >/dev/null 2>&1
}
check() {
    local what="$1"
    shift
    if "$@"; then
        printf 'ok: %s\n' "$what"
    else
        printf 'FAILED: %s\n' "$what" >&2
        cat "$root/out" "$state/state" >&2 2>/dev/null || true
        exit 1
    fi
}

# The RPC: $root/aur.json maps a name to its record; each request's query is appended to
# $root/requests; $root/mode makes it answer 429, 500 or what is not JSON.
cat >"$root/rpc.py" <<'PY'
import http.server, json, os, sys, urllib.parse
root = sys.argv[1]
class Handler(http.server.BaseHTTPRequestHandler):
    def log_message(self, *args):
        pass
    def do_GET(self):
        url = urllib.parse.urlparse(self.path)
        with open(os.path.join(root, "requests"), "a") as log:
            log.write(url.query + "\n")
        mode = open(os.path.join(root, "mode")).read().strip() if os.path.exists(os.path.join(root, "mode")) else ""
        if mode in ("429", "500"):
            self.send_response(int(mode)); self.end_headers(); return
        if url.path != "/rpc/v5/info":
            self.send_response(404); self.end_headers(); return
        names = urllib.parse.parse_qs(url.query).get("arg[]", [])
        known = json.load(open(os.path.join(root, "aur.json")))
        results = [known[n] for n in names if n in known]
        body = b"not json" if mode == "garbage" else json.dumps(
            {"version": 5, "type": "multiinfo", "resultcount": len(results), "results": results}).encode()
        self.send_response(200)
        self.send_header("Content-Type", "application/json")
        self.end_headers()
        self.wfile.write(body)
server = http.server.HTTPServer(("127.0.0.1", 0), Handler)
open(os.path.join(root, "port"), "w").write(str(server.server_port))
server.serve_forever()
PY
start_server() {
    rm -f "$root/port"
    python3 -I "$root/rpc.py" "$root" &
    server=$!
    for _ in $(seq 50); do [[ -s "$root/port" ]] && break; sleep 0.1; done
    port="$(cat "$root/port")"
}
start_server
# record NAME BASE VERSION MAINTAINER [OUTOFDATE]: a record of the RPC, as aurweb writes it.
record() {
    local maintainer=null
    [[ "$4" == - ]] || maintainer="\"$4\""
    jq --arg n "$1" --arg b "$2" --arg v "$3" --argjson m "$maintainer" --argjson o "${5:-null}" \
        '.[$n] = {Name: $n, PackageBase: $b, Version: $v, Maintainer: $m, OutOfDate: $o, LastModified: 1765000000}' \
        "$root/aur.json" >"$root/aur.json.new"
    mv "$root/aur.json.new" "$root/aur.json"
}
echo '{}' >"$root/aur.json"

# The bases' repositories: commit BASE VERSION [HOST] commits a recipe of that version.
git config --global user.name test
git config --global user.email test@localhost
git config --global init.defaultBranch master
git config --global --add safe.directory '*'
commit() {
    local base="$1" version="$2" host="${3:-downloads.example.org}" work="$root/work/$1"
    if [[ ! -d "$work" ]]; then
        git init -q "$work"
    fi
    printf 'pkgname=%s\npkgver=%s\npkgrel=%s\nsource=("https://%s/%s-%s.tar.gz")\n' \
        "$base" "${version%-*}" "${version##*-}" "$host" "$base" "${version%-*}" >"$work/PKGBUILD"
    printf 'pkgbase = %s\n\tpkgver = %s\n\tpkgrel = %s\n\tarch = x86_64\n\tsource = https://%s/%s-%s.tar.gz\n\npkgname = %s\n' \
        "$base" "${version%-*}" "${version##*-}" "$host" "$base" "${version%-*}" "$base" >"$work/.SRCINFO"
    git -C "$work" add -A
    git -C "$work" commit -q -m "$version"
    rm -rf "$root/git/$base.git"
    git clone -q --bare "$work" "$root/git/$base.git"
}

# pacman: the foreign packages in $root/foreign ("name version"), -Q of one of them.
install -d "$root/bin"
cat >"$root/bin/pacman" <<'STUB'
#!/usr/bin/env bash
case "$1" in
    -Qm) cat "$FAKE/foreign" ;;
    -Q) grep -q "^${3:-$2} " "$FAKE/foreign" ;;
    *) exit 2 ;;
esac
STUB
chmod 755 "$root/bin/pacman"
: >"$root/foreign"
chown -R builder:builder "$root"
home=/home/builder

# check_aur [ARGS...]: `sherlockos-update aur check` as the user, its status in $status.
check_aur() {
    status=0
    runuser -u builder -- env PATH="$root/bin:$PATH" FAKE="$root" HOME="$home" \
        SHERLOCKOS_UPDATE_AUR="$repo/distro/update/sherlockos-update-aur" SHERLOCKOS_UPDATE_STATE="$root/system" \
        SHERLOCKOS_AUR_RPC="http://127.0.0.1:$port/rpc/v5/info" SHERLOCKOS_AUR_GIT="file://$root/git" \
        "$repo/distro/update/sherlockos-update" aur check "$@" >"$root/out" 2>&1 || status=$?
}
state="$home/.local/state/sherlockos/aur"
cache="$home/.cache/sherlockos/aur"
line() {
    grep -E "^$1 name=$2 " "$state/state"
}
has() {
    grep -qE -- "$2" <<<"$(line package "$1")"
}
# As if the last check was long ago.
age() {
    sed -i -E 's/^(checked|tried|limited)=.*/\1=2000-01-01T00:00:00Z/' "$state/state"
}
requests() {
    if [[ -f "$root/requests" ]]; then wc -l <"$root/requests"; else echo 0; fi
}

# Nothing foreign: nothing asked.
check_aur --now
check "without foreign packages, nothing to say" test "$status" == 0
check "and the AUR is not asked" test "$(requests)" == 0
check "the state says none" grep -qx 'result=none' "$state/state"

# Claude Desktop installed from the AUR, its update; yay up to date; a package the AUR does not know.
commit claude-desktop 0.9-1
commit claude-desktop 1.0-1
printf 'big\n' >"$root/work/claude-desktop/notes"
commit claude-desktop 1.1-1
commit yay-bin 12.4-1
record claude-desktop claude-desktop 1.1-1 alice
record yay-bin yay-bin 12.4-1 bob
printf '%s\n' 'claude-desktop 1.0-1' 'claude-desktop-debug 1.0-1' 'yay-bin 12.4-1' 'oldlib 2.0-1' >"$root/foreign"
chown -R builder:builder "$root"
age
check_aur --now
check "an update found: status 10" test "$status" == 10
check "one request for three names" test "$(requests)" == 1
check "the -debug package is not asked" not grep -q debug "$root/requests"
check "the update listed, with its versions and maintainer" \
    grep -qE '^package name=claude-desktop installed=1.0-1 version=1.1-1 base=claude-desktop maintainer=alice flags=- commit=[0-9a-f]{40}$' "$state/state"
check "yay up to date" grep -qx 'current name=yay-bin installed=12.4-1 base=yay-bin maintainer=bob flags=-' "$state/state"
check "the name the AUR does not know" grep -qx 'unknown name=oldlib installed=2.0-1' "$state/state"
check "the count" grep -qx 'count=1' "$state/state"
check "yay said" grep -qx 'helper=yay' "$state/state"
check "the maintainers seen first are kept" grep -qx 'claude-desktop alice' "$state/seen"
check "the diff since 1.0-1: the recipe" grep -q '^-pkgver=1.0$' "$cache/claude-desktop/diff"
check "to 1.1-1" grep -q '^+pkgver=1.1$' "$cache/claude-desktop/diff"
check "the PKGBUILD before the other files" \
    test "$(grep -n '^diff --git' "$cache/claude-desktop/diff" | head -n 1 | grep -c PKGBUILD)" == 1
check "the other files after" grep -q '^+++ b/notes$' "$cache/claude-desktop/diff"
check "not 0.9-1" not grep -q '^-pkgver=0.9$' "$cache/claude-desktop/diff"
check "the commit of the installed version kept" grep -qE '^from=[0-9a-f]{40}$' "$cache/claude-desktop/from"
check "no git repository for a package up to date" test ! -e "$cache/yay-bin"
check "the repository is bare, its tip the listed commit" \
    test "$(git -C "$cache/claude-desktop/git" rev-parse master)" == "$(line package claude-desktop | sed -n 's/.*commit=//p')"

# Not asked again too soon.
check_aur --scheduled
check "the timer, before 20 hours: not asked" test "$status" == 75
check_aur --now
check "the user, before 10 minutes: not asked" test "$status" == 75
check "no request for either" test "$(requests)" == 1
check "the list stays" line package claude-desktop

# A hundred names a request.
for i in $(seq 1 150); do printf 'local%03d 1.0-1\n' "$i"; done >>"$root/foreign"
: >"$root/requests"
age
check_aur --now
check "153 names: two requests" test "$(requests)" == 2
check "a hundred in the first" test "$(head -n 1 "$root/requests" | grep -o 'arg' | wc -l)" == 100
check "the rest in the second" test "$(tail -n 1 "$root/requests" | grep -o 'arg' | wc -l)" == 53
sed -i '/^local/d' "$root/foreign"

# The maintainer changed since the first seen: said, with the one before.
record claude-desktop claude-desktop 1.1-1 mallory
age
check_aur --now
check "the maintainer changed" has claude-desktop 'maintainer=mallory flags=maintainer-changed previous=alice'
check "the first seen stays the baseline" test "$(grep -c '^claude-desktop ' "$state/seen")" == 1
# Root's approvals come first: mallory approved, alice is the change.
install -d -o builder "$root/system/aur"
printf 'claude-desktop mallory downloads.example.org\n' >"$root/system/aur/approved"
record claude-desktop claude-desktop 1.1-1 alice
age
check_aur --now
check "against root's approval" has claude-desktop 'maintainer=alice flags=maintainer-changed previous=mallory'
rm -rf "$root/system/aur"

# Orphaned, flagged out of date.
record claude-desktop claude-desktop 1.1-1 - 1765000000
age
check_aur --now
check "an orphan, flagged" has claude-desktop 'maintainer=- flags=orphan,outofdate'

# A new host for the sources.
commit claude-desktop 1.2-1 evil.example.net
record claude-desktop claude-desktop 1.2-1 alice
chown -R builder:builder "$root"
age
check_aur --now
check "the new host said" has claude-desktop 'newhosts=evil.example.net$'

# The installed version not in the history: the whole recipe.
printf '%s\n' 'claude-desktop 0.5-1' >"$root/foreign"
age
check_aur --now
check "history missing, said" has claude-desktop 'flags=history-missing'
check "the whole recipe shown" grep -q '^+pkgver=1.2$' "$cache/claude-desktop/diff"
check "no line removed" not grep -q '^-pkgver' "$cache/claude-desktop/diff"

# A diff too long: cut, said.
head -c 400000 /dev/zero | tr '\0' 'x' | fold -w 100 >"$root/work/claude-desktop/notes"
commit claude-desktop 1.3-1
record claude-desktop claude-desktop 1.3-1 alice
printf '%s\n' 'claude-desktop 1.2-1' >"$root/foreign"
chown -R builder:builder "$root"
age
check_aur --now
check "a long diff cut" has claude-desktop 'flags=diff-cut'
check "at 256 KiB" test "$(stat -c %s "$cache/claude-desktop/diff")" == 262144

# Offline: the last list stays, its date too.
age
checked="checked=2000-01-01T00:00:00Z"
kill "$server"
wait "$server" 2>/dev/null || true
server=""
check_aur --now
check "offline: status 69" test "$status" == 69
check "said offline" grep -qx 'result=offline' "$state/state"
check "the date of the last answer kept" grep -qx "$checked" "$state/state"
check "the list kept" line package claude-desktop
start_server

# An answer 429: the list kept, nothing asked for six hours, even by the user.
printf '429\n' >"$root/mode"
chown builder "$root/mode"
age
: >"$root/requests"
check_aur --now
check "429: status 69" test "$status" == 69
check "said limited" grep -qx 'result=rate-limited' "$state/state"
check "the list kept after 429" line package claude-desktop
sed -i -E 's/^tried=.*/tried=2000-01-01T00:00:00Z/' "$state/state"
check_aur --now
check "not asked again after 429" test "$status" == 75
check "no second request" test "$(requests)" == 1

# An answer that is not JSON: the list kept.
printf 'garbage\n' >"$root/mode"
age
check_aur --now
check "an answer not read: status 69" test "$status" == 69
check "said an error" grep -qx 'result=error' "$state/state"
check "the list kept after it" line package claude-desktop
rm -f "$root/mode"

# Fields that cannot be read are left out.
jq '.["claude-desktop"].Maintainer = "a b;rm" | .["yay-bin"].Version = "1 2"' "$root/aur.json" >"$root/aur.json.new"
mv "$root/aur.json.new" "$root/aur.json"
printf '%s\n' 'claude-desktop 1.2-1' 'yay-bin 12.4-1' >"$root/foreign"
chown -R builder:builder "$root"
age
check_aur --now
check "a maintainer that cannot be read: left out" not line package claude-desktop
check "a version that cannot be read: left out" not line current yay-bin

# As root: refused.
status=0
SHERLOCKOS_UPDATE_AUR="$repo/distro/update/sherlockos-update-aur" "$repo/distro/update/sherlockos-update" aur check \
    >/dev/null 2>&1 || status=$?
check "refused as root" test "$status" == 2
echo "test-aur: all passed"
