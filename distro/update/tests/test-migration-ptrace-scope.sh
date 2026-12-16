#!/usr/bin/env bash
# Tests the migration 0018-ptrace-scope on a throwaway folder standing for /, systemd-sysctl stood
# in for: the copy of a development install removed from /etc/sysctl.d, a file the user wrote
# kept, the setting applied by its prefix only, run twice without harm, a failing systemd-sysctl
# said, never an error. `just test-update`, and the `scripts` job of the CI.
set -euo pipefail

here="$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)"
# shellcheck source=distro/packages/tests/fake-repo.sh
. "$here/../../packages/tests/fake-repo.sh"
migration="$here/../migrations/0018-ptrace-scope"
root="$(mktemp -d)"
trap 'rm -rf "$root"' EXIT
export SHERLOCKOS_ROOT="$root" FAKE_LOG="$root/calls"
mkdir -p "$root/bin" "$root/etc/sysctl.d" "$root/proc/sys/kernel/yama"
# A systemd-sysctl that writes the value of the package's file where the root's /proc stands.
cat >"$root/bin/systemd-sysctl" <<'STUB'
#!/bin/sh
printf 'systemd-sysctl %s\n' "$*" >>"$FAKE_LOG"
[ -z "${FAKE_SYSCTL_FAILS:-}" ] || exit 1
echo 0 >"$SHERLOCKOS_ROOT/proc/sys/kernel/yama/ptrace_scope"
STUB
chmod 755 "$root/bin/systemd-sysctl"
copy="$root/etc/sysctl.d/60-sherlockos-ptrace.conf"
value="$root/proc/sys/kernel/yama/ptrace_scope"

# The file `just install-session` copied before lot Q-293.
old_file() {
    cat >"$copy" <<'CONF'
# SherlockOS (lot D-25k, ADR 0023): a process may only trace its own descendants. A program of
# the user can then no longer read the memory of the lock screen, the login screen or the
# compositor, nor make them act. Arch's kernel leaves it at 0. Debuggers still start programs;
# attaching to a running one asks for root (or CAP_SYS_PTRACE).
kernel.yama.ptrace_scope = 1
CONF
}

old_file
echo 1 >"$value"
: >"$FAKE_LOG"
SHERLOCKOS_SYSCTL="$root/bin/systemd-sysctl" sh "$migration" >"$root/out"
check "the development install's copy removed" test ! -e "$copy"
check "and said" grep -q 'removed /etc/sysctl.d/60-sherlockos-ptrace.conf' "$root/out"
check "the setting applied by its prefix only" \
    grep -qx 'systemd-sysctl --prefix=kernel.yama.ptrace_scope' "$FAKE_LOG"
check "now 0" grep -qx 'kernel.yama.ptrace_scope applied: 0' "$root/out"

SHERLOCKOS_SYSCTL="$root/bin/systemd-sysctl" sh "$migration" >"$root/out"
check "run again: nothing to remove" test "$(grep -c removed "$root/out")" == 0

printf 'kernel.yama.ptrace_scope = 1\n' >"$copy"
SHERLOCKOS_SYSCTL="$root/bin/systemd-sysctl" sh "$migration" >/dev/null
check "a file the user wrote stays" grep -qx 'kernel.yama.ptrace_scope = 1' "$copy"

old_file
sed -i 's/= 1$/= 2/' "$copy"
SHERLOCKOS_SYSCTL="$root/bin/systemd-sysctl" sh "$migration" >/dev/null
check "our file the user changed stays" grep -qx 'kernel.yama.ptrace_scope = 2' "$copy"

rm -f "$copy"
FAKE_SYSCTL_FAILS=1 SHERLOCKOS_SYSCTL="$root/bin/systemd-sysctl" sh "$migration" >"$root/out"
check "a failing systemd-sysctl is no error" grep -q 'at the next start' "$root/out"

: >"$FAKE_LOG"
sh "$migration" >/dev/null
check "in another root, nothing applied" test ! -s "$FAKE_LOG"

checks_end
