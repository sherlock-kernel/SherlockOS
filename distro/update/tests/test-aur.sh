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
arch_setup git jq python nodejs >/dev/null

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
    local base="$1" version="$2" host="${3:-downloads.example.org}" work="$root/work/$1" dep
    if [[ ! -d "$work" ]]; then
        git init -q "$work"
    fi
    printf 'pkgname=%s\npkgver=%s\npkgrel=%s\nsource=("https://%s/%s-%s.tar.gz")\n' \
        "$base" "${version%-*}" "${version##*-}" "$host" "$base" "${version%-*}" >"$work/PKGBUILD"
    {
        printf 'pkgbase = %s\n\tpkgver = %s\n\tpkgrel = %s\n\tarch = x86_64\n\tsource = https://%s/%s-%s.tar.gz\n' \
            "$base" "${version%-*}" "${version##*-}" "$host" "$base" "${version%-*}"
        # DEPS, MAKEDEPS and KEYS of the environment: the recipe's dependencies and keys.
        for dep in ${DEPS:-}; do printf '\tdepends = %s\n' "$dep"; done
        for dep in ${MAKEDEPS:-}; do printf '\tmakedepends = %s\n' "$dep"; done
        for dep in ${KEYS:-}; do printf '\tvalidpgpkeys = %s\n' "$dep"; done
        printf '\npkgname = %s\n' "$base"
    } >"$work/.SRCINFO"
    git -C "$work" add -A
    git -C "$work" commit -q -m "$version"
    rm -rf "$root/git/$base.git"
    git clone -q --bare "$work" "$root/git/$base.git"
}

# pacman: the foreign packages in $root/foreign and the others in $root/native ("name version"),
# the system's databases in $root/sync ("repo name version size"), the orphans in $root/orphans;
# each call in $root/calls. FAKE_NEWER: a dependency's transaction also upgrades glibc.
install -d "$root/bin"
cat >"$root/bin/pacman" <<'STUB'
#!/usr/bin/env bash
printf 'pacman %s\n' "$*" >>"$FAKE/calls"
op="$1"
# The names: after « -- » when there is one, else the arguments that are not options.
names=()
after=no
for arg in "${@:2}"; do
    if [[ "$after" == yes ]]; then names+=("$arg"); elif [[ "$arg" == -- ]]; then after=yes; names=(); elif [[ "$arg" != -* ]]; then names+=("$arg"); fi
done
installed() { cat "$FAKE/foreign" "$FAKE/native" 2>/dev/null | awk -v n="$1" '$1 == n { print $2 }'; }
synced() { awk -v n="$1" '$2 == n' "$FAKE/sync" 2>/dev/null; }
case "$op" in
    -Qm) cat "$FAKE/foreign" ;;
    -Qqm) awk '{ print $1 }' "$FAKE/foreign" ;;
    -Qdtq) cat "$FAKE/orphans" 2>/dev/null ;;
    -Q)
        status=0
        for name in "${names[@]}"; do
            version="$(installed "$name")"
            if [[ -n "$version" ]]; then echo "$name $version"; else status=1; fi
        done
        exit "$status"
        ;;
    -T)
        for spec in "${names[@]}"; do
            name="${spec%%[<>=]*}"
            version="$(installed "$name")"
            if [[ -z "$version" ]]; then echo "$spec"; continue; fi
            if [[ "$spec" == *'>='* && "$(vercmp "$version" "${spec#*>=}")" -lt 0 ]]; then echo "$spec"; fi
        done
        ;;
    -Si) [[ -n "$(synced "${names[0]}")" ]] ;;
    -S)
        for spec in "${names[@]}"; do
            line="$(synced "${spec%%[<>=]*}")"
            [[ -n "$line" ]] || { echo "error: target not found: $spec" >&2; exit 1; }
        done
        if [[ " $* " == *" --print "* ]]; then
            [[ -z "${FAKE_NEWER:-}" ]] || echo "core glibc 2.43-1 100"
            for spec in "${names[@]}"; do
                read -r repo name version size <<<"$(synced "${spec%%[<>=]*}")"
                [[ " $* " == *" --needed "* && -n "$(installed "$name")" ]] && continue
                if [[ "$*" == *"--print-format %n --"* ]]; then echo "$name"; else echo "$repo $name $version $size"; fi
            done
        else
            for spec in "${names[@]}"; do
                read -r _ name version _ <<<"$(synced "${spec%%[<>=]*}")"
                [[ -n "$(installed "$name")" ]] || echo "$name $version" >>"$FAKE/native"
            done
        fi
        ;;
    -U)
        [[ -z "${FAKE_PACMAN_FAILS:-}" ]] || exit 1
        for file in "${names[@]}"; do
            info="$(bsdtar -xOf "$file" .PKGINFO)"
            name="$(sed -n 's/^pkgname = //p' <<<"$info")"
            version="$(sed -n 's/^pkgver = //p' <<<"$info")"
            sed -i "/^$name /d" "$FAKE/foreign"
            echo "$name $version" >>"$FAKE/foreign"
        done
        ;;
    -R)
        for name in "${names[@]}"; do
            sed -i "/^$name /d" "$FAKE/native"
            sed -i "/^$name$/d" "$FAKE/orphans"
        done
        ;;
    *) exit 2 ;;
