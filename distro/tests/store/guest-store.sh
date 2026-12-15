#!/bin/bash
# Given by the store's test (lot ST-08, docs/store.md) to an installed system through QEMU's
# fw_cfg, and run as root by its boot marker, with the bench's mirror plugged (prepare.sh's drive):
# Arch's catalog read on the disk; an application of Arch installed and removed by
# `sherlockos-update app` and its unit, from the mirror; a Flatpak of the mirror's test remote
# the same way, the `flathub` remote pointed at it. Nothing reaches Flathub nor Arch (ADR 0055):
# the machine has no network card. The system's writes go to the bench's throwaway layer.
set -u
drive=/run/sherlockos-store
update=/usr/lib/sherlockos/sherlockos-update
state=/var/lib/sherlockos-update/app
swcatalog=/usr/share/swcatalog
# An application of Arch's catalog that the disk does not have; prepare.sh puts its package on
# the drive. The Flatpak and its runtime are the drive's (distro/tests/store/flatpak-repo.sh).
package=galculator
flatpak_id=org.sherlockos.BenchApp
flatpak_runtime=org.sherlockos.BenchPlatform

say() {
    printf 'store: %s\n' "$*"
}
die() {
    say "FAILED, $*"
    exit 1
}
# apply TARGET VERB: the plan shown, then its unit started as the store starts it, as root here
# (no password). The plan is in $plan; the unit ends with the state file's result=done.
apply() {
    local target="$1" verb="$2" unit
    plan="$("$update" app plan "$verb" "$target")" || die "the plan of $verb $target failed"
    awk -v prefix="store: plan $verb $target: " '{ print prefix $0 }' <<<"$plan"
    unit="$(sed -n 's/^unit=//p' <<<"$plan")"
    [[ -n "$unit" ]] || die "the plan of $verb $target has no unit: refused or nothing to do"
    systemctl start "$unit" || say "$unit failed"
    sed "s/^/store: state: /" "$state"
    grep -qx 'result=done' "$state" || die "$unit did not end with result=done"
    grep -qE '^snapshot=[0-9]+$' "$state" || die "$unit took no snapshot"
}

# The automatic updates take the same lock: none starts during the test, and one running ends first.
systemctl stop sherlockos-update.timer
for _ in {1..150}; do
    systemctl -q is-active sherlockos-update.service sherlockos-update-check.service || break
    sleep 2
done

# Arch's catalog (ST-01): archlinux-appstream-data's collections, well-formed, of their origin; the
# application's component, its package and a cached icon on the disk.
command -v xmllint >/dev/null || die "xmllint (libxml2) is missing"
for repository in core extra multilib; do
    file="$swcatalog/xml/$repository.xml.gz"
    [[ -s "$file" ]] || die "no $file: archlinux-appstream-data is missing"
    zcat "$file" | xmllint --stream --noout - || die "$file is not well-formed XML"
    zcat "$file" | grep -c "origin=\"archlinux-arch-$repository\"" >/dev/null || die "$file is not the collection of $repository"
    say "catalog of $repository: $(zcat "$file" | grep -c '<component type="desktop-application"') desktop applications"
done
component="$(zcat "$swcatalog/xml/extra.xml.gz" |
    awk -v pkg="<pkgname>$package</pkgname>" '/<component[ >]/ { block = "" } { block = block $0 "\n" }
        /<\/component>/ && index(block, pkg) && !found { printf "%s", block; found = 1 }')"
[[ -n "$component" ]] || die "no component of $package in Arch's catalog"
grep -q '<component type="desktop-application"' <<<"$component" || die "$package is not a desktop application of the catalog"
icon="$(sed -n 's/.*<icon type="cached"[^>]*>\([^<]*\)<\/icon>.*/\1/p' <<<"$component" | head -n 1)"
[[ -n "$icon" ]] || die "the component of $package names no cached icon"
compgen -G "$swcatalog/icons/archlinux-arch-extra/*/$icon" >/dev/null ||
    die "the cached icon of $package ($icon) is not on the disk"
say "catalog: $package is $(sed -n 's/.*<id>\([^<]*\)<\/id>.*/\1/p' <<<"$component" | head -n 1), its icon $icon"

