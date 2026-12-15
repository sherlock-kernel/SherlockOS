# ADR 0073: wireless earbuds: a session service, one family at a time, the computer's microphone in calls

- Status: proposed
- Date: 2026-12-15
- Lot: EB-01 (the lots EB-02 to EB-08 follow it)

## Context

The owner wants wireless earbuds to behave on SherlockOS as they do on a Mac: the battery of
each earbud and of the case, the listening mode, wear detection that pauses and resumes the
playback, a « Connecter » offered when the case opens, and calls that do not sound bad. It must
arrive through an ordinary update, with nothing to set up. Three decisions of the owner are not
discussed here:

1. An accessible system, no tinkering: no configuration file, no Bluetooth identity to change,
   no command to type.
2. AirPods first, the others after: one interface « earbuds » (batteries, modes, wear), one
   implementation per family, so that Google Fast Pair earbuds and other brands come without a
   rewrite.
3. A call must not sound bad because Bluetooth earbuds are connected.

### The protocol of AirPods

AirPods speak AAP (Apple Accessory Protocol, « AACP » in some sources) on a classic L2CAP
channel, PSM `0x1001`. It is documented by the LibrePods project
(<https://github.com/kavishdevar/librepods>, `docs/AAP Definitions.md`,
`docs/control_commands.md`, `docs/opcodes.md`, GPL-3.0), after the work of tyalie
(<https://github.com/tyalie/AAP-Protocol-Defintion>, no license given). Every frame the host
reads or writes is `04 00 04 00`, a 16-bit opcode in little endian, then its data; the handshake
(`00 00 04 00 01 00 02 00 …`) comes first, then the host's capabilities (opcode `0x4D`) and the
request for notifications (opcode `0x0F`). The battery (`0x04`), wear (`0x06`) and the listening
mode (control command `0x09`, identifier `0x0D`) are the frames this work needs.

### What was measured

A throwaway probe on the reference laptop, 15 December 2026 (AirPods Pro, product `0x2027`,
BlueZ 5.88, kernel 7.3.6):

- the channel opens as an ordinary user and the handshake passes **without changing the
  computer's Device ID** (LibrePods says some features need Apple's; which ones is not
  established);
- the battery of the left and right earbuds is read; the case reads « disconnected » while the
  earbuds are worn;
- the listening mode is read, set to noise cancellation and back to transparency, each change
  confirmed by the earbuds within about a second;
- wear is reported live, each earbud out and in within a second, the primary and secondary
  swapping;
- a temporary MPRIS hook (`Pause` on removal, `Play` on return) paused and resumed a video in
  Firefox.

Not measured: the case's advertisement when it opens, quick connection, any other model of
AirPods, any other brand. A reading of the `0x07` advertisement gave fields that made no sense.

### Calls

In a voice call (Discord on the reference laptop), the AirPods leave the listening profile
(A2DP, AAC) for the headset profile (HFP, mSBC, mono), because the application opened their
microphone: A2DP carries no microphone. WirePlumber 0.5 does it by itself: its setting
`bluetooth.autoswitch-to-headset-profile` (true by default) offers a stand-in microphone for
each Bluetooth headset and switches the profile when a program records from it. With the
stand-in among the sources, it can become the default microphone, and every call then turns
the earbuds into a telephone.

## Decision

### A session service, `sherlockos-earbuds`

The earbuds' client lives in **a program of the session**, `sherlockos-earbuds`, started and
kept by `sherlockos-session` like the bar and the notification daemon (ADR 0005), not in the bar:
wear detection and the batteries must exist with the bar's panel closed, and only one process may
hold a device's AAP channel. It is the new crate `desktop/earbuds`, a library (the protocols,
the shared model, the policies, all tested without Bluetooth) and the binary.

