# shellcheck shell=bash
# wine-launcher.sh: what the helpers of the Windows launchers on Proton share (lot G-16,
# docs/games.md): sherlockos-ea-app sets the launcher's names and sources this file, from
# /usr/lib/sherlockos/gaming. Every game of SherlockOS runs on Proton: each launcher runs on
# GE-Proton through umu (umu-launcher), in a prefix of its own under ~/Games, as Star Citizen's
# RSI Launcher does (sherlockos-star-citizen, lot G-08).
#
#   <helper> install [--prefix DIR]              the prefix, then the launcher, from the
#                                                 publisher's installer, its signature checked
#   <helper> launch  [--prefix DIR] [-- ARG...]  the launcher, with its own arguments (an
#                                                 address it opens, its command line)
#   <helper> run     [--prefix DIR] -- EXE [ARG...]
#                                                 a program of the prefix (a game), EXE an
#                                                 absolute path inside its drive_c
#   <helper> open    [--prefix DIR]              install when missing, then launch
#   <helper> status  [--prefix DIR]              installed, installing, failed <reason>, absent
#
# The helper sets, before sourcing this file:
#   NAME           the helper's name (sherlockos-ea-app)
#   KEY            the launcher's word: its state file, its source of games, the mark its
#                  programs carry (SHERLOCKOS_LAUNCHER=<KEY>)
#   TITLE          its name, as its publisher writes it
#   PREFIX_NAME    its prefix's folder under ~/Games
#   GAMEID, STORE  for umu: the id of its fixes (umu's database has none for the launchers
#                  themselves, checked on 2026-12-14) and the store protonfixes reads its fixes from
#   INSTALLER_URL  the publisher's own address of its installer
#   INSTALLER_FILE its name in the cache
#   INSTALLER_ARGS its arguments (an array)
#   SIGNERS        the organizations allowed to sign it (an array, Authenticode's O=)
#   ROOTS          SHA-256 of roots trusted beside the system's (an array, may be empty)
#   LAUNCHER_EXE   the launcher's program, inside the prefix
#   SETTLE         seconds the installer may go on once the launcher is there
#   MIN_FREE_GIB   room asked where the prefix goes
#   DLL_OVERRIDES  optional: Wine's DLL overrides the launcher needs (WINEDLLOVERRIDES' form)
# and may define before_installer and after_installer, run around the installer, in the
# Proton environment.
#
# No root. umu downloads GE-Proton itself, checked against the release's sha512sum, and Steam's
# runtime it runs in. The publishers give no checksum of their installers: their Authenticode
# signature is checked instead (sherlockos-authenticode), as Windows checks it before running
# them. While it installs, the state is written whole in
# $XDG_DATA_HOME/sherlockos/games/<KEY>-install (`running <pid> <done> <total>`), which the Games
# interface reads for the tile of « Lanceurs »; the log goes to <KEY>-install.log beside it. An
# install that fails leaves `failed <reason>` (space, download, checksum, prepare, installer,
# missing, other); the next install writes over it, a success removes it.

readonly PROTON_DEFAULT=GE-Proton
readonly PROTON_MARK=.sherlockos-proton
readonly MARK=SHERLOCKOS_LAUNCHER
# Where the helpers' shared programs are; a test points it at the sources.
gaming_lib=${SHERLOCKOS_GAMING_LIB:-/usr/lib/sherlockos/gaming}

say() { printf '%s: %s\n' "$NAME" "$*" >&2; }
die() {
    say "$*"
    exit 1
}

