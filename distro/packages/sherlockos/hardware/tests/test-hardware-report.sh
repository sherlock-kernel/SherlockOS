#!/usr/bin/env bash
# Tests sherlockos-hardware and sherlockos-hardware-notify against a fake /sys and kernel log, with
# notify-send, pacman, xdg-user-dir and sherlockos-hardware-packages stood in for, on any machine
# with sh (lot S-35): the devices without a driver of the kinds that need one, not the others; the
# firmware the kernel did not find; a report with each section and nothing personal; a
# notification that names the devices, once for the same list, never on the key, and saves the
# report when asked. The graphics report (lot G-06) on the desktop whose login screen looped: an
# NVIDIA card alone on nouveau without its firmware nor NVIDIA's modules, then on NVIDIA's driver
# without modeset. `just test-update`, and the `scripts` job of the CI.
# shellcheck disable=SC2016 # The stand-ins' code expands when they run.
set -euo pipefail

here="$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)"
root="$(mktemp -d)"
trap 'rm -rf "$root"' EXIT
sys="$root/sys"
bin="$root/bin"
log="$root/log"
install -d "$bin" "$root/home/Documents"

fail() { printf 'test-hardware-report: %s\n' "$*" >&2; exit 1; }
check() {
    local what="$1"
    shift
    "$@" || fail "$what"
    printf 'test-hardware-report: %s\n' "$what"
}

# pci ADDRESS CLASS VENDOR DEVICE [DRIVER]
pci() {
    local device="$sys/bus/pci/devices/$1"
    install -d "$device"
    printf '%s\n' "$2" >"$device/class"
    printf '%s\n' "$3" >"$device/vendor"
    printf '%s\n' "$4" >"$device/device"
    if [[ -n "${5:-}" ]]; then
        install -d "$sys/bus/pci/drivers/$5"
        ln -s "$sys/bus/pci/drivers/$5" "$device/driver"
    fi
}
# usb DEVICE VENDOR PRODUCT INTERFACE_CLASS [DRIVER]
usb() {
    local device="$sys/bus/usb/devices/$1"
    install -d "$device" "$device:1.0"
    printf '%s\n' "$2" >"$device/idVendor"
    printf '%s\n' "$3" >"$device/idProduct"
    printf 'Some device\n' >"$device/product"
    printf '%s\n' "$4" >"$device:1.0/bInterfaceClass"
    if [[ -n "${5:-}" ]]; then
        install -d "$sys/bus/usb/drivers/$5"
        ln -s "$sys/bus/usb/drivers/$5" "$device:1.0/driver"
    fi
}

install -d "$sys/class/dmi/id" "$sys/class/net/wlan0" "$sys/firmware/efi"
printf 'Apple Inc.\n' >"$sys/class/dmi/id/sys_vendor"
printf 'MacBookPro11,1\n' >"$sys/class/dmi/id/product_name"
printf 'C02SERIAL1234\n' >"$sys/class/dmi/id/product_serial"
printf '00:11:22:33:44:55\n' >"$sys/class/net/wlan0/address"
# A host bridge and an SMBus without a driver: usual. A Broadcom Wi-Fi card without one, a NVMe
# controller with its own, a card reader without one.
pci 0000:00:00.0 0x060000 0x8086 0x0d04
pci 0000:00:1f.3 0x0c0500 0x8086 0x8c22
pci 0000:03:00.0 0x028000 0x14e4 0x43a0
pci 0000:04:00.0 0x010802 0x144d 0xa808 nvme
pci 0000:05:00.0 0x080501 0x14e4 0x16bc
ln -s "$sys/bus/pci/devices/0000:03:00.0" "$sys/class/net/wlan0/device"
# USB: Bluetooth without a driver, a keyboard with its own, a fingerprint reader of its maker's
# class (ff) without one.
usb 1-3 05ac 828f e0
usb 1-4 05ac 0262 03 usbhid
usb 1-5 06cb 00bd ff
printf '%s\n' '[    2.1] bluetooth hci0: Direct firmware load for brcm/BCM.hcd failed with error -2' \
    '[    2.2] amdgpu 0000:05:00.0: firmware: failed to load amdgpu/psp_14_0_0_ta.bin (-2)' \
    '[    2.3] usb 1-4: new full-speed USB device' >"$root/kernel.log"
export SHERLOCKOS_SYS="$sys" SHERLOCKOS_KERNEL_LOG="$root/kernel.log"

unbound="$(sh "$here/../sherlockos-hardware" unbound)"
expected='pci 0000:03:00.0 0280 14e4:43a0
pci 0000:05:00.0 0805 14e4:16bc
usb 1-3 e0 05ac:828f'
check "the devices without a driver, of the kinds that need one" test "$unbound" == "$expected"

