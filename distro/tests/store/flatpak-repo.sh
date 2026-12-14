#!/usr/bin/env bash
# The Flatpak test remote of the bench's mirror (lot ST-08, docs/store.md): an application and the
# runtime it names, made by hand rather than built (the bench never reaches Flathub, ADR 0055,
# and a real runtime is hundreds of MiB), exported to an OSTree repository signed by the
# throwaway key, with the application's AppStream data. Nothing in it runs: the store's test
# installs and removes it. Called by prepare.sh in the Arch container, flatpak installed, the key
# in GNUPGHOME.
#
#   flatpak-repo.sh REPOSITORY KEY_ID
set -euo pipefail

[[ $# -eq 2 ]] || { printf 'flatpak-repo: usage: flatpak-repo.sh REPOSITORY KEY_ID\n' >&2; exit 2; }
repository="$1"
key="$2"
app=org.sherlockos.BenchApp
runtime=org.sherlockos.BenchPlatform
arch="$(flatpak --default-arch)"
work="$(mktemp -d)"
trap 'rm -rf "$work"' EXIT

# The runtime: its metadata and one file. flatpak's export of a runtime reads usr/ and wants
# files/ to be there.
install -d "$work/runtime/usr" "$work/runtime/files"
printf '[Runtime]\nname=%s\nruntime=%s/%s/stable\nsdk=%s/%s/stable\n' "$runtime" "$runtime" "$arch" "$runtime" "$arch" \
    >"$work/runtime/metadata"
printf 'The runtime of the store test application of SherlockOS: nothing to run.\n' >"$work/runtime/usr/README"

# The application: a program, and its component where flatpak build-update-repo reads it for the
# remote's AppStream branch.
install -d "$work/app/files/bin" "$work/app/files/share/app-info/xmls"
printf '[Application]\nname=%s\nruntime=%s/%s/stable\nsdk=%s/%s/stable\n' "$app" "$runtime" "$arch" "$runtime" "$arch" \
    >"$work/app/metadata"
printf '#!/bin/sh\necho "The store test application of SherlockOS."\n' >"$work/app/files/bin/bench-app"
chmod 755 "$work/app/files/bin/bench-app"
gzip -n >"$work/app/files/share/app-info/xmls/$app.xml.gz" <<EOF
<?xml version="1.0" encoding="UTF-8"?>
<components version="0.14" origin="flatpak">
  <component type="desktop-application">
    <id>$app</id>
    <name>Bench application</name>
    <summary>The test application of the store of SherlockOS</summary>
    <project_license>GPL-3.0-or-later</project_license>
    <launchable type="desktop-id">$app.desktop</launchable>
    <bundle type="flatpak" runtime="$runtime/$arch/stable" sdk="$runtime/$arch/stable">app/$app/$arch/stable</bundle>
  </component>
</components>
EOF
flatpak build-finish --command=bench-app "$work/app" >/dev/null

flatpak build-export --runtime --gpg-sign="$key" "$repository" "$work/runtime" stable >/dev/null
flatpak build-export --gpg-sign="$key" "$repository" "$work/app" stable >/dev/null
flatpak build-update-repo --gpg-sign="$key" "$repository" >/dev/null
printf 'flatpak-repo: %s and %s in the test remote, signed by the throwaway key\n' "$app" "$runtime"
