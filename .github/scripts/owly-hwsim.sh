#!/usr/bin/env bash
# Owly's radio modes on mac80211_hwsim (ADR 0081, docs/apple-devices.md): the source the owly
# package builds, at its pin and checksum, with our patches applied in order, then upstream's
# hwsim test, which loads the module, puts three simulated radios in network namespaces of their
# own and runs every mode on them, with patch 0004's scenario (the access point moved to
# channel 1). Needs root through sudo, iw, hostapd and the kernel's mac80211_hwsim; run by
# .github/workflows/ci-owly.yml on a GitHub machine, never on a developer's: it loads and
# unloads a kernel module.
set -euo pipefail

repo=$(cd "$(dirname "$0")/../.." && pwd)
package="$repo/distro/packages/owly"
work=${1:?the work folder}

commit=$(sed -n 's/^_commit=\([0-9a-f]\{40\}\)$/\1/p' "$package/PKGBUILD")
sum=$(sed -n "s/^sha256sums=('\([0-9a-f]\{64\}\)'$/\1/p" "$package/PKGBUILD")
[[ -n $commit && -n $sum ]] || { echo "no pin or checksum in $package/PKGBUILD" >&2; exit 1; }

mkdir -p "$work"
archive="$work/owly-$commit.tar.gz"
curl -fsSL --retry 3 -o "$archive" "https://github.com/t4t5/owly/archive/$commit.tar.gz"
echo "$sum  $archive" | sha256sum -c -
tar -xzf "$archive" -C "$work"
source="$work/owly-$commit"
for patch in "$package"/0*.patch; do
    echo "applying $(basename "$patch")"
    patch -d "$source" -p1 --forward --no-backup-if-mismatch <"$patch"
done

cd "$source"
cargo test --locked -p owly-radio --test hwsim --no-run
# Upstream's `just hwsim`: the test binary run as root, asked to run (OWLY_HWSIM=1).
cargo test --locked -p owly-radio --test hwsim \
    --config "target.'cfg(all())'.runner = 'sudo OWLY_HWSIM=1'" -- --nocapture