esac
STUB
# snapper: its configuration of the root, the number 7 for each snapshot.
cat >"$root/bin/snapper" <<'STUB'
#!/usr/bin/env bash
printf 'snapper %s\n' "$*" >>"$FAKE/calls"
[[ " $* " != *" create "* ]] || echo 7
STUB
# makepkg: what it is asked and in which environment in $root/makepkg; a package of the PKGBUILD in
# $PKGDEST, its .PKGINFO as makepkg writes it. FAKE_MAKEPKG_FAILS fails it.
cat >"$root/bin/makepkg" <<'STUB'
#!/usr/bin/env bash
printf 'args=%s\nHOME=%s\nBUILDDIR=%s\nPKGDEST=%s\nSRCDEST=%s\nGNUPGHOME=%s\nPWD=%s\n' "$*" "$HOME" "$BUILDDIR" \
    "$PKGDEST" "$SRCDEST" "$GNUPGHOME" "$PWD" >"$FAKE/makepkg"
[[ -z "${FAKE_MAKEPKG_FAILS:-}" ]] || { echo "==> ERROR: A failure occurred in build()."; exit 4; }
. ./PKGBUILD
work="$(mktemp -d)"
printf 'pkgname = %s\npkgver = %s-%s\narch = x86_64\n' "$pkgname" "$pkgver" "$pkgrel" >"$work/.PKGINFO"
bsdtar --zstd -cf "$PKGDEST/$pkgname-$pkgver-$pkgrel-x86_64.pkg.tar.zst" -C "$work" .PKGINFO
rm -rf "$work"
echo "==> Finished making: $pkgname"
STUB
cat >"$root/bin/notify" <<'STUB'
#!/usr/bin/env bash
printf '%s\n' "$*" >>"$FAKE/notified"
STUB
chmod 755 "$root"/bin/*
: >"$root/foreign"
: >"$root/native"
: >"$root/sync"
: >"$root/calls"
chmod 666 "$root/calls"
chown -R builder:builder "$root"
home=/home/builder

# check_aur [ARGS...]: `sherlockos-update aur check` as the user, its status in $status.
check_aur() {
    status=0
    runuser -u builder -- env PATH="$root/bin:$PATH" FAKE="$root" HOME="$home" \
        SHERLOCKOS_UPDATE_AUR="$repo/distro/update/sherlockos-update-aur" SHERLOCKOS_UPDATE_STATE="$root/system" \
        SHERLOCKOS_AUR_RPC="http://127.0.0.1:$port/rpc/v5/info" SHERLOCKOS_AUR_GIT="file://$root/git" \
        SHERLOCKOS_UPDATE_NOTIFY="$root/bin/notify" \
        "$repo/distro/update/sherlockos-update" aur check "$@" >"$root/out" 2>&1 || status=$?
}
# notified: the notifications sent, once the one in the background is written.
notified() {
    local _
    for _ in $(seq 1 50); do
        [[ ! -s "$root/notified" ]] || break
        sleep 0.1
    done
    cat "$root/notified" 2>/dev/null || true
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
check "the user's own check notifies nothing" test -z "$(notified)"

# The timer's check: a notification, once for the same list.
age
check_aur --scheduled
check "the timer finds the update" test "$status" == 10
check "and notifies it" test "$(notified)" == "aur 1"
age
check_aur --scheduled
sleep 1
check "not again for the same list" test "$(notified)" == "aur 1"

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

# ---------------------------------------------------------------------------------------------
# The plan, the build and the install (AU-03).
# as_user [VAR=value...]: `sherlockos-update aur ${aur_args[@]}` as the user, with those variables.
as_user() {
    status=0
    runuser -u builder -- env PATH="$root/bin:$PATH" FAKE="$root" HOME="$home" \
        SHERLOCKOS_UPDATE_AUR="$repo/distro/update/sherlockos-update-aur" SHERLOCKOS_UPDATE_STATE="$root/system" \
        SHERLOCKOS_AUR_KEYSERVER=hkp://127.0.0.1:1 "$@" "$repo/distro/update/sherlockos-update" aur "${aur_args[@]}" \
        >"$root/out" 2>&1 || status=$?
}
aur_user() {
    aur_args=("$@")
    as_user
}
as_root() {
    status=0
    env PATH="$root/bin:$PATH" FAKE="$root" SHERLOCKOS_UPDATE_AUR="$repo/distro/update/sherlockos-update-aur" \
        SHERLOCKOS_UPDATE_APPS="$repo/distro/update/sherlockos-update-apps" SHERLOCKOS_UPDATE_STATE="$root/system" \
        SHERLOCKOS_LOCALE_CONF=/nonexistent "$repo/distro/update/sherlockos-update" aur "$@" >"$root/out" 2>&1 || status=$?
}
called() {
    grep -qxF -- "$1" "$root/calls"
}
value() {
    sed -n "s/^$1=//p" "$root/out" | head -n 1
}
run_state() {
    grep -qxF -- "$1" "$root/system/aur/run"
}
build_state() {
    grep -qxF -- "$1" "$cache/claude-desktop/status"
}

# Claude Desktop 2.0-1 needs electron33, and nodejs to build.
DEPS=electron33 MAKEDEPS=nodejs commit claude-desktop 2.0-1
record claude-desktop claude-desktop 2.0-1 alice
printf '%s\n' 'claude-desktop 1.3-1' >"$root/foreign"
printf '%s\n' 'glibc 2.42-1' >"$root/native"
printf '%s\n' 'core glibc 2.42-1 9000' 'extra electron33 33.2-1 50000' 'extra nodejs 22.0-1 20000' >"$root/sync"
install -d -o builder "$root/system"
chown -R builder:builder "$root"
age
check_aur --now
check "Claude Desktop 2.0-1 found" has claude-desktop 'version=2.0-1'

aur_user plan claude-desktop
check "the plan, as the user" test "$status" == 0
check "the package of the base, its version and arch" grep -qx 'package claude-desktop 2.0-1 x86_64' "$root/out"
check "its dependencies from the repositories" grep -qx 'dep electron33' "$root/out"
check "its makedepends too" grep -qx 'dep nodejs' "$root/out"
check "resolved by pacman" grep -qx 'install extra electron33 33.2-1 50000' "$root/out"
check "the host" grep -qx 'host downloads.example.org' "$root/out"
check "the maintainer" grep -qx 'maintainer=alice' "$root/out"
check "never refreshed" not grep -qE -- '-S[a-z]*y|--refresh' "$root/calls"
fingerprint="$(value fingerprint)"
deps_fingerprint="$(value deps_fingerprint)"
check "the build's unit, by the base escaped" test "$(value build_unit)" == 'sherlockos-aur-build@claude\x2ddesktop.service'
check "the install's, for this user" \
    test "$(value install_unit)" == "sherlockos-aur@install-builder-claude\\x2ddesktop-$fingerprint.service"
check "the dependencies' unit" \
    test "$(value deps_unit)" == "sherlockos-aur@deps-builder-claude\\x2ddesktop-$deps_fingerprint.service"
check "the plan kept for the build and root" grep -qx "fingerprint=$fingerprint" "$cache/claude-desktop/plan"
aur_user plan claude-desktop
check "the same plan, the same fingerprint" test "$(value fingerprint)" == "$fingerprint"
aur_user plan yay-bin
check "a package without an update: refused" grep -qx 'refused=unknown' "$root/out"
aur_args=(plan claude-desktop)
as_user FAKE_NEWER=1
check "a partial upgrade: refused" grep -qx 'refused=outdated' "$root/out"
check "named" grep -qx 'newer=glibc' "$root/out"

# An AUR dependency: refused, or after its own update.
DEPS=libfoo commit libthing 1.1-1
record libthing libthing 1.1-1 alice
DEPS='libthing>=1.1' commit app2 2.0-1
record app2 app2 2.0-1 alice
printf '%s\n' 'claude-desktop 1.3-1' 'libthing 1.0-1' 'app2 1.0-1' >"$root/foreign"
chown -R builder:builder "$root"
age
check_aur --now
aur_user plan libthing
check "a dependency in the AUR, not installed: refused" grep -qx 'refused=aur-dependency' "$root/out"
check "named" grep -qx 'dependency=libfoo' "$root/out"
aur_user plan app2
check "a dependency of the AUR with an update: that one first" grep -qx 'refused=aur-first' "$root/out"
check "named by its base" grep -qx 'first=libthing' "$root/out"
printf '%s\n' 'claude-desktop 1.3-1' >"$root/foreign"
aur_user plan claude-desktop
check "planned again" test "$(value fingerprint)" == "$fingerprint"

# Root: the dependencies, by the fingerprint shown.
instance="deps-builder-claude\\x2ddesktop-$deps_fingerprint"
: >"$root/calls"
as_root unit 'deps-builder-claude\x2ddesktop-0123456789abcdef'
check "another fingerprint: refused" test "$status" == 1
check "said" run_state 'result=failed'
check "nothing installed" not called 'pacman -S --needed --asdeps --noconfirm -- electron33 nodejs'
as_root unit "deps-builder-claude-desktop-$deps_fingerprint"
check "a name not escaped: not an instance" test "$status" == 2
as_root unit "deps-nobody-claude\\x2ddesktop-$deps_fingerprint"
check "nobody, not a user of the machine: refused" test "$status" == 2
touch /var/lib/pacman/db.lck
as_root unit "$instance"
rm -f /var/lib/pacman/db.lck
check "pacman running: busy" test "$status" == 75
check "said busy" run_state 'reason=busy: another update or pacman is running'
as_root unit "$instance"
check "the dependencies installed" test "$status" == 0
check "with --asdeps, never -y" called 'pacman -S --needed --asdeps --noconfirm -- electron33 nodejs'
check "a snapshot before" grep -q '^snapper --no-dbus -c root create .*--type pre --description Before the dependencies of claude-desktop' "$root/calls"
check "and after" grep -q '^snapper --no-dbus -c root create .*--type post --pre-number 7' "$root/calls"
check "done" run_state 'result=done'
check "what came kept for after" test "$(sort "$root/system/aur/deps-claude-desktop" | tr '\n' ' ')" == 'electron33 nodejs '
as_root unit "$instance"
check "again: they are there, the plan differs" test "$status" == 1

# The build, as the user.
aur_user build claude-desktop
check "built" test "$status" == 0
check "said built" build_state 'result=built'
check "its file" build_state 'files=claude-desktop-2.0-1-x86_64.pkg.tar.zst'
check "makepkg --cleanbuild, nothing installed by it" grep -qx 'args=--cleanbuild --noconfirm --noprogressbar --nocolor' "$root/makepkg"
check "in the base's folder" grep -qx "PWD=$cache/claude-desktop/src" "$root/makepkg"
check "its home there" grep -qx "HOME=$cache/claude-desktop/home" "$root/makepkg"
check "its packages there" grep -qx "PKGDEST=$cache/claude-desktop/out" "$root/makepkg"
check "its keys there" grep -qx "GNUPGHOME=$cache/claude-desktop/gnupg" "$root/makepkg"
check "the commit's files, without git" test -f "$cache/claude-desktop/src/PKGBUILD" -a ! -e "$cache/claude-desktop/src/.git"
check "the commit planned" grep -qx 'pkgver=2.0' "$cache/claude-desktop/src/PKGBUILD"
cp "$cache/claude-desktop/plan" "$root/plan.good"
sed -i 's/^dep nodejs$/dep nodejs-evil/' "$cache/claude-desktop/plan"
aur_user build claude-desktop
check "a plan changed after: not built" test "$status" == 1
check "said" build_state 'reason=the plan cannot be read: plan it again'
cp "$root/plan.good" "$cache/claude-desktop/plan"
aur_args=(build claude-desktop)
as_user FAKE_MAKEPKG_FAILS=1
check "makepkg failing: failed" test "$status" == 1
check "at the build" build_state 'step=build'
check "where to read why" build_state 'reason=makepkg failed (4): see build.log'
check "makepkg's words kept" grep -q 'A failure occurred in build' "$cache/claude-desktop/build.log"
status=0
SHERLOCKOS_UPDATE_AUR="$repo/distro/update/sherlockos-update-aur" "$repo/distro/update/sherlockos-update" aur build claude-desktop \
    >/dev/null 2>&1 || status=$?
check "never as root" test "$status" == 2
KEYS=0123456789ABCDEF0123456789ABCDEF01234567 DEPS=electron33 MAKEDEPS=nodejs commit claude-desktop 2.0-2
record claude-desktop claude-desktop 2.0-2 alice
chown -R builder:builder "$root"
age
check_aur --now
aur_user plan claude-desktop
check "the recipe's key in the plan" grep -qx 'key 0123456789ABCDEF0123456789ABCDEF01234567' "$root/out"
aur_user build claude-desktop
check "a key that cannot be fetched: not built" test "$status" == 1
check "at the keys" build_state 'step=keys'
DEPS=electron33 MAKEDEPS=nodejs commit claude-desktop 2.0-3
record claude-desktop claude-desktop 2.0-3 alice
chown -R builder:builder "$root"
age
check_aur --now
aur_user plan claude-desktop
fingerprint="$(value fingerprint)"
aur_user build claude-desktop
check "built again" build_state 'result=built'

# Root: the install, by the fingerprint shown.
instance="install-builder-claude\\x2ddesktop-$fingerprint"
printf 'nodejs\n' >"$root/orphans"
: >"$root/calls"
as_root unit 'install-builder-claude\x2ddesktop-0123456789abcdef'
check "another fingerprint: not installed" test "$status" == 1
check "no pacman -U" not grep -q '^pacman -U' "$root/calls"
package="$cache/claude-desktop/out/claude-desktop-2.0-3-x86_64.pkg.tar.zst"
mv "$package" "$root/package"
ln -s /etc/shadow "$package"
as_root unit "$instance"
check "a link in place of the package: refused" test "$status" == 1
rm "$package"
# A package whose .PKGINFO says another version than its name.
work="$(mktemp -d)"
printf 'pkgname = claude-desktop\npkgver = 9.9-9\narch = x86_64\n' >"$work/.PKGINFO"
bsdtar --zstd -cf "$package" -C "$work" .PKGINFO
chown builder "$package"
as_root unit "$instance"
check "another version inside: refused" test "$status" == 1
check "said" grep -q 'is not claude-desktop 2.0-3 (x86_64) as planned' "$root/system/aur/run"
check "still nothing installed" not grep -q '^pacman -U' "$root/calls"
mv -f "$root/package" "$package"
printf 'extra claude-desktop 2.0-3 1\n' >>"$root/sync"
as_root unit "$instance"
check "a name of the repositories: refused" test "$status" == 1
sed -i '/ claude-desktop /d' "$root/sync"
printf '%s\n' 'other 1.0-1' >"$root/foreign"
as_root unit "$instance"
check "not an AUR package installed here: refused" test "$status" == 1
printf '%s\n' 'claude-desktop 1.3-1' >"$root/foreign"
as_root unit "$instance"
check "installed" test "$status" == 0
check "from root's copy" called "pacman -U --noconfirm -- $root/system/aur/stage/claude-desktop/claude-desktop-2.0-3-x86_64.pkg.tar.zst"
check "the version installed" grep -qx 'claude-desktop 2.0-3' "$root/foreign"
check "a snapshot before" grep -q '^snapper --no-dbus -c root create .*--type pre --description Before the AUR update of claude-desktop' "$root/calls"
check "and after" grep -q '^snapper --no-dbus -c root create .*--type post --pre-number 7 --description After the AUR update of claude-desktop' "$root/calls"
check "the makedepends nothing requires removed" called 'pacman -R --noconfirm -- nodejs'
check "the dependency kept" grep -qx 'electron33 33.2-1' "$root/native"
check "approved: the maintainer and the hosts" grep -qx 'claude-desktop alice downloads.example.org' "$root/system/aur/approved"
check "done" run_state 'result=done'
check "root's copy removed" test ! -e "$root/system/aur/stage/claude-desktop"
: >"$root/calls"
as_root unit "$instance"
check "again: already there, nothing done" test "$status" == 0
check "no pacman -U again" not grep -q '^pacman -U' "$root/calls"

# The polkit rule, as polkit runs it.
rules="$repo/distro/update/50-sherlockos-aur.rules"
cat >"$root/polkit.js" <<'JS'
const fs = require("fs");
const rules = [];
const polkit = { Result: { NO: "no", AUTH_ADMIN_KEEP: "auth_admin_keep", NOT_HANDLED: "not_handled", YES: "yes" },
    addRule: (f) => rules.push(f) };
eval(fs.readFileSync(process.argv[2], "utf8"));
const [id, unit, verb, user, local, active] = process.argv.slice(3);
const action = { id, lookup: (k) => ({ unit, verb })[k] };
const subject = { user, local: local == "yes", active: active == "yes", isInGroup: () => true };
let answer;
for (const rule of rules) { answer = rule(action, subject); if (answer !== undefined && answer !== "not_handled") break; }
console.log(answer === undefined ? "not_handled" : answer);
JS
polkit() {
    node "$root/polkit.js" "$rules" org.freedesktop.systemd1.manage-units "$@"
}
good='sherlockos-aur@install-dorian-claude\x2ddesktop-0123456789abcdef.service'
check "his own install: the password, kept" test "$(polkit "$good" start dorian yes yes)" == auth_admin_keep
check "his dependencies too" \
    test "$(polkit 'sherlockos-aur@deps-dorian-claude\x2ddesktop-0123456789abcdef.service' start dorian yes yes)" == auth_admin_keep
check "another user's: no" test "$(polkit "$good" start mallory yes yes)" == no
check "not active: no" test "$(polkit "$good" start dorian yes no)" == no
check "not local: no" test "$(polkit "$good" start dorian no yes)" == no
check "stopped: no" test "$(polkit "$good" stop dorian yes yes)" == no
check "another verb in the name: no" \
    test "$(polkit 'sherlockos-aur@build-dorian-claude\x2ddesktop-0123456789abcdef.service' start dorian yes yes)" == no
check "a name not escaped: no" \
    test "$(polkit 'sherlockos-aur@install-dorian-claude-desktop-0123456789abcdef.service' start dorian yes yes)" == no
check "another unit: not this rule's" test "$(polkit sherlockos-update-now.service start dorian yes yes)" == not_handled

# The build's sandbox, as its unit says it.
unit="$repo/distro/update/sherlockos-aur-build@.service"
for property in 'ProtectHome=tmpfs' 'BindPaths=%h/.cache/sherlockos/aur/%I' 'InaccessiblePaths=%t' 'ProtectSystem=strict' \
    'PrivateTmp=yes' 'NoNewPrivileges=yes' 'ExecStart=/usr/lib/sherlockos/sherlockos-update aur build %I'; do
    check "the build's unit: $property" grep -qxF "$property" "$unit"
done
check "the session's sockets not passed" grep -q '^UnsetEnvironment=.*DBUS_SESSION_BUS_ADDRESS' "$unit"
check "never another user: no User=" not grep -q '^User=' "$unit"
# ---------------------------------------------------------------------------------------------
# The automatic option (AU-04): root's run, the build by a user of no account (here the builder,
# as systemd would start sherlockos-aur-autobuild@ with DynamicUser), the user told.
cat >"$root/bin/systemctl" <<'STUB'
#!/usr/bin/env bash
printf 'systemctl %s\n' "$*" >>"$FAKE/calls"
[[ "$1" == start && "$2" == sherlockos-aur-autobuild@*.service ]] || exit 0
base="$(systemd-escape -u -- "${2#sherlockos-aur-autobuild@}")"
base="${base%.service}"
exec runuser -u builder -- env PATH="$PATH" FAKE="$FAKE" HOME=/nonexistent CACHE_DIRECTORY="$FAKE/autocache" \
    SHERLOCKOS_AUR_RECIPE="$FAKE/system/aur/auto/$base" SHERLOCKOS_UPDATE_AUR="$SHERLOCKOS_UPDATE_AUR" \
    FAKE_MAKEPKG_FAILS="${FAKE_MAKEPKG_FAILS:-}" SHERLOCKOS_AUR_KEYSERVER=hkp://127.0.0.1:1 \
    "$REPO/distro/update/sherlockos-update" aur autobuild "$base"
STUB
cat >"$root/bin/loginctl" <<'STUB'
#!/usr/bin/env bash
case "$1 $*" in
    list-sessions*) echo "1 1000 builder seat0" ;;
    *Name*) echo builder ;;
    *Type*) echo wayland ;;
    *Active*) echo yes ;;
esac
STUB
cat >"$root/bin/systemd-run" <<'STUB'
#!/usr/bin/env bash
printf '%s\n' "${*: -2}" >>"$FAKE/told"
STUB
chmod 755 "$root/bin/systemctl" "$root/bin/loginctl" "$root/bin/systemd-run"
install -d -o builder "$root/autocache"
as_auto() {
    status=0
    env PATH="$root/bin:$PATH" FAKE="$root" REPO="$repo" SHERLOCKOS_UPDATE_AUR="$repo/distro/update/sherlockos-update-aur" \
        SHERLOCKOS_UPDATE_APPS="$repo/distro/update/sherlockos-update-apps" SHERLOCKOS_UPDATE_STATE="$root/system" \
        SHERLOCKOS_UPDATE_CONF="$root/update.conf" SHERLOCKOS_AUR_AUTO_CACHE="$root/autocache" \
        SHERLOCKOS_AUR_RPC="http://127.0.0.1:$port/rpc/v5/info" SHERLOCKOS_AUR_GIT="file://$root/git" \
        SHERLOCKOS_UPDATE_NOTIFIER=notify SHERLOCKOS_LOCALE_CONF=/nonexistent \
        "$repo/distro/update/sherlockos-update" aur auto >"$root/out" 2>&1 || status=$?
}
auto_has() {
    grep -qxF -- "$1" "$root/system/aur/automatic"
}
told() {
    cat "$root/told" 2>/dev/null || true
}

# Off, as shipped: nothing asked.
cp "$repo/distro/update/update.conf" "$root/update.conf"
: >"$root/requests"
as_auto
check "off: nothing done" test "$status" == 0
check "said" grep -q 'the automatic option is off' "$root/out"
check "the AUR not asked" test "$(requests)" == 0
sed -i 's/^aur_auto=no$/aur_auto=yes/' "$root/update.conf"

# On: a new makedepends the system lacks waits for the user.
DEPS=electron33 MAKEDEPS=nodejs commit claude-desktop 2.1-1
record claude-desktop claude-desktop 2.1-1 alice
: >"$root/calls"
as_auto
check "on: the run ends well" test "$status" == 0
check "a new dependency: it waits" auto_has 'waiting base=claude-desktop version=2.1-1 reason=dependencies'
check "nothing built" not grep -q '^systemctl start sherlockos-aur-autobuild' "$root/calls"
check "the user told it waits" test "$(told)" == "aur-waiting 1"
as_auto
check "told once for the same list" test "$(told)" == "aur-waiting 1"

# The same maintainer, hosts and dependencies: built by the user of no account, installed.
DEPS=electron33 commit claude-desktop 2.1-2
record claude-desktop claude-desktop 2.1-2 alice
: >"$root/calls"
: >"$root/told"
as_auto
check "updated" auto_has 'updated base=claude-desktop version=2.1-2'
check "the version installed" grep -qx 'claude-desktop 2.1-2' "$root/foreign"
check "built by its unit" called 'systemctl start sherlockos-aur-autobuild@claude\x2ddesktop.service'
check "in its cache, from root's recipe" grep -q "^PWD=$root/autocache/claude-desktop/src$" "$root/makepkg"
check "makepkg --cleanbuild" grep -qx 'args=--cleanbuild --noconfirm --noprogressbar --nocolor' "$root/makepkg"
check "the build's package is the builder's, not root's" test "$(stat -c %U "$root"/autocache/claude-desktop/out/*.pkg.tar.zst)" == builder
check "installed from root's copy" called "pacman -U --noconfirm -- $root/system/aur/stage/claude-desktop/claude-desktop-2.1-2-x86_64.pkg.tar.zst"
check "between two snapshots" grep -q '^snapper --no-dbus -c root create .*--type pre --description Before the AUR update of claude-desktop' "$root/calls"
check "the user told it was updated" test "$(told)" == "aur-updated 1"
check "still approved" grep -qx 'claude-desktop alice downloads.example.org' "$root/system/aur/approved"
: >"$root/calls"
as_auto
check "again: nothing to do" not grep -q '^systemctl start' "$root/calls"

# What changed since the approval: each waits, said why.
commit claude-desktop 2.2-1
record claude-desktop claude-desktop 2.2-1 mallory
as_auto
check "another maintainer: it waits" auto_has 'waiting base=claude-desktop version=2.2-1 reason=maintainer'
record claude-desktop claude-desktop 2.2-1 alice 1765000000
as_auto
check "flagged out of date: it waits" auto_has 'waiting base=claude-desktop version=2.2-1 reason=flagged'
commit claude-desktop 2.2-1 evil.example.net
record claude-desktop claude-desktop 2.2-1 alice
as_auto
check "a new host: it waits" auto_has 'waiting base=claude-desktop version=2.2-1 reason=hosts'
check "nothing built for any" not grep -q '^systemctl start' "$root/calls"
check "never installed" grep -qx 'claude-desktop 2.1-2' "$root/foreign"
commit claude-desktop 2.2-2
record claude-desktop claude-desktop 2.2-2 alice
FAKE_MAKEPKG_FAILS=1 as_auto
check "a build that fails: it waits" auto_has 'waiting base=claude-desktop version=2.2-2 reason=build'
unset FAKE_MAKEPKG_FAILS
check "nothing installed" grep -qx 'claude-desktop 2.1-2' "$root/foreign"
# The automatic build's sandbox, as its unit says it.
unit="$repo/distro/update/sherlockos-aur-autobuild@.service"
for property in 'DynamicUser=yes' 'ProtectHome=yes' 'ProtectSystem=strict' 'PrivateTmp=yes' 'NoNewPrivileges=yes' \
    'BindReadOnlyPaths=/var/lib/sherlockos-update/aur/auto/%I:/run/sherlockos-aur-recipe' \
    'ExecStart=/usr/lib/sherlockos/sherlockos-update aur autobuild %I'; do
    check "the automatic build's unit: $property" grep -qxF "$property" "$unit"
done
aur_user autobuild claude-desktop
check "autobuild without the unit's cache: refused" test "$status" != 0
echo "test-aur: all passed"
