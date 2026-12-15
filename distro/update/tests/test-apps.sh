#!/usr/bin/env bash
# Tests the store's applications of sherlockos-update (sherlockos-update-apps, ADR 0065) on any
# machine: the functions of sherlockos-update they use (the lock, the snapshots, the language)
# and pacman, flatpak, snapper and systemctl stood in for, with the real descriptions of
# distro/modules. The names refused (options, patterns, paths); the plans of Arch and Flathub, their
# fingerprint and unit; the refusals (SherlockOS's, protected, the base's, a module's, required,
# a partial upgrade); an addition and a removal of each source with exactly their commands, a
# plan changed refused, Flathub's commit checked; the state; the unit's instance; the polkit rules.
# `just test-update`, and the `scripts` job of the CI.
set -euo pipefail

here="$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)"
# shellcheck source=distro/packages/tests/fake-repo.sh
. "$here/../../packages/tests/fake-repo.sh"
root="$(mktemp -d)"
trap 'rm -rf "$root"' EXIT
export FAKE="$root" SHERLOCKOS_MODULES="$here/../../modules"
mkdir -p "$root/bin"
not() {
    ! "$@" >/dev/null 2>&1
}

# pacman: the installed packages in $FAKE/installed ("name version size"), the system's databases in
# $FAKE/sync ("repo name version download installed-MiB depends,…"), the reverse dependencies in
# $FAKE/required ("name by…"); each call in $FAKE/calls.
cat >"$root/bin/pacman" <<'STUB'
#!/usr/bin/env bash
printf 'pacman %s\n' "$*" >>"$FAKE/calls"
op="$1"
names=()
after=no
for arg in "$@"; do
    if [[ "$after" == yes ]]; then names+=("$arg"); elif [[ "$arg" == -- ]]; then after=yes; fi
done
local_of() { awk -v n="$1" '$1 == n' "$FAKE/installed"; }
sync_of() { awk -v n="${1#*/}" -v r="${1%/*}" '$2 == n && ($1 == r || r == n)' "$FAKE/sync" | head -n 1; }
print=no
[[ " $* " == *" --print "* ]] && print=yes
case "$op" in
    -Q)
        status=0
        for name in "${names[@]}"; do
            line="$(local_of "$name")"
            [[ -n "$line" ]] && echo "${line% *}" || { echo "error: package '$name' was not found" >&2; status=1; }
        done
        exit "$status"
        ;;
    -Qi)
        [[ -n "$(local_of "${names[0]}")" ]] || exit 1
        by="$(awk -v n="${names[0]}" '$1 == n { $1 = ""; print substr($0, 2) }' "$FAKE/required")"
        printf 'Name            : %s\nRequired By     : %s\nOptional For    : None\n' "${names[0]}" "${by:-None}"
        ;;
    -Sl) [[ -s "$FAKE/sync" ]] ;;
    -Si)
        found=no
        for name in "${names[@]}"; do
            line="$(sync_of "$name")"
            [[ -n "$line" ]] || continue
            found=yes
            read -r repo n version _ isize _ <<<"$line"
            printf 'Repository      : %s\nName            : %s\nVersion         : %s\nInstalled Size  : %s MiB\n\n' \
                "$repo" "$n" "$version" "$isize"
        done
        [[ "$found" == yes ]]
        ;;
    -S)
        line="$(sync_of "${names[0]}")"
        [[ -n "$line" ]] || { echo "error: target not found: ${names[0]}" >&2; exit 1; }
        read -r repo n version download _ depends <<<"$line"
        if [[ "$print" == yes ]]; then
            for dep in ${depends//,/ }; do
                [[ -n "$(local_of "$dep")" && -z "${FAKE_NEWER:-}" ]] && continue
                read -r drepo dn dversion ddownload _ <<<"$(sync_of "$dep")"
                echo "$drepo $dn $dversion $ddownload"
            done
            echo "$repo $n $version $download"
        else
            [[ -z "${FAKE_PACMAN_FAILS:-}" ]] || exit 1
            for dep in ${depends//,/ }; do
                [[ -n "$(local_of "$dep")" ]] || echo "$dep 1.0 1000" >>"$FAKE/installed"
            done
            echo "$n $version 3000" >>"$FAKE/installed"
        fi
        ;;
    -Rs)
        line="$(local_of "${names[0]}")"
        if [[ "$print" == yes ]]; then
            echo "$line"
            awk -v n="${names[0]}" '$1 == n { for (i = 2; i <= NF; i++) print $i }' "$FAKE/orphans" |
                while read -r orphan; do local_of "$orphan"; done
        else
            sed -i "/^${names[0]} /d" "$FAKE/installed"
        fi
        ;;
    *) exit 2 ;;