stub() { printf '#!/bin/sh\nprintf "%%s\\n" "%s $*" >>"%s"\n%s\n' "$1" "$log" "${2:-}" >"$bin/$1"; chmod +x "$bin/$1"; }
stub sherlockos-hardware-packages 'echo broadcom-wl; echo broadcom-wl-lts'
stub pacman '[ "$2" = broadcom-wl ]'
stub notify-send "case \"\$*\" in *--wait*) cat $root/answer ;; esac"
stub xdg-user-dir "echo $root/home/Documents"
printf '#!/bin/sh\nexec sh %s "$@"\n' "$here/../sherlockos-hardware" >"$bin/sherlockos-hardware"
chmod +x "$bin/sherlockos-hardware"
export PATH="$bin:$PATH" HOME="$root/home" XDG_STATE_HOME="$root/state" SHERLOCKOS_KEY="$root/no-key"
# The user's language as Control Room writes it (lot Q-275): French, then English.
install -d "$root/home/.config"
echo LANG=fr_FR.UTF-8 >"$root/home/.config/locale.conf"
unset XDG_CONFIG_HOME

report="$(sherlockos-hardware report)"
for heading in "PCI devices" "USB devices" "Devices without a driver" \
    "Firmware the kernel did not find" "Packages this machine needs" "Network cards"; do
    check "the report has « $heading »" grep -qxF "## $heading" <<<"$report"
done
check "it names the machine" grep -q 'Machine: Apple Inc. MacBookPro11,1' <<<"$report"
check "it says UEFI" grep -qx 'Boot: UEFI' <<<"$report"
check "the firmware not found" grep -qx 'brcm/BCM.hcd' <<<"$report"
check "the optional firmware too" grep -qx 'amdgpu/psp_14_0_0_ta.bin' <<<"$report"
check "an installed package" grep -qx 'broadcom-wl (installed)' <<<"$report"
check "a package to install" grep -qx 'broadcom-wl-lts (not installed)' <<<"$report"
check "the Wi-Fi card and its driver" grep -qx 'wlan0 ' <<<"$report"
check "no serial number" bash -c '! grep -q C02SERIAL1234 <<<"$1"' _ "$report"
check "no network address" bash -c '! grep -q 00:11:22:33:44:55 <<<"$1"' _ "$report"
check "no name of the computer" bash -c '! grep -qF "$2" <<<"$1"' _ "$report" "$(uname -n)"

notify() { : >"$log"; printf '%s\n' "$1" >"$root/answer"; sh "$here/../sherlockos-hardware-notify"; }
SHERLOCKOS_KEY="$root" notify later
check "nothing on the key" test ! -s "$log"
notify later
check "the notification names the Wi-Fi card" grep -q 'ta carte Wi-Fi (14e4:43a0)' "$log"
check "the card reader" grep -q 'ton lecteur de cartes (14e4:16bc)' "$log"
check "and Bluetooth" grep -q 'un adaptateur Bluetooth (05ac:828f)' "$log"
check "nothing saved after « Plus tard »" test ! -e "$root/home/Documents/rapport-materiel.txt"
notify save
check "silent for the same list" test ! -s "$log"
rm "$root/state/sherlockos/hardware-unbound"
notify save
check "the report saved when asked" grep -qxF '## PCI devices' "$root/home/Documents/rapport-materiel.txt"
check "and said where" grep -q 'Documents/rapport-materiel.txt' "$log"
# Lot Q-275: in English when the interface is, the report's file too.
echo LANG=en_US.UTF-8 >"$root/home/.config/locale.conf"
rm "$root/state/sherlockos/hardware-unbound"
notify save
check "in English: the Wi-Fi card named" grep -q 'your Wi-Fi card (14e4:43a0)' "$log"
check "the title" grep -q 'Some devices have no driver' "$log"
check "the report saved under an English name" grep -qxF '## PCI devices' "$root/home/Documents/hardware-report.txt"
check "and said where" grep -q 'It is in .*Documents/hardware-report.txt' "$log"
rm -rf "$sys/bus/usb/devices/1-3" "$sys/bus/usb/devices/1-3:1.0" \
    "$sys/bus/pci/devices/0000:03:00.0" "$sys/bus/pci/devices/0000:05:00.0"
check "nothing without a driver: nothing said" test -z "$(sherlockos-hardware unbound)"

