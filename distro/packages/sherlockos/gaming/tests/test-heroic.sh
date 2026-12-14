#!/usr/bin/env bash
# Tests sherlockos-heroic with flatpak and curl stood in for, in a home of its own: the first
# « open » installs Heroic's Flatpak, puts GE-Proton (checked) in Heroic's tools and writes
# Heroic's defaults, then opens it; the next one opens it only; a config.json of Heroic's is
# never changed; a GE-Proton whose checksum does not match is not used; GE-Proton's release
# named as before 11-17 still read; HoYoverse's games get UMU_USE_STEAM and the two others in
# their own settings, only when missing and only while Heroic is not running. `just
# test-update`, and the `scripts` job of the CI.
set -euo pipefail

here="$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)"
script="$here/../sherlockos-heroic"
root="$(mktemp -d)"
trap 'rm -rf "$root"' EXIT

# GE-Proton's release, as GitHub serves it: since 11-17, GE-Proton11-17-x86_64.tar.gz holding
# GE-Proton11-17-x86_64/proton, beside its sha512sum and their aarch64 siblings; until 11-16,
# GE-Proton10-25.tar.gz holding GE-Proton10-25/proton (`make_release <tag> <suffix>`).
release="$root/release"
make_release() {
    local tag=$1 suffix=$2 name size
    name=$tag$suffix
    rm -rf "$release"
    mkdir -p "$release/$name"
    printf '#!/usr/bin/env python3\n' >"$release/$name/proton"
    tar -czf "$release/$name.tar.gz" -C "$release" "$name"
    size=$(stat -c %s "$release/$name.tar.gz")
    (cd "$release" && sha512sum "$name.tar.gz" >"$name.sha512sum")
    cat >"$release/latest.json" <<EOF
{"tag_name": "$tag", "assets": [
  {"name": "$tag-aarch64.sha512sum", "size": 160, "browser_download_url": "https://github.test/$tag-aarch64.sha512sum"},
  {"name": "$tag-aarch64.tar.gz", "size": 1, "browser_download_url": "https://github.test/$tag-aarch64.tar.gz"},
  {"name": "$name.sha512sum", "size": 160, "browser_download_url": "https://github.test/$name.sha512sum"},
  {"name": "$name.tar.gz", "size": $size, "browser_download_url": "https://github.test/$name.tar.gz"}
]}
EOF
}
make_release GE-Proton11-17 -x86_64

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
# flatpak: Heroic installed for the user once `install` ran; `run` says so; `ps` lists it while
# $FAKE_ROOT/running is there. pgrep never sees a Heroic of the machine's own.
cat >"$root/bin/flatpak" <<'STUB'
#!/usr/bin/env bash
echo "flatpak $*" >>"$FAKE_CALLS"
case $1 in
info) [[ $2 == --user && -f $FAKE_ROOT/installed ]] ;;
remote-add) exit 0 ;;
install) touch "$FAKE_ROOT/installed" ;;
run) echo "opened $2" >>"$FAKE_CALLS" ;;
ps) if [[ -f $FAKE_ROOT/running ]]; then echo com.heroicgameslauncher.hgl; fi ;;
*) exit 2 ;;
esac
STUB
printf '#!/bin/sh\nexit 1\n' >"$root/bin/pgrep"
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
[[ -f $heroic/tools/proton/GE-Proton11-17-x86_64/proton ]] || fail "GE-Proton not in Heroic's tools"
python3 -I - "$heroic/config.json" "$heroic/tools/proton/GE-Proton11-17-x86_64/proton" "$HOME" <<'EOF' ||
import json, sys
path, proton, home = sys.argv[1:]
config = json.load(open(path))
settings = config["defaultSettings"]
assert config["version"] == "v0", config
assert settings["wineVersion"] == {"bin": proton, "name": "GE-Proton11-17-x86_64", "type": "proton"}, settings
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
printf '%0128d  GE-Proton11-17-x86_64.tar.gz\n' 0 >"$release/GE-Proton11-17-x86_64.sha512sum"
: >"$FAKE_CALLS"
if "$script" open >/dev/null 2>&1; then fail "a bad checksum was accepted"; fi
[[ ! -e $heroic/tools/proton/GE-Proton11-17-x86_64 && ! -e $heroic/config.json ]] ||
    fail "a GE-Proton not checked was used"
! grep -q '^opened ' "$FAKE_CALLS" || fail "Heroic opened without its defaults"
[[ $("$script" status) == installed ]] || fail "status: the Flatpak is installed"
rm -f "$root/installed"
[[ $("$script" status) == absent ]] || fail "status without Heroic"

# GE-Proton's release named as before 11-17: GE-Proton10-25.tar.gz, its folder GE-Proton10-25.
rm -rf "$HOME" "$root/installed"
make_release GE-Proton10-25 ""
"$script" open >"$root/log" 2>&1 || { cat "$root/log" >&2; fail "the open on the old names failed"; }
[[ -f $heroic/tools/proton/GE-Proton10-25/proton ]] || fail "GE-Proton10-25 not in Heroic's tools"
grep -q '"name": "GE-Proton10-25"' "$heroic/config.json" || fail "Heroic's default is not GE-Proton10-25"

