#!/bin/bash
# The user's journey (lot Q-110, docs/user-journey.md). Given by `just test-journey` through QEMU's
# fw_cfg to the system test-install installed, and run as root by its boot marker once the login
# screen is up. It goes where a user goes: the password typed on the login screen's keyboard (the
# bench presses the keys this script asks for on the serial port), the session's programs, the lock
# screen with a wrong then the right password, every application of the menu started as the
# launcher starts it, `claude` in ~/.local/bin, the user's folders and Evidence on Documents.
# Every failure is listed at the end, and one is enough for the boot marker to write no BOOT-OK.
set -u

# The account of distro/tests/install/erase.json, on the bench's disk only. The keys are QEMU's,
# named where they are on a QWERTY keyboard: these letters are at the same place on the AZERTY
# keyboard of the plan.
user=bench
full_name="Camille Martin"
password=(s h e r l o c k)
wrong=(b r o u i l l o n)
# Lines of session.log at the ERROR level that are expected in the virtual machine, as extended
# regular expressions, one per line (none yet).
expected_errors=''
# The session's own programs (their names cut to 15 characters, as the kernel keeps them), never
# stopped between two applications.
session_programs='^(compositor|bar|dock|notifications|launcher|sherlockos-apps|sherlockos-comp|sherlockd|Xwayland|systemd|dbus-daemon|dbus-broker|dbus-broker-lau)$'
# Lines that say a program of the desktop stopped or crashed (lot Q-305), as extended regular
# expressions, read in session.log, the journal of this boot and the output of the applications
# the journey started. The bar's watchdog of Q-300 stopped the bar every 30 s on every machine,
# and the journey passed: its windows came all the same.
stop_lines=(
    # The session (sherlockos-session's `keep`) started one of the programs it keeps again: the
    # bar, the dock, the notifications, the launcher, the applications view, Sherlock's services,
    # the polkit agent, the toolkits' theme...
    'session: .* stopped \(status [0-9]+\), started again'
    # ... or gave it up, after 5 stops within 60 s.
    'session: .* given up'
    # The compositor's watchdog stopped the bar (Q-300).
    'bar watchdog: .*stopped'
    # The compositor started the lock program again: it died, gave up its lock or did not lock in
    # time; or none could lock and the compositor shows its rescue.
    'next lock program'
    'lock: every lock program failed'
    # A Rust program panicked, a process was killed by a segfault, a core was dumped.
    'panicked at'
    'segfault at'
    'dumped core'
)
# Those of them that are expected in the virtual machine, as extended regular expressions, each
# with why (none yet).
expected_stops=()
# stops: the lines of its input that say a program stopped, but those expected.
stops() {
    local found
    found=$(sed 's/\x1b\[[0-9;]*m//g' | grep -E -f <(printf '%s\n' "${stop_lines[@]}"))
    if ((${#expected_stops[@]} > 0)); then
        found=$(grep -vE -f <(printf '%s\n' "${expected_stops[@]}") <<<"$found")
    fi
    [[ -z "$found" ]] || printf '%s\n' "$found"
}
# The check of `stops` on lines of the bench's logs (journey.sh runs it before the boot, and
# `just test-update`): the lines of run 49710700211 (the bar stopped every 30 s, Q-300) and others
# found, none of an ordinary journey.
if [[ "${1:-}" == --self-test ]]; then
    caught=$(stops <<'EOF'
journey: session.log: 2026-12-16T06:23:16.993198Z  WARN compositor::bar_watchdog: bar watchdog: the bar has shown nothing on a lit screen: stopped, the session starts it again pid=7391 seconds=16 surfaces=0
journey: session.log: session: /usr/lib/sherlockos/bar stopped (status 143), started again in 16 s
session: /usr/lib/sherlockos/dock stopped (status 0), started again in 1 s
session: /usr/lib/sherlockos/notifications stopped 5 times within 60 s (last status 101): given up
2026-12-16T06:23:16.993198Z  INFO compositor::lock: next lock program delay=1s attempts=1
2026-12-16T06:23:16.993198Z  WARN compositor::lock: lock: every lock program failed, the compositor shows the rescue
thread 'main' panicked at desktop/bar/src/main.rs:12:5:
[  612.345678] sherlockos kernel: dock[812]: segfault at 0 ip 000055d0 sp 00007ffd error 4 in dock[55d0+1000]
[  613.001234] sherlockos systemd-coredump[901]: Process 812 (dock) of user 1000 dumped core.
EOF
    )
    missed=$(stops <<'EOF'
journey: session.log: 2026-12-16T06:22:59.925361Z  INFO compositor::bar_watchdog: bar watchdog: the bar is watched pid=7391
journey: session.log: 2026-12-16T06:23:00.992746Z  INFO compositor::bar_watchdog: bar watchdog: the bar shows nothing on a lit screen, waiting pid=7391
2026-12-16T06:23:00.992746Z  INFO compositor::lock: lock program started program="/usr/lib/sherlockos/lock" pid=901
session: D-Bus session bus of its own
journey: the session's bar is not running
EOF
    )
    if (($(grep -c . <<<"$caught") != 9)) || [[ -n "$missed" ]]; then
        printf 'guest-journey: stops caught %s line(s) of 9:\n%s\nand wrongly:\n%s\n' \
            "$(grep -c . <<<"$caught")" "$caught" "$missed" >&2
        exit 1
    fi
    printf 'guest-journey: stops catches its 9 lines and none of the 5 ordinary ones\n'
    exit 0
fi
# --scan FILE...: the lines of these files (serial logs of the bench) that `stops` keeps.
if [[ "${1:-}" == --scan ]]; then
    shift
    cat -- "$@" | stops
    exit 0
fi

failures=()
say() {
    printf 'journey: %s\n' "$*"
}
fail() {
    failures+=("$*")
    say "FAILED: $*"
}
finish() {
    say "$SECONDS s in all"
    if [[ -f "${log:-}" ]]; then
        sed 's/\x1b\[[0-9;]*m//g' "$log" | tail -n 120 | sed 's/^/journey: session.log: /'
    fi
    if ((${#failures[@]} == 0)); then
        say "passed"
        exit 0
    fi
    say "${#failures[@]} failure(s):"
    for failure in "${failures[@]}"; do
        say "  - $failure"
    done
    exit 1
}
# The bench (distro/tests/boot.sh) reads these lines on the serial port: it presses the keys, or
# takes a screenshot of the virtual screen, journey-<name>.png in its output folder.
press() {
    printf 'sherlockos-bench: keys %s end\n' "$*"
    sleep $(($# / 3 + 3))
}
shot() {
    printf 'sherlockos-bench: screenshot journey-%s end\n' "$1"
    sleep 3
}

# The account, as the installer made it from the plan, and a stand-in of Claude Code where its
# installer puts it.
if ! account=$(getent passwd "$user"); then
    fail "no account $user"
    finish
fi
IFS=: read -r _ _ uid gid gecos home _ <<<"$account"
say "account $user, uid $uid, full name « ${gecos%%,*} », home $home"
[[ "${gecos%%,*}" == "$full_name" ]] || fail "the account's full name is « ${gecos%%,*} », not « $full_name »"
install -d -o "$uid" -g "$gid" -m 755 "$home/.local" "$home/.local/bin"
printf '#!/bin/sh\necho "claude: the bench'"'"'s stand-in"\n' >"$home/.local/bin/claude"
chown "$uid:$gid" "$home/.local/bin/claude"
chmod 755 "$home/.local/bin/claude"
log="$home/.local/state/sherlockos/session.log"

# The login screen, untouched since it started (the bench compares it with its screen after a key
# without effect, distro/tests/journey/visible.py); then the password typed, Enter, and the
# session's programs.
shot login
press shift
shot login-key
press "${password[@]}" ret
dock=""
for _ in $(seq 90); do
    dock=$(pgrep -u "$uid" -x dock | head -n 1)
    [[ -n "$dock" ]] && break
    sleep 1
done
if [[ -z "$dock" ]]; then
    fail "no session 90 s after the password typed on the login screen"
    shot login-failed
    journalctl -b -u greetd --no-pager -n 40 | sed 's/^/journey: greetd: /'
    finish
fi
# The arrival of the desktop, then whether its programs stayed.
sleep 10
for program in compositor bar dock notifications launcher; do
    pgrep -u "$uid" -x "$program" >/dev/null || fail "the session's $program is not running"
done
session=$(loginctl show-user "$user" -p Display --value 2>/dev/null)
say "session $session: $(loginctl show-session "$session" -p Type -p State -p Active 2>&1 | tr '\n' ' ')"
shot desktop

# The session's environment, the one the dock gives the applications it starts.
mapfile -d '' -t session_env <"/proc/$dock/environ"
env_of() {
    local variable
    for variable in "${session_env[@]}"; do
        [[ "$variable" == "$1="* ]] && printf '%s' "${variable#*=}"
    done
}
as_user() {
    (cd "$home" && setpriv --reuid="$uid" --regid="$gid" --init-groups env -i "${session_env[@]}" "$@")
}
say "session PATH $(env_of PATH)"

# The keyring (lot UX-04b). greetd's PAM service has the two optional lines of
# sherlockos-login-keyring, PAM read it without a complaint, and the password typed on the
# login screen opened the « login » keyring: it is there and unlocked, nothing was asked.
say "greetd's PAM service: $(/usr/lib/sherlockos/sherlockos-login-keyring status 2>&1)"
grep -v '^#' /etc/pam.d/greetd | grep . | sed 's/^/journey: pam: /'
[[ "$(/usr/lib/sherlockos/sherlockos-login-keyring status 2>&1)" == applied ]] ||
    fail "greetd's PAM service does not have the keyring's lines"
complaints=$(journalctl -b --no-pager -o cat _COMM=greetd 2>/dev/null |
    grep -E 'PAM (unable to|adding faulty module|bad jump)|\(greetd\) (illegal|no (module name|control flag)|unknown)' | head -n 8)
if [[ -n "$complaints" ]]; then
    fail "PAM complains about greetd's service"
    printf '%s\n' "$complaints" | sed 's/^/journey: pam: /'
fi
locked=""
for _ in $(seq 30); do
    locked=$(as_user busctl --user get-property org.freedesktop.secrets \
        /org/freedesktop/secrets/collection/login org.freedesktop.Secret.Collection Locked 2>&1)
    [[ "$locked" == "b false" ]] && break
    sleep 1
done
if [[ "$locked" == "b false" ]]; then
    say "the « login » keyring is open, without a question"
else
    fail "the « login » keyring is not open 30 s after the login: $locked"
    journalctl -b --no-pager -o cat _COMM=greetd | grep -i 'keyring\|pam' | tail -n 12 | sed 's/^/journey: greetd: /'
    journalctl -b --no-pager -o cat _COMM=gnome-keyring-d | tail -n 12 | sed 's/^/journey: keyring: /'
fi
say "keyring daemons: $(pgrep -a -x gnome-keyring-d | while read -r pid _; do printf '%s(%s) ' "$pid" "$(stat -c %U "/proc/$pid" 2>/dev/null)"; done)"

# Claude Code, found by Sherlock and by a terminal of the session.
claude=$(as_user sh -c 'command -v claude')
if [[ "$claude" == "$home/.local/bin/claude" ]]; then
    say "claude found: $(as_user claude)"
else
    fail "claude not found in the session's PATH ($(env_of PATH))"
fi

# The user's folders, which Evidence shows as favourites.
documents=""
if [[ -f "$home/.config/user-dirs.dirs" ]]; then
    while IFS='=' read -r name value; do
        [[ "$name" == XDG_*_DIR ]] || continue
        value=${value#\"}
        value=${value%\"}
        folder=${value/\$HOME/$home}
        say "$name $folder"
        [[ -d "$folder" ]] || fail "$name: $folder does not exist"
        [[ "$name" == XDG_DOCUMENTS_DIR ]] && documents=$folder
    done <"$home/.config/user-dirs.dirs"
    [[ -n "$documents" ]] || fail "no XDG_DOCUMENTS_DIR in ~/.config/user-dirs.dirs"
else
    fail "no ~/.config/user-dirs.dirs"
fi

# The lock screen: logind asks the session to lock, a wrong password is refused, the right one
# unlocks.
lines() {
    if [[ -f "$log" ]]; then wc -l <"$log"; else echo 0; fi
}
since() {
    tail -n +"$(($1 + 1))" "$log" 2>/dev/null | sed 's/\x1b\[[0-9;]*m//g'
}
wait_log() {
    local _
    for _ in $(seq "$3"); do
        since "$1" | grep -qE -- "$2" && return 0
        sleep 1
    done
    return 1
}
verdict='authentication: (authentication refused|too many tries|PAM unavailable.*|a check is still running)'
# Whether a process of the user reads one byte of the memory of the process $1, which is neither
# its parent nor its ancestor: what Wine and Proton's launchers and anti-cheats do.
reads_memory() {
    local start
    start=$(as_user head -n 1 "/proc/$1/maps" 2>/dev/null | cut -d - -f 1)
    as_user dd if="/proc/$1/mem" of=/dev/null bs=1 count=1 iflag=skip_bytes \
        skip=$((16#${start:-0})) status=none 2>/dev/null
}
# ptrace_scope at 0, and the programs that see the password closed to the user's processes (ADR
# 0023, lot Q-293): the lock screen, the compositor, the password sheet are not dumpable (their
# /proc files are root's), and a process of the user reads the memory of another, not of them.
memory_checks() {
    local scope program pid owner other
    scope=$(cat /proc/sys/kernel/yama/ptrace_scope 2>/dev/null)
    say "ptrace_scope ${scope:-unknown}"
    [[ "$scope" == 0 ]] || fail "kernel.yama.ptrace_scope is ${scope:-unknown}, not 0"
    for program in sherlockos-lock compositor sherlockos-auth; do
        pid=$(pgrep -u "$uid" -x "$program" | head -n 1)
        if [[ -z "$pid" ]]; then
            # The sheet gives up where polkit has no agent to take (docs/auth-agent.md).
            if [[ "$program" == sherlockos-auth ]]; then
                say "no $program running: its memory not checked"
            else
                fail "no $program running while locked"
            fi
            continue
        fi
        owner=$(stat -c %u "/proc/$pid/environ" 2>/dev/null)
        say "$program ($pid): /proc files of uid ${owner:-unknown}"
        [[ "$owner" == 0 ]] || fail "$program is dumpable: its memory is open to the user's processes"
        if reads_memory "$pid"; then
            fail "a process of the user read the memory of $program"
        fi
    done
    as_user setsid sleep 120 </dev/null >/dev/null 2>&1 &
    other=""
    for _ in $(seq 20); do
        other=$(pgrep -u "$uid" -x sleep | head -n 1)
        [[ -n "$other" ]] && break
        sleep 0.2
    done
    if [[ -n "$other" ]] && reads_memory "$other"; then
        say "a process of the user read the memory of another, not its descendant"
    else
        fail "a process of the user could not read the memory of another (${other:-none}): Wine needs it"
    fi
    [[ -z "$other" ]] || kill "$other" 2>/dev/null || true
}
mark=$(lines)
loginctl lock-session "$session" || fail "loginctl lock-session $session failed"
if wait_log "$mark" 'lock confirmed' 30; then
    sleep 3
    shot locked
    memory_checks
    # Space only brings the form; then the wrong password, and Enter.
    press spc
    mark=$(lines)
    press "${wrong[@]}" ret
    if wait_log "$mark" "$verdict" 30; then
        answer=$(since "$mark" | grep -oE -- "$verdict" | head -n 1)
        say "wrong password: $answer"
        [[ "$answer" == "authentication: authentication refused" ]] ||
            fail "the wrong password got « $answer », not « authentication: authentication refused »"
    else
        fail "no answer to the wrong password in session.log within 30 s"
    fi
    sleep 1
    shot lock-refused
    mark=$(lines)
    press "${password[@]}" ret
    if wait_log "$mark" 'session unlocked' 40; then
        say "the right password unlocked the session"
    else
        fail "the right password did not unlock the session: $(since "$mark" | grep -oE -- "$verdict" | tr '\n' ' ')"
    fi
    sleep 3
    shot unlocked
else
    fail "loginctl lock-session did not lock the session within 30 s"
    shot lock-failed
fi

# Sherlock's consent window, one round trip against the real compositor (lot Q-319): Sherlock asks
# to put a file of Documents in the trash, as Evidence's panel does, the window shows, Enter grants
# it, the file goes. The compositor is not dumpable (Q-293), and sherlockd, which named it by its
# /proc/<pid>/exe, refused every action « Action impossible » without asking anything.
consent_check() {
    local name=journey-consent.txt file out err proxy trashed
    # Sherlock's tool and its argument, by their French names.
    # check-language: allow-next-line
    local tool=mettre_a_la_corbeille argument=chemin
    if [[ -z "$documents" ]]; then
        fail "no Documents folder: Sherlock's consent window not tried"
        return
    fi
    file="$documents/$name"
    trashed="$home/.local/share/Trash/files/$name"
    printf 'consent\n' | as_user tee "$file" >/dev/null
    out=$(mktemp)
    err=$(mktemp)
    mark=$(lines)
    printf '%s\n' \
        '{"jsonrpc":"2.0","id":1,"method":"initialize","params":{"protocolVersion":"2025-06-18","capabilities":{},"clientInfo":{"name":"journey","version":"1"}}}' \
        "{\"jsonrpc\":\"2.0\",\"id\":2,\"method\":\"tools/call\",\"params\":{\"name\":\"$tool\",\"arguments\":{\"$argument\":\"$file\"}}}" |
        as_user timeout 120 /usr/lib/sherlockos/sherlockd --proxy >"$out" 2>"$err" &
    proxy=$!
    if wait_log "$mark" 'consent asked' 60; then
        sleep 2
        shot consent
        press ret
    else
        fail "Sherlock's consent window did not show within 60 s"
    fi
    wait "$proxy"
    say "sherlockd --proxy: $(grep '"id":2' "$out" | head -c 400)"
    if [[ ! -e "$file" && -f "$trashed" ]]; then
        say "Sherlock put $name in the trash once the window granted it"
    else
        fail "Sherlock's call through the consent window did not put $name in the trash"
        tail -n 8 "$err" | sed 's/\x1b\[[0-9;]*m//g; s/^/journey: sherlockd: /'
        since "$mark" | grep -E 'consent' | tail -n 5 | sed 's/^/journey: session.log: /'
    fi
    rm -f "$out" "$err"
}
consent_check

# The applications of the menu, started as the launcher and the dock start them (docs/launcher.md):
# their Exec with the session's environment, the field codes given the file or dropped, a terminal
# for Terminal=true. Each must show a window within 45 s, and a process of it must still live 5 s
# later; then it is stopped before the next one. The compositor writes « window shown app=<id> » in
# session.log when a window shows its first content.
key() {
    awk -v key="$2" '
        /^\[/ { inside = ($0 == "[Desktop Entry]") }
        inside && index($0, key "=") == 1 { print substr($0, length(key) + 2); exit }
    ' "$1"
}
command_of() {
    local exec=$1 file=${2:-} code
    exec=${exec//%%/$'\x01'}
    for code in f F u U; do
        exec=${exec//%$code/${file:+\'$file\'}}
    done
    for code in i c k d D n N v m; do
        exec=${exec//%$code/}
    done
    printf '%s' "${exec//$'\x01'/%}"
}
mkdir -p /run/journey
# start NAME COMMAND [APPLICATION]: starts COMMAND as the user and waits for the compositor to
# show a new window (of APPLICATION when given).
start() {
    local name=$1 command=$2 wanted=${3:-} mark waited shown
    mark=$(lines)
    pgrep -u "$uid" | sort >/run/journey/before
    as_user setsid sh -c "exec $command" >"/run/journey/$name.log" 2>&1 </dev/null &
    for waited in $(seq 45); do
        sleep 1
        shown=$(since "$mark" | grep -oE 'window shown app=[^[:space:]]*' |
            grep -E "app=${wanted:-.*}\$" | head -n 1)
        if [[ -n "$shown" ]]; then
            say "$name: $shown after $waited s"
            return 0
        fi
    done
    return 1
}
# waiting NAME: where each thread of the processes started since `start` waits, for a program
# that showed no window (lot Q-297): its name, the kernel function it sleeps in and its system
# call (7 is poll on x86_64), so that a program blocked on its own socket says so.
waiting() {
    local name=$1 pid task
    for pid in $(started); do
        for task in /proc/"$pid"/task/*; do
            say "$name: process $pid ($(cat /proc/"$pid"/comm 2>/dev/null)), thread $(cat "$task"/comm 2>/dev/null): waits in $(cat "$task"/wchan 2>/dev/null), system call $(cut -d' ' -f1 "$task"/syscall 2>/dev/null)"
        done
    done
}
# The processes started since `start`, the session's own programs aside.
started() {
    local pid
    for pid in $(pgrep -u "$uid" | sort | comm -13 /run/journey/before -); do
        grep -qE "$session_programs" "/proc/$pid/comm" 2>/dev/null || echo "$pid"
    done
}
stop() {
    local pids
    pids=$(started)
    [[ -n "$pids" ]] || return 0
    # shellcheck disable=SC2086 # one argument per process.
    kill -TERM $pids 2>/dev/null
    sleep 2
    pids=$(started)
    # shellcheck disable=SC2086
    [[ -z "$pids" ]] || kill -KILL $pids 2>/dev/null
}
# The menu's entries as the launcher reads them (mime-apps): the applications folder of each data
# folder of the session, the user's first, the first entry of an id kept.
applications=0
declare -A seen=()
entries=()
IFS=: read -ra folders <<<"$(env_of XDG_DATA_HOME):$home/.local/share:$(env_of XDG_DATA_DIRS)"
for folder in "${folders[@]}"; do
    for file in "$folder"/applications/*.desktop; do
        [[ -n "$folder" && -f "$file" && -z "${seen[${file##*/}]:-}" ]] || continue
        seen[${file##*/}]=1
        entries+=("$file")
    done
done
for file in "${entries[@]}"; do
    [[ "$(key "$file" Type)" == Application ]] || continue
    [[ "$(key "$file" NoDisplay)" == true || "$(key "$file" Hidden)" == true ]] && continue
    exec=$(key "$file" Exec)
    [[ -n "$exec" ]] || continue
    try=$(key "$file" TryExec)
    # shellcheck disable=SC2016 # $1 is for the user's shell.
    if [[ -n "$try" ]] && ! as_user sh -c 'command -v "$1"' sh "$try" >/dev/null; then
        say "$(basename "$file"): left out of the menu, TryExec $try is missing"
        continue
    fi
    name=$(basename "$file" .desktop | tr '[:upper:]' '[:lower:]' | tr -c 'a-z0-9\n-' '-')
    command=$(command_of "$exec")
    [[ "$(key "$file" Terminal)" == true ]] && command="sherlockos-terminal -e $command"
    applications=$((applications + 1))
    say "$name: $command"
    if start "$name" "$command"; then
        sleep 5
        [[ -n "$(started)" ]] || fail "$name: no process of it left 5 s after its window came"
        # A key without effect, so that the screens never go off for want of input.
        press shift
        shot "app-$name"
    else
        fail "$name: no window within 45 s ($command)"
        sed 's/^/journey: '"$name"': /' "/run/journey/$name.log" | tail -n 20
        waiting "$name"
        shot "app-$name"
    fi
    stop "$name"
done
say "$applications applications in the menu"
for program in compositor bar dock; do
    pgrep -u "$uid" -x "$program" >/dev/null || fail "the session's $program stopped while the applications ran"
done
((applications > 0)) || fail "no application in the menu"

# Evidence on Documents, given as the launcher gives a folder to it: the folder it watches is
# that one (inotify, docs/evidence.md), not the home folder it falls back to.
if [[ -n "$documents" && -f /usr/share/applications/evidence.desktop ]]; then
    command=$(command_of "$(key /usr/share/applications/evidence.desktop Exec)" "$documents")
    if start evidence-documents "$command" evidence; then
        inode=$(printf '%x' "$(stat -c %i "$documents")")
        shown=no
        for _ in $(seq 10); do
            for pid in $(pgrep -u "$uid" -x evidence); do
                grep -qs "^inotify .* ino:$inode " /proc/"$pid"/fdinfo/* && shown=yes
            done
            [[ "$shown" == yes ]] && break
            sleep 1
        done
        if [[ "$shown" == yes ]]; then
            say "Evidence shows $documents"
        else
            fail "Evidence does not show $documents"
        fi
        shot evidence-documents
    else
        fail "Evidence: no window on $documents within 45 s"
        sed 's/^/journey: evidence: /' /run/journey/evidence-documents.log | tail -n 20
        waiting evidence-documents
    fi
    stop evidence-documents
fi

# No program of the desktop stopped or crashed during the journey (lot Q-305): session.log (and
# what it moved aside beyond 5 MiB), the journal of this boot, the output of the applications
# started above, and the cores systemd-coredump kept since the boot.
stopped=0
report_stops() {
    local found
    found=$(stops)
    [[ -n "$found" ]] || return 0
    printf '%s\n' "$found" | sed "s/^/journey: stopped: $1: /"
    stopped=$((stopped + $(grep -c . <<<"$found")))
}
report_stops session.log < <(cat "$log.old" "$log" 2>/dev/null)
report_stops journal < <(journalctl -b --no-pager -o short-monotonic 2>/dev/null)
for output in /run/journey/*.log; do
    [[ -f "$output" ]] && report_stops "${output##*/}" <"$output"
done
if command -v coredumpctl >/dev/null; then
    cores=$(coredumpctl list --no-pager --no-legend --since="$(uptime -s)" 2>/dev/null)
    if [[ -n "$cores" ]]; then
        printf '%s\n' "$cores" | sed 's/^/journey: stopped: coredumpctl: /'
        stopped=$((stopped + $(grep -c . <<<"$cores")))
    fi
else
    say "no coredumpctl: the cores are looked for in the journal only"
fi
if ((stopped > 0)); then
    fail "$stopped line(s) say a program of the desktop stopped or crashed (journey: stopped: above)"
else
    say "no program of the desktop stopped or crashed"
fi

# The session's log: no error but those expected in a virtual machine.
if [[ -f "$log" ]]; then
    errors=$(sed 's/\x1b\[[0-9;]*m//g' "$log" | grep -E '(^|[[:space:]])ERROR[[:space:]]')
    if [[ -n "$expected_errors" ]]; then
        errors=$(grep -vE -f <(printf '%s\n' "$expected_errors") <<<"$errors")
    fi
    if [[ -n "$errors" ]]; then
        printf '%s\n' "$errors" | sed 's/^/journey: unexpected error: /'
        fail "$(grep -c . <<<"$errors") unexpected ERROR line(s) in session.log"
    fi
else
    fail "no $log"
fi
finish
