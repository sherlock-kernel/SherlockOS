# Wireless earbuds

Earbuds as on a Mac, AirPods first (ADR 0073): the battery of each earbud and of the case, the
listening mode, wear detection that pauses and resumes the playback, « Connecter » when the case
opens, calls in listening quality, and the buttons. This page grows with the lots EB-02 to EB-11; the manual
test plan for the reference laptop is at its end.

## The library (`desktop/earbuds`, lot EB-02)

Standard library only, no Bluetooth: bytes in, bytes out.

**The shared model** (`earbuds::model`), what every family gives and what the bar and Control
Room show:

| Field | Meaning |
| --- | --- |
| `batteries` | `left`, `right`, `case`, or `single` for a headset: a level from 0 to 100 and whether it charges. A part out of reach is `None`, never a guess |
| `modes` | The listening modes the device offers, among « Désactivé », « Réduction de bruit », « Transparence », « Adaptatif ». Empty until the device reported one |
| `mode` | The mode the device last **confirmed**: a mode asked is shown only once the earbuds answer it |
| `wear` | Where the primary and the secondary earbud are: in the ear, out, in the case |

**AirPods' protocol** (`earbuds::aap`), from LibrePods' documentation (`THIRD_PARTY.md`). The
computer opens L2CAP PSM `0x1001` and sends, in this order, each after the previous one's answer:

| Frame | Bytes | Answer |
| --- | --- | --- |
| `HANDSHAKE` | `00 00 04 00 01 00 02 00 00 00 00 00 00 00 00 00` | `01 00 04 00 …` |
| `CAPABILITIES` (opcode `0x4D`) | `04 00 04 00 4d 00 ff 00 00 00 00 00 00 00` | opcode `0x2B` |
| `NOTIFICATIONS` (opcode `0x0F`) | `04 00 04 00 0f 00 ff ff ff ff` | the reports below |
| `mode_frame` (opcode `0x09`, command `0x0D`) | `04 00 04 00 09 00 0d [mode] 00 00 00` | the same frame with the mode taken |
| `KEYS_REQUEST` (opcode `0x30`) | `04 00 04 00 30 00 05 00` | opcode `0x31`, used by EB-07 |

What the earbuds send and what is read of it:

| Opcode | Content | Read as |
| --- | --- | --- |
| `0x04` battery | `[n] ([part] 01 [level] [charge] 01) × n`; part `01` headset, `02` right, `04` left, `08` case; charge `00` unknown, `01` charging, `02` not, `04` out of reach | The parts reported; out of reach is `None`. The first earbud listed is the primary |
| `0x06` wear | `[primary] [secondary]`: `00` in the ear, `01` out, `02` in the case | `Wear` |
| `0x09` command `0x0D` | `[mode]`: `01` off, `02` noise cancellation, `03` transparency, `04` adaptive | The current mode; the three first are then offered, « Adaptatif » too for AirPods Pro 2 (`0x2014`, `0x2024`, documented) or once reported |
| `0x31` keys | `02`, then `01 00 10 ?` and 16 bytes (identity key), `04 00 10 ?` and 16 bytes (encryption key) | `Keys`, never printed |
| `0x09`, other commands | AirPods' own settings: `0x0A`, `0x16`, `0x17`, `0x18`, `0x1A`, `0x28` | `Settings` (lot PH-04d, below) |
| others | device information, the commands not listed | Ignored |

**Bounds.** A frame above 1 KiB is refused whole. A frame shorter or longer than its fields, a
battery count of 0 or above 4, a fixed byte that is not `01`, a level above 100, an unknown part,
charge, placement or mode is `Malformed`, logged by the caller, and changes nothing: the state is
never half updated. `Tracker::take` returns what changed (`Change`), so that the service publishes
only on a change and sees each wear transition with the state before it.

**Tests.** `src/model.rs` and `src/aap.rs`: LibrePods' battery example, a disconnected case, the
mode frame, the products with « Adaptatif », the keys and a key frame cut by one byte.
`tests/frames.rs` replays `fixtures/aap-session.txt`, a session written frame by frame from the
documentation and the probe's notes (shapes documented, values made up): handshake, reports, a
mode asked and confirmed, a mode changed from the stem, an earbud out and back, the primary
swapping, the earbuds into the case; five malformed frames that must change nothing. Then every
prefix of every frame, frames at and past the bound, a battery report announcing 255 parts, and
20,000 frames of noise from a fixed seed: no panic, no level above 100.

**Not tried for real.** The fixture is not a capture: the probe of 15 December 2026 read the
same frames on the reference laptop, but its bytes were not kept. Only AirPods Pro `0x2027`
were measured.

## The channel and the conversation (lot EB-03a)

**The channel** (`earbuds::link`): an L2CAP socket of sequential packets to PSM `0x1001`, opened
as the user within 10 s (`link::l2cap`); one frame per packet; a packet above 1 KiB is dropped and
reported with its real length (`MSG_TRUNC`), never read past the buffer. The tests use a pair of
Unix sockets of the same kind (`Link::pair`).

**The conversation** (`earbuds::driver::drive`), one thread per pair: `HANDSHAKE`; `CAPABILITIES`
once it is answered; `NOTIFICATIONS` once the capabilities are (or after 1 s without); the request
sent once more after 3 s without a battery report (LibrePods does the same after 2 s). No answer
to the handshake within 3 s ends it (`Ended::Silent`). Each change of the `Tracker` is an
`Update` (the state; a wear transition with the state before it; the keys); a listening mode asked
is sent as its frame, never before the handshake. A refused frame is logged, the first eight only,
and changes nothing. It ends when the other side closes, when it is told to stop, or on an error
of the channel. A frame the computer sends to earbuds that already closed (`EPIPE`, `ECONNRESET`,
`ENOTCONN`: they left between two frames) is their closing, `Ended::Closed`, as a read says it,
not an error of the channel (Q-306).

**Tests.** `src/link.rs`: addresses written for the kernel; a frame through a socket pair; a packet
too long dropped with its length; the other side closing. `src/driver.rs`: fake earbuds at the
other end: the frames in order, the reports, wear transitions, a mode asked after a report and
confirmed, garbage ignored; earbuds that leave, also before a frame sent to them; silent earbuds
given up after 3 s.

**Not tried for real.** This code did not open an L2CAP channel: the owner's probe opened the same
channel with the same frames on the reference laptop.

## Which devices, and what is published (lot EB-03b)

