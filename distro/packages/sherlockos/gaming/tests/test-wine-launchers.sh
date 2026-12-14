#!/usr/bin/env bash
# Tests the helpers of the Windows launchers on Proton (lots G-16 to G-19, docs/games.md) in a
# home of their own, umu-run, curl and df stood in for: the first « open » downloads the
# installer, checks its signature, prepares the prefix, runs the installer and opens the
# launcher with its mark; an installer not signed is not run; `run` refuses a program outside
# the prefix; Ubisoft Connect's overlay set off before its installer, the user's settings kept;
# Battle.net's web views without the card, its DLL override, a game by its command line; the
# Rockstar Games Launcher's game by its folder.
# Then sherlockos-authenticode against a program signed here by a certificate authority of the
# test's: accepted, then refused once changed, by another signer, or under another root.
# `just test-update`, and the `scripts` job of the CI.
set -euo pipefail

here="$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)"
gaming="$here/.."
root="$(mktemp -d)"
trap 'rm -rf "$root"' EXIT

fail() {
    echo "FAIL: $*" >&2
    exit 1
}

# The helpers' library, with a signature check that trusts what the test says is signed: the
# real one is tested on its own below.
lib="$root/lib"
mkdir -p "$lib" "$root/bin" "$root/www"
cp "$gaming/wine-launcher.sh" "$lib/"
cat >"$lib/sherlockos-authenticode" <<'STUB'
import os, sys
with open(os.environ["FAKE_CALLS"], "a") as calls:
    print("authenticode", *sys.argv[2:], file=calls)
with open(sys.argv[1], "rb") as file:
    sys.exit(0 if file.read(9) == b"MZ signed" else 1)
STUB

# curl: the installer served from $root/www by its name, its size for --head.
cat >"$root/bin/curl" <<'STUB'
#!/usr/bin/env bash
out="" url="" head=0
while (($#)); do
    case $1 in
    --output) out=$2; shift 2 ;;
    --head) head=1; shift ;;
    --) url=$2; shift 2 ;;
    *) shift ;;
    esac