# The graphics report (lot G-06): the desktop of the crash loop, an RTX 3060 Ti alone on nouveau.
gsys="$root/gsys"
groot="$root/groot"
kernel="$(uname -r)"
sys="$gsys"
pci 0000:2b:00.0 0x030000 0x10de 0x2489 nouveau
pci 0000:2b:00.1 0x040300 0x10de 0x228b snd_hda_intel
install -d "$gsys/bus/pci/devices/0000:2b:00.0/drm/card1/card1-DP-2" \
    "$gsys/bus/pci/devices/0000:2b:00.0/drm/card1/card1-HDMI-A-2" "$gsys/module/nouveau" \
    "$gsys/class/drm" "$groot/usr/lib/modules/$kernel/kernel/drivers/gpu/drm/nouveau" \
    "$groot/usr/lib/modules/6.18.65-1-lts/kernel/drivers/gpu/drm/nouveau" \
    "$groot/usr/lib/modules/6.18.65-1-lts/extramodules" "$groot/etc/modprobe.d" \
    "$groot/usr/lib/modprobe.d" "$groot/etc/mkinitcpio.conf.d" "$groot/proc" \
    "$groot/usr/share/hwdata" "$root/gstate/sherlockos"
printf '1\n' >"$gsys/bus/pci/devices/0000:2b:00.0/boot_vga"
printf 'connected\n' >"$gsys/bus/pci/devices/0000:2b:00.0/drm/card1/card1-DP-2/status"
printf 'disconnected\n' >"$gsys/bus/pci/devices/0000:2b:00.0/drm/card1/card1-HDMI-A-2/status"
ln -s "$gsys/bus/pci/devices/0000:2b:00.0/drm/card1" "$gsys/class/drm/card1"
: >"$groot/usr/lib/modules/$kernel/kernel/drivers/gpu/drm/nouveau/nouveau.ko.zst"
: >"$groot/usr/lib/modules/6.18.65-1-lts/kernel/drivers/gpu/drm/nouveau/nouveau.ko.zst"
: >"$groot/usr/lib/modules/6.18.65-1-lts/extramodules/nvidia.ko.zst"
printf '# nvidia-utils\nblacklist nouveau\noptions nvidia NVreg_TemporaryFilePath=/var/tmp\n# unrelated\nblacklist pcspkr\n' \
    >"$groot/usr/lib/modprobe.d/nvidia-utils.conf"
printf 'softdep nouveau pre: nvidia\n' >"$groot/etc/modprobe.d/nvidia-utils.conf"
printf 'MODULES=()\nHOOKS=(base udev)\n' >"$groot/etc/mkinitcpio.conf"
printf 'MODULES+=(nouveau)\n' >"$groot/etc/mkinitcpio.conf.d/zz-sherlockos-kms.conf"
printf 'BOOT_IMAGE=/@/boot/vmlinuz-linux root=UUID=x rw quiet splash nvidia-drm.modeset=1\n' \
    >"$groot/proc/cmdline"
printf '10de  NVIDIA Corporation\n\t2488  GA104 [GeForce RTX 3070]\n\t2489  GA104 [GeForce RTX 3060 Ti]\n1002  Advanced Micro Devices\n' \
    >"$groot/usr/share/hwdata/pci.ids"
printf '%s\n' '[    1.0] nouveau 0000:2b:00.0: NVIDIA GA104 (b74000a1)' \
    '[    1.1] nouveau 0000:2b:00.0: acr: firmware unavailable' \
    '[    1.2] nouveau 0000:2b:00.0: gr: firmware unavailable' \
    '[    1.3] usb 1-4: new full-speed USB device' >"$root/gkernel.log"
printf '%s\n' ' INFO compositor: compositor starting' \
    'Error: real session: no card to render among [Card { name: "card1" }]' \
    'Error: real session: no card to render among [Card { name: "card1" }]' >"$root/greeter.log"
printf '%s\n' '2026-12-08T21:30:00Z  INFO compositor::udev: the card that renders card="card1" nvidia=false' \
    '(II) GLX: Initialized DRISWRAST GL provider for screen 0' \
    '2026-12-08T21:30:01Z  INFO something else' >"$root/gstate/sherlockos/session.log"
stub sherlockos-secure-boot 'printf "secure_boot=off\nsetup_mode=no\n"'
graphics() {
    SHERLOCKOS_SYS="$gsys" SHERLOCKOS_ROOT="$groot" SHERLOCKOS_KERNEL_LOG="$root/gkernel.log" \
        SHERLOCKOS_GREETER_LOG="$root/greeter.log" XDG_STATE_HOME="$root/gstate" \
        sherlockos-hardware graphics
}
report="$(graphics)"
for heading in "Graphics cards" "Kernel modules" "Blacklists and options (modprobe.d)" \
    "Initramfs" "Secure Boot" "Kernel errors (graphics, this boot)" "Session" "Next steps"; do
    check "the graphics report has « $heading »" grep -qxF "## $heading" <<<"$report"
