#!/usr/bin/env bash
# Tests the sherlockos-update package and its notifier in the Arch container: the files where
# systemd, polkit and Control Room look for them, units systemd accepts, and the notifier's texts
# and actions with notify-send and systemctl stood in for. `just test-update`, and the `scripts`
# job of the CI.
set -euo pipefail

repo=/repo
# shellcheck source=distro/arch/setup.sh
. "$repo/distro/arch/setup.sh"
# shellcheck source=distro/packages/tests/fake-repo.sh
. "$repo/distro/packages/tests/fake-repo.sh"
arch_setup gnupg libxml2 >/dev/null

not() {
    ! "$@" >/dev/null 2>&1
}
root="$(mktemp -d)"
chmod 755 "$root"
trap 'rm -rf "$root"' EXIT
install -d "$root/build"
cp "$repo/distro/packages/sherlockos-update/PKGBUILD" "$repo"/distro/update/sherlockos-update* \
    "$repo"/distro/update/sherlockos-pacnew "$repo"/distro/update/sherlockos-module@.service "$repo"/distro/update/sherlockos-app@.service \
    "$repo"/distro/update/sherlockos-aur-check.service "$repo"/distro/update/sherlockos-aur@.service \
    "$repo"/distro/update/sherlockos-aur-build@.service "$repo"/distro/update/sherlockos-aur-auto.service \
    "$repo"/distro/update/sherlockos-aur-autobuild@.service "$repo"/distro/update/sherlockos-migrate "$repo"/distro/update/*.{timer,rules,policy} \
    "$repo"/distro/update/update.{conf,schema.json} "$root/build/"
# A migration of the test, to see it shipped.
printf '#!/bin/sh\nexit 0\n' >"$root/build/0001-test"
chown -R builder:builder "$root/build"
(cd "$root/build" && runuser -u builder -- env SHERLOCKOS_PKGVER=1.0 makepkg --noconfirm --nodeps >/dev/null)
check "the package installs, with its dependencies" \
    pacman -U --noconfirm "$root"/build/sherlockos-update-1.0-1-any.pkg.tar.zst
for file in /usr/lib/sherlockos/sherlockos-update /usr/lib/sherlockos/sherlockos-update-notify \
    /usr/lib/sherlockos/sherlockos-pacnew /usr/lib/sherlockos/sherlockos-migrate /usr/lib/sherlockos/migrations/0001-test \
    /usr/lib/sherlockos/sherlockos-update-settings; do
    check "$file is a program" test -x "$file"
done
for file in /etc/sherlockos/update.conf /usr/share/sherlockos/update.schema.json \
    /usr/share/polkit-1/rules.d/50-sherlockos-update.rules /usr/share/polkit-1/actions/org.sherlockos.update.policy \
    /usr/share/polkit-1/rules.d/50-sherlockos-module.rules /usr/lib/sherlockos/sherlockos-update-modules \
    /usr/share/polkit-1/rules.d/50-sherlockos-app.rules /usr/lib/sherlockos/sherlockos-update-apps \
    /usr/lib/sherlockos/sherlockos-update-aur /usr/share/polkit-1/rules.d/50-sherlockos-aur.rules; do
    check "$file is installed" test -f "$file"
done
check "the modules' functions are sourced, not run" test ! -x /usr/lib/sherlockos/sherlockos-update-modules
check "the applications' too" test ! -x /usr/lib/sherlockos/sherlockos-update-apps
check "the AUR's too" test ! -x /usr/lib/sherlockos/sherlockos-update-aur
check "pkexec runs the settings, and nothing else, for the action" grep -q \
    '<annotate key="org.freedesktop.policykit.exec.path">/usr/lib/sherlockos/sherlockos-update-settings</annotate>' \
    /usr/share/polkit-1/actions/org.sherlockos.update.policy
check "the policy is well-formed XML" xmllint --noout /usr/share/polkit-1/actions/org.sherlockos.update.policy
check "the settings are kept on upgrade" grep -q 'etc/sherlockos/update.conf' <(pacman -Qii sherlockos-update)
check "the timer is enabled by the package" \
    test "$(readlink /usr/lib/systemd/system/timers.target.wants/sherlockos-update.timer)" == ../sherlockos-update.timer
for unit in sherlockos-update.service sherlockos-update-now.service sherlockos-update-check.service \
    sherlockos-update.timer; do
    check "systemd accepts $unit" systemd-analyze verify "/usr/lib/systemd/system/$unit"
done
# The AUR's check, in each user's service manager (docs/aur.md).
check "the AUR's timer is enabled for every user" \
    test "$(readlink /usr/lib/systemd/user/timers.target.wants/sherlockos-aur-check.timer)" == ../sherlockos-aur-check.timer
for unit in sherlockos-aur-check.service sherlockos-aur-check.timer; do
    check "systemd accepts the user's $unit" systemd-analyze verify "/usr/lib/systemd/user/$unit"
done
# The AUR's templates, through an instance each (docs/aur.md).
install -d "$root/units"
ln -s /usr/lib/systemd/system/sherlockos-aur@.service "$root/units/sherlockos-aur@install-test.service"
check "systemd accepts sherlockos-aur@install-test.service" \
    systemd-analyze verify "$root/units/sherlockos-aur@install-test.service"
ln -s /usr/lib/systemd/user/sherlockos-aur-build@.service "$root/units/sherlockos-aur-build@test.service"
check "systemd accepts the user's sherlockos-aur-build@test.service" \
    systemd-analyze verify "$root/units/sherlockos-aur-build@test.service"
# The automatic option's (aur_auto, docs/aur.md): the timer enabled, the build a dynamic user's.
check "the automatic AUR timer is enabled by the package" \
    test "$(readlink /usr/lib/systemd/system/timers.target.wants/sherlockos-aur-auto.timer)" == ../sherlockos-aur-auto.timer
for unit in sherlockos-aur-auto.service sherlockos-aur-auto.timer; do
    check "systemd accepts $unit" systemd-analyze verify "/usr/lib/systemd/system/$unit"
done
ln -s /usr/lib/systemd/system/sherlockos-aur-autobuild@.service "$root/units/sherlockos-aur-autobuild@test.service"
check "systemd accepts sherlockos-aur-autobuild@test.service" \
    systemd-analyze verify "$root/units/sherlockos-aur-autobuild@test.service"
check "the automatic build is a user of no account" grep -qx DynamicUser=yes /usr/lib/systemd/system/sherlockos-aur-autobuild@.service
check "the shipped settings leave it off" grep -qx aur_auto=no /etc/sherlockos/update.conf
# The template of the modules, verified through an instance of it.
ln -s /usr/lib/systemd/system/sherlockos-module@.service "$root/units/sherlockos-module@add-office.service"
check "systemd accepts sherlockos-module@add-office.service" \
    systemd-analyze verify "$root/units/sherlockos-module@add-office.service"
# The store's: the template verified through an instance (systemd-analyze reads a « : » of its
# arguments as an alias; test-apps.sh checks the escapes against systemd-escape).
ln -s /usr/lib/systemd/system/sherlockos-app@.service "$root/units/sherlockos-app@add-test.service"
check "systemd accepts sherlockos-app@add-test.service" \
    systemd-analyze verify "$root/units/sherlockos-app@add-test.service"
check "the instance given as it is" grep -qx 'ExecStart=/usr/lib/sherlockos/sherlockos-update app unit %i' \
    /usr/lib/systemd/system/sherlockos-app@.service
# Read, then refused as a command: the settings are read, nothing runs.
check "the settings installed are valid: nothing ignored" \
    not grep -q ignored <(/usr/lib/sherlockos/sherlockos-update run --read-only 2>&1 || true)

# The notifier, as the user would run it: notify-send answers $root/answer, systemctl is logged.
install -d "$root/bin"
cat >"$root/bin/notify-send" <<'STUB'
#!/usr/bin/env bash
printf '%s\n' "$@" >"$FAKE_ROOT/notification"
[[ " $* " != *" --wait "* ]] || cat "$FAKE_ROOT/answer"
STUB
cat >"$root/bin/systemctl" <<'STUB'
#!/usr/bin/env bash
printf '%s\n' "$*" >>"$FAKE_ROOT/systemctl"
STUB
chmod +x "$root/bin/"*
cat >"$root/bin/control-room" <<'STUB'
#!/usr/bin/env bash
printf '%s\n' "$*" >"$FAKE_ROOT/control-room"
STUB
chmod +x "$root/bin/control-room"
export PATH="$root/bin:$PATH" FAKE_ROOT="$root"
notify=/usr/lib/sherlockos/sherlockos-update-notify
# The user's language as Control Room writes it (lot Q-275): French, then English at the end.
install -d "$root/config"
echo LANG=fr_FR.UTF-8 >"$root/config/locale.conf"
export XDG_CONFIG_HOME="$root/config"

check "installed: a notification" "$notify" installed 1 12
# check-language: allow-next-line
check "« SherlockOS est à jour »" grep -qx 'SherlockOS est à jour' "$root/notification"
# check-language: allow-next-line
check "one update, singular" grep -qx '1 mise à jour installée.' "$root/notification"
check "without an action of its own" not grep -q -- '--action=[^d]' "$root/notification"
# Lot Q-286: a click on it opens Control Room's updates page, its window named for the daemon.
check "a click on it is its default action" grep -qx -- '--action=default=Ouvrir' "$root/notification"
check "Control Room's desktop entry" grep -qx -- '--hint=string:desktop-entry:control-room' "$root/notification"
echo default >"$root/answer"
check "pacnew: a notification" "$notify" pacnew 2
check "clicked, Control Room opens on its updates page" grep -qx -- '--page updates' "$root/control-room"
echo restart >"$root/answer"
check "restart: a notification" "$notify" restart 3 12
# check-language: allow-next-line
check "with the action « Redémarrer »" grep -qx -- '--action=restart=Redémarrer' "$root/notification"
# check-language: allow-next-line
check "three updates, plural" grep -q '^3 mises à jour installées\.' "$root/notification"
check "chosen, it restarts" grep -qx reboot "$root/systemctl"
echo install >"$root/answer"
check "ready: a notification" "$notify" ready 2
# check-language: allow-next-line
check "chosen, « Installer » starts the update now" \
    grep -qx 'start --no-block sherlockos-update-now.service' "$root/systemctl"
# The AUR's (docs/aur.md): « Voir » opens the updates page.
cat >"$root/bin/control-room" <<'STUB'
#!/usr/bin/env bash
printf '%s\n' "$*" >"$FAKE_ROOT/control-room"
STUB
chmod +x "$root/bin/control-room"
echo show >"$root/answer"
check "aur: a notification" env SHERLOCKOS_CONTROL_ROOM="$root/bin/control-room" "$notify" aur 2
# check-language: allow-next-line
check "« Mises à jour AUR disponibles »" grep -qx 'Mises à jour AUR disponibles' "$root/notification"
# check-language: allow-next-line
check "two packages, plural" grep -q "^2 paquets installés depuis l'AUR ont une nouvelle version\." "$root/notification"
# check-language: allow-next-line
check "with the action « Voir »" grep -qx -- '--action=show=Voir' "$root/notification"
for _ in $(seq 1 50); do [[ ! -s "$root/control-room" ]] || break; sleep 0.1; done
check "chosen, Control Room opens its updates page" grep -qx -- '--page updates' "$root/control-room"
echo "" >"$root/answer"
check "aur-updated: a notification" "$notify" aur-updated 1
# check-language: allow-next-line
check "« Paquets AUR mis à jour »" grep -qx 'Paquets AUR mis à jour' "$root/notification"
check "aur-waiting: a notification" "$notify" aur-waiting 2
# check-language: allow-next-line
check "two wait, plural" grep -q '^2 mises à jour AUR attendent ta confirmation' "$root/notification"
check "problems: the snapshot to go back to is named" "$notify" problems 2 41
# check-language: allow-next-line
check "in the text" grep -q '(instantané 41)\.$' "$root/notification"
echo "" >"$root/answer"
check "rolled-back: a notification" "$notify" rolled-back 0 41
# check-language: allow-next-line
check "« La mise à jour a été annulée »" grep -qx 'La mise à jour a été annulée' "$root/notification"
# check-language: allow-next-line
check "the restart goes back, the snapshot named" grep -q 'retrouver le système précédent (instantané 41)\.$' "$root/notification"
# check-language: allow-next-line
check "with the action « Redémarrer »" grep -qx -- '--action=restart=Redémarrer' "$root/notification"
# A failure offers Sherlock (lot A-32): his panel opens with a request written in it.
cat >"$root/bin/launcher" <<'STUB'
#!/usr/bin/env bash
printf '%s\n' "$@" >"$FAKE_ROOT/launcher"
STUB
chmod +x "$root/bin/launcher"
export SHERLOCKOS_BIN="$root/bin"
echo explain >"$root/answer"
check "error: a notification" "$notify" error
# check-language: allow-next-line
check "with the actions « Expliquer » and « Réparer »" \
    grep -qx -- '--action=explain=Expliquer' "$root/notification"
# check-language: allow-next-line
check "and « Réparer »" grep -qx -- '--action=repair=Réparer' "$root/notification"
check "explain: Sherlock's panel is asked, with --ask" grep -qx -- '--ask' "$root/launcher"
# check-language: allow-next-line
check "the request asks to change nothing" grep -q 'Ne change rien' "$root/launcher"
echo repair >"$root/answer"
check "problems: a notification" "$notify" problems 2 41
# check-language: allow-next-line
check "repair: the request asks for a repair" grep -q 'propose-moi de le réparer' "$root/launcher"
echo installed-nothing >"$root/answer"
check "installed: no Sherlock action" "$notify" installed 1
check "without the action « Expliquer »" not grep -q -- '--action=explain' "$root/notification"
check "an unknown kind is refused" not "$notify" whatever
# shellcheck disable=SC2016 # not expanded, on purpose.
check "a count that is not a number is not shown" "$notify" installed '$(reboot)'
# check-language: allow-next-line
check "it shows zero" grep -qx '0 mise à jour installée.' "$root/notification"

# Lot Q-275: in English when Control Room's language is, whatever the manager's LANG says.
echo 'LANG="en_US.UTF-8"' >"$root/config/locale.conf"
check "in English: a notification" env LANG=fr_FR.UTF-8 "$notify" installed 1 12
check "« SherlockOS is up to date »" grep -qx 'SherlockOS is up to date' "$root/notification"
check "one update, singular" grep -qx '1 update installed.' "$root/notification"
check "zero updates, plural" "$notify" installed 0
check "in the text" grep -qx '0 updates installed.' "$root/notification"
echo "" >"$root/answer"
check "rolled-back, in English" "$notify" rolled-back 0 41
check "the snapshot named" grep -q 'get the previous system back (snapshot 41)\.$' "$root/notification"
check "with the action « Restart »" grep -qx -- '--action=restart=Restart' "$root/notification"
check "and « Explain »" grep -qx -- '--action=explain=Explain' "$root/notification"
echo explain >"$root/answer"
check "error, in English" "$notify" error
check "Sherlock is asked in English" grep -q 'Do not change anything' "$root/launcher"
checks_end