done
echo "curl $url" >>"$FAKE_CALLS"
file="$FAKE_WWW/${url##*/}"
[[ -f $file ]] || exit 22
if ((head)); then printf 'HTTP/1.1 200 OK\r\nContent-Length: %s\r\n' "$(stat -c %s "$file")"
else cp "$file" "$out"; fi
STUB
# umu-run: says what it ran and with what; the installer puts the launcher where
# $FAKE_INSTALLS_TO says (in the prefix).
cat >"$root/bin/umu-run" <<'STUB'
#!/usr/bin/env bash
echo "umu-run $* | GAMEID=$GAMEID STORE=$STORE PROTONPATH=$PROTONPATH VERB=${PROTON_VERB:-} MARK=${SHERLOCKOS_LAUNCHER:-} DLL=$WINEDLLOVERRIDES" >>"$FAKE_CALLS"
echo "card DXVK=${DXVK_FILTER_DEVICE_NAME:-} SELECT=${MESA_VK_DEVICE_SELECT:-} PRIME=${__NV_PRIME_RENDER_OFFLOAD:-}" >>"$FAKE_CALLS"
case $1 in
reg) exit 0 ;;
*/sherlockos/*/*.exe)
    mkdir -p "$(dirname "$WINEPREFIX/$FAKE_INSTALLS_TO")"
    echo MZ >"$WINEPREFIX/$FAKE_INSTALLS_TO"
    ;;
esac
STUB
# sherlockos-gpu-run --game: one card (nothing) unless $FAKE_CARDS: the reference laptop's.
cat >"$root/bin/sherlockos-gpu-run" <<'STUB'
#!/usr/bin/env bash
echo "gpu-run $*" >>"$FAKE_CALLS"
[[ -n ${FAKE_CARDS:-} ]] || exit 0
case $2 in
integrated | auto) printf '%s\n' MESA_VK_DEVICE_SELECT=1002:1636 DXVK_FILTER_DEVICE_NAME=RADV ;;
dedicated) printf '%s\n' __NV_PRIME_RENDER_OFFLOAD=1 MESA_VK_DEVICE_SELECT=10de:2560 DXVK_FILTER_DEVICE_NAME=NVIDIA ;;
esac
STUB
cat >"$root/bin/df" <<'STUB'
#!/bin/sh
printf 'Avail\n%s\n' "${FAKE_FREE:-500}"
STUB
chmod 755 "$root/bin/"*
export PATH="$root/bin:/usr/bin:/bin" FAKE_CALLS="$root/calls" FAKE_WWW="$root/www"
export HOME="$root/home" SHERLOCKOS_GAMING_LIB="$lib"
unset XDG_DATA_HOME XDG_CACHE_HOME PROTONPATH

# The EA app: EA's installer puts it in a folder of its version, moved afterwards.
ea="$gaming/sherlockos-ea-app"
prefix="$HOME/Games/ea-app"
launcher="drive_c/Program Files/Electronic Arts/EA Desktop/EA Desktop/EALauncher.exe"
export FAKE_INSTALLS_TO="drive_c/Program Files/Electronic Arts/EA Desktop/13.1.0/EA Desktop/EALauncher.exe"
printf 'MZ signed by EA\n' >"$root/www/EAappInstaller.exe"
[[ $("$ea" status) == absent ]] || fail "status before the install"

: >"$FAKE_CALLS"
"$ea" open >"$root/log" 2>&1 || { cat "$root/log" >&2; fail "the first open failed"; }
grep -q '^curl https://origin-a.akamaihd.net/EA-Desktop-Client-Download/installer-releases/EAappInstaller.exe$' "$FAKE_CALLS" ||
    fail "EA's installer not downloaded from EA"
grep -q "^umu-run reg add .* | GAMEID=umu-ea STORE=ea PROTONPATH=GE-Proton VERB= MARK= DLL=winemenubuilder.exe=d$" "$FAKE_CALLS" ||
    fail "the prefix not prepared with GE-Proton through umu"
grep -q "^umu-run $HOME/.cache/sherlockos/ea/EAappInstaller.exe EAX_LAUNCH_CLIENT=0 | .* VERB=run MARK= DLL" "$FAKE_CALLS" ||
    fail "the installer not run as Lutris runs it"
[[ -f $prefix/$launcher && -f $prefix/.sherlockos-proton ]] || fail "the EA app not in its usual place"
[[ ! -e $prefix/drive_c/Program\ Files/Electronic\ Arts/EA\ Desktop/13.1.0 ]] ||
    fail "the folder of its version stays"
grep -q "^umu-run $prefix/$launcher | GAMEID=umu-ea .* MARK=ea DLL" "$FAKE_CALLS" ||
    fail "the EA app not opened with its mark"
[[ ! -e $HOME/.local/share/sherlockos/games/ea-install ]] || fail "the state stays after the install"
grep -q 'install of EA app' "$HOME/.local/share/sherlockos/games/ea-install.log" || fail "no log"
[[ $("$ea" status) == installed ]] || fail "status after the install"

# The next « open »: the EA app only.
: >"$FAKE_CALLS"
"$ea" open >/dev/null 2>&1 || fail "the second open failed"
! grep -q '^curl\|EAappInstaller' "$FAKE_CALLS" || fail "installed again"
grep -q "^umu-run $prefix/$launcher |" "$FAKE_CALLS" || fail "not opened the second time"

# A game of the prefix, with its arguments; never a program outside the prefix's drive_c.
game="$prefix/drive_c/Program Files/EA Games/The Sims 4/Game/Bin/TS4_x64.exe"
mkdir -p "$(dirname "$game")" && echo MZ >"$game"
: >"$FAKE_CALLS"
"$ea" run --prefix "$prefix" -- "$game" -x >/dev/null 2>&1 || fail "the game not run"
grep -q "^umu-run $game -x | GAMEID=umu-ea .* MARK=ea DLL" "$FAKE_CALLS" || fail "the game run without its mark"
echo MZ >"$root/other.exe"
ln -s "$root/other.exe" "$prefix/drive_c/link.exe"
for bad in "$root/other.exe" "$prefix/drive_c/link.exe" "$prefix/drive_c/../../x.exe" relative.exe; do
    if "$ea" run -- "$bad" >/dev/null 2>&1; then fail "ran $bad"; fi
done
"$ea" launch -- 'origin2://game/launch?offerIds=1' >/dev/null 2>&1 || fail "launch with an address"
grep -q "^umu-run $prefix/$launcher origin2://game/launch?offerIds=1 |" "$FAKE_CALLS" ||
    fail "the address not handed to the EA app"

grep -q '^card DXVK= SELECT= PRIME=$' "$FAKE_CALLS" || fail "a card given on a machine with one"

# Two cards (lot G-21): the EA app and its games see one, « Menu »'s, « Automatique » the AMD
# chip; a card the user set is kept.
export FAKE_CARDS=1
: >"$FAKE_CALLS"
"$ea" launch >/dev/null 2>&1 || fail "launch with two cards"
grep -q '^gpu-run --game auto$' "$FAKE_CALLS" || fail "« Automatique » not asked"
grep -q '^card DXVK=RADV SELECT=1002:1636 PRIME=$' "$FAKE_CALLS" || fail "the AMD chip not given"
mkdir -p "$HOME/.local/state/sherlockos"
printf 'done=1\ncard=dedicated\n' >"$HOME/.local/state/sherlockos/games-onboarding"
: >"$FAKE_CALLS"
"$ea" run -- "$game" >/dev/null 2>&1 || fail "run with « Menu »'s card"
grep -q '^card DXVK=NVIDIA SELECT=10de:2560 PRIME=1$' "$FAKE_CALLS" || fail "« Menu »'s card not given"
: >"$FAKE_CALLS"
DXVK_FILTER_DEVICE_NAME=Intel "$ea" launch >/dev/null 2>&1 || fail "launch with the user's card"
grep -q '^card DXVK=Intel SELECT= PRIME=$' "$FAKE_CALLS" || fail "the user's card replaced"
rm -f "$HOME/.local/state/sherlockos/games-onboarding"
unset FAKE_CARDS

# An installer not signed by EA: not run, the install failed with its reason.
rm -rf "$HOME"
printf 'MZ not signed\n' >"$root/www/EAappInstaller.exe"
: >"$FAKE_CALLS"
if "$ea" install >/dev/null 2>&1; then fail "an installer not signed was accepted"; fi
! grep -q 'EAappInstaller.exe EAX' "$FAKE_CALLS" || fail "an installer not signed was run"
[[ $("$ea" status) == "failed checksum" ]] || fail "status of a refused installer: $("$ea" status)"
[[ ! -e $HOME/.cache/sherlockos/ea/EAappInstaller.exe ]] || fail "a refused installer kept"

# Too little room: nothing downloaded.
rm -rf "$HOME"
: >"$FAKE_CALLS"
if FAKE_FREE=3 "$ea" install >/dev/null 2>&1; then fail "installed without room"; fi
[[ $("$ea" status) == "failed space" ]] || fail "status without room"
! grep -q '^curl' "$FAKE_CALLS" || fail "downloaded without room"

# Ubisoft Connect: its installer silent, signed by Ubisoft under Microsoft's root, pinned; its
# overlay off before it runs, unless the user's settings are there.
ubisoft="$gaming/sherlockos-ubisoft-connect"
prefix="$HOME/Games/ubisoft-connect"
export FAKE_INSTALLS_TO="drive_c/Program Files (x86)/Ubisoft/Ubisoft Game Launcher/UbisoftConnect.exe"
printf 'MZ signed by Ubisoft\n' >"$root/www/UbisoftConnectInstaller.exe"
: >"$FAKE_CALLS"
"$ubisoft" open >"$root/log" 2>&1 || { cat "$root/log" >&2; fail "Ubisoft Connect's first open failed"; }
grep -q '^curl https://ubistatic3-a.akamaihd.net/orbit/launcher_installer/UbisoftConnectInstaller.exe$' "$FAKE_CALLS" ||
    fail "Ubisoft's installer not downloaded from Ubisoft"
grep -q '^authenticode --signer UBISOFT ENTERTAINMENT INC. --root 5367f20c7ade0e2bca790915056d086b720c33c1fa2a2661acf787e3292e1270$' "$FAKE_CALLS" ||
    fail "Ubisoft's signer or Microsoft's root not asked"
grep -q "^umu-run $HOME/.cache/sherlockos/ubisoft/UbisoftConnectInstaller.exe /S | GAMEID=umu-ubisoftconnect STORE=ubisoft " "$FAKE_CALLS" ||
    fail "Ubisoft's installer not run silently"
grep -q '^  enabled: false$' "$prefix/drive_c/users/steamuser/AppData/Local/Ubisoft Game Launcher/settings.yaml" ||
    fail "the overlay not turned off"
grep -q "^umu-run $prefix/$FAKE_INSTALLS_TO | .* MARK=ubisoft DLL" "$FAKE_CALLS" || fail "Ubisoft Connect not opened"
"$ubisoft" launch -- uplay://launch/5595/0 >/dev/null 2>&1 || fail "a game's address"
grep -q "^umu-run $prefix/$FAKE_INSTALLS_TO uplay://launch/5595/0 |" "$FAKE_CALLS" ||
    fail "the address not handed to Ubisoft Connect"
rm -rf "$prefix"
mkdir -p "$prefix/drive_c/users/steamuser/AppData/Local/Ubisoft Game Launcher"
echo 'mine: true' >"$prefix/drive_c/users/steamuser/AppData/Local/Ubisoft Game Launcher/settings.yaml"
"$ubisoft" install >/dev/null 2>&1 || fail "Ubisoft Connect's second install failed"
[[ $(cat "$prefix/drive_c/users/steamuser/AppData/Local/Ubisoft Game Launcher/settings.yaml") == "mine: true" ]] ||
    fail "the user's settings changed"

# Battle.net: Blizzard's installer by the address that sends to the latest; its web views
# without the graphics card; Windows' location API off; a game by Battle.net's command line.
battlenet="$gaming/sherlockos-battlenet"
prefix="$HOME/Games/battlenet"
export FAKE_INSTALLS_TO="drive_c/Program Files (x86)/Battle.net/Battle.net Launcher.exe"
printf 'MZ signed by Blizzard\n' >"$root/www/getInstallerForGame?os=win&gameProgram=BATTLENET_APP&version=Live"
: >"$FAKE_CALLS"
"$battlenet" open >"$root/log" 2>&1 || { cat "$root/log" >&2; fail "Battle.net's first open failed"; }
grep -q '^authenticode --signer Blizzard Entertainment, Inc.$' "$FAKE_CALLS" || fail "Blizzard's signer not asked"
grep -q "^umu-run $HOME/.cache/sherlockos/battlenet/Battle.net-Setup.exe | GAMEID=umu-battlenet STORE=battlenet .* DLL=winemenubuilder.exe=d;locationapi=d$" "$FAKE_CALLS" ||
    fail "Blizzard's installer not run with the location API off"
grep -q '"HardwareAcceleration": "false"' "$prefix/drive_c/users/steamuser/AppData/Roaming/Battle.net/Battle.net.config" ||
    fail "Battle.net's hardware acceleration not turned off"
client="$prefix/drive_c/Program Files (x86)/Battle.net/Battle.net.exe"
echo MZ >"$client"
"$battlenet" run -- "$client" '--exec=launch WTCG' >/dev/null 2>&1 || fail "Hearthstone through Battle.net"
grep -q "^umu-run $client --exec=launch WTCG | .* MARK=battlenet " "$FAKE_CALLS" ||
    fail "Battle.net not asked for Hearthstone"

# The Rockstar Games Launcher: Rockstar's installer, its signer; a game by the launcher's own
# command line.
rockstar="$gaming/sherlockos-rockstar"
prefix="$HOME/Games/rockstar"
export FAKE_INSTALLS_TO="drive_c/Program Files/Rockstar Games/Launcher/Launcher.exe"
printf 'MZ signed by Rockstar\n' >"$root/www/Rockstar-Games-Launcher.exe"
: >"$FAKE_CALLS"
"$rockstar" open >"$root/log" 2>&1 || { cat "$root/log" >&2; fail "Rockstar's first open failed"; }
grep -q '^curl https://gamedownloads.rockstargames.com/public/installer/Rockstar-Games-Launcher.exe$' "$FAKE_CALLS" ||
    fail "Rockstar's installer not downloaded from Rockstar"
grep -q '^authenticode --signer Rockstar Games, Inc.$' "$FAKE_CALLS" || fail "Rockstar's signer not asked"
grep -q "^umu-run $prefix/$FAKE_INSTALLS_TO | GAMEID=umu-rockstar STORE=none .* MARK=rockstar " "$FAKE_CALLS" ||
    fail "the Rockstar Games Launcher not opened"
"$rockstar" run -- "$prefix/$FAKE_INSTALLS_TO" -launchTitleInFolder 'C:\Program Files\Rockstar Games\Grand Theft Auto V' >/dev/null 2>&1 ||
    fail "GTA V through the launcher"
grep -qF "umu-run $prefix/$FAKE_INSTALLS_TO -launchTitleInFolder C:\Program Files\Rockstar Games\Grand Theft Auto V |" "$FAKE_CALLS" ||
    fail "the launcher not asked for GTA V"

# sherlockos-authenticode against a program signed here: a certificate authority, a publisher's
# certificate for code signing, a PE file signed by it as Authenticode signs one (CMS form).
pki="$root/pki"
mkdir -p "$pki"
openssl req -x509 -newkey rsa:2048 -nodes -keyout "$pki/ca.key" -out "$pki/ca.pem" -days 30 \
    -subj "/O=Test Root/CN=Test Root" 2>/dev/null
openssl req -newkey rsa:2048 -nodes -keyout "$pki/leaf.key" -out "$pki/leaf.csr" \
    -subj "/O=Test Publisher, Inc./CN=Test Publisher" 2>/dev/null
printf 'extendedKeyUsage=codeSigning\n' >"$pki/ext"
openssl x509 -req -in "$pki/leaf.csr" -CA "$pki/ca.pem" -CAkey "$pki/ca.key" -CAcreateserial \
    -out "$pki/leaf.pem" -days 30 -extfile "$pki/ext" 2>/dev/null
python3 -I - "$pki" <<'EOF'
import hashlib, struct, subprocess, sys
pki = sys.argv[1]
# A PE32+ file: DOS header, PE signature, COFF header, optional header with 16 directories.
optional = bytearray(240)
struct.pack_into("<H", optional, 0, 0x20B)
struct.pack_into("<I", optional, 108, 16)
pe = bytearray(b"MZ" + bytes(0x3A) + struct.pack("<I", 0x40))
pe += b"PE\0\0" + struct.pack("<HHIIIHH", 0x8664, 0, 0, 0, 0, 240, 0x22) + optional
pe += b"a game" * 100
pe += bytes(-len(pe) % 8)
opt = 0x40 + 24
entry = opt + 112 + 4 * 8
digest = hashlib.sha256(pe[: opt + 64] + pe[opt + 68 : entry] + pe[entry + 8 :]).digest()
def der(tag, body):
    n = len(body)
    size = bytes([n]) if n < 128 else bytes([0x80 | ((n.bit_length() + 7) // 8)]) + n.to_bytes((n.bit_length() + 7) // 8, "big")
    return bytes([tag]) + size + body
spc_pe = bytes.fromhex("060a2b06010401823702010f")
sha256 = bytes.fromhex("0609608648016503040201")
content = der(0x30, der(0x30, spc_pe) + der(0x30, der(0x30, sha256 + b"\x05\x00") + der(0x04, digest)))
open(f"{pki}/content.der", "wb").write(content)
subprocess.run(["openssl", "cms", "-sign", "-binary", "-nodetach", "-outform", "DER",
    "-econtent_type", "1.3.6.1.4.1.311.2.1.4", "-md", "sha256", "-signer", f"{pki}/leaf.pem",
    "-inkey", f"{pki}/leaf.key", "-certfile", f"{pki}/ca.pem", "-in", f"{pki}/content.der",
    "-out", f"{pki}/signature.der"], check=True)
signature = open(f"{pki}/signature.der", "rb").read()
table = struct.pack("<IHH", 8 + len(signature), 0x200, 2) + signature
table += bytes(-len(table) % 8)
struct.pack_into("<II", pe, entry, len(pe), len(table))
open(f"{pki}/signed.exe", "wb").write(bytes(pe) + table)
EOF
check() { python3 -I "$gaming/sherlockos-authenticode" "$@"; }
check "$pki/signed.exe" --signer "Test Publisher, Inc." --ca-file "$pki/ca.pem" >/dev/null ||
    fail "a program signed by the publisher refused"
if check "$pki/signed.exe" --signer "Electronic Arts, Inc." --ca-file "$pki/ca.pem" 2>/dev/null; then
    fail "a program signed by another accepted"
fi
if check "$pki/signed.exe" --signer "Test Publisher, Inc." 2>/dev/null; then
    fail "a root out of the system's bundle trusted"
fi
fingerprint=$(openssl x509 -in "$pki/ca.pem" -noout -fingerprint -sha256 | cut -d= -f2)
check "$pki/signed.exe" --signer "Test Publisher, Inc." --root "$fingerprint" --ca-file /dev/null >/dev/null ||
    fail "a pinned root carried by the signature refused"
cp "$pki/signed.exe" "$pki/changed.exe"
printf 'X' | dd of="$pki/changed.exe" bs=1 seek=300 conv=notrunc 2>/dev/null
if check "$pki/changed.exe" --signer "Test Publisher, Inc." --ca-file "$pki/ca.pem" 2>/dev/null; then
    fail "a program changed after its signature accepted"
fi
if check "$here/test-wine-launchers.sh" --signer "Test Publisher, Inc." 2>/dev/null; then
    fail "a file that is no program accepted"
fi

echo "test-wine-launchers: ok"
