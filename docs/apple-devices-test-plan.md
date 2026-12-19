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
   `0.5.0.r4.gb611c30-2` (or later) and `hostapd`, both required by `sherlockos-hardware`.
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
   reconnects. (Owly alone does not watch the sleep; the sharing agent stops the radio before
   it: step 8.11.)

## 6. Who may turn the radio on

1. From another computer, `ssh` to the laptop and run `owly radio up --for 20`: refused, no
   password asked (`50-sherlockos-owly.rules`).
2. From the desktop session: allowed without a password.

## 7. A machine that cannot

On any other computer of the house (or the same laptop booted on the install key in QEMU):
after the update, `owly doctor --json` says why in `missing`, `owlyd` was never started before
that call, and the Wi-Fi was never touched.

## 8. On the desktop

After the steps above, logged in to the session as usual. `journalctl --user -b -t
sherlockos-share` (or `journalctl --user -b | grep sherlockos-share`) shows the agent.

1. **Nothing before the first look.** Just after logging in: `busctl --user status
   org.sherlockos.Share1` fails (the agent is not running), `systemctl is-active owlyd` says
   `inactive` if the laptop was restarted since step 2.
2. **The tile.** Open the quick settings (the bar's right side). The agent starts
   (`busctl --user status org.sherlockos.Share1` answers), `owlyd` is started for one report,
   and within a few seconds a half tile « Appareils Apple » shows next to « Ne pas déranger ».
   `ls $XDG_RUNTIME_DIR/sherlockos-share/available` finds the file.
3. **Receiving, the Wi-Fi cut.** Click the tile: a sheet says the Wi-Fi will be cut for
   1 minute; « Activer ». The Wi-Fi drops, the bar shows an indicator with the time left, the
   Wi-Fi menu says « Wi-Fi coupé pendant la réception ».
4. **A request.** Share a photo from the iPhone to the computer's name: a sheet shows the
   iPhone's name, the file's name and its preview (write down whether the preview shows; it is
   the JPEG 2000 of step 3.3). « Accepter » is greyed out for an instant, then works. Accept:
   the file is in « Téléchargements », the dock's downloads stack shows it, a notification says
   so; clicking it opens the file in Evidence.
5. **Refuse, and the end.** Share again, « Refuser » (or Escape): the iPhone says it was
   declined. Wait for the minute to end: the indicator leaves, the Wi-Fi comes back, a
   notification says so.
6. **Stopped by hand.** Open receiving again, then click the bar's indicator: it stops at once
   (a sheet asks first only while a file is coming), the Wi-Fi comes back.
7. **A link.** Open receiving, share a link from Safari: the notification shows the address as
   text; nothing opens it.
8. **Sending from Evidence.** Right-click a file in Evidence: « Envoyer à un appareil
   Apple… ». A sheet lists the devices as they answer (the iPhone unlocked, its share sheet
   open); click the iPhone; the sheet shows « En attente de l'accord de … », then a bar once
   accepted; a notification says it was sent. The Wi-Fi comes back. The entry is absent on a
   folder, in the trash and on a server.
9. **Sending from the launcher.** Search a file in the launcher, open its actions: the same
   entry, the same sheet.
10. **Control Room.** « Appareils Apple » shows in « Connexions » after Bluetooth: « Recevoir »
    opens a window (the same sheet as the tile first), the time left counts down,
    « Arrêter » stops it. The name shown is the one the iPhone listed.
11. **Sleep.** Open receiving, close the lid, wait 10 s, open it: the window was closed before
    the sleep, the Wi-Fi reconnects.
12. **The session ends.** Open receiving, log out: at the next login the Wi-Fi is connected and
    `systemctl status owlyd` shows the radio given back (`State` `"idle"`).

## 9. Speed

Use the same photo every time (a few MB, from the iPhone's library). Write its size down.

1. **Defaults.** Receive it from the tile. Keep the `kb_per_s` of the line
   `receiving: files whole in the folder` (`journalctl --user -b | grep receiving:`).
2. **A capture of the slots.** In one terminal, run `owly radio up`. In a second, run
   `owly receive --dir /tmp/owly-test`. Find the phone's address with `owly radio peers`. In a
   third terminal, run
   `sudo owly capture receive --ios <version> --peer <address> --out ~/owly-capture --seconds 60`.
   Then send the photo. The capture is anonymised by Owly. Send back the `.pcap` and its
   `.toml`: they show how many of its 16 slots the phone gives channel 44 during the transfer.
3. **One setting at a time.** For each line below, write it alone into `/etc/owly/radio.toml`
   (with `sudo`), receive the photo from the tile as in 1, and keep `kb_per_s`:
   - `tx_amsdu = true` (our TCP acknowledgments grouped by up to 8);
   - `aggregation = true` (the phone's Block Ack request accepted);
   - `channels = [149]`.
   Remove the file afterwards: the defaults are back.

## 10. On the MT7925 and the MT7921 (ADR 0081)

These checks follow the update that brings `owly` `0.5.0.r4.gb611c30-2`, with patch 0004.

- On the desktop (MT7925 `14c3:7925`, Wi-Fi on channel 60), the session now offers receiving.
  The Wi-Fi is cut for the minute of a window.
- On the laptop (MT7921 `14c3:7961`), nothing changes: exclusive mode, as before.

Neither card's driver changed: the kernel's own `mt7925e` and `mt7921e` run them. Do it on each
machine, the MT7925 first.

1. **The Wi-Fi still connects.** After the update and the restart, before opening anything, run
   `nmcli -t -f STATE general` and `ping -c 5 1.1.1.1`.
   - Expected: `connected`, and the pings answered.
   - `systemctl is-active owlyd` says `inactive`, or `active` if the bar already asked for a
     report. Either way, nothing is held.
2. **What the card says.** Run `owly doctor --json; echo $?`.
   - On the MT7925: `"device": "14c3:7925"`, `"status": "tested"`, `"mode": "exclusive"`,
     `"channel": 44`, `"missing": []`, exit `0`. The first of `issues` says « Wi-Fi is on
     5300 MHz, a channel AirDrop can't share… ».
     (Before the update, it said `"mode": "shared"` and a `radio` entry about 5300 MHz.)
   - On the MT7921: `"device": "14c3:7961"`, `"mode": "exclusive"`, `"missing": []`.
   - Check the Wi-Fi again with `nmcli -t -f STATE general`: still `connected`. The report
     changed nothing.
3. **The desktop shows it.** In Control Room › Appareils Apple:
   - « Recevoir » is there, with « Le Wi-Fi est coupé pendant la réception : elle dure 1 minute,
     puis le Wi-Fi revient. »;
   - the quick settings show the « Appareils Apple » tile.
4. **AirDrop receive from an iPhone.**
   1. On the iPhone, open Control Center › AirDrop › « Tout le monde pendant 10 minutes ».
   2. On the computer, click « Recevoir », then « Activer » on the sheet. The Wi-Fi drops.
   3. On the iPhone, share a photo of a few MB.
   4. The computer's name shows in the iPhone's list. Write down after how long, and tap it.
   5. The request's sheet shows the iPhone's name and the file. Click « Accepter ».
   - Expected: the file is whole in « Téléchargements », and a notification names it.
   - Keep the `kb_per_s` of the agent's line: `journalctl --user -b | grep 'files whole'`.
   - If the name never shows in 60 s, write that down and go to step 7: it is the finding this
     test is for.
5. **The Wi-Fi comes back.** At the end of the minute, or after « Arrêter »:
   - within 60 s, a notification « Le Wi-Fi est rétabli. »;
   - `nmcli -t -f STATE general` says `connected`.
   Then check it holds. Owly's table says the MT7925's firmware can stop receiving after a
   monitor interface is removed. Run `ping -c 300 -i 1 1.1.1.1`, five minutes:
   - Expected: no gap longer than a few seconds.
   - Write down the losses.
6. **AirDrop send.**
   1. In Evidence, right-click a photo › « Envoyer à un appareil Apple… », then « Activer ».
   2. On the iPhone, unlock it and keep AirDrop on « Tout le monde ».
   3. The iPhone shows in the sheet within about 30 s. Click it.
   4. Accept on the iPhone.
   - Expected: the sheet shows the progress, then that it was sent, and the photo is on the
     iPhone.
   - Then the Wi-Fi comes back, as in step 5.
7. **If something failed.** Keep these and send them back:
   - `journalctl -b -u owlyd`;
   - `journalctl --user -b | grep -E 'receiving:|sending:|owly'`;
   - `journalctl -k -b | grep -i -E 'mt79|mt76'`;
   - `cat /run/owly/*.log` if any;
   - the output of step 2.
   If the Wi-Fi does not come back by itself, do these in order:
   1. `sudo systemctl restart owlyd`: Owly gives the station back from its journal.
   2. Else `nmcli radio wifi off; nmcli radio wifi on`.
   3. Else restart the computer.
   Nothing of the driver was changed, so a restart always brings the stock Wi-Fi back.

## What to send back

The times of steps 3.3 and 4.2, the format of the preview, whether it showed in step 8.4, the
`kb_per_s` of each run of step 9 and its capture, every step that differed, and
`journalctl -b -u owlyd` and `journalctl --user -b` from the run. The agent's lines start with
`receiving:` or `owly`; each has its duration (`docs/apple-devices.md`, « Where the time goes »).