esac
STUB

# flatpak: the system's installation in $FAKE/flatpaks ("ref commit size origin runtime"), Flathub in
# $FAKE/remote ("ref commit download installed runtime"), metadata in $FAKE/meta/<id>.
cat >"$root/bin/flatpak" <<'STUB'
#!/usr/bin/env bash
printf 'flatpak %s\n' "$*" >>"$FAKE/calls"
field() { awk -v r="$1" -v i="$2" '$1 == r { print $i }' "$3"; }
case "$1" in
    --default-arch) echo x86_64 ;;
    info)
        ref="${*: -1}"
        [[ -n "$(field "$ref" 1 "$FAKE/flatpaks")" ]] || { echo "error: $ref not installed" >&2; exit 1; }
        case "$3" in
            -c) field "$ref" 2 "$FAKE/flatpaks" ;;
            -s) echo "$(field "$ref" 3 "$FAKE/flatpaks") bytes" ;;
            -o) field "$ref" 4 "$FAKE/flatpaks" ;;
            --show-runtime) field "$ref" 5 "$FAKE/flatpaks" ;;
        esac
        ;;
    remote-info)
        ref="${*: -1}"
        [[ -z "${FAKE_OFFLINE:-}" ]] || { echo "error: Unable to load summary from remote flathub: Could not resolve hostname" >&2; exit 1; }
        [[ -n "$(field "$ref" 1 "$FAKE/remote")" ]] || { echo "error: No entry for $ref in remote 'flathub' summary flatpak cache" >&2; exit 1; }
        if [[ "$3" == -m ]]; then
            id="${ref#*/}"
            cat "$FAKE/meta/${id%%/*}" 2>/dev/null
            exit 0
        fi
        printf '\nAn application\n\n            ID: x\n           Ref: %s\n Download Size: %s\nInstalled Size: %s\n' \
            "$ref" "$(field "$ref" 3 "$FAKE/remote" | sed 's/_/\xc2\xa0/')" "$(field "$ref" 4 "$FAKE/remote" | sed 's/_/\xc2\xa0/')"
        runtime="$(field "$ref" 5 "$FAKE/remote")"
        [[ "$runtime" == - ]] || printf '       Runtime: %s\n' "$runtime"
        printf '\n        Commit: %s\n        Parent: -\n' "$(field "$ref" 2 "$FAKE/remote")"
        ;;
    list) awk '$1 ~ /^app\// { split($1, p, "/"); print p[2] "\t" $5 }' "$FAKE/flatpaks" ;;
    install)
        ref="${*: -1}"
        [[ -z "${FAKE_FLATPAK_FAILS:-}" ]] || exit 1
        commit="${FAKE_OTHER_COMMIT:-$(field "$ref" 2 "$FAKE/remote")}"
        echo "$ref $commit 1000 flathub $(field "$ref" 5 "$FAKE/remote")" >>"$FAKE/flatpaks"
        ;;
    uninstall)
        if [[ " $* " == *" --unused "* ]]; then
            used="$(awk '$1 ~ /^app\// { print "runtime/" $5 }' "$FAKE/flatpaks")"
            awk -v used="$used" '$1 ~ /^app\// || index(used, $1)' "$FAKE/flatpaks" >"$FAKE/flatpaks.new"
            mv "$FAKE/flatpaks.new" "$FAKE/flatpaks"
        else
            ref="${*: -1}"
            awk -v r="$ref" '$1 != r' "$FAKE/flatpaks" >"$FAKE/flatpaks.new"
            mv "$FAKE/flatpaks.new" "$FAKE/flatpaks"
        fi
        ;;
    *) exit 2 ;;
