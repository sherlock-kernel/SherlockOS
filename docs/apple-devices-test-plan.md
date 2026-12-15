# Files with Apple devices: the manual test plan

What only a real card and an Apple device can confirm (ADR 0072), on the reference laptop
(MediaTek MT7921 `14c3:7961`, driver `mt7921e`) with an iPhone, after the update that brings
the `owly` package. Every step says what to do and what to see. Write down what differs, with
the time it took, and keep the logs (`journalctl -b -u owlyd`, `journalctl --user -b`).

No test of the CI replaces this: the CI builds the package and runs its unit tests, installs and
updates a system in QEMU, where there is no Wi-Fi card at all.

## What the package does on its own: nothing

Built so that a machine whose card cannot, or whose user never asks, is left as it was:

- **No service at boot.** `owlyd` is started by D-Bus when something calls it; its unit is never
  enabled (the package checks it at build time) and the image ships no preset that would.
  `hostapd` is installed for Owly's hidden access point and is never enabled either.
- **No Wi-Fi change until asked.** NetworkManager's `90-owly-unmanaged.conf` and udev's
  `10-owly-awdl0.link` match only the interfaces Owly creates (`awdl0`, `owlymon0`, `owlyibss0`,
  `owlyap0`, `owlygo0`); none exists until a window is opened. The update only reloads
  NetworkManager's configuration, which touches no connection.
- **Only the active local session.** `50-sherlockos-owly.rules` allows the radio to the active
  local session and refuses everyone else, password or not.
- **The radio always comes back.** Every lease has a bound (`--for`); `owlyd` gives it back when
  its owner leaves the bus, and from its journal in `/run/owly` after a crash; the session's
  agent (lot AD-04) stops it on SIGTERM, when the session ends (PR_SET_PDEATHSIG) and before
  sleep (a logind delay inhibitor).
- **Port 8771.** The image has no firewall. The receiver's socket exists only while a window is
  open, and is bound to `awdl0`'s link-local address alone: nothing listens on the other
  interfaces, and nothing at all outside a window (step 3.2 and 3.7 check it). A firewall added
  later must allow TCP 8771 on `awdl0` only.
- **The interface only when the card can.** The session shows nothing of the feature unless
  `owly doctor` says the card is ready (ADR 0072). Without any Wi-Fi interface, the session does
  not even ask `owlyd`.

## Before

- The laptop is up to date and connected to its usual Wi-Fi network.
- On the iPhone: unlocked, Bluetooth and Wi-Fi on, Control Center > AirDrop >
  « Tout le monde pendant 10 minutes ».
- A terminal; `jq` is handy (`pacman -S jq`).

## 1. The package, before anything uses it

1. `pacman -Qi owly hostapd | grep -E '^(Name|Version|Required By)'`: `owly`
   `0.5.0.r4.gb611c30-1` and `hostapd`, both required by `sherlockos-hardware`.
2. `systemctl is-enabled owlyd; systemctl is-active owlyd`: `disabled` (or `static`) and
   `inactive`. `systemctl is-enabled hostapd`: `disabled`. Nothing was started by the update.
3. `nmcli -t -f STATE general`: `connected`, as before the update. `ls
   /usr/lib/NetworkManager/conf.d/90-owly-unmanaged.conf /usr/lib/systemd/network/10-owly-awdl0.link`:
   both there; they name only `awdl0`, `owlymon0`, `owlyibss0`, `owlyap0` and `owlygo0`.
4. `pkaction --verbose --action-id io.github.t4t5.Owly.acquire` shows Owly's defaults, and
   `/usr/share/polkit-1/rules.d/50-sherlockos-owly.rules` is there.

## 2. What the card can do

1. `owly doctor --json`: `"driver": "mt7921e"`, `"device": "14c3:7961"`, `"status": "tested"`,
   `"mode": "exclusive"`, `"channel": 44`, `"missing": []`; exit status 0.