**Which devices** (`earbuds::bluez::candidates`, from BlueZ's `GetManagedObjects`): connected,
paired, Apple's by its own word (`Modalias` `bluetooth:v004C…` or Apple's `ManufacturerData`, lot
Q-284) **and** listing AAP's service (`74ec2172-0bad-4d01-8f77-997b2be0722a`). Another maker
listing the same UUID is not trusted with it.

**Tried again, never in a loop** (`bluez::Supervisor`): a channel that fails or ends while its
device is still a candidate is opened again after 2, 4, 8 then 16 s; after the fourth failure,
not before the device leaves the candidates and comes back. A channel that answered the handshake
starts the count again. A device no longer a candidate has its channel closed.

**On the session bus**, `org.sherlockos.Earbuds` at `/org/sherlockos/Earbuds` (`earbuds::bus`):

| Member | Signature | What |
| --- | --- | --- |
| `Devices()` | `a(ssa(syb)ass(ss))` | One `Entry` per pair: its BlueZ path, its family (`apple`), the batteries known (`left`, `right`, `case`, `single`; level; charging), the modes offered, the current mode, where the primary and secondary earbuds are (`in-ear`, `out`, `in-case`) |
| `SetMode(s device, s mode)` | | A mode among those the entry offers (`off`, `noise-cancellation`, `transparency`, `adaptive`), sent to that device's driver; refused otherwise. The entry changes once the earbuds confirm |
| `Settings()` | `a(sa{su})` | AirPods' own settings, per device, those known only (lot PH-04d, below) |
| `SetSetting(s device, s key, u value)` | | One of them, refused when the key, the value or the device does not fit (lot PH-04d) |
| `Changed()` | signal | At every change of an entry or of its settings |

A reader (`bus::devices`, `bus::changes`) reads an entry with the same bounds as the frames
(`Entry::state`: a level above 100, an unknown part, mode or placement is left out), gets no
earbuds when the service does not run, and hears it start and stop (`NameOwnerChanged`).

**Tests.** `src/bluez.rs`: the candidates among four devices (connected AirPods; not connected;
another maker with AAP's UUID; an Apple keyboard); the retries at 2, 4, 8, 16 s, then none until
the device comes back, the count started again by a handshake, a running channel closed when its
device goes. `src/bus.rs`: an entry there and back, and one whose fields do not fit.
`tests/bus.rs`: the interface on its own `dbus-daemon`: no service, no earbuds; its arrival heard;
the entry read; a mode offered reaching its device's driver; a mode not offered, an unknown device,
a device gone, refused with nothing sent.

## The session service (`sherlockos-earbuds`, lot EB-03c)

Started and kept by `sherlockos-session` in the desktop mode, like the bar; installed in
`/usr/lib/sherlockos` by the package `sherlockos-shell`. It runs as the user, with no privilege,
and logs to the session's log. A second one finds the name `org.sherlockos.Earbuds` taken and
stops.

**Its loop** (`earbuds::service::serve`): BlueZ's objects read at the start, then again at each
change BlueZ announces (`system_services::bluetooth::changes`), 300 ms after the first of a burst
(`candidates_of`); BlueZ absent means no candidates. For each `Open` of the supervisor, a thread
opens the channel (`link::l2cap`) and drives it; each state it reports becomes the device's entry,
with `Changed`; when it ends, the entry goes, with `Changed`, and the supervisor says when to try
again. A thread of a channel closed before is never taken for the one opened after it to the same
device. The candidates and the way to open a channel are given to `serve`, so that the tests give
their own.

**Tests.** `tests/service.rs`: the service on its own `dbus-daemon`, candidates given by the test,
fake AirPods behind each channel: the entry published with its signal; a mode taken, one refused;
the earbuds leaving: the entry gone, the channel closed. A channel that fails tried again 2 s
later, nothing published for it. `compositor/tests/session.rs`: the session starts it.

**Not tried for real.** The service in a real session against the real BlueZ, the reconnection
after the earbuds go into their case and out, and two pairs at once.

## The control centre (lot EB-04a)

In the control centre's Bluetooth devices, under the line of connected earbuds the service talks
to: the batteries of the parts it knows (« Gauche », « Droite », « Boîtier », or « Casque » for a
single one), each with the kit's battery gauge, a bolt while it charges and its percentage, amber
at 20 % and under when it does not charge; then « Mode d'écoute » with the current mode's full
name, and the modes offered as a segmented control with short names (« Désactivé »,
« Réduction », « Transparence », « Adaptatif »). A part the earbuds do not report is not shown;
nothing is shown for a device the service does not talk to, nor when the service is absent: the
line stays what BlueZ says.

The drawing is shared with Control Room (`sherlock_ui::earbuds`: `batteries`, `modes`, the texts
in `locales/<lang>/earbuds.ftl`). The bar reads `Devices()` when the panel opens and at each
`Changed`, or when the service starts or stops, while the control centre is open
(`bar::quick::earbuds::watch`). A mode chosen is shown at once and sent with `SetMode`; the
segments wait until the earbuds confirm it or report another; refused, the mode goes back and
the line says « Impossible de changer le mode d'écoute. Vérifie que les écouteurs sont dans tes
oreilles. ».

**Tests.** `bar/tests/render.rs`: `bluetooth-earbuds` and `bluetooth-earbuds-light`, earbuds
connected with the left at 82 %, the right at 15 % (amber), the case charging at 60 %, four
modes and « Transparence ». `sherlock-ui`: every text in both languages.

**Not tried for real.** The panel against the real service and real earbuds: how fast a mode
chosen shows as confirmed, and the levels as the earbuds report them.

## In the bar (lot EB-10)

The connected earbuds' battery shows before the bar's indicators: the lowest earbud's level, or
each one's when they are far apart, a popup with the case's on hover, and a click on it opens the
control centre's Bluetooth devices. Hidden by « Afficher la batterie des écouteurs » in Control
Room › « Barre ». The bar now follows the service at all times, not only while the control centre is
open. Details, benchmark and captures: `docs/bar.md`, « The earbuds' battery ».

## Control Room's Bluetooth page (lot EB-04b)

Under a connected paired device the service talks to, between its name and its buttons: the same
batteries as in the control centre, then « Mode d'écoute » over the segmented control with the
modes' full names. The page reads `Devices()` when it opens and follows `Changed` (and the service
starting or stopping) while it is open, beside BlueZ's changes; a mode is asked as in the
control centre, and a refusal shows in red under the control.

