#!/bin/sh
# Run as root by the boot marker of the installed disk (BOOT_FW_CFG_SCRIPT, install.sh; issue
# #832, docs/installer.md): the made-up Wi-Fi network sherlockos-install-auto saved on the key,
# as the network page saves the one it joins, is in the installed system, root's only (0600) as
# NetworkManager keeps it, and NetworkManager knows it. Status 0 when all of it holds. Its
# password is never written here.
set -u
profile=/etc/NetworkManager/system-connections/sherlockos-bench-wifi.nmconnection
if [ ! -f "$profile" ]; then
	echo "wifi-check: the Wi-Fi network saved on the key is not in the installed system"
	exit 1
fi
owner=$(stat -c '%a %U:%G' "$profile")
folder=$(stat -c '%a %U' /etc/NetworkManager/system-connections)
echo "wifi-check: the profile $owner, its folder $folder"
fail=0
[ "$owner" = '600 root:root' ] || fail=1
[ "$folder" = '700 root' ] || fail=1
known=$(nmcli -t -f NAME,TYPE connection show 2>&1 | grep -c '^sherlockos-bench-wifi:802-11-wireless$')
echo "wifi-check: NetworkManager knows it: $known"
[ "$known" = 1 ] || fail=1
exit "$fail"