- It watches BlueZ on the system bus (`system_services::bluetooth::changes`). For each device
  **connected, paired, of Apple by its own word** (the existing rule of lot Q-284: `Modalias`
  `bluetooth:v004C…` or Apple's `ManufacturerData`) **and offering AAP's service** (UUID
  `74ec2172-0bad-4d01-8f77-997b2be0722a`, as LibrePods checks), it opens the L2CAP channel to
  PSM `0x1001` as the user, sends the handshake, the capabilities and the request for
  notifications, and reads.
- What it learns it publishes on the session bus, `org.sherlockos.Earbuds` at
  `/org/sherlockos/Earbuds`: one entry per device (its BlueZ path, the family, the batteries of
  the left and right earbuds and of the case with their charging state, the modes the device
  offers and the current one, the wear of each earbud), a signal at each change, and a method to
  ask a listening mode. The bar and Control Room read it; neither opens a Bluetooth channel.
- The channel closes when BlueZ says the device left, and is opened again when it comes back.
  A channel that fails is tried again after 2, 4, 8 then 16 s, never in a loop; the published
  state then holds only what BlueZ gives (`org.bluez.Battery1`).
- The service runs in the desktop mode. The game mode may start it later; not in these lots.

### Written in Rust in the repository, after LibrePods' documentation

The useful protocol is a dozen frames. The client is **written here, in Rust**, from the
documents above; no code of LibrePods (a Qt application, GPL-3.0-only) nor of tyalie (no
license) is copied, and their example captures are not reused as fixtures: the test frames are
written from the documentation and from the probe's notes. Both projects are cited in
`THIRD_PARTY.md` as the documentation the protocol was read from, and the module says which
document each frame comes from.

**Everything that comes from the earbuds is parsed with bounds**: a frame is read into a buffer
of 1 KiB at most; a frame shorter than its fields, longer than allowed, with an unknown opcode, a
battery count above 3, a level above 100, an unknown component or state, is ignored with a line
in the log, never a panic and never a state half updated. Strings (the device information
frame `0x1D`) are not used.

### One interface « earbuds », one implementation per family

The shared model (`earbuds::model`) knows: a battery per part (left, right, case, or a single one
for a headset), each with a level and whether it charges; the listening modes among « Désactivé »,
« Réduction de bruit », « Transparence » and « Adaptatif », those the device offers and the
current one; and the wear of each earbud (in the ear, out, in the case). A family is a module that
turns its frames into this model and a wished mode into its frames: `aap` first. A family that
knows nothing of a device leaves it to the common base: the battery of `org.bluez.Battery1`, the
connection offered, the microphone policy below.

**A listening mode is shown only once the device has reported one**, and « Adaptatif » only for the
products LibrePods documents with it (AirPods Pro 2, `0x2014` and `0x2024`) or once the device
reported it. A mode chosen is sent; the screen then shows **what the earbuds confirm**, not what
was asked, so a change made from the stem shows, and a mode the device refuses never shows as
set.

### The name and the marks

« AirPods » is Apple's mark. The interface names AirPods only when the device says it is
Apple's (lot Q-284); otherwise it says « écouteurs ». No icon, picture, sound or animation of
Apple's is used: the earbuds and the case are drawn with the kit's own glyphs, the motion is
`sherlock_ui::motion`'s. The product identifier is never shown as a model name.

### Wear detection pauses and resumes

When the earbuds report that an earbud left the ear while both were in (or the only one in),
the service pauses **the player whose sound goes to these earbuds**, through MPRIS
(`system_services::mpris`): the player that is `Playing` and whose stream (PipeWire's sink input,
`pactl list sink-inputs`) goes to the earbuds' output, matched by its process (the same process,
a parent or a child, or the same program). It remembers that one player. When the earbud is back,
it sends `Play` **to that player only, and only if it is still paused** and was not resumed,
stopped or changed by the user meanwhile; anything else forgets it. A player that cannot be tied
to the earbuds' output is not touched. It is a setting, « Mettre en pause quand tu retires un
écouteur », on by default, in Control Room's Bluetooth page.

### The microphone in calls

**Calls keep the earbuds in listening quality, and use the computer's microphone, when the computer
has one.** The service sets WirePlumber's `bluetooth.autoswitch-to-headset-profile` to false
**at run time**, for this session (`wpctl settings`, never `--save`), when all three hold:

1. the computer has a microphone of its own: a capture source that is not Bluetooth (the
   built-in one, a webcam's, a USB microphone);
2. the user did not choose the earbuds' microphone in Control Room;
3. the user did not make a Bluetooth microphone the default himself (WirePlumber's
   `default.configured.audio.source` names none).

Otherwise the setting is left to WirePlumber's default (true): **without a microphone of the
computer, the switch happens as before**, and WirePlumber picks the best call codec the earbuds
and BlueZ agree on (mSBC on the AirPods measured; LC3-SWB where both sides have it). Nothing is
written to `/etc` or `/usr`, and WirePlumber's own files are untouched: the setting lasts while
WirePlumber runs, is applied again when it restarts, and stopping the service or removing the
package gives WirePlumber's default back.

Control Room › Son offers « Micro pour les appels »: « Micro de l'ordinateur » (the default when
there is one) or « Micro des écouteurs », with the cost said: « Le son passe en qualité d'appel tant
que le micro des écouteurs est utilisé. » Choosing the earbuds gives WirePlumber back its switch
and makes their microphone the default input; choosing the computer reverses both. Without a
microphone of the computer, the choice is not offered and says why.

LE Audio (LC3, BAP duplex) keeps a good sound with the microphone open; no AirPods offer it, and
nothing of it was tried here: the interface promises nothing about it. This lot changes every
call of every machine, so it is **merged only after the owner's test on the reference laptop**
(the manual plan of `docs/earbuds.md`), whatever its CI says.

### The case opening

