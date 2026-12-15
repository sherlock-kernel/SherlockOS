#!/usr/bin/env bash
# Our out-of-tree modules against Linus's latest kernel (lot K-05, docs/kernels.md): NVIDIA's open
# modules and Broadcom's wl, at the versions of distro/kernels/set, built against a mainline
# release candidate configured as Arch's `linux` of the set. Run in the Arch container
# (distro/arch/container.sh, as root) by the workflow `Kernel mainline`; a failure says that the
# next kernel will break a module before Arch ships it. Nothing built here is kept or published.
#
#   kernel-mainline.sh VERSION SOURCE
#
# VERSION is kernel.org's name (7.4-rc7), SOURCE its tarball (kernel.org's releases.json). Only
# the kernel's `modules_prepare` is built, not the kernel: the modules are compiled and linked
# against its headers and configuration. Without the kernel's Module.symvers, modpost only warns
# about the symbols it cannot find: a symbol the kernel no longer exports is not caught here, a
# change of its interfaces (the usual breakage) is.
set -euo pipefail

repo=/repo
work=/home/builder/mainline
archive=https://archive.archlinux.org/packages

fail() {
    printf 'kernel-mainline: %s\n' "$*" >&2
    exit 1
}

version="${1:-}"
source="${2:-}"
[[ "$version" =~ ^[0-9]+\.[0-9]+(-rc[0-9]+)?$ ]] || fail "usage: kernel-mainline.sh VERSION SOURCE (7.4-rc7 …)"
[[ "$source" =~ ^https://(git\.kernel\.org|cdn\.kernel\.org)/ ]] || fail "the source must come from kernel.org: $source"

# shellcheck source=distro/arch/setup.sh
. "$repo/distro/arch/setup.sh"

declare -A set=()
while IFS='=' read -r name value; do
    set[$name]="$value"
done < <(grep -v '^#' "$repo/distro/kernels/set" | grep -v '^$')
for name in linux nvidia broadcom_wl; do
    [[ -n "${set[$name]:-}" ]] || fail "distro/kernels/set has no $name"
done

# What a kernel's modules_prepare needs, and dkms.
arch_setup dkms bc cpio libelf pahole perl python tar xz zstd

rm -rf "$work"
install -d "$work/packages"

# Arch's packages, from the archive and signed by Arch, as distro/kernels/build.sh takes them: the
# headers of the set's linux for its configuration, NVIDIA's and Broadcom's sources.
for entry in "linux-headers:${set[linux]}" "nvidia-open-dkms:${set[nvidia]}" \
    "broadcom-wl-dkms:${set[broadcom_wl]}" "nvidia-utils:${set[nvidia]}"; do
    name="${entry%%:*}"
    file="$name-${entry#*:}-x86_64.pkg.tar.zst"
    for suffix in "" .sig; do
        curl --fail --silent --show-error --location --retry 5 \
            --output "$work/packages/$file$suffix" "$archive/${name:0:1}/$name/$file$suffix"
    done
    pacman-key --verify "$work/packages/$file.sig" "$work/packages/$file" >/dev/null 2>&1 ||
        fail "$file: Arch's signature does not match"
done
config="$(grep -m 1 -E '^usr/lib/modules/[^/]+/build/\.config$' \
    < <(bsdtar -tf "$work/packages/linux-headers-${set[linux]}-x86_64.pkg.tar.zst"))" ||
    fail "no .config in linux-headers"
bsdtar -xOf "$work/packages/linux-headers-${set[linux]}-x86_64.pkg.tar.zst" "$config" >"$work/config"

# The sources of the release candidate. Its tarball is git.kernel.org's archive of the tag, which
# kernel.org does not sign: nothing built from it leaves this container.
printf 'kernel-mainline: Linux %s from %s\n' "$version" "$source"
curl --fail --silent --show-error --location --retry 5 --output "$work/linux.tar.gz" "$source"
install -d -o builder -g builder "$work/linux"
runuser -u builder -- tar -xzf "$work/linux.tar.gz" -C "$work/linux" --strip-components=1
rm -f "$work/linux.tar.gz"
install -m 644 -o builder -g builder "$work/config" "$work/linux/.config"
# Arch's configuration, its new options at their defaults; the headers and scripts modules need.
runuser -u builder -- make -C "$work/linux" -s olddefconfig
runuser -u builder -- make -C "$work/linux" -s -j"$(nproc)" modules_prepare
release="$(runuser -u builder -- make -C "$work/linux" -s kernelrelease)"
# A Module.symvers read from the sources, as the kernel's build would not be: every
# EXPORT_SYMBOL* of the tree, whatever the configuration, without CRCs. NVIDIA's conftest.sh
# decides by it which functions it may call (timer_delete_sync rather than the del_timer_sync
# the kernel removed): without it, every such test said "absent", and the module failed on
# functions the release candidate still has. A symbol exported by code the configuration leaves
# out is listed too: modpost only warns about what it cannot find (KBUILD_MODPOST_WARN).
awk '
    match($0, /^EXPORT_SYMBOL[A-Z_]*\([[:space:]]*/) {
        type = ($0 ~ /^EXPORT_SYMBOL_GPL|_NS_GPL\(/) ? "EXPORT_SYMBOL_GPL" : "EXPORT_SYMBOL"
        symbol = substr($0, RLENGTH + 1)
        if (!(symbol in seen)) { seen[symbol] = 1; printf "0x00000000\t%s\tvmlinux\t%s\t\n", symbol, type }
    }' < <(grep -rhoE --include='*.c' --include='*.h' --include='*.S' \
    'EXPORT_SYMBOL(_GPL)?(_NS(_GPL)?|_FOR_MODULES)?\([[:space:]]*[A-Za-z_][A-Za-z0-9_]*' \
    "$work/linux") >"$work/linux/Module.symvers"
chown builder:builder "$work/linux/Module.symvers"
printf 'kernel-mainline: %s exported symbols read from the sources\n' "$(wc -l <"$work/linux/Module.symvers")"
printf 'kernel-mainline: configured as Arch'\''s linux %s: %s\n' "${set[linux]}" "$release"

# NVIDIA's and Broadcom's sources in /usr/src, for dkms. No kernel is installed in the container,
# so their pacman hooks build nothing; dkms then finds the release candidate by its build link.
pacman -U --noconfirm --needed --asdeps "$work/packages"/nvidia-utils-*.pkg.tar.zst \
    "$work/packages"/nvidia-open-dkms-*.pkg.tar.zst "$work/packages"/broadcom-wl-dkms-*.pkg.tar.zst
install -d "/usr/lib/modules/$release"
ln -sfn "$work/linux" "/usr/lib/modules/$release/build"

nvidia="${set[nvidia]%-*}"
wl="${set[broadcom_wl]%-*}"
failed=()
install -d "$work/dkms"
for module in "nvidia/$nvidia" "broadcom-wl/$wl"; do
    printf '::group::dkms build %s for %s\n' "$module" "$release"
    result=built
    KBUILD_MODPOST_WARN=1 dkms build --dkmstree "$work/dkms" -m "$module" \
        -k "$release" --kernelsourcedir "$work/linux" || result=failed
    # dkms keeps the module's own build log beside its tree.
    find "$work/dkms/${module%%/*}" -name make.log -exec cat {} + 2>/dev/null || true
    printf '::endgroup::\n'
    built="$({ find "$work/dkms/${module%%/*}" -path "*/$release/*" -name '*.ko*' 2>/dev/null || true; } |
        wc -l)"
    [[ "$built" -gt 0 ]] || result=failed
    printf 'kernel-mainline: %s against Linux %s: %s, %s modules\n' "$module" "$version" "$result" "$built"
    [[ "$result" == built ]] || failed+=("$module")
done

((${#failed[@]} == 0)) || fail "does not build against Linux $version: ${failed[*]}"
printf 'kernel-mainline: nvidia %s and broadcom-wl %s build against Linux %s\n' "$nvidia" "$wl" "$version"