**Tests.** `control-room` scenario `captures_of_the_bluetooth_page`:
`control-room-bluetooth-earbuds-wide-dark`, and a click on « Réduction de bruit » asks that mode
of the right device.

**Not tried for real.** As for the control centre.

## Wear detection (lot EB-05a)

When the earbuds report that one left the ear (the number of earbuds in an ear falls: from two to
one, or from the only one to none), the service pauses the players whose sound goes to these
earbuds; when it is back to what it was, within 5 minutes, it resumes them, those still paused
only. Both earbuds put in the case, or 5 minutes gone, forget the pause: nothing is resumed. The
first report of a channel decides nothing: earbuds already out when they connect pause nothing.
`earbuds::wear::Detection` decides; `earbuds::playback` acts.

**Which players.** The earbuds' sinks are found in `pactl list short sinks`
(`bluez_output.<address>…`), their streams in `pactl list sink-inputs` (the C locale), the
players of the session among the names `org.mpris.MediaPlayer2.*` that are `Playing`. A player is
a stream's when its process (`GetConnectionUnixProcessID`) is the stream's
(`application.process.id`), or its parent, or its child (a browser plays from a child process).
Only for a stream no player is found for that way: the same program (`/proc/<pid>/exe`), or the
same Flatpak application (MPRIS's `DesktopEntry` against `pipewire.access.portal.app_id`). A player
whose sound goes elsewhere, or a stream of no player (a game), is not touched. `Pause` and `Play`
go to those players only; before `Play`, `PlaybackStatus` must still be `Paused`: a player the
user stopped, played again or closed is left alone.

**The setting.** `pause-on-removal = on|off` in `~/.config/sherlockos/earbuds.conf`
(`desktop_config::earbuds`), on by default, read at each change of wear: switched off, nothing is
paused. Control Room's switch (lot EB-05b): « Mettre en pause quand tu retires un
écouteur », on the Bluetooth page under the adapter's switch, writes it; the service reads it at
the next change of wear, so it counts at once.

**Tests.** `wear`: one earbud out and back, a single one worn, too late, both in the case,
earbuds put in. `playback`: the sinks and streams read from `pactl`'s output, the players chosen
by process, by program only without a process, by Flatpak id, a player already paused or playing
elsewhere left out. `tests/service.rs`: fake AirPods report the wear; the fake playback is asked
to pause the right address, then to resume the players it paused; switched off in
`earbuds.conf`, nothing; both in the case, nothing resumed.

**Not tried for real.** No real player was paused: the processes of Firefox, Chromium, mpv, VLC
and Spotify (Flatpak) against their streams, and how fast the pause follows the earbud.

## The microphone in calls (lot EB-06)

**What it does.** The service (`earbuds::microphone`, every 5 s on a thread of its own) sets
WirePlumber's `bluetooth.autoswitch-to-headset-profile` to `false` **at run time**
(`wpctl settings bluetooth.autoswitch-to-headset-profile false`, never `--save`) when the three
conditions of ADR 0073 hold:

1. the computer has a microphone of its own: `pactl list sources` gives a source that is not a
   monitor and whose name does not start with `bluez_`;
2. `call-microphone = computer` in `~/.config/sherlockos/earbuds.conf` (the default);
3. WirePlumber's `default.configured.audio.source` (`pw-metadata -n default 0
   default.configured.audio.source`) names no `bluez_` source: the user did not make a Bluetooth
   microphone the default himself.

Then an application that records (a call) no longer switches the earbuds to the call profile:
they keep their listening quality, and the call takes the computer's microphone, the default
input. When a condition stops holding (the USB microphone unplugged, « Micro des écouteurs »
chosen, a Bluetooth microphone made the default), the service gives WirePlumber back **the value
it found** (true, its default, unless the user's files said otherwise). If WirePlumber's switch
was already off when the service looked, it is left alone and never set back. Nothing is written
to WirePlumber's files, `/etc` or `/usr`.

**Reversible.** The service gives the value back when it stops (SIGTERM, SIGINT, SIGHUP, waited
for on a thread of its own: `pkill sherlockos-earbud`, the end of the session). WirePlumber
restarted (`systemctl --user restart wireplumber`) starts from its own value, and the service
sets it again within 5 s if the conditions hold. While the switch is the service's,
`$XDG_RUNTIME_DIR/sherlockos-earbuds-autoswitch` says so, with the value found: a service killed
without giving it back is followed by one that knows the switch is its own and gives it back
when it must. Uninstalling the package leaves nothing behind.

**The choice.** Control Room › Son, « Micro pour les appels »: « Micro de l'ordinateur »
(default) or « Micro des écouteurs », under it « Le son passe en qualité d'appel tant que le micro
des écouteurs est utilisé. ». Choosing the earbuds gives WirePlumber its switch back, then makes
their microphone the default input once it exists (WirePlumber creates it within a few seconds;
waited for 6 rounds); choosing the computer makes its microphone the default input again (when a
Bluetooth one is the default), then the switch goes off. Without a microphone of the computer
there is no choice: « Cet ordinateur n'a pas de micro : pendant un appel, celui des écouteurs est
utilisé et le son passe en qualité d'appel. », and nothing is changed.

**Tests.** `microphone`: the three conditions; `wpctl`'s and `pw-metadata`'s answers read; with
a microphone of its own the switch off once, given back when the service stops; without one, or
with the microphones unreadable, nothing; a switch already off left alone and never given back;
the earbuds chosen then the computer again, the default input following; a Bluetooth microphone
the user made the default wins; the earbuds' microphone waited for a few rounds only.
`desktop-config`: `call-microphone`, read and written.

**Not tried for real.** Nothing of this lot ran against a real WirePlumber: whether a call in
Firefox, Chromium or a native application keeps the A2DP profile with the switch off and takes
the built-in microphone; how fast the earbuds' microphone appears once the switch is back; the
quality of the call profile WirePlumber then picks (mSBC on the AirPods per ADR 0073). **This
lot changes every call of every machine: its steps below are to run on the reference laptop.**

## The case opening: what is read (lot EB-07a)

**The pair's key.** Once the channel speaks, after the notifications, the driver asks the keys
(`aap::KEYS_REQUEST`, answered by `0x31`), at each connection so that a key changed by a reset is
followed. The service keeps the identity resolving key (IRK) only, in
`$XDG_STATE_HOME/sherlockos/earbuds/<address>.irk` (`~/.local/state/…`), in hexadecimal, written
aside then renamed, 0600 in a folder 0700, and only when it changed (`earbuds::keys`). The
encryption key that comes with it is not kept: nothing reads the encrypted end of the
advertisement. The key is never logged (`Keys` prints `Keys(…)`).

**The advertisement.** `earbuds::proximity::parse` reads Apple's `ManufacturerData` (0x004C) of
type 0x07, with LibrePods' layout (`linux/ble/blemanager.cpp`, read, not copied; table in the
module): a paired pair (byte 2 = 0x01) gives its product (bytes 3 and 4, byte-swapped: 0x2420
for 0x2024), its left, right and case batteries in tens of percent with their charging (the
primary earbud's nibble first, bit 5 of byte 5 saying which one is the left), and whether the lid
is open (bit 3 of byte 8, meaningful only when the earbud advertising is in the case, bit 6 of
byte 5). Byte 2 = 0x00 is a pair in pairing mode: its layout differs and is not documented, so
nothing more is read of it than that. At most 64 bytes are read; a short one is refused.

**The address.** The case advertises from a resolvable private address.
`earbuds::proximity::resolves` checks it against a key kept (Bluetooth Core, Vol 3, Part H,
2.2.2, `ah`: AES-128 of the address's random part under the key, its low 24 bits against the
address's hash), with the key as AAP gives it (least significant octet first, as LibrePods reads
it). AES-128 is RustCrypto's `aes` crate, not written by hand.

What the service does with an advertisement (the monitor, « Connecter », « Appairer ») is lot
EB-07b.

**Tests.** `proximity`: the specification's example (appendix D.7: IRK `ec0234a3…7d9b`,
`70:81:94:0D:FB:AA`), an address of another key or not private, not an address; a case open
read (product, batteries, charging, lid) with either earbud primary, out of the case, unknown
levels; pairing mode, other kinds, short and long ones, every prefix. `keys`: kept for the user
alone (0600, 0700), the same key not written again, a new one replacing it, no path out of the
folder, a broken file ignored. `driver`: the keys asked after the notifications and reported.
`tests/service.rs`: the key kept once the fake AirPods give it.

**Not tried for real.** No real AirPods were asked for their keys, so neither the order of the
IRK's octets in AAP's answer nor the resolution of a real case's address was checked; the
advertisement's layout was not checked against a real case either.

## The case opening: what is done (lot EB-07b)

**BlueZ hears it.** At start the service looks for an adapter offering
`org.bluez.AdvertisementMonitorManager1`. When one does, it serves a monitor
(`/org/sherlockos/earbuds/monitor0`, under an `ObjectManager` at `/org/sherlockos/earbuds`), of
type `or_patterns`, one pattern: AD type 0xFF from its start, `4C 00 07` (Apple's identifier,
then « Proximity Pairing »), and registers it. The monitor is passive: no active scan, ever. BlueZ
5.88 offers it only when `bluetoothd` runs with its experimental interfaces (`-E`, or
`Experimental = true` in `/etc/bluetooth/main.conf`): **SherlockOS does not turn them on**; the
log then says « BlueZ offers no advertisement monitor », and a case opening is heard only while
something else scans (Control Room's Bluetooth page). The service also follows `PropertiesChanged`
of `ManufacturerData` on BlueZ's devices.

**The offer** (`earbuds::case::Watcher`). For each device heard, its properties are read; only
Apple's data of kind `0x07` goes further:

- a paired pair (byte 2 = `0x01`), its lid open, whose address one of the kept keys resolves,
  BlueZ knowing that pair as paired and not connected: « Connecter », the summary the pair's name
  as BlueZ gives it (its alias: the device's own name, never one made up from the model), the
  body « Boîtier ouvert à côté de l'ordinateur » and the batteries the case gives (« Gauche
  80 % · Droite 70 % · Boîtier 50 % (en charge) »). A neighbour's AirPods of the same model: no key
  resolves them, nothing shows.
- a pair in pairing mode (byte 2 = `0x00`), at -60 dBm or stronger: « Écouteurs prêts à être
  appairés », « Leur boîtier est ouvert à côté de l'ordinateur. », « Appairer ». The threshold
  was not measured on a real case.
- at most one offer per pair a minute (one for all pairs in pairing mode, whose addresses
  change); a new offer replaces the pair's last notification.

**The buttons.** « Connecter » asks BlueZ to connect the pair's own device (`Device1.Connect` on
its path), not the address heard. « Appairer » opens Control Room's Bluetooth page
(`control-room --page bluetooth`), where the pairing goes through the existing flow; **the sheet
of lot UX-07 takes over there** once it is a shared component (`opening.rs`, `Offer::Pair`). The
service serves no Bluetooth agent.

**Tests.** `case`: one's own case open offers « Connecter » once a minute; a neighbour's pair, no
key, a pair BlueZ forgot, a connected one, a closed lid, an earbud out of the case, another kind:
nothing; pairing mode only close by, once a minute whatever its address. `monitor`: the pattern,
a device's Apple data and strength read, too long refused, the paired devices. `notice`: the
texts. `tests/opening.rs`: against a fake BlueZ and a fake notification daemon on a private bus,
the monitor is registered, `DeviceFound` gives « Connecter » with the batteries, the click
connects the paired device.

**Not tried for real.** No real BlueZ with its experimental interfaces registered the monitor
here; no real case was heard; whether BlueZ updates `ManufacturerData` of a device the monitor
found at each opening is not known; the -60 dBm threshold is a guess.

## Other families: Google Fast Pair (lot EB-08)

**What is read.** Earbuds that are not Apple's and speak Google Fast Pair (Pixel Buds, many
Sony, JBL, Bose…) report their batteries over the **Message Stream**: RFCOMM on the service
`df21fe2c-2515-4fdb-8886-f12c4d67927c`, opened by the computer. From Google's specification
(read, not copied): each message is a group (1 byte), a code (1 byte), the length of its data
(2 bytes, big-endian), the data; group `0x03` « Device information event », code `0x01` the
model id (3 bytes), code `0x03` « Battery updated »: the left earbud, the right one, the case, a
byte each, `0bSVVVVVVV` (S charging, V the level 0 to 100, `0x7F` unknown).
`earbuds::fastpair::next` splits and reads them, bounded (64 bytes of data at most, refused from
the header alone); every other message is skipped by its length.

**How it opens.** The service registers an external profile with BlueZ
(`org.bluez.ProfileManager1.RegisterProfile`, `/org/sherlockos/earbuds/fastpair`, the client
role, `AutoConnect`): when earbuds offering the service connect, BlueZ opens the RFCOMM channel and
hands it over (`NewConnection`). A thread per stream reads it (a timeout of 500 ms to look whether
it must stop), and each change of the batteries goes on the session bus as an entry of the family
`fast-pair`: the control centre and Control Room show its batteries like AirPods', without a
listening mode. A device AAP already speaks to keeps AAP's entry. The stream's end, or a message
out of step, removes the entry.

**What is not done.** Fast Pair's pairing (its key-based pairing over GATT, account keys) is not
done: pairing goes through BlueZ as for any device. Listening modes, wear detection and the case
opening are AirPods' only: Fast Pair defines no common message for them.

**Feasibility of other brands.** Sony, Bose, Jabra, Samsung and others have their own protocols
for modes; none is documented publicly under a license that lets us implement it without reverse
engineering, so they stay out (ADR 0073). Their batteries still show when they support BlueZ's
battery (`Battery1`, HFP's indicator), in the existing Bluetooth line.

**Tests.** `fastpair`: the specification's example (`0x0303000357417F`: left 87 %, right 65 %,
case unknown), charging and above-100 levels, messages split whole across reads, too long or of
the wrong size refused. `stream`: a socket pair standing for RFCOMM: the batteries reported once
when they change, the end reported; a stream out of step given up. `tests/service.rs`: an entry of
the `fast-pair` family published then removed.

**Not tried for real.** No Fast Pair earbuds were used: whether BlueZ's `AutoConnect` opens the
Message Stream of real earbuds on connection, and whether they send « Battery updated » without
being asked, are not known.

## Wear detection on real AirPods (lot EB-09)

The owner's first test on real AirPods: the service spoke AAP, `Devices()` followed the wear, and
yet nothing paused, without a line in `session.log`. What changed:

- **A line at each step**, at `INFO`: the wear changed (before, after, the decision, whether
  `pause-on-removal` is on); then, for a pause, what was seen and chosen (« an earbud left the ear:
  the players to pause »: the earbuds' sinks, the default output, the number of streams and
  those on the earbuds, the players that play, the reason, the players chosen); each player
  paused or resumed, and why one is not resumed.
- **The earbuds' sink is found whatever its separators**: `bluez_output.74_77_…`, `…74:77:…`,
  `.1`, `.a2dp-sink` (`playback::is_earbuds_sink`). Before, only the underscores were.
- **A Flatpak's stream** is also matched by `pipewire.sec.pid`, the process PipeWire saw connect
  outside the sandbox.
- **A fallback, never worse than nothing** (`playback::decide`): no stream tied to a player that
  plays, but the earbuds are the default output, or everything that plays goes to them: the
  players that play are paused, as an iPhone pauses what plays through its AirPods. Streams on
  the earbuds and others elsewhere, none tied to a player: nothing is guessed (`Unmatched` in the
  log).
- **The handshake tells other AirPods only the minimum.** The host's capabilities (`0x4D`, an
  Apple host's) are sent only to AirPods with the adaptive mode (AirPods Pro 2), which need them
  for it. Other AirPods get the handshake, the notifications and the keys, as LibrePods' minimum,
  so that they keep the pause they do themselves with any phone (AVRCP). Whether the `0x4D`
  frame is what made them stop was not measured: it is the one frame that tells them the host is
  an Apple one. When the earbuds paused already, the service finds no player that plays and
  pauses nothing; the earbuds resume it themselves.
- An earbud reported `0x03` (not connected, as LibrePods reads it) is out of the ear instead of
  the whole frame refused.
- The service's object is served before its name is taken (zbus's warning at start).

**Tests.** `playback`: the sink in every naming; a Flatpak matched by `pipewire.sec.pid`; the
fallback by default output, by everything on the earbuds, and nothing guessed otherwise.
`tests/playback.rs`: a browser whose stream names its sandbox's pid, on a private bus with a
stand-in `pactl` whose sink has colons, paused then resumed through the blocking connection the
service uses, and a player stopped meanwhile not resumed. `driver`: the exact frames sent to
AirPods without the adaptive mode (handshake, notifications, keys, no `0x4D`) and to AirPods Pro 2
(with it). `aap`: `0x03` read as out of the ear.

**Not tried for real.** The fallback and the minimum handshake on the owner's AirPods; whether
they pause by themselves again with it.

## The headphones' buttons (lot EB-11)

The owner, 18 December: « les raccourcis AirPods genre skip music marchent pas ». A double press
of AirPods did not go to the next track, a triple press not back.

**Why.** A headset's buttons are AVRCP « pass-through » commands (`PLAY`, `PAUSE`, `FORWARD`,
`BACKWARD`, `STOP`) sent to the computer's AVRCP target, BlueZ. BlueZ 5.88
(`profiles/audio/avrcp.c`, `avctp.c`) gives them to a media player registered with it
(`org.bluez.Media1.RegisterPlayer`); only without one does it make them keys of an input device
of its own, « AirPods (AVRCP) » through `uinput`, which the compositor takes as media keys. On
SherlockOS no player was ever registered: PipeWire 1.6's stand-in, `bluez5.dummy-avrcp-player`,
is off by default and WirePlumber 0.5's configuration does not turn it on, and no `mpris-proxy`
runs. BlueZ's target then has no playback status to give, and AirPods send no `FORWARD` nor
`BACKWARD` at all, nor the `PAUSE` of their own wear detection: LibrePods' notes name the same
cause and the same cure. So the keys never reached the compositor, whose mapping was right
(`XF86AudioPlay`, `XF86AudioPause`, `XF86AudioNext`, `XF86AudioPrev` to MPRIS, lot D-35). Owly
and the AAP channel take no part in it: AAP gives the presses to the host only once asked with
the « raw gestures » command (`0x39`), which the service never sends, so AirPods keep sending
AVRCP.

**What the service does** (`earbuds::remote`). It serves a player on the system bus,
`/org/sherlockos/earbuds/player`, `org.mpris.MediaPlayer2.Player`, and registers it with every
adapter offering `org.bluez.Media1`, as « SherlockOS ». BlueZ calls it for every headset:

| Button | AirPods | BlueZ calls | Sent to the session's player (MPRIS) |
| --- | --- | --- | --- |
| `PLAY` | a press while paused | `Play` | `Play` |
| `PAUSE` | a press while playing, an earbud out | `Pause` | `Pause` |
| `FORWARD` | a double press | `Next` | `Next` |
| `BACKWARD` | a triple press | `Previous` | `Previous` |
| `STOP` | | `Stop` | `Pause`, so that the music can go on |

The player that gets it is the one the media keys choose (`system_services::mpris::send`): the
one that plays, else one that is paused, else the first by name. Its properties are that
player's: `PlaybackStatus`, so that the earbuds send « pause » while it plays and « play » while
it is paused, and `Metadata` (title, artists, album, length), which some headsets and cars show;
it can always play, pause, go next and back, so that BlueZ always gives the button to it rather
than to `uinput`. They follow the session's players (their `PropertiesChanged`, a player arriving
or leaving), 150 ms after the first signal of a burst. BlueZ restarted, or an adapter plugged in,
the player is registered again. Each button is a line in `session.log` (« a headphone button »,
the button and the player).

**Beside it.** The other buttons (volume, numbers) still go through `uinput` to the compositor.
A player registered by someone else (PipeWire's stand-in turned on by hand, `mpris-proxy`) comes
after ours or before it: BlueZ uses the first; turning them on again is not needed and not
advised. The buttons act on a locked session too, as on a phone; in the game mode, where the
service does not run, BlueZ's `uinput` keys and the compositor take them again. Wear detection
(EB-05) and the earbuds' own pause now both pause when an earbud comes out: the second finds
nothing playing and does nothing.

**Tests.** `remote`: a player's metadata read and given back, what does not fit left out, `Stop`
as `Pause`, what BlueZ is told the player can do. `tests/remote.rs`, a fake BlueZ and a fake
player on a private bus: the player registered with the adapter with the status and title of
what plays; `Next`, `Previous`, `Pause`, `Play`, `PlayPause` and `Stop` as BlueZ sends them
reaching the player (`Stop` as `Pause`); the player paused, the status BlueZ reads follows;
BlueZ started again, the player registered again; with no player, a button answered and lost.

**Not tried for real.** No real AirPods nor headset pressed: whether AirPods send `FORWARD` and
`BACKWARD` once a player is registered (LibrePods' users say so), how fast, and whether their own
pause on an earbud out now comes. The owner's steps below.

## AirPods' settings (lot PH-04d)

**What.** The settings an iPhone shows on the AirPods' page, read from the earbuds and set from
Control Room › Bluetooth, under « Mode d'écoute »: « Détection automatique de l'oreille »,
« Détection des conversations » (AirPods Pro 2, AirPods 4 with noise cancellation), the modes
« Appui long » goes through, « Vitesse d'appui » and « Durée du maintien ». The side of the long
press (the listening modes or Siri) is read and can be set on the bus, but is not shown: there
is no Siri here.

**The frames**, control commands (opcode `0x09`) as LibrePods documents them
(`docs/control_commands.md`, `docs/AAP Definitions.md`; read, not copied):
`04 00 04 00 09 00 [identifier] [data1] [data2] 00 00`.

| Identifier | Setting | `data1` (`data2`) | On the bus (`bus::keys`) |
| --- | --- | --- | --- |
| `0x0A` | Automatic ear detection | `01` on, `02` off | `ear-detection`: `1`, `0` |
| `0x28` | Conversation awareness | `01` on, `02` off | `conversation-awareness`: `1`, `0` |
| `0x17` | Press speed (« DoubleClickInterval ») | `00` default, `01` slower, `02` slowest | `press-speed`: `0`, `1`, `2` |
| `0x18` | Hold duration (« ClickHoldInterval ») | `00` default, `01` shorter, `02` shortest | `hold-duration`: `0`, `1`, `2` |
| `0x1A` | The long press's modes (« ListeningModeConfigs ») | bits: `01` off, `02` noise cancellation, `04` transparency, `08` adaptive | `long-press-modes`: the same bits |
| `0x16` | What the long press does (« ClickHoldMode ») | right (left): `01` the listening modes, `05` Siri | `hold-left`, `hold-right`: `0` modes, `1` Siri |

**Read.** `aap::parse` gives `Frame::Setting`; the `Tracker` keeps each in `State::settings`
(`model::Settings`, each field `None` until reported or set). A value the table does not list
(a switch `00` or `03`, a step above `02`, a set of modes empty or with a bit above `08`, a side
neither `01` nor `05`) is `Malformed` and changes nothing; an identifier not listed is ignored.
The earbuds report their settings after the notifications are asked; conversation awareness
only once, not at each change.

**Set.** `SetSetting` refuses an unknown device, a device that is not AirPods, an unknown key, a
value out of bounds, conversation awareness on earbuds that never reported it, a long press with
fewer than two modes or a mode the earbuds do not offer, and one side of the long press while
the other is not known (`bus::asked`). Taken, the setting goes to the driver like a mode: sent
once the handshake is answered (waiting for it when asked before), and, since the documents say
nothing of an echo, taken as the current value at once (as LibrePods does), with `Changed`; a
later report of the earbuds still wins. `Devices()` is unchanged.

**Control Room.** Under « Mode d'écoute » of a connected device the service talks to, only the
settings it knows: the two detections as switches with a line of help, « Appui long » as check
boxes of the modes offered (one of the last two checked stays checked, as on iOS),
« Vitesse d'appui » (« Par défaut », « Lente », « La plus lente ») and « Durée du maintien »
(« Par défaut », « Plus courte », « La plus courte ») as segmented controls. A setting chosen
shows at once; refused, the settings are read again and « Impossible de changer ce réglage.
Vérifie que les écouteurs sont connectés. » shows under them. The page reads `Settings()` when
it opens and at each `Changed`.

**Tests.** `aap`: every identifier's frame, built and parsed back; values out of bounds refused
with nothing changed; an unknown identifier ignored. `model`: the set of modes and its bits.
`fixtures/aap-session.txt` and `tests/frames.rs`: the settings reported, two set by the
computer and taken without an echo, the long press reported again; four more malformed frames;
the noise now reaches each identifier. `driver`: a setting asked before the handshake sent after
it, one asked after a report sent and taken. `bus`: the settings there and back, out of bounds
left out, `asked`'s refusals. `tests/bus.rs`: `Settings()` and `SetSetting` on a private
`dbus-daemon`, refusals sending nothing. `tests/service.rs`: fake AirPods report their settings,
published; one asked reaches them as its frame and is published at once with `Changed`; they go
with the earbuds. `control-room`: a setting chosen shown at once, the long press kept at two
modes, a refusal said; the capture `control-room-bluetooth-airpods-settings-wide-dark`, where a
click on « La plus lente » and on « La plus courte » asks `press-speed` = 2 and `hold-duration` = 2
of the right device.

**Not tried for real.** No real AirPods were sent these frames: which settings each model
reports after the notifications, whether they echo a setting, and whether Apple's ranges hold
for every model (AirPods 2 and 3 have no long press of modes) are LibrePods' word only.

## Manual test plan (reference laptop)

To be run by the owner, with AirPods paired, as each lot lands. Each line says what to do and
what must be seen.

- EB-02, EB-03a, EB-03b: nothing to try by hand, no program of their own.
- EB-03c, the service:
  1. Install the update, log out and in. `pgrep -af sherlockos-earbuds` shows one process (`-f`:
     without it, `pgrep` compares only the first 15 characters of the name).
  2. Put the AirPods in the ears; wait for the connection sound.
  3. `busctl --user call org.sherlockos.Earbuds /org/sherlockos/Earbuds org.sherlockos.Earbuds Devices`:
     one entry, `apple`, the left and right batteries as an iPhone shows them, the case absent,
     the current mode, `in-ear` twice.
  4. `busctl --user monitor org.sherlockos.Earbuds` in a terminal; take one earbud out: a
     `Changed` within a second, the entry says `out` for one of them.
  5. `busctl --user call org.sherlockos.Earbuds /org/sherlockos/Earbuds org.sherlockos.Earbuds SetMode ss <path> noise-cancellation`
     (`<path>` from step 3): the noise cancellation comes on, and the entry says so within
     about a second.
  6. Change the mode from the stem: the entry follows.
  7. Put both earbuds in the case and close it: the entry goes. Take them out again: it comes
     back without restarting anything.
  8. `~/.local/state/sherlockos/session.log`: no line about the earbuds repeated in a loop.
- EB-04a, the control centre:
  1. With the AirPods in the ears, open the control centre, then « Bluetooth »: under the
     AirPods' line, « Gauche » and « Droite » with their levels, the same as step 3 above.
  2. Put one earbud in the case with the lid open: « Boîtier » appears with its level, and a
     bolt on the earbud that charges.
  3. Click « Réduction »: it is chosen at once, the noise cancellation comes on, and « Mode
     d'écoute » says « Réduction de bruit ». Change the mode from the stem: the control follows
     within about a second, the panel open.
  4. Stop the service (`pkill -f sherlockos-earbuds`): the batteries and the modes go, the line
     stays; it comes back by itself once the session restarts the service.
- EB-04b, Control Room:
  1. With the AirPods in the ears, open Control Room › Bluetooth: under the AirPods, their
     batteries as in the control centre, then the four modes with their full names.
  2. Click « Réduction de bruit »: the noise cancellation comes on; change the mode from the
     stem: the page follows within about a second.
  3. Disconnect the AirPods from the page: the batteries and the modes go with the connection.
- EB-05a, wear detection:
  1. Play a video in Firefox with the AirPods as the output. Take one earbud out: the video
     pauses within about a second. Put it back: it plays again.
  2. Take one out, then press play on the video yourself, then put the earbud back: nothing
     changes (it was not paused any more). Take one out, wait 6 minutes, put it back: it stays
     paused.
  3. Play music in mpv on the laptop's speakers (`mpv --audio-device=pulse/<speakers>`) and the
     video in Firefox on the AirPods: an earbud out pauses the video only.
  4. Spotify (Flatpak) on the AirPods: an earbud out pauses it; back, it plays.
  5. `pause-on-removal = off` in `~/.config/sherlockos/earbuds.conf`: an earbud out pauses
     nothing. Remove the line: it pauses again.
  6. `~/.local/state/sherlockos/session.log`: one `paused` and one `resumed` line per earbud
     out and back, naming the player.
- EB-05b, the switch:
  1. Control Room › Bluetooth: « Mettre en pause quand tu retires un écouteur » is on.
  2. Switch it off: `~/.config/sherlockos/earbuds.conf` says `pause-on-removal = off`, and an
     earbud out no longer pauses the video. Switch it on: it pauses again.
  3. Search « écouteur » in Control Room: the setting is found.
- EB-06, the microphone in calls (**to run first on the reference laptop**):
  1. Before installing: `wpctl settings bluetooth.autoswitch-to-headset-profile` says
     `Value: true`. Note it.
  2. Install the update, log out and in, AirPods connected and playing music. After 5 s the same
     command says `Value: false`; `~/.local/state/sherlockos/session.log` says « calls keep the
     earbuds in listening quality ».
  3. Start a call with the microphone (a test call in a browser, or `pw-record /tmp/t.wav`): the
     music in the AirPods keeps its quality (no switch to the narrow call sound);
     `pactl get-default-source` names the built-in microphone, and the recording has the
     laptop's microphone. `pactl list cards` shows the AirPods' card on `a2dp-sink`.
  4. Control Room › Son: « Micro pour les appels », « Micro de l'ordinateur » chosen. Choose
     « Micro des écouteurs »: within 10 s `Value: true`, then `pactl get-default-source` names a
     `bluez_input.…` source. Start the call again: the AirPods switch to the call profile (the
     sound narrows) and the recording has their microphone. Stop it: the music comes back in
     full quality.
  5. Choose « Micro de l'ordinateur » again: within 10 s the default input is the built-in
     microphone and `Value: false`.
  6. `pkill sherlockos-earbud`: within a second `Value: true` (given back); the session starts
     the service again and, 5 s later, `Value: false`.
  7. `systemctl --user restart wireplumber`: `Value: true` at once, `false` again within 5 s.
  8. Make the AirPods' microphone the default input yourself in the bar's sound panel while
     « Micro de l'ordinateur » is chosen: within 10 s `Value: true` (your choice wins).
  9. On a machine without a microphone of its own (or with it disabled in the BIOS): Control
     Room › Son says « Cet ordinateur n'a pas de micro… », `Value: true` stays, and a call
     switches the AirPods to their microphone as before this lot.
  10. Uninstall the package or stop the service for good: `Value: true`, and
      `~/.local/state/wireplumber/` holds no `bluetooth.autoswitch` setting
      (`grep -r autoswitch ~/.local/state/wireplumber/` finds nothing written by this lot).
- EB-07a, the pair's key:
  1. Connect the AirPods. `ls -l ~/.local/state/sherlockos/earbuds/`: one `<ADDRESS>.irk`,
     `-rw-------`, in a folder `drwx------`. `session.log` says « the pair's key kept » once.
  2. Disconnect and connect them again: the file is not rewritten (its time stays).
  3. Open the case near the laptop with the AirPods disconnected and run
     `bluetoothctl scan le` for a few seconds, then `bluetoothctl info <random address>` on the
     line with `ManufacturerData Key: 0x004c` starting with `07`: note the bytes for the test of
     EB-07b.
- EB-07b, the case opening:
  1. Without BlueZ's experimental interfaces (the default): `session.log` says « BlueZ offers no
     advertisement monitor ». AirPods disconnected, Control Room › Bluetooth open (it scans), open
     the case: within a few seconds, a notification with the AirPods' name, « Boîtier ouvert à
     côté de l'ordinateur », the batteries, « Connecter ». Close Control Room.
  2. Click « Connecter »: the AirPods connect; their batteries show in the control centre.
  3. Close the case, wait a minute, open it again with the AirPods connected: no notification.
  4. To test the monitor (changes BlueZ's behaviour, to undo after): `sudo systemctl edit
     bluetooth` with `ExecStart=` then `ExecStart=/usr/lib/bluetooth/bluetoothd -E`, restart
     bluetooth, log out and in: `session.log` says « BlueZ listens for cases opening ». With
     nothing scanning, open the case of the disconnected AirPods: the notification shows. Undo with
     `sudo systemctl revert bluetooth`.
  5. A friend's AirPods of the same model, never connected here: open their case near the
     laptop: no notification.
  6. Put a pair in pairing mode (button on the back of the case) right next to the laptop:
     « Écouteurs prêts à être appairés », « Appairer » opens Control Room's Bluetooth page. Two
     metres away: nothing (note the distance where it stops, for the threshold).
- EB-08, Fast Pair earbuds (Pixel Buds or any « Fast Pair » earbuds):
  1. Pair and connect them in Control Room › Bluetooth. Within a few seconds `session.log` says
     « Fast Pair's message stream opened ».
  2. The control centre's Bluetooth panel and Control Room show their left, right and case
     batteries; take an earbud out of the case and put it back: the case's charging changes.
  3. `busctl --user call org.sherlockos.Earbuds /org/sherlockos/Earbuds org.sherlockos.Earbuds
     Devices`: their entry, family `fast-pair`.
  4. Disconnect them: the entry goes, the batteries disappear.
- EB-09, wear detection on real AirPods:
  1. Play a YouTube video in the browser with the AirPods as the output. Take one earbud out: it
     pauses within about a second; put it back: it plays again.
  2. `grep -E 'wear changed|players to pause|paused|resumed' ~/.local/state/sherlockos/session.log`:
     one « wear changed » per earbud moved; for the pause, the sinks seen, the default output,
     `reason` (`Streams`, `DefaultOutput` or `OnlyEarbudsPlay`) and the player chosen.
  3. `pause-on-removal = off` in `~/.config/sherlockos/earbuds.conf`: an earbud out no longer
     pauses through the service; the log says `pause_on_removal = false`. Note whether the
     AirPods pause by themselves then (their own AVRCP pause, as before the service).
  4. Play music in a player on the speakers while the AirPods are connected but not the default
     output: an earbud out pauses nothing; the log says `NotOnEarbuds`.
- EB-10, the earbuds' battery in the bar:
  1. Connect the AirPods: their glyph and the lowest earbud's level show before the Wi-Fi within
     a few seconds; disconnect them: it goes.
  2. Hover it: a popup under it with « Gauche », « Droite » and « Boîtier »; move the pointer
     away quickly: it closes.
  3. Click it: the control centre opens on its Bluetooth devices, the AirPods' line with its
     batteries.
  4. Put one earbud in the case and use the other until they are 20 points apart: « G … D … ».
  5. Control Room › « Barre », « Afficher la batterie des écouteurs » off: it goes at once; on: it
     comes back.
- EB-11, the buttons (AirPods, then any Bluetooth headset with buttons):
  1. Install the update, log out and in, connect the AirPods. `grep 'headphones' ~/.local/state/sherlockos/session.log`
     says « the headphones' buttons go to the session's player » for the adapter.
  2. Play an album in a player (Spotify, mpv, a YouTube playlist in the browser) with the
     AirPods as the output.
  3. Double press a stem: the next track within a second. Triple press: the previous one (or the
     start of the track, as the player decides). A single press pauses; again, it plays.
     `grep 'a headphone button' ~/.local/state/sherlockos/session.log`: one line per press, the
     button (`Next`, `Previous`, `Pause`, `Play`) and the player.
  4. Take an earbud out: the music pauses (the earbuds' own pause and the service's). Put it
     back: it plays again.
  5. Pause in the player itself, then press the stem once: it plays (the earbuds knew it was
     paused).
  6. `pkill -f sherlockos-earbuds`, press the stem while the session starts it again: the
     buttons come back within a few seconds.
  7. A headset of another maker with play and next buttons: the same steps 3 and 5.
- PH-04d, AirPods' own settings (AirPods Pro, then any other AirPods):
  1. Connect the AirPods, open Control Room › Bluetooth: under « Mode d'écoute »,
     « Détection automatique de l'oreille » on, « Appui long » with the modes an iPhone shows
     checked, « Vitesse d'appui » and « Durée du maintien » on « Par défaut » (or what the iPhone
     set). AirPods Pro 2: « Détection des conversations » too. Note what is missing.
  2. `busctl --user call org.sherlockos.Earbuds /org/sherlockos/Earbuds org.sherlockos.Earbuds Settings`:
     the same values (`ear-detection` 1…).
  3. Switch « Détection automatique de l'oreille » off, then take an earbud out: note whether
     the music still pauses (the earbuds' own pause should stop; the service's, from their wear
     reports, may not). Switch it on again: an earbud out pauses as before.
  4. Uncheck « Réduction de bruit » in « Appui long » (two others checked): a long press on a stem
     now skips it. With two checked, a click on one of them leaves it checked.
  5. « Vitesse d'appui » « La plus lente »: a double press with a slower rhythm still skips the
     track. « Durée du maintien » « La plus courte »: a shorter hold changes the mode.
  6. Disconnect and connect the AirPods: the page shows what was set (they keep it; if not,
     note which setting came back to its default).
  7. AirPods Pro 2: « Détection des conversations » off, speak: the sound no longer lowers.