esac
STUB
# shellcheck disable=SC2016 # expanded by the stand-ins.
printf '#!/bin/sh\nprintf "snapper %%s\\n" "$*" >>"$FAKE/calls"\n' >"$root/bin/snapper"
# shellcheck disable=SC2016 # expanded by the stand-ins.
printf '#!/bin/sh\nprintf "systemctl %%s\\n" "$*" >>"$FAKE/calls"\n' >"$root/bin/systemctl"
chmod 755 "$root"/bin/*
export PATH="$root/bin:$PATH"

# apps ARGS...: the functions, with stand-ins of sherlockos-update's own, in a shell of their own,
# as sherlockos-update runs them (pipefail, LC_ALL=C).
# shellcheck disable=SC2317,SC2329 # The stand-ins are called by the applications' functions.
apps() {
    (
        export LC_ALL=C
        # shellcheck disable=SC2034 # read by the applications' functions.
        state="$FAKE/state"
        log() { printf '%s\n' "$*"; }
        take_lock() {
            printf 'lock\n' >>"$FAKE/calls"
            [[ -z "${FAKE_BUSY:-}" ]] || { log "busy: another update or pacman is running"; exit 75; }
        }
        snapshot() { printf 'snapshot %s\n' "$*" >>"$FAKE/calls"; echo 7; }
        system_says() { if [[ -n "${FAKE_ENGLISH:-}" ]]; then printf '%s' "$1"; else printf '%s' "$2"; fi; }
        # shellcheck source=distro/update/sherlockos-update-apps
        . "$here/../sherlockos-update-apps"
        "$@"
    )
}
# plan VERB APP: the plan as a user would ask it, in $root/out.
plan() {
    apps app_main plan "$@" >"$root/out" 2>"$root/err"
}
fingerprint() {
    sed -n 's/^fingerprint=//p' "$root/out"
}
fresh() {
    printf '%s\n' 'glibc 2.42-1 40000' 'base 3-2 0' 'sherlockos-base 1.0-1 0' 'sherlockos-module-creation 1.0-1 0' \
        'gtk3 3.24-1 9000' 'gimp 3.0-1 90000' 'babl 0.1-1 800' 'nano 8.0-1 2000' >"$root/installed"
    printf '%s\n' 'core glibc 2.42-1 9000 40 -' 'extra gtk3 3.24-1 3000 9 glibc' 'extra babl 0.1-1 300 1 glibc' \
        'extra gimp 3.0-1 30000 90 gtk3,babl' 'extra krita 5.2-1 50000 120 gtk3,libkrita' 'extra libkrita 5.2-1 2000 4 glibc' \
        'extra nano 8.0-1 1000 2 glibc' 'extra inkscape 1.4-1 40000 100 gtk3' 'sherlockos sherlockos-hello 1.0-1 10 1 -' \
        'extra gimp-help 3.0-1 5000 50 -' >"$root/sync"
    printf '%s\n' 'glibc base gtk3 babl' 'nano sherlockos-base' 'gimp sherlockos-module-creation' \
        'gtk3 gimp inkscape' 'babl gimp' 'inkscape' 'sherlockos-base' >"$root/required"
    printf '%s\n' 'inkscape' >"$root/orphans"
    : >"$root/flatpaks"
    # Sizes as flatpak prints them, a « _ » for their no-break space.
    printf '%s\n' "app/org.gimp.GIMP/x86_64/stable $(printf 'a%.0s' {1..64}) 102.6_MB 268.8_MB org.gnome.Platform/x86_64/51" \
        "runtime/org.gnome.Platform/x86_64/51 $(printf 'b%.0s' {1..64}) 435.0_MB 1.1_GB -" \
        "runtime/org.gnome.Platform.Locale/x86_64/51 $(printf 'c%.0s' {1..64}) 20_MB 300_MB -" \
        "runtime/org.gimp.GIMP.Codecs/x86_64/stable $(printf 'd%.0s' {1..64}) 1_MB 2_MB -" \
        "app/com.wps.Office/x86_64/stable $(printf 'e%.0s' {1..64}) 1_MB 2_MB org.gnome.Platform/x86_64/51" >"$root/remote"
    mkdir -p "$root/meta"
    printf '%s\n' '[Application]' 'name=org.gimp.GIMP' '[Extension org.gimp.GIMP.Codecs]' 'directory=codecs' \
        '[Extension org.gimp.GIMP.Plugin]' 'subdirectories=true' '[Extension org.gimp.GIMP.Manual]' 'no-autodownload=true' \
        >"$root/meta/org.gimp.GIMP"
    printf '%s\n' '[Runtime]' 'name=org.gnome.Platform' '[Extension org.gnome.Platform.Locale]' 'directory=share/runtime/locale' \
        '[Extension org.freedesktop.Platform.GL]' 'versions=24.08;1.4' 'subdirectories=true' \
        '[Extension org.gnome.Platform.Missing]' 'directory=x' >"$root/meta/org.gnome.Platform"
    : >"$root/calls"
    rm -rf "$root/state"
    unset FAKE_NEWER FAKE_PACMAN_FAILS FAKE_OFFLINE FAKE_OTHER_COMMIT FAKE_FLATPAK_FAILS FAKE_BUSY
}
# in_order PATTERN...: the first call matching each comes after the one before.
in_order() {
    local pattern line last=0
    for pattern in "$@"; do
        line="$(grep -n -m 1 -E -- "$pattern" "$root/calls" | cut -d: -f1)"
        [[ -n "$line" && "$line" -gt "$last" ]] || return 1
        last="$line"
    done
}
called() {
    grep -qxF -- "$1" "$root/calls"
}
out() {
    grep -qxF -- "$1" "$root/out"
}
app_state() {
    grep -qx -- "$1" "$root/state/app"
}

# Through sherlockos-update itself, as a client runs it.
fresh
SHERLOCKOS_UPDATE_APPS="$here/../sherlockos-update-apps" SHERLOCKOS_UPDATE_STATE="$root/state" \
    "$here/../sherlockos-update" app plan add arch:krita >"$root/out"
check "sherlockos-update app plan: the plan" out 'install krita 5.2-1 50000'
check "with its unit" grep -qE '^unit=sherlockos-app@add-arch:krita-[0-9a-f]{16}\.service$' "$root/out"
check "a usage refused: status 2" test "$(SHERLOCKOS_UPDATE_APPS="$here/../sherlockos-update-apps" \
    "$here/../sherlockos-update" app plan add arch:-Syu >/dev/null 2>&1; echo $?)" == 2

# The names: arch:<package> and flathub:<id>, nothing else, never an option, a pattern or a path.
fresh
for bad in 'arch:-Syu' 'arch:--config=/tmp/x' 'arch:gimp*' 'arch:extra/gimp' 'arch:GIMP' 'arch:' 'arch:a b' \
    'flathub:../x' 'flathub:org.gimp' 'flathub:org/gimp/GIMP' 'flathub:-org.gimp.GIMP' 'flathub:org.gimp-x.GIMP' \
    'sherlockos:sherlockos-hello' 'aur:yay' 'gimp' "arch:$(printf 'a%.0s' {1..129})" \
    "flathub:org.example.$(printf 'a-%.0s' {1..60})"; do
    check "refused as a name: $bad" not apps app_main plan add "$bad"
done
check "and nothing asked of pacman nor flatpak" test ! -s "$root/calls"
check "a verb not known: refused" not apps app_main plan install arch:gimp
check "a fingerprint not 16 digits: refused" not apps app_main add arch:inkscape 0123
check "an option as fingerprint: refused" not apps app_main add arch:inkscape --noconfirm

# The plan of an Arch package: what pacman prints on the system's databases, never refreshed.
fresh
plan add arch:krita
check "an Arch addition: its pacman command, after --, never -y" \
    called "pacman -S --needed --noconfirm --print --print-format %r %n %v %s -- extra/krita"
check "no refresh" not grep -qE 'pacman -S[a-z]*y' "$root/calls"
check "its packages, dependencies first" out 'install libkrita 5.2-1 2000'
check "and the application" out 'install krita 5.2-1 50000'
check "the download" out 'download=52000'
check "the installed size, from -Si" out "disk=$((124 * 1048576))"
check "the network needed" out 'network=yes'
check "the repository" out 'repository=extra'
check "a fingerprint of 16 digits" grep -qE '^fingerprint=[0-9a-f]{16}$' "$root/out"
check "its unit" out "unit=sherlockos-app@add-arch:krita-$(fingerprint).service"
first="$(fingerprint)"
plan add arch:krita
check "the same plan, the same fingerprint" test "$(fingerprint)" == "$first"
# pacman's cache changes the download, not the plan.
sed -i 's/^extra libkrita 5.2-1 2000/extra libkrita 5.2-1 0/' "$root/sync"
plan add arch:krita
check "a package in the cache: the same fingerprint" test "$(fingerprint)" == "$first"
sed -i 's/^extra krita 5.2-1 50000/extra krita 5.2-1 0/' "$root/sync"
plan add arch:krita
check "everything in the cache: no network" out 'network=no'
sed -i 's/^extra krita 5.2-1 0/extra krita 5.2-2 0/' "$root/sync"
plan add arch:krita
check "another version: another fingerprint" test "$(fingerprint)" != "$first"

fresh
plan add arch:nano
check "installed already: nothing to do" out 'installed=yes'
check "no fingerprint then" not grep -q '^fingerprint=' "$root/out"
plan add arch:sherlockos-hello
check "a package of SherlockOS: refused" out 'refused=sherlockos'
plan add arch:photoshop
check "a name Arch does not have (a group, a provider): refused" out 'refused=unknown'
check "never given to -S" not grep -q -- '-S --needed' "$root/calls"
FAKE_NEWER=1 plan add arch:inkscape
check "a dependency installed in another version: refused, a partial upgrade" out 'refused=outdated'
check "said which" out 'newer=gtk3'
check "and no fingerprint" not grep -q '^fingerprint=' "$root/out"
: >"$root/sync"
not plan add arch:krita
check "no databases: said so" grep -q 'databases are not synced' "$root/err"

# The plan of an Arch removal: -Rs --print, never -c nor -n; what may not be removed, refused.
fresh
echo 'inkscape 1.4-1 100000' >>"$root/installed"
echo 'potrace 1.16-1 300' >>"$root/installed"
echo 'inkscape potrace' >"$root/orphans"
plan remove arch:inkscape
check "an Arch removal: -Rs --print" called "pacman -Rs --noconfirm --print --print-format %n %v %s -- inkscape"
check "never -c nor -n" not grep -qE 'pacman -R[a-z]*[cn]' "$root/calls"
check "what goes" out 'remove inkscape 1.4-1 100000'
check "with what it alone brought" out 'remove potrace 1.16-1 300'
check "the space freed" out 'freed=100300'
check "the data kept" out 'keep home'
check "no network" out 'network=no'
check "its unit" out "unit=sherlockos-app@remove-arch:inkscape-$(fingerprint).service"
plan remove arch:glibc
check "a protected package: refused" out 'refused=protected'
plan remove arch:nano
check "a package of the base: refused" out 'refused=base'
plan remove arch:gimp
check "a package of a module: refused" out 'refused=module'
check "said which" out 'module=creation'
plan remove arch:babl
check "a package another requires: refused" out 'refused=required'
check "said by which" out 'required-by=gimp'
plan remove arch:krita
check "not installed: nothing to do" out 'installed=no'
echo 'sherlockos-hello 1.0-1 10' >>"$root/installed"
plan remove arch:sherlockos-hello
check "a package of SherlockOS: refused" out 'refused=sherlockos'
echo 'inkscape glibc' >"$root/orphans"
plan remove arch:inkscape
check "a protected package among the dependencies going: refused" out 'refused=protected'

# The plan of a Flathub application: the reference, its commit, its runtime and extensions.
fresh
plan add flathub:org.gimp.GIMP
check "Flathub's information, for the system" called 'flatpak remote-info --system flathub app/org.gimp.GIMP/x86_64/stable'
check "the reference, its commit, Flathub's sizes" \
    out "install-ref app/org.gimp.GIMP/x86_64/stable $(printf 'a%.0s' {1..64}) 102600000 268800000"
check "its runtime" grep -q '^install-ref runtime/org.gnome.Platform/x86_64/51 b' "$root/out"
check "the runtime's extensions it pulls" grep -q '^install-ref runtime/org.gnome.Platform.Locale/x86_64/51 c' "$root/out"
check "the application's" grep -q '^install-ref runtime/org.gimp.GIMP.Codecs/x86_64/stable d' "$root/out"
check "not those flatpak finds by itself, nor those not downloaded" not grep -qE 'Plugin|Manual|GL|Missing' "$root/out"
check "the download" out "download=$((102600000 + 435000000 + 20000000 + 1000000))"
check "the network needed" out 'network=yes'
check "its unit" out "unit=sherlockos-app@add-flathub:org.gimp.GIMP-$(fingerprint).service"
check "nothing installed by a plan" not grep -qE 'flatpak (install|uninstall)' "$root/calls"
first="$(fingerprint)"
echo "runtime/org.gnome.Platform/x86_64/51 $(printf 'b%.0s' {1..64}) 1000 flathub -" >>"$root/flatpaks"
plan add flathub:org.gimp.GIMP
check "the runtime there: not pulled" not grep -q '^install-ref runtime/org.gnome.Platform/' "$root/out"
check "another fingerprint" test "$(fingerprint)" != "$first"
plan add flathub:org.example.Nothing
check "an application Flathub does not have: refused" out 'refused=unknown'
FAKE_OFFLINE=1 plan add flathub:org.gimp.GIMP || true
check "offline: said so, no plan" grep -q '^error: Flathub cannot be reached' "$root/err"
plan add flathub:com.wps.Office
check "an option of a module: refused, the module's" out 'refused=module'
check "said which" out 'module=office-wps'
check "never through Flathub's information" not called 'flatpak remote-info --system flathub app/com.wps.Office/x86_64/stable'

fresh
printf '%s\n' "app/org.gimp.GIMP/x86_64/stable $(printf 'a%.0s' {1..64}) 268800000 flathub org.gnome.Platform/x86_64/51" \
    "runtime/org.gnome.Platform/x86_64/51 $(printf 'b%.0s' {1..64}) 1100000000 flathub -" >"$root/flatpaks"
plan remove flathub:org.gimp.GIMP
check "a Flathub removal: the reference" out "remove-ref app/org.gimp.GIMP/x86_64/stable $(printf 'a%.0s' {1..64}) 268800000"
check "its runtime, used by no other" grep -q '^remove-ref runtime/org.gnome.Platform/x86_64/51 ' "$root/out"
check "the data kept" out 'keep ~/.var/app/org.gimp.GIMP'
check "no network" out 'network=no'
echo "app/org.gnome.Maps/x86_64/stable $(printf 'f%.0s' {1..64}) 1000 flathub org.gnome.Platform/x86_64/51" >>"$root/flatpaks"
plan remove flathub:org.gimp.GIMP
check "a runtime another application uses: kept" not grep -q '^remove-ref runtime/' "$root/out"
sed -i 's/ flathub org.gnome.Platform\/x86_64\/51$/ my-remote org.gnome.Platform\/x86_64\/51/' "$root/flatpaks"
plan remove flathub:org.gnome.Maps
check "from a remote the user added: refused" out 'refused=unknown'

# Applied: as root, the plan made again under the lock, between snapshots, exactly these commands.
fresh
plan add arch:krita
given="$(fingerprint)"
: >"$root/calls"
apps eval "app_source=arch app_id=krita app_action=add app_name=arch:krita app_fingerprint=$given; app_apply add $given" >/dev/null
check "the lock first" test "$(head -n 1 "$root/calls")" == lock
# check-language: allow-next-line
check "a snapshot before, named" called "snapshot --type pre --description Avant l'installation de krita"
check "exactly pacman -S --needed --noconfirm of the plan, after --" \
    called 'pacman -S --needed --noconfirm -- extra/krita'
# check-language: allow-next-line
check "a snapshot after" called "snapshot --type post --pre-number 7 --description Après l'installation de krita"
check "installed" grep -q '^krita ' "$root/installed"
check "its state: done" app_state 'result=done'
check "the application in the state" app_state 'app=arch:krita'
check "its fingerprint" app_state "fingerprint=$given"
check "readable by everyone" test "$(stat -c %a "$root/state/app")" == 644
check "the order: lock, plan, snapshot, transaction, snapshot" in_order '^lock$' '^pacman -S --needed --noconfirm --print' \
    '^snapshot --type pre' '^pacman -S --needed --noconfirm -- ' '^snapshot --type post'

# The same through the unit's instance, and through app_main.
fresh
plan remove arch:nano
check "the base: refused before any unit" out 'refused=base'
fresh
echo 'inkscape 1.4-1 100000' >>"$root/installed"
plan remove arch:inkscape
given="$(fingerprint)"
: >"$root/calls"
apps eval "app_instance remove-arch:inkscape-$given && app_source=arch app_id=inkscape app_action=remove app_name=arch:inkscape app_fingerprint=$given app_apply remove $given" >/dev/null
check "a removal: exactly pacman -Rs --noconfirm, after --" called 'pacman -Rs --noconfirm -- inkscape'
check "never -c nor -n" not grep -qE 'pacman -R[a-z]*[cn]' "$root/calls"
# check-language: allow-next-line
check "between two snapshots" called "snapshot --type pre --description Avant la suppression de inkscape"
check "removed" not grep -q '^inkscape ' "$root/installed"
check "its state: done" app_state 'result=done'

# A plan changed between the sheet and the password: refused, nothing done.
fresh
plan add arch:krita
given="$(fingerprint)"
sed -i 's/^extra krita 5.2-1/extra krita 5.3-1/' "$root/sync"
: >"$root/calls"
apps eval "app_source=arch app_id=krita app_action=add app_name=arch:krita app_fingerprint=$given; app_apply add $given" >/dev/null 2>&1 || true
check "a plan changed: refused" app_state 'result=failed'
check "said so" grep -q '^reason=the plan changed since it was shown' "$root/state/app"
check "no snapshot, no transaction" not grep -qE '^snapshot|pacman -S --needed --noconfirm --( |$)' "$root/calls"

fresh
FAKE_BUSY=1 apps eval "app_source=arch app_id=krita app_action=add app_name=arch:krita app_fingerprint=0123456789abcdef; trap app_exit EXIT; app_apply add 0123456789abcdef" >/dev/null 2>&1 || true
check "another update running: refused, said busy" grep -q '^reason=busy' "$root/state/app"
check "nothing planned nor changed" not grep -q '^pacman' "$root/calls"

fresh
plan add arch:krita
given="$(fingerprint)"
FAKE_PACMAN_FAILS=1 apps eval "app_source=arch app_id=krita app_action=add app_name=arch:krita app_fingerprint=$given; app_apply add $given" >/dev/null 2>&1 || true
check "pacman failing: said, with the snapshot" grep -q '^reason=pacman failed: the system can go back to snapshot 7' "$root/state/app"
check "the snapshot in the state" app_state 'snapshot=7'

# Flathub: installed for the system, the commit checked.
fresh
plan add flathub:org.gimp.GIMP
given="$(fingerprint)"
: >"$root/calls"
FAKE_ENGLISH=1 apps eval "app_source=flathub app_id=org.gimp.GIMP app_action=add app_name=flathub:org.gimp.GIMP app_fingerprint=$given; app_apply add $given" >/dev/null
check "a snapshot before, in the system's language" \
    called 'snapshot --type single --description Before installing org.gimp.GIMP'
check "exactly flatpak install --system --noninteractive flathub <ref>" \
    called 'flatpak install --system --noninteractive flathub app/org.gimp.GIMP/x86_64/stable'
check "the commit installed read" called 'flatpak info --system -c app/org.gimp.GIMP/x86_64/stable'
check "its state: done" app_state 'result=done'
fresh
plan add flathub:org.gimp.GIMP
given="$(fingerprint)"
: >"$root/calls"
FAKE_OTHER_COMMIT="$(printf '9%.0s' {1..64})" apps eval "app_source=flathub app_id=org.gimp.GIMP app_action=add app_name=flathub:org.gimp.GIMP app_fingerprint=$given; app_apply add $given" >/dev/null 2>&1 || true
check "another commit than planned: failed" grep -q '^reason=Flathub gave another commit' "$root/state/app"
check "and taken away" called 'flatpak uninstall --system --noninteractive app/org.gimp.GIMP/x86_64/stable'
check "nothing left of it" not grep -q '^app/org.gimp.GIMP/' "$root/flatpaks"

fresh
printf '%s\n' "app/org.gimp.GIMP/x86_64/stable $(printf 'a%.0s' {1..64}) 268800000 flathub org.gnome.Platform/x86_64/51" \
    "runtime/org.gnome.Platform/x86_64/51 $(printf 'b%.0s' {1..64}) 1100000000 flathub -" >"$root/flatpaks"
plan remove flathub:org.gimp.GIMP
given="$(fingerprint)"
: >"$root/calls"
apps eval "app_source=flathub app_id=org.gimp.GIMP app_action=remove app_name=flathub:org.gimp.GIMP app_fingerprint=$given; app_apply remove $given" >/dev/null
check "a Flathub removal: exactly flatpak uninstall --system --noninteractive <ref>" \
    called 'flatpak uninstall --system --noninteractive app/org.gimp.GIMP/x86_64/stable'
check "then what is left unused" called 'flatpak uninstall --system --unused --noninteractive'
check "in that order" in_order '^flatpak uninstall --system --noninteractive app/' '^flatpak uninstall --system --unused'
check "after a snapshot" in_order '^snapshot --type single' '^flatpak uninstall'
check "nothing left" test ! -s "$root/flatpaks"
check "its state: done" app_state 'result=done'

# The unit's instance: the escape of systemd-escape, read back only when it is exact.
fresh
apps eval 'app_parse arch:python-foo+bar && app_unit add 0123456789abcdef' >"$root/out"
check "escaped as systemd-escape does" out 'sherlockos-app@add-arch:python\x2dfoo\x2bbar-0123456789abcdef.service'
if command -v systemd-escape >/dev/null; then
    check "the same as systemd-escape" test "$(systemd-escape 'arch:python-foo+bar')" == 'arch:python\x2dfoo\x2bbar'
fi
# shellcheck disable=SC2016 # expanded in the functions' shell.
apps eval 'app_instance "add-arch:python\x2dfoo\x2bbar-0123456789abcdef" && echo "$app_verb $app_source:$app_id $app_given"' >"$root/out"
check "the instance read back" out 'add arch:python-foo+bar 0123456789abcdef'
check "an instance with a dash of its own: refused" not apps app_instance 'add-arch:python-foo-0123456789abcdef'
check "an escape not systemd's: refused" not apps app_instance 'add-arch:gim\x70-0123456789abcdef'
check "an escaped option: refused" not apps app_instance 'add-arch:\x2dSyu-0123456789abcdef'
check "an escaped path: refused" not apps app_instance 'add-flathub:\x2e\x2e\x2fx-0123456789abcdef'
apps eval "app_parse flathub:org.example.$(printf 'a%.0s' {1..170}) && app_unit remove 0123456789abcdef" >"$root/out"
check "the longest name: a unit under systemd's 255 characters" test "$(wc -c <"$root/out")" -le 255
if [[ "$(id -u)" != 0 ]]; then
    check "an addition, not as root: refused" not apps app_main add arch:krita 0123456789abcdef
fi

# The polkit rules: the unit's name of the store's, the base's rule for Flatpak.
rules="$here/../50-sherlockos-app.rules"
pattern="$(sed -n 's|^.*if (/\(.*\)/\.test(action.lookup("unit")).*$|\1|p' "$rules")"
check "the rule's pattern read" test -n "$pattern"
for unit in 'sherlockos-app@add-arch:gimp-0123456789abcdef.service' \
    'sherlockos-app@remove-arch:python\x2dfoo\x2bbar-0123456789abcdef.service' \
    'sherlockos-app@add-flathub:org.gimp.GIMP-0123456789abcdef.service'; do
    check "the rule takes $unit" test "$([[ "$unit" =~ $pattern ]] && echo yes)" == yes
done
for unit in 'sherlockos-app@install-arch:gimp-0123456789abcdef.service' 'sherlockos-app@add-aur:yay-0123456789abcdef.service' \
    'sherlockos-app@add-arch:gimp-0123.service' 'sherlockos-app@add-arch:gimp-0123456789abcdef.service.d' \
    'sherlockos-app@add-arch:a/b-0123456789abcdef.service' 'sherlockos-app@add-arch:a-b-0123456789abcdef.service' \
    'sherlockos-module@add-office.service'; do
    check "the rule refuses $unit" test "$([[ "$unit" =~ $pattern ]] && echo yes)" != yes
done
# With a JavaScript engine, the rules themselves, as polkit runs them.
if command -v node >/dev/null; then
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
        node "$root/polkit.js" "$@"
    }
    manage=org.freedesktop.systemd1.manage-units
    good='sherlockos-app@add-flathub:org.gimp.GIMP-0123456789abcdef.service'
    check "the store's unit, the active local user: the password, kept" \
        test "$(polkit "$rules" "$manage" "$good" start dorian yes yes)" == auth_admin_keep
    check "not active: no" test "$(polkit "$rules" "$manage" "$good" start dorian yes no)" == no
    check "not local: no" test "$(polkit "$rules" "$manage" "$good" start dorian no yes)" == no
    check "stopped: no" test "$(polkit "$rules" "$manage" "$good" stop dorian yes yes)" == no
    check "another name of it: no" \
        test "$(polkit "$rules" "$manage" 'sherlockos-app@add-arch:a-b-0123456789abcdef.service' start dorian yes yes)" == no
    check "another unit: not this rule's" \
        test "$(polkit "$rules" "$manage" 'sherlockos-update-now.service' start dorian yes yes)" == not_handled
    flatpak_rules="$here/../../packages/sherlockos/flatpak/49-sherlockos-flatpak.rules"
    for action in app-install runtime-install app-uninstall runtime-uninstall modify-repo; do
        check "Flatpak's $action: the password, kept" \
            test "$(polkit "$flatpak_rules" "org.freedesktop.Flatpak.$action" - - dorian yes yes)" == auth_admin_keep
    done
    check "root is not asked" \
        test "$(polkit "$flatpak_rules" org.freedesktop.Flatpak.app-install - - root yes yes)" == not_handled
    check "the AppStream data refreshed: left to Arch's rule" \
        test "$(polkit "$flatpak_rules" org.freedesktop.Flatpak.appstream-update - - dorian yes yes)" == not_handled
else
    printf 'node not found: the polkit rules checked by their pattern only\n'
fi
check "the Flatpak rule read before Arch's" test "$(printf '%s\n' 49-sherlockos-flatpak.rules org.freedesktop.Flatpak.rules | LC_ALL=C sort | head -n 1)" == 49-sherlockos-flatpak.rules
checks_end