done
check "the card, named by pci.ids" grep -qxF '0000:2b:00.0 10de:2489 NVIDIA Corporation GA104 [GeForce RTX 3060 Ti]' <<<"$report"
check "its driver, DRM card and screens" grep -qxF '  driver: nouveau; DRM card: card1; boot screen (boot_vga): 1; screens: DP-2' <<<"$report"
check "not its sound chip" bash -c '! grep -q 228b <<<"$1"' _ "$report"
check "the loaded driver" grep -qx 'Loaded: nouveau' <<<"$report"
check "the modules of the running kernel" grep -qxF "$kernel (running): nvidia no, nvidia-drm no, nouveau yes" <<<"$report"
check "and of the other one" grep -qxF '6.18.65-1-lts: nvidia yes, nvidia-drm no, nouveau yes' <<<"$report"
check "the command line's graphics options" grep -qxF 'Kernel command line, graphics: nvidia-drm.modeset=1' <<<"$report"
check "the blacklist of nouveau" grep -qxF '/usr/lib/modprobe.d/nvidia-utils.conf:blacklist nouveau' <<<"$report"
check "the softdep that overrides it" grep -qxF '/etc/modprobe.d/nvidia-utils.conf:softdep nouveau pre: nvidia' <<<"$report"
check "not the other blacklists" bash -c '! grep -q pcspkr <<<"$1"' _ "$report"
check "the initramfs' modules" grep -qxF '/etc/mkinitcpio.conf.d/zz-sherlockos-kms.conf:MODULES+=(nouveau)' <<<"$report"
check "Secure Boot" grep -qx 'secure_boot=off' <<<"$report"
check "nouveau's missing firmware" grep -qF 'gr: firmware unavailable' <<<"$report"
check "not the other kernel lines" bash -c '! grep -q "USB device" <<<"$1"' _ "$report"
check "the card the compositor chose" grep -qF 'the card that renders card="card1"' <<<"$report"
check "how Xwayland renders" grep -qxF '(II) GLX: Initialized DRISWRAST GL provider for screen 0' <<<"$report"
check "the login screen's failures" grep -qF 'Error: real session: no card to render' <<<"$report"
check "next: install NVIDIA's driver" grep -qF "NVIDIA's driver is not installed for kernel $kernel" <<<"$report"
check "next: nouveau's firmware" grep -qF 'sudo pacman -S linux-firmware-nvidia' <<<"$report"
check "next: the login screen's journal" grep -qF 'The login screen failed 2 times this boot' <<<"$report"
check "next: Xwayland on the processor" grep -qF 'Xwayland renders on the processor' <<<"$report"
check "no serial number in it either" bash -c '! grep -q C02SERIAL1234 <<<"$1"' _ "$report"

# The same card on NVIDIA's driver, without modeset, with the firmware's framebuffer left.
rm -r "$gsys/bus/pci/devices/0000:2b:00.0/driver" "$gsys/module/nouveau"
ln -s "$gsys/bus/pci/drivers/nvidia" "$gsys/bus/pci/devices/0000:2b:00.0/driver"
install -d "$gsys/bus/pci/drivers/nvidia" "$gsys/module/nvidia_drm/parameters" \
    "$groot/usr/lib/modules/$kernel/extramodules" "$gsys/devices/platform/simple-framebuffer.0/drm/card0" \
    "$gsys/bus/platform/drivers/simple-framebuffer"
printf 'N\n' >"$gsys/module/nvidia_drm/parameters/modeset"
printf 'N\n' >"$gsys/module/nvidia_drm/parameters/fbdev"
: >"$groot/usr/lib/modules/$kernel/extramodules/nvidia.ko.zst"
: >"$groot/usr/lib/modules/$kernel/extramodules/nvidia-drm.ko.zst"
ln -s "$gsys/devices/platform/simple-framebuffer.0" "$gsys/devices/platform/simple-framebuffer.0/drm/card0/device"
ln -s "$gsys/bus/platform/drivers/simple-framebuffer" "$gsys/devices/platform/simple-framebuffer.0/driver"
ln -s "$gsys/devices/platform/simple-framebuffer.0/drm/card0" "$gsys/class/drm/card0"
: >"$root/greeter.log"
: >"$root/gkernel.log"
printf '(II) GLX: Initialized glamor GL provider for screen 0\n' >"$root/gstate/sherlockos/session.log"
report="$(graphics)"
check "NVIDIA's driver" grep -qxF '  driver: nvidia; DRM card: card1; boot screen (boot_vga): 1; screens: DP-2' <<<"$report"
check "nvidia-drm's parameters" grep -qxF 'nvidia-drm: modeset=N fbdev=N' <<<"$report"
check "the firmware's framebuffer" grep -qF "card0: the firmware's framebuffer (simple-framebuffer)" <<<"$report"
check "next: modeset" grep -qF 'nvidia-drm.modeset=1 must be on the kernel command line' <<<"$report"
check "nothing about nouveau now" bash -c '! grep -q "linux-firmware-nvidia\|nouveau took" <<<"$1"' _ "$report"
check "nor about Xwayland on glamor" bash -c '! grep -q "Xwayland renders on the processor" <<<"$1"' _ "$report"
printf 'test-hardware-report: passed\n'