2. `systemctl is-active owlyd`: `active` now: D-Bus started it for the report. It holds nothing:
   `busctl get-property io.github.t4t5.Owly /io/github/t4t5/Owly io.github.t4t5.Owly.Radio1
   State` says `"idle"`, and the Wi-Fi is still connected.
3. Wi-Fi off (the bar's switch), then `owly doctor --json`: a `radio` entry in `missing`. Wi-Fi
   on again.

## 3. Receiving, by hand

1. `owly radio up --json --for 120`: `{"event":"ready"}` within 30 s. The Wi-Fi drops (`nmcli -t
   -f STATE general` says `disconnected` or `asleep`); `nmcli device` lists `awdl0` and
   `owlyap0` as `unmanaged`.
2. In a second terminal: `mkdir -p /tmp/owly-test && owly receive --json --dir /tmp/owly-test`.
   `{"event":"ready"}`. `ss -ltn | grep 8771`: it listens on `awdl0`'s link-local address only
   (`[fe80::…%awdl0]:8771`), nowhere else.
3. On the iPhone, share a photo. Within 30 s the computer's name shows in the iPhone's list
   (write down the time). Tap it. A `request` line comes, with an `icon` field: copy the line
   into `line.json`, then `jq -r .icon line.json | base64 -d > icon.bin; file icon.bin`, and
   write down the format (JPEG 2000 expected). Answer `{"id":N,"accept":true}` (N from the
   line). A `received` line names the file; `file` and an image viewer show it whole. Write down
   the size and the time from the answer to `received`.
4. Share again, answer `{"id":N,"accept":false}`: the iPhone says it was declined.
5. Share again, answer nothing: a `withdrawn` line after about 15 s.
6. Share a link (Safari > Share): a `request` whose items are the link; accept: a `urls` line.
7. Ctrl-C the receiver, then the radio. The Wi-Fi comes back by itself within about 10 s;
   `ip link show awdl0` says it does not exist; `ss -ltn | grep 8771` finds nothing.

## 4. Sending, by hand

1. `owly radio up --json --for 120`.
2. `owly browse --json --seconds 45`, the iPhone unlocked with its share sheet open: a
   `receiver` line with the iPhone's name (write down after how long).
3. `owly send --seconds 30 --to <id> -- /usr/share/pixmaps/sherlockos.png`: accept on the
   iPhone; the progress shows on the error output, the last line is `delivered`.
4. Ctrl-C the radio. The Wi-Fi comes back.

## 5. The radio always comes back

1. **Its bound.** `owly radio up --for 20`, then wait 30 s without touching anything: the Wi-Fi
   is back.
2. **Its owner killed.** `owly radio up --for 120 & sleep 20; kill -9 $!`: the Wi-Fi is back
   within about 10 s (`owlyd` saw the owner leave the bus).
3. **`owlyd` killed.** `owly radio up --for 120 &`, then `sudo systemctl kill -s KILL owlyd`,
   then `owly doctor`: `owlyd` starts again and gives the Wi-Fi back (its journal in
   `/run/owly`).
4. **Sleep.** `owly radio up --for 300 &`, close the lid, wait 10 s, open it: the Wi-Fi
   reconnects. (Owly alone does not watch the sleep; the sharing agent will stop the radio
   before it, lot AD-04.)

## 6. Who may turn the radio on

1. From another computer, `ssh` to the laptop and run `owly radio up --for 20`: refused, no
   password asked (`50-sherlockos-owly.rules`).
2. From the desktop session: allowed without a password.

## 7. A machine that cannot

On any other computer of the house (or the same laptop booted on the install key in QEMU):
after the update, `owly doctor --json` says why in `missing`, `owlyd` was never started before
that call, and the Wi-Fi was never touched.

## What to send back

The times of steps 3.3 and 4.2, the format of the preview, every step that differed, and
`journalctl -b -u owlyd` from the run.