# The mirror: Arch's packages at the date of its index, read by pacman instead of the archive.
mkdir -p "$drive"
mountpoint -q "$drive" || mount -o ro LABEL=sherlockos-test "$drive" || die "the bench's mirror is missing"
date="$(sed -n 's/^arch_snapshot=//p' "$drive/repo-current/sherlockos-index.asc" | head -n 1)"
[[ -f "$drive/arch/$date/extra/os/x86_64/extra.db" ]] || die "the mirror has no Arch packages of $date"
mirrors="$(readlink -f /etc/pacman.d/sherlockos-mirrors)"
# shellcheck disable=SC2016 # $repo and $arch are pacman's variables.
printf 'Server = file://%s/arch/%s/$repo/os/$arch\n' "$drive" "$date" >"$mirrors/arch"
! pacman -Q "$package" >/dev/null 2>&1 || die "$package is on the disk already"
# [sherlockos]'s database on the disk is signed by the drive's throwaway key, which the system
# trusted for its installation only: trusted again for the test, as the upgrade test does
# (pacman refuses every database otherwise). The plans read the sync databases, never refreshed.
if ! pacman-key --add "$drive/test.asc" >/dev/null 2>&1 ||
    ! pacman-key --lsign-key "$(cat "$drive/test.fpr")" >/dev/null 2>&1; then
    die "the test key is refused"
fi
say "sync databases: $(find /var/lib/pacman/sync -mindepth 1 -maxdepth 1 -printf '%f ' 2>/dev/null)"
# A system just installed has [multilib] turned on but not its database (the installer syncs
# core and extra only): pacman then refuses any transaction, the store's plans included. Said,
# and the mirror's put there, of the date the system was installed from, as its first
# `pacman -Sy` would.
if grep -qx '\[multilib\]' /etc/pacman.conf && [[ ! -f /var/lib/pacman/sync/multilib.db ]]; then
    say "WARNING: [multilib] has no sync database on the installed system: the mirror's of $date put there"
    install -m 644 "$drive/arch/$date/multilib/os/x86_64/multilib.db" /var/lib/pacman/sync/multilib.db ||
        die "the mirror has no database of multilib"
fi
pacman -Sl core >/dev/null 2>/run/sherlockos-store-pacman.err ||
    die "pacman cannot read the sync databases: $(head -c 400 /run/sherlockos-store-pacman.err)"

# An application of Arch (ST-03), installed then removed.
apply "arch:$package" add
grep -qx 'repository=extra' <<<"$plan" || die "the plan does not take $package from extra"
grep -q "^install $package " <<<"$plan" || die "the plan does not install $package"
pacman -Q "$package" >/dev/null 2>&1 || die "$package is not installed"
[[ -x "/usr/bin/$package" ]] || die "$package is installed without its program"
say "arch:$package installed: $(pacman -Q "$package")"
apply "arch:$package" remove
grep -q "^remove $package " <<<"$plan" || die "the plan does not remove $package"
! pacman -Q "$package" >/dev/null 2>&1 || die "$package is still installed"
say "arch:$package removed"

# A Flatpak (ST-03): the system's flathub remote pointed at the drive's test remote, signed by the
# drive's throwaway key; its AppStream data where the store reads Flathub's catalog.
flatpak remote-modify --system --url="file://$drive/flatpak" --gpg-import="$drive/test.gpg" flathub ||
    die "the flathub remote cannot be pointed at the test remote"
flatpak update --system --appstream flathub || die "the test remote's AppStream data cannot be read"
zcat "/var/lib/flatpak/appstream/flathub/$(flatpak --default-arch)/active/appstream.xml.gz" |
    grep -c "<id>$flatpak_id</id>" >/dev/null || die "the test remote's catalog has no $flatpak_id"
ref="app/$flatpak_id/$(flatpak --default-arch)/stable"
runtime="runtime/$flatpak_runtime/$(flatpak --default-arch)/stable"
apply "flathub:$flatpak_id" add
grep -q "^install-ref $ref " <<<"$plan" || die "the plan does not install $ref"
grep -q "^install-ref $runtime " <<<"$plan" || die "the plan does not install its runtime"
# Its sizes as flatpak prints them, a no-break space before « kB » (about 1.5 kB and 1.0 kB here).
[[ "$(sed -n 's/^disk=//p' <<<"$plan")" -ge 1000 ]] || die "the plan's installed size is not read"
[[ "$(flatpak info --system -o "$ref" 2>/dev/null)" == flathub ]] || die "$ref is not installed from flathub"
flatpak info --system "$runtime" >/dev/null 2>&1 || die "its runtime is not installed"
say "flathub:$flatpak_id installed"
apply "flathub:$flatpak_id" remove
grep -q "^remove-ref $ref " <<<"$plan" || die "the plan does not remove $ref"
grep -q "^remove-ref $runtime " <<<"$plan" || die "the plan does not remove its runtime"
! flatpak info --system "$ref" >/dev/null 2>&1 || die "$ref is still installed"
! flatpak info --system "$runtime" >/dev/null 2>&1 || die "its runtime is still installed"
say "flathub:$flatpak_id removed, with its runtime"
say "passed"
