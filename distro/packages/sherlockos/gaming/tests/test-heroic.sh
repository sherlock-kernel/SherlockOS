#!/usr/bin/env bash
# Tests sherlockos-heroic with flatpak and curl stood in for, in a home of its own: the first
# « open » installs Heroic's Flatpak, puts GE-Proton (checked) in Heroic's tools and writes
# Heroic's defaults, then opens it; the next one opens it only; a config.json of Heroic's is
# never changed; a GE-Proton whose checksum does not match is not used. `just test-update`, and
# the `scripts` job of the CI.
set -euo pipefail

here="$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)"
script="$here/../sherlockos-heroic"
root="$(mktemp -d)"
trap 'rm -rf "$root"' EXIT

# GE-Proton's release, as GitHub serves it: an archive holding GE-Proton10-25/proton.
release="$root/release"
mkdir -p "$release/GE-Proton10-25"
printf '#!/usr/bin/env python3\n' >"$release/GE-Proton10-25/proton"
tar -czf "$release/GE-Proton10-25.tar.gz" -C "$release" GE-Proton10-25
size=$(stat -c %s "$release/GE-Proton10-25.tar.gz")
cat >"$release/latest.json" <<EOF
{"tag_name": "GE-Proton10-25", "assets": [
  {"name": "GE-Proton10-25-aarch64.tar.gz", "size": 1, "browser_download_url": "https://github.test/GE-Proton10-25-aarch64.tar.gz"},
  {"name": "GE-Proton10-25.sha512sum", "size": 160, "browser_download_url": "https://github.test/GE-Proton10-25.sha512sum"},
  {"name": "GE-Proton10-25.tar.gz", "size": $size, "browser_download_url": "https://github.test/GE-Proton10-25.tar.gz"}
]}
EOF
(cd "$release" && sha512sum GE-Proton10-25.tar.gz >GE-Proton10-25.sha512sum)

install -d "$root/bin"
# curl: the release's files by their address, written to --output or printed.
cat >"$root/bin/curl" <<'STUB'
#!/usr/bin/env bash
out="" url=""
while (($#)); do
    case $1 in
    --output) out=$2; shift 2 ;;
    --) url=$2; shift 2 ;;
    *) shift ;;
    esac
done
echo "$url" >>"$FAKE_CALLS"
case $url in
*/releases/latest) file=latest.json ;;
*) file=${url##*/} ;;
esac
[[ -f $FAKE_RELEASE/$file ]] || exit 22
if [[ -n $out ]]; then cp "$FAKE_RELEASE/$file" "$out"; else cat "$FAKE_RELEASE/$file"; fi
STUB
# flatpak: Heroic installed for the user once `install` ran; `run` says so.
cat >"$root/bin/flatpak" <<'STUB'
#!/usr/bin/env bash
echo "flatpak $*" >>"$FAKE_CALLS"
case $1 in
info) [[ $2 == --user && -f $FAKE_ROOT/installed ]] ;;
remote-add) exit 0 ;;
install) touch "$FAKE_ROOT/installed" ;;
run) echo "opened $2" >>"$FAKE_CALLS" ;;
*) exit 2 ;;
esac
STUB
chmod 755 "$root/bin/"*
export PATH="$root/bin:/usr/bin:/bin" FAKE_CALLS="$root/calls" FAKE_RELEASE="$release"
export FAKE_ROOT="$root" HOME="$root/home"
unset XDG_DATA_HOME XDG_CONFIG_HOME XDG_CACHE_HOME
heroic="$HOME/.var/app/com.heroicgameslauncher.hgl/config/heroic"

fail() {
    echo "FAIL: $*" >&2
    exit 1
}

# The first « open »: everything, then Heroic opened.
: >"$FAKE_CALLS"
"$script" open >"$root/log" 2>&1 || { cat "$root/log" >&2; fail "the first open failed"; }
grep -q '^flatpak install --user --noninteractive flathub com.heroicgameslauncher.hgl$' "$FAKE_CALLS" ||
    fail "Heroic's Flatpak not installed for the user"
grep -q '^flatpak remote-add --user --if-not-exists flathub ' "$FAKE_CALLS" ||
    fail "Flathub not added to the user's installation"
grep -q '^opened com.heroicgameslauncher.hgl$' "$FAKE_CALLS" || fail "Heroic not opened"
[[ -f $heroic/tools/proton/GE-Proton10-25/proton ]] || fail "GE-Proton not in Heroic's tools"
python3 -I - "$heroic/config.json" "$heroic/tools/proton/GE-Proton10-25/proton" "$HOME" <<'EOF' ||
import json, sys
path, proton, home = sys.argv[1:]
config = json.load(open(path))
settings = config["defaultSettings"]
assert config["version"] == "v0", config
assert settings["wineVersion"] == {"bin": proton, "name": "GE-Proton10-25", "type": "proton"}, settings
assert settings["disableUMU"] is False, settings
assert settings["defaultWinePrefixDir"] == home + "/Games/Heroic/Prefixes", settings
assert settings["winePrefix"] == home + "/Games/Heroic/Prefixes/shared", settings
EOF
    fail "Heroic's defaults are not GE-Proton through umu"
[[ ! -e $HOME/.local/share/sherlockos/games/heroic-install ]] || fail "the state stays after the install"
[[ $("$script" status) == installed ]] || fail "status after the install"

# The next « open »: Heroic only, nothing downloaded again.
: >"$FAKE_CALLS"
"$script" open >/dev/null 2>&1 || fail "the second open failed"
! grep -q 'github.test\|releases/latest\|flatpak install' "$FAKE_CALLS" || fail "installed again"
grep -q '^opened ' "$FAKE_CALLS" || fail "Heroic not opened the second time"

# Heroic started before by the user: its settings are kept, nothing downloaded.
rm -rf "$HOME" "$root/installed"
mkdir -p "$heroic"
echo '{"defaultSettings": {"wineVersion": {"name": "Proton-CachyOS"}}, "version": "v0"}' >"$heroic/config.json"
before=$(cat "$heroic/config.json")
: >"$FAKE_CALLS"
"$script" open >/dev/null 2>&1 || fail "open with the user's settings failed"
[[ $(cat "$heroic/config.json") == "$before" ]] || fail "the user's config.json changed"
! grep -q 'github.test' "$FAKE_CALLS" || fail "GE-Proton downloaded for a Heroic set up already"
grep -q '^opened ' "$FAKE_CALLS" || fail "Heroic not opened over the user's settings"

# A checksum that does not match: no GE-Proton, no defaults, Heroic not opened.
rm -rf "$HOME" "$root/installed"
printf '%0128d  GE-Proton10-25.tar.gz\n' 0 >"$release/GE-Proton10-25.sha512sum"
: >"$FAKE_CALLS"
if "$script" open >/dev/null 2>&1; then fail "a bad checksum was accepted"; fi
[[ ! -e $heroic/tools/proton/GE-Proton10-25 && ! -e $heroic/config.json ]] ||
    fail "a GE-Proton not checked was used"
! grep -q '^opened ' "$FAKE_CALLS" || fail "Heroic opened without its defaults"
[[ $("$script" status) == installed ]] || fail "status: the Flatpak is installed"
rm -f "$root/installed"
[[ $("$script" status) == absent ]] || fail "status without Heroic"

echo "sherlockos-heroic: ok"