# HoYoverse's games: Genshin Impact by its title (settings Heroic wrote, without environment),
# Petit Planet by its files (a title not known, Heroic's and the user's variables already there),
# Fortnite left alone, a game without settings yet given them, a DLC skipped.
legendary="$heroic/legendaryConfig/legendary"
games="$HOME/Games/Heroic"
mkdir -p "$legendary" "$heroic/GamesConfig" "$games/PetitPlanet/Game" "$games/Fortnite" "$games/ZZZ"
touch "$games/PetitPlanet/launcher_epic.exe" "$games/PetitPlanet/Game/mhypbase.dll"
cat >"$legendary/installed.json" <<EOF
{
  "41869934302e4b8cafac2d3c0e7c293d": {"app_name": "41869934302e4b8cafac2d3c0e7c293d", "title": "Genshin Impact",
    "install_path": "/run/media/absent/Genshin", "executable": "launcher_epic.exe", "is_dlc": false, "platform": "Windows"},
  "petitplanet": {"app_name": "petitplanet", "title": "PETIT PLANET™ (Early Access)",
    "install_path": "$games/PetitPlanet", "executable": "launcher_epic.exe", "is_dlc": false, "platform": "Windows"},
  "Fortnite": {"app_name": "Fortnite", "title": "Fortnite", "install_path": "$games/Fortnite",
    "executable": "FortniteLauncher.exe", "is_dlc": false, "platform": "Windows"},
  "zzz": {"app_name": "zzz", "title": "Zenless Zone Zero", "install_path": "$games/ZZZ",
    "executable": "launcher_epic.exe", "is_dlc": false, "platform": "Windows"},
  "dlc": {"app_name": "dlc", "title": "Honkai: Star Rail", "install_path": "$games/ZZZ", "is_dlc": true}
}
EOF
python3 -I - "$heroic/config.json" <<'EOF'
import json, sys
config = json.load(open(sys.argv[1]))
config["defaultSettings"]["enviromentOptions"] = [{"key": "DXVK_HUD", "value": "fps"}]
json.dump(config, open(sys.argv[1], "w"))
EOF
cat >"$heroic/GamesConfig/41869934302e4b8cafac2d3c0e7c293d.json" <<'EOF'
{"41869934302e4b8cafac2d3c0e7c293d": {"disableUMU": false, "showFps": true}, "version": "v0", "explicit": true}
EOF
cat >"$heroic/GamesConfig/petitplanet.json" <<'EOF'
{"petitplanet": {"enviromentOptions": [{"key": "UMU_USE_STEAM", "value": "0"}, {"key": "PROTON_USE_XALIA=1", "value": ""}],
  "wrapperOptions": [], "useGameMode": true}, "version": "v0", "explicit": true}
EOF
echo '{"Fortnite": {"showFps": true}, "version": "v0", "explicit": true}' >"$heroic/GamesConfig/Fortnite.json"
fortnite=$(cat "$heroic/GamesConfig/Fortnite.json")

# Heroic running: nothing written, `open` still opens it.
touch "$root/running"
genshin=$(cat "$heroic/GamesConfig/41869934302e4b8cafac2d3c0e7c293d.json")
"$script" fix-games >"$root/log" 2>&1 || fail "fix-games failed while Heroic runs"
grep -q 'Heroic is running' "$root/log" || fail "fix-games does not say Heroic runs"
[[ $(cat "$heroic/GamesConfig/41869934302e4b8cafac2d3c0e7c293d.json") == "$genshin" ]] ||
    fail "a game's settings written while Heroic runs"
[[ ! -e $heroic/GamesConfig/zzz.json ]] || fail "a game's settings made while Heroic runs"
rm -f "$root/running"

# Heroic not running: `open` writes them, then opens Heroic.
: >"$FAKE_CALLS"
"$script" open >"$root/log" 2>&1 || { cat "$root/log" >&2; fail "open with HoYoverse's games failed"; }
grep -q '^opened ' "$FAKE_CALLS" || fail "Heroic not opened after the games' settings"
[[ $(cat "$heroic/GamesConfig/Fortnite.json") == "$fortnite" ]] || fail "Fortnite's settings changed"
[[ ! -e $heroic/GamesConfig/dlc.json ]] || fail "a DLC was given settings"
python3 -I - "$heroic/GamesConfig" <<'EOF' || fail "HoYoverse's games' settings are not right"
import json, os, sys
folder = sys.argv[1]
def env(app):
    config = json.load(open(os.path.join(folder, app + ".json")))
    assert config["version"] == "v0" and config["explicit"] is True, config
    return config[app], [(o["key"], o["value"]) for o in config[app]["enviromentOptions"]]
ours = [("UMU_USE_STEAM", "1"), ("WINE_DISABLE_VULKAN_OPWR", "1"), ("PROTON_USE_XALIA", "0")]
settings, options = env("41869934302e4b8cafac2d3c0e7c293d")
assert settings["showFps"] is True and settings["disableUMU"] is False, settings
assert options == [("DXVK_HUD", "fps")] + ours, options
settings, options = env("petitplanet")
assert settings["useGameMode"] is True and settings["wrapperOptions"] == [], settings
assert options == [("UMU_USE_STEAM", "0"), ("PROTON_USE_XALIA=1", ""), ("WINE_DISABLE_VULKAN_OPWR", "1")], options
settings, options = env("zzz")
assert set(settings) == {"enviromentOptions"}, settings
assert options == [("DXVK_HUD", "fps")] + ours, options
EOF

# Again: nothing missing, nothing written.
before=$(cat "$heroic"/GamesConfig/*.json)
"$script" fix-games >"$root/log" 2>&1 || fail "the second fix-games failed"
[[ $(cat "$heroic"/GamesConfig/*.json) == "$before" ]] || fail "the games' settings written twice"
! grep -q 'added' "$root/log" || fail "the second fix-games added something"

echo "sherlockos-heroic: ok"
