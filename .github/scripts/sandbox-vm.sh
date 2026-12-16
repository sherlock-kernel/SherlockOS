#!/usr/bin/env bash
# The sandboxes' microVM test (ADR 0069, docs/sandboxes.md), in an Arch container given
# /dev/kvm: Podman and krun from Arch's own packages, a user of its own, rootless as on
# SherlockOS. Started by .github/workflows/ci-sandbox.yml as root in the container, with the
# test binaries and the static guest in /out.
#
# What differs from SherlockOS, because this is a container in a container: the storage is vfs
# (overlay on overlay is refused) and Podman makes no cgroups (the runner's container has no
# memory controller to give): SHERLOCKOS_SANDBOX_CGROUPS=0, so the test skips « Figer »; and
# /var/tmp is a tmpfs, for podman build's overlay (lot L-36).
set -euo pipefail

test_binary=/out/microvm
timing_binary=/out/boot_time
sherlock_binary=/out/sandboxes_vm
guest=/out/sherlockos-sandbox-guest
for file in "$test_binary" "$timing_binary" "$sherlock_binary" "$guest"; do
    [[ -x $file ]] || { echo "missing $file" >&2; exit 1; }
done
[[ -c /dev/kvm ]] || { echo "no /dev/kvm in the container" >&2; exit 1; }

for attempt in 1 2 3; do
    pacman -Syu --noconfirm --needed podman krun passt netavark aardvark-dns && break
    [[ $attempt = 3 ]] && exit 1
    sleep $((attempt * 15))
done
pacman -Q podman crun krun libkrun libkrunfw

# A user as on SherlockOS: a range of sub-ids, and /dev/kvm open to all (Arch's rule, 0666).
useradd -m sandboxer
grep -q '^sandboxer:' /etc/subuid || echo 'sandboxer:100000:65536' >>/etc/subuid
grep -q '^sandboxer:' /etc/subgid || echo 'sandboxer:100000:65536' >>/etc/subgid
# The image's layers lose the file capabilities of newuidmap and newgidmap.
chmod u+s /usr/bin/newuidmap /usr/bin/newgidmap
chmod 0666 /dev/kvm
install -m 0755 "$guest" /usr/local/lib/sherlockos-sandbox-guest
install -m 0755 "$test_binary" /home/sandboxer/microvm
install -m 0755 "$timing_binary" /home/sandboxer/boot_time
install -m 0755 "$sherlock_binary" /home/sandboxer/sandboxes_vm

# podman build mounts an overlay over the build's folder, its upper layer in /var/tmp: an
# overlay's upper layer cannot be on the container's own overlay, so /var/tmp is a tmpfs here.
mount -t tmpfs -o mode=1777 tmpfs /var/tmp

runtime=/tmp/sandboxer-runtime
install -d -m 0700 -o sandboxer -g sandboxer "$runtime"
config=/home/sandboxer/.config/containers
install -d -o sandboxer -g sandboxer /home/sandboxer/.config "$config"
printf '[storage]\ndriver = "vfs"\n' >"$config/storage.conf"
printf '[engine]\ncgroup_manager = "cgroupfs"\nevents_logger = "file"\n' >"$config/containers.conf"
chown sandboxer:sandboxer "$config"/*.conf

su - sandboxer -c "
    set -e
    export XDG_RUNTIME_DIR=$runtime
    export CONTAINERS_STORAGE_CONF=$config/storage.conf CONTAINERS_CONF=$config/containers.conf
    export SHERLOCKOS_SANDBOX_VM=1 SHERLOCKOS_SANDBOX_CGROUPS=0
    export SHERLOCKOS_SANDBOX_GUEST=/usr/local/lib/sherlockos-sandbox-guest
    podman info --format '{{.Host.OCIRuntime.Name}} {{.Store.GraphDriverName}}'
    ./microvm --nocapture --test-threads=1
    # Sherlock's sandboxes as microVMs, through sherlockd's tools (lot L-35).
    ./sandboxes_vm --nocapture --test-threads=1
    # The time to a usable shell, against its budgets (lot L-21): each preset made twice, the
    # second from its image already there; stopped and started again.
    SHERLOCKOS_SANDBOX_BENCH=linux,python,linux,python ./boot_time --nocapture --test-threads=1
"