When the case of known earbuds opens near the computer, a notification offers « Connecter »,
with the batteries; earbuds in pairing mode near offer « Appairer ». From the documentation:

- AirPods' case advertises Apple's « Proximity Pairing » message (`ManufacturerData` 0x004C,
  kind `0x07`). Its third byte says paired (`0x01`) or in pairing mode (`0x00`). In the paired
  form, LibrePods documents the product (bytes 3 and 4), the status flags, both earbuds' battery
  and the case's in tens of percent, the charging flags and the lid. **The pairing-mode form is
  not documented** (LibrePods skips it): only its kind and its third byte are used, nothing else.
- The advertisement comes from a random resolvable address: it is tied to **the user's own**
  earbuds by the identity key (IRK) the earbuds give over AAP (opcode `0x30`, answered by
  `0x31`), kept per device in `$XDG_STATE_HOME/sherlockos/earbuds/` (0600), resolved with
  AES-128 as the Bluetooth core specification defines it. Earbuds whose key is not known (never
  connected since the service exists) are not offered: a neighbour's AirPods of the same model
  must never prompt.
- An advertisement is heard by BlueZ only while it scans. The service registers a passive
  **advertisement monitor** (`org.bluez.AdvertisementMonitorManager1`, a pattern on Apple's
  `0x07`), which costs no active scan. BlueZ 5.88 still marks that interface experimental: it
  exists only when `bluetoothd` runs with its experimental interfaces. Lot EB-07 uses it when it
  is there and does nothing otherwise; turning those interfaces on for every machine is a change
  of BlueZ's behaviour left to the owner after a test on the reference laptop. A continuous
  active scan is refused: it costs battery and disturbs the audio.

« Connecter » and « Appairer » go through the sheet of lot UX-07 once it is a shared component;
until then an actionable notification carries them (`system_services::notify`), and the place
where the sheet takes over is marked in the code. The service does not serve a Bluetooth agent:
pairing questions are answered by the session's agent (lot UX-06) or by the program that pairs.

### Quick connection

« À la mise dans l'oreille, la sortie bascule sur les écouteurs » is what PipeWire already does
when earbuds connect: their output becomes the default if the user had none chosen. The service
does not change the default output itself: it is measured on the reference laptop first, and
changed only if it fails.

### Other families

- **Google Fast Pair** has a public specification. From the computer's side, without
  certification nor Google account: earbuds in pairing mode advertise a model identifier (service
  data `0xFE2C`), which can offer « Appairer » with the name the device gives over classic
  inquiry; once connected, the Message Stream (RFCOMM, UUID
  `df21fe2c-2515-4fdb-8886-f12c4d67927c`) reports the battery of each earbud and of the case
  (group `0x03`, code `0x03`). What is **not** feasible without Google: the model's name and
  picture (Google's device registry, with an API key under Google's terms), key-based pairing
  (it needs the model's anti-spoofing public key from that registry), and recognising one's own
  earbuds in their advertisements (it needs an account key written by a key-based pairing).
  Lot EB-08 does the battery over the Message Stream, the rest is not promised.
- **Other brands** (Sony, Samsung, Bose, Huawei…) speak protocols of their own, documented only by
  other free projects; each is a family to add when someone can test it. Until then they get the
  common base.

## Consequences

- One more program in the session, small and asleep without Apple earbuds connected.
- The bar and Control Room show the batteries, the mode and the wear of the earbuds from the
  session bus; with the service absent they show what BlueZ gives, as now.
- Every claim of compatibility waits for a test: the documentation says AirPods Pro measured on
  the reference laptop, nothing else. Each pull request says what was not tried for real.
- Calls on a computer with a microphone no longer turn the earbuds into a telephone: the other
  side hears the computer's microphone, which a laptop far from the mouth may do worse than the
  earbuds'. The setting is one click away and says what it costs.
- The case-opening offer works only where BlueZ's advertisement monitor is there; on a stock
  BlueZ 5.88 it is not, until the owner decides.

The lots: EB-02 the AAP library; EB-03 the session service; EB-04 the control centre and Control
Room; EB-05 wear detection and the pause; EB-06 the microphone policy (merged after the owner's
test); EB-07 the case opening; EB-08 the other families. `docs/earbuds.md` holds the manual test
plan for the reference laptop.

## What would change our mind

- AirPods that refuse the channel or a feature without Apple's Device ID on the computer: then
  the Device ID is a question for the owner (rule 1 forbids asking the user).
- A WirePlumber that keeps a good sound with the microphone open (LE Audio duplex on common
  earbuds, or a better HFP codec on AirPods): then the switch can come back by default.
- BlueZ making its advertisement monitor stable, or the owner's test showing the experimental
  interfaces harmless: then the case opening works everywhere.
- LibrePods publishing a library with a stable interface and a license we can link: then the
  client may depend on it instead.