xdg() {
    local value=$1 default=$2
    if [[ $value == /* ]]; then printf '%s\n' "$value"; else printf '%s\n' "$default"; fi
}
data_home=$(xdg "${XDG_DATA_HOME:-}" "$HOME/.local/share")
cache_home=$(xdg "${XDG_CACHE_HOME:-}" "$HOME/.cache")
state_dir="$data_home/sherlockos/games"
state_file="$state_dir/$KEY-install"
log_file="$state_dir/$KEY-install.log"
cache="$cache_home/sherlockos/$KEY"

launcher_installed() { [[ -f "$prefix/$LAUNCHER_EXE" ]]; }
# A process of the user carries this launcher's mark: its prefix's Wine runs.
prefix_busy() { grep -qsxz "$MARK=$KEY" /proc/[0-9]*/environ; }

# The state the Games interface reads, written whole.
progress() {
    mkdir -p "$state_dir"
    printf 'running %s %s %s\n' "$$" "$1" "$2" >"$state_file.tmp"
    mv -f "$state_file.tmp" "$state_file"
}
failed() {
    mkdir -p "$state_dir"
    printf 'failed %s\n' "$1" >"$state_file.tmp"
    mv -f "$state_file.tmp" "$state_file"
}
# fail REASON MESSAGE: the install stops, its reason left for the interface.
fail() {
    failed "$1"
    shift
    die "$*"
}
# The end of an install: its state goes when it succeeded; a failure not said yet is `other`.
install_ended() {
    local status=$1
    if ((status == 0)); then
        rm -f -- "$state_file"
    elif ! grep -qs '^failed ' "$state_file"; then
        failed other
    fi
}

# Whether FILE is the publisher's: its Authenticode signature, by one of SIGNERS.
signed() {
    local args=() signer root
    for signer in "${SIGNERS[@]}"; do args+=(--signer "$signer"); done
    for root in "${ROOTS[@]}"; do args+=(--root "$root"); done
    python3 -I "$gaming_lib/sherlockos-authenticode" "$1" "${args[@]}"
}

# The publisher's installer in the cache, downloaded unless one there is signed; its progress
# for the interface. Sets installer.
fetch_installer() {
    local part total have pid
    installer="$cache/$INSTALLER_FILE"
    part="$installer.part"
    mkdir -p "$cache"
    if [[ -f $installer ]] && signed "$installer" >/dev/null 2>&1; then
        say "already downloaded: $INSTALLER_FILE"
        return
    fi
    rm -f -- "$installer" "$part"
    total=$(curl --fail --location --silent --head --max-time 20 -- "$INSTALLER_URL" |
        tr -d '\r' | sed -nE 's/^[Cc]ontent-[Ll]ength: *([0-9]+)$/\1/p' | tail -n1) || true
    total=${total:-0}
    say "downloading $INSTALLER_FILE from $INSTALLER_URL…"
    progress 0 "$total"
    curl --fail --location --silent --show-error --retry 3 --output "$part" -- "$INSTALLER_URL" &
    pid=$!
    while kill -0 "$pid" 2>/dev/null; do
        have=$(stat -c %s -- "$part" 2>/dev/null || echo 0)
        progress "$((total > 0 && have > total ? total : have))" "$total"
        sleep 1
    done
    wait "$pid" || fail download "the download of $INSTALLER_URL failed"
    if ! signed "$part"; then
        rm -f -- "$part"
        fail checksum "$INSTALLER_FILE is not signed by ${SIGNERS[*]}: not run"
    fi
    mv -f -- "$part" "$installer"
    have=$(stat -c %s -- "$installer")
    progress "$have" "$((total > 0 ? total : have))"
}

# The graphics card of the launcher and of the games it starts, on a machine with a dedicated
# card (lot G-21, ADR 0068): the card of the Games interface's « Menu » (`card=` of
# $XDG_STATE_HOME/sherlockos/games-onboarding), « Automatique » otherwise (the integrated chip
# beside an NVIDIA card), its variables from `sherlockos-gpu-run --game`. That card alone is
# visible to DXVK: with two, a Chromium launcher (the EA app, Ubisoft Connect, Battle.net, the
# Rockstar Games Launcher) whose surface Wine refuses once tries every adapter again, without end,
# and stays white. Variables of a card already set (the user's) are left as they are.
card_env() {
    local menu=auto state_home line variable
    command -v sherlockos-gpu-run >/dev/null || return 0
    for variable in DXVK_FILTER_DEVICE_NAME VKD3D_FILTER_DEVICE_NAME MESA_VK_DEVICE_SELECT \
        __NV_PRIME_RENDER_OFFLOAD DRI_PRIME; do
        if [[ -n $(printenv -- "$variable") ]]; then return 0; fi
    done
    state_home=$(xdg "${XDG_STATE_HOME:-}" "$HOME/.local/state")
    while IFS= read -r line; do
        case $line in
        card=dedicated | card=integrated) menu=${line#card=} ;;
        esac
    done < <(cat -- "$state_home/sherlockos/games-onboarding" 2>/dev/null || true)
    while IFS= read -r line; do
        [[ $line =~ ^[A-Za-z_][A-Za-z0-9_]*=[^[:space:]]*$ ]] && export "${line?}"
    done < <(sherlockos-gpu-run --game "$menu" 2>/dev/null || true)
}

# The environment umu runs Proton in, for this prefix.
proton_env() {
    card_env
    export WINEPREFIX="$prefix"
    export GAMEID STORE
    export PROTONPATH="${PROTONPATH:-$PROTON_DEFAULT}"
    export WINEDEBUG=-all
    # No menu entries nor file associations of Windows programs in the desktop's; the
    # launcher's own overrides after.
    export WINEDLLOVERRIDES="winemenubuilder.exe=d${DLL_OVERRIDES:+;$DLL_OVERRIDES}"
    unset SDL_VIDEODRIVER
}

install() {
    local avail parent pid waited
    mkdir -p "$state_dir"
    exec 9>"$state_dir/$KEY-install.lock"
    flock -n 9 || die "an install is already under way"
    if launcher_installed; then
        say "$TITLE is already installed in $prefix"
        return
    fi
    trap 'install_ended $?' EXIT
    # Under way from now: a failure said by an install of before is not this one's.
    progress 0 0
    exec > >(tee -a "$log_file") 2>&1
    say "install of $TITLE in $prefix, $(date -Is)"
    for program in umu-run curl python3 openssl flock; do
        command -v "$program" >/dev/null ||
            fail missing "$program is missing (sherlockos-module-gaming; umu-run: umu-launcher)"
    done
    parent=$prefix
    while [[ ! -d $parent ]]; do parent=$(dirname -- "$parent"); done
    avail=$(df -B1G --output=avail -- "$parent" | tail -n1 | tr -d ' ')
    ((avail >= MIN_FREE_GIB)) ||
        fail space "only ${avail} GiB free where $prefix goes: $TITLE asks $MIN_FREE_GIB GiB"
    mkdir -p "$prefix"
    touch "$prefix/$PROTON_MARK"

    fetch_installer
    proton_env
    # umu's first run downloads GE-Proton and Steam's runtime (about 1 GB), then makes the prefix.
    say "preparing the prefix with $PROTONPATH: several minutes the first time…"
    umu-run reg add 'HKEY_CURRENT_USER\Software\Wine\FileOpenAssociations' \
        /v Enable /d N /f >/dev/null ||
        fail prepare "the prefix could not be prepared (umu-run)"
    if declare -F before_installer >/dev/null; then before_installer; fi
    say "installing $TITLE…"
    # In its own Proton session (Proton's `run` does not wait for the prefix's other programs):
    # some installers start the launcher once done, and never end.
    PROTON_VERB=run umu-run "$installer" "${INSTALLER_ARGS[@]}" &
    pid=$!
    while kill -0 "$pid" 2>/dev/null && ! launcher_installed; do sleep 2; done
    # The launcher is there: the installer may finish its own work a while.
    waited=0
    while kill -0 "$pid" 2>/dev/null && ((waited < SETTLE)); do
        sleep 2
        waited=$((waited + 2))
    done
    if declare -F after_installer >/dev/null; then after_installer; fi
    launcher_installed || fail installer "the installer of $TITLE ended without it"
    say "done. In $TITLE: sign in, then install the games there."
}

# The launcher with ARGS, its output in the prefix's log: Qt's and Chromium's web views under
# Wine cannot write to the journal's socket.
launch() {
    launcher_installed || die "$TITLE is not installed in $prefix"
    proton_env
    export "$MARK=$KEY"
    # The launcher running already: a second one hands it ARGS and leaves. Proton's default verb
    # would wait for the first one to end.
    if prefix_busy; then export PROTON_VERB=run; fi
    cd "$prefix" || exit
    exec umu-run "$prefix/$LAUNCHER_EXE" "$@" >>"$prefix/sherlockos-launch.log" 2>&1 </dev/null
}

# A program of the prefix, a game: never one outside its drive_c.
run() {
    local exe=${1:-} real
    shift || true
    launcher_installed || die "$TITLE is not installed in $prefix"
    [[ $exe == /* && ${exe,,} == *.exe && -f $exe ]] || die "not a program: $exe"
    real=$(realpath -e -- "$exe") || die "not a program: $exe"
    [[ $real == "$(realpath -e -- "$prefix")/drive_c/"* ]] ||
        die "$exe is not inside the prefix's drive_c"
    proton_env
    export "$MARK=$KEY"
    if prefix_busy; then export PROTON_VERB=run; fi
    cd "$(dirname -- "$real")" || exit
    exec umu-run "$real" "$@" >>"$prefix/sherlockos-launch.log" 2>&1 </dev/null
}

status() {
    if launcher_installed; then
        echo installed
    elif [[ -f $state_file ]] && grep -q '^running ' "$state_file" &&
        kill -0 "$(cut -d' ' -f2 "$state_file")" 2>/dev/null; then
        echo installing
    elif grep -qs '^failed ' "$state_file"; then
        head -n1 "$state_file"
    else
        echo absent
    fi
}

main() {
    local command=${1:-} given=""
    shift || true
    while (($#)); do
        case $1 in
        --prefix)
            [[ $# -ge 2 && $2 == /* ]] || die "--prefix takes an absolute folder"
            given=$2
            shift 2
            ;;
        --)
            shift
            break
            ;;
        *) die "unknown argument: $1" ;;
        esac
    done
    prefix=${given:-$HOME/Games/$PREFIX_NAME}
    case $command in
    install) install ;;
    launch) launch "$@" ;;
    run) run "$@" ;;
    open)
        launcher_installed || (install)
        launch
        ;;
    status) status ;;
    *)
        die "usage: $NAME install|open|status [--prefix DIR]," \
            "$NAME launch [--prefix DIR] [-- ARG...], $NAME run [--prefix DIR] -- EXE [ARG...]"
        ;;
    esac
}
