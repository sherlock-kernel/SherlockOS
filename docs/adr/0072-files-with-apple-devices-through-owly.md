# ADR 0072: files with Apple devices through Owly, on demand, for a short time

- Status: proposed
- Date: 2026-12-15
- Lot: AD-01 (the lots AD-02 to AD-08 follow it)

## Context

The owner wants SherlockOS to send files to and receive files from iPhones, iPads and Macs, the
way they share with each other (AirDrop), and wants it to arrive through an ordinary update. A
throwaway prototype on the reference laptop (15 December 2026) showed it can be done. The owner
fixed six rules, not discussed here:

1. Nothing to set up: no router channel, no configuration file, no hardware to buy. The system
   finds the card and chooses.
2. Receiving opens on demand, from the control centre, for 1 minute. Never a permanent listener:
   a neighbour opening AirDrop must not be able to cut anything.
3. When the card cuts the Wi-Fi, a sheet says so first, with « Activer » and « Annuler ». No
   answer is a refusal. A notification says when the Wi-Fi is back.
4. When the card keeps the Wi-Fi, no warning, and a longer window is acceptable.
5. Nothing is received without consent. Each request shows the sender, the file names and a
   preview of the image before « Accepter » or « Refuser ». A request closed, expired or that
   cannot be shown is a refusal. Links are shown, never opened.
6. Sending from Evidence: an item of the context menu opens the choice of the device, then the
   progress.

The owner then asked that it be part of the desktop, not an application of its own: a tile in
the control centre, an indicator in the bar while receiving is open, our sheets and
notifications, the Wi-Fi menu saying why the Wi-Fi is off, a page in Control Room, and sending
from Evidence, the launcher and the screenshots.

### The building block: Owly

AirDrop runs over AWDL, Apple's own Wi-Fi link. [Owly](https://github.com/t4t5/owly) (Rust, MIT,
which GPL-3.0-or-later code may use and ship) implements AWDL and AirDrop in user space:

- `owlyd`, a system service started by D-Bus (`io.github.t4t5.Owly`), sandboxed by systemd with
  `CAP_NET_ADMIN` and `CAP_NET_RAW` only, which lends the radio (`awdl0`) to one caller at a
  time after asking polkit (`io.github.t4t5.Owly.acquire`: `yes` for the active session,
  `auth_admin` otherwise). It parses nothing above AWDL. A lease ends with its duration, with
  its owner leaving the bus, or with the link; its journal in `/run/owly` gives the Wi-Fi back
  after a crash.
- `owly`, the command, run as the user: `doctor --json` (what the card can do: `mode` among
  `shared`, `concurrent`, `exclusive`, `active-monitor`, and `missing`, what stands in the way),
  `radio up --json --for SECONDS`, `receive --json --dir FOLDER`, `browse --json --seconds N`
  and `send --seconds N --to ID -- FILES`. The JSON Lines interface for desktops
  (`docs/cli-json.md`) is on `main` since commit `b611c302` (8 December 2026), not in 0.5.0.
- Its crates `owly-airdrop`, `owly-awdl` and `owly-radio` can be used as libraries.

`shared` and `concurrent` keep the Wi-Fi connected; `exclusive` and `active-monitor` take it
down while the radio is held.

### What was measured

On the reference laptop (MediaTek MT7921 `14c3:7961`, driver `mt7921e`, kernel 7.3.6, an
iPhone 16 Pro):

- Owly as published does not work: the driver no longer offers an active monitor (upstream issue
  124). It took `main` merged with upstream pull request 149 (commit `8f154eb5`: exclusive mode
  through a hidden access point, which needs `hostapd`), with a trivial conflict in `quirks.rs`.
- Exclusive mode, channel 44: a 3.6 MB photo from the iPhone in about 50 s, 1.3 MB to it in
  15 s; the Wi-Fi came back by itself.
- Concurrent mode keeps the Wi-Fi but the card hears nothing on channel 44: unusable on this
  card, and nothing in Owly to tune.
- One try each way: not a measure of reliability. Not tried: shared mode, several files, links,
  a Mac, another card.

The traps the prototype met: the iPhone says « Envoyé » long before the file is whole on the
computer, and Owly reports no progress while receiving; an iPhone can take 30 s to be heard (a
15 s `browse` finds nothing); the standard output of `owly receive` can stay open after it was
stopped; the preview (`FileIcon`) is read by Owly but not given in JSON, and is probably JPEG
2000; the receiver listens on TCP 8771 on `awdl0`; names and file names come from the network.

## Decision

### Owly is a package of ours, driven through its JSON interface

**`owly` is packaged in our repository** (`distro/packages/owly`), from upstream commit
`b611c302` (an archive pinned by its SHA-256), with three patches of ours, each offered upstream:

1. upstream pull request 149, as it merges on `b611c302` (the conflict in `quirks.rs` resolved
   by keeping both checks);
2. the request's preview in the JSON `request` event: a field `icon`, the bytes the sender gave in
   Base64, left out above 256 KiB;
3. the MT7921 `14c3:7961` marked `tested` in `drivers.toml`, with the measurements above, in its
   own `[devices."14c3:7961"]` entry (pull request 149 leaves the driver `untested`, which Owly
   runs only with `allow_untested` in `/etc/owly/radio.toml`: a configuration file, against rule
   1). Every other card keeps Owly's own verdict.

The package keeps Owly's files as they are: the unit with its sandbox and its two capabilities,
the D-Bus policy and activation file, the polkit action with its defaults, NetworkManager's
`90-owly-unmanaged.conf` and udev's `10-owly-awdl0.link`. It depends on `hostapd` (the hidden
access point of pull request 149). It builds in the CI like `supergfxctl`, never on a
developer's machine. When pull request 149 is merged upstream, patch 1 goes and the pin moves to
that commit; when upstream gives the preview in JSON, patch 2 goes.

**The desktop drives the `owly` command; it does not link Owly's crates.** Linking them would
bring tokio, rustls with ring, and AirDrop's parsing of the network (TLS, property lists, cpio
archives, mDNS) into a desktop process; the command keeps it in a process of its own, run as the
user, which can crash or be killed without taking anything with it. The JSON interface is
documented upstream and versioned with the pin; a new Owly is a new pin. The cost is what the
interface lacks: no preview (patch 2) and no JSON for `send` (its progress is read from its
error output, `N / M bytes`, as an indication only, and the outcome from its last line,
`delivered`, `declined` or `failed: …`; a `send --json` is to be proposed upstream).

### Base, not a module

`owly` and `hostapd` are dependencies of `sherlockos-hardware`, so the update brings them to
every installed system without a migration. It is hardware support, like Bluetooth: whether it
appears depends on the card, not on a choice of programs, and a module would ask the user to know
that his Wi-Fi card can talk to an iPhone (rule 1). Installed and unused it costs nothing:
`owlyd` starts only when called, and nothing in the session calls `owly` until the user asks.
The installer and Control Room's modules do not change.

### What the session runs

- **`owly-session`** (crate `desktop/owly-session`): the session's side of Owly, without an
  interface. It reads `owly doctor --json`, starts and stops `owly` (`radio up`, `receive`,
  `browse`, `send`), reads their JSON Lines, bounded and validated (a line of 512 KiB at most,
  unknown events and malformed lines ignored and logged), cleans what comes from the network,
  and holds the state machine of receiving and sending with its time limits. It is tested
  against a fake `owly`.
- **`sherlockos-share`** (crate `desktop/share-agent`): the sharing agent of the session, as
  `sherlockos-auth` is the polkit agent. It owns `org.sherlockos.Share1` on the session bus and
  is started by D-Bus when first called. It holds the state, runs `owly` through
  `owly-session`, and shows our sheets (the confirmation, the incoming request, the choice of the
  device, the progress) as `sherlockos-auth` shows its own: a layer-shell surface of the
  `overlay` layer that takes the keyboard, the sheet's tokens and `motion::Appear::SHEET`. It
  moves to `sherlock_ui::sheet` when lot UX-07 makes the sheet a component.
- The **bar** (tile, indicator, Wi-Fi line), **Evidence**, the **launcher**, the **screenshots**
  and **Control Room** are clients of `org.sherlockos.Share1`. None of them runs `owly`.

### When the feature is there

The agent asks `owly doctor --json` when first called and before each opening. The feature
**appears only when the card can**: `hardware` true, `missing` empty, `mode` one of the four.
Otherwise the tile, the items of Evidence and of the launcher, and the screenshot's action are
**absent**, not greyed out; nothing at all calls the agent when `/usr/bin/owly` is not
installed. Control Room's page « Appareils Apple » is the one place that says why, in French,
from `missing`'s identifiers (`hardware`: the card cannot; `radio`: the Wi-Fi is off or blocked,
and how to turn it on; `backend`: the service does not answer, and to restart), never Owly's
English sentence. A card Owly marks `untested` or `broken` counts as unable.

### The modes, onto the owner's rules

| `mode` | Wi-Fi | Receiving opens | Window | Sheet first | Notification after |
| --- | --- | --- | --- | --- | --- |
| `shared`, `concurrent` | kept | at once | 10 minutes (an iPhone's « Tout le monde pendant 10 minutes ») | no | no |
| `exclusive`, `active-monitor` | cut | after « Activer » | 1 minute | yes: the Wi-Fi is cut for the whole window; no answer within 30 s is « Annuler » | « Le Wi-Fi est rétabli. », or that it is not and how to reconnect |

Sending in a mode that cuts the Wi-Fi asks the same sheet first (« pendant l'envoi »), and the
same notification follows.

### Receiving, step by step

1. « Activer » (or the tile, in a mode that keeps the Wi-Fi): `owly radio up --json --for T`,
   where T is the window plus 5 minutes of grace for a transfer under way (6 minutes in a mode
   that cuts the Wi-Fi, 15 minutes otherwise). That bound is `owlyd`'s own: the radio comes back
   at T whatever happens to the session. `ready` within 30 s, else the attempt fails and says
   so.
2. `owly receive --json --dir` on the download folder (« Téléchargements », created if missing;
   the desktop when the owner chose it, lot DK-05)
   with the computer's name; `ready` within 15 s, else the same.
3. The window counts down in the tile and in the bar's indicator. Each `request` opens the
   request's sheet: the sender, the file names, the preview, « Accepter » and « Refuser ». The
   sheet closes on `withdrawn` (the sender left, or Owly's 15 s ran out), and any close without
   « Accepter » writes `{"id":N,"accept":false}`. Several requests wait in turn.
4. From « Accepter » on, the state is « Réception… » until `received` or `failed`: Owly gives no
   progress, and the iPhone's « Envoyé » means nothing here. **The radio is never given back
   while a transfer runs**: at the end of the window, receiving stays open for it alone, up to T;
   a new request then is refused.
5. `received`: a notification names the files, opens them in Evidence when clicked, and the
   files are in « Téléchargements », so in the Dock's stack. `urls`: the links are shown as text in
   a notification, with no action that opens them. `failed`: a notification says it failed.
6. Closing (the window ends, the indicator or the tile is clicked, nothing under way): the
   receiver's input is closed (unanswered requests are refused), then SIGTERM; the radio's process
   gets SIGTERM, which runs Owly's restoration. Each wait is bounded (2 s for the receiver, its
   output never awaited, 10 s for the radio), then SIGKILL; `owlyd` ends a lease whose owner left
   the bus. In a mode that cuts the Wi-Fi, the agent then follows NetworkManager for up to 60 s
   and sends the notification.

### Sending, step by step

`sherlockos-share send -- FILES` (Evidence, the launcher, the screenshot's notification) asks
the agent: the sheet first in a mode that cuts the Wi-Fi; `owly radio up --for 6 minutes`;
`owly browse --json --seconds 45`, its devices listed in the sheet as they answer (an iPhone can
take 30 s, so the list says to unlock it and open AirDrop); the user's choice; then
`owly send --seconds 30 --to ID -- FILES`, its progress and its outcome in the same sheet. The
radio is given back when the sheet closes, or at its bound.

### Always giving the Wi-Fi back

- Every `owly` process is started with `PR_SET_PDEATHSIG` (SIGTERM) from a thread that lives as
  long as the agent, as the bar starts its own, and is stopped by SIGTERM, then SIGKILL after its
  bound.
- `--for` bounds the radio in `owlyd` itself, whatever the session does.
- **The session ends**: the agent ends with it; its children get SIGTERM; `owlyd` sees the owner
  leave the bus.
- **The laptop sleeps**: while the radio is held, the agent holds a logind `delay` inhibitor; on
  `PrepareForSleep(true)` it closes everything as in step 6 (a transfer under way is lost and
  said so after the wake), then lets the sleep go on. NetworkManager reconnects after the wake.
- **Canceled in the middle**: closing the sheet or the indicator during a transfer asks first
  (« Arrêter la réception ? Le fichier en cours sera perdu. »); a confirmed stop is step 6.
- **The agent crashes**: as the session's end. **`owlyd` crashes**: its journal in `/run/owly`
  gives the Wi-Fi back at its next start (`Restart=on-failure`).
- The bar's Wi-Fi tile and menu say « Wi-Fi coupé pendant la réception » (or « pendant
  l'envoi ») while a mode that cuts it holds the radio, and the Wi-Fi switch does nothing then
  but say so: a state of the Wi-Fi is never left half done.

### What comes from the network

Sender names, device names, file names and links are cut to a bound (64 characters for a name,
128 for a file name, 2,048 for a link, 50 items listed then « et N autres »), stripped of control
and direction characters, and escaped before any markup (the notification bodies). The preview
is decoded only if it is at most 256 KiB, as JPEG, PNG or JPEG 2000 (the pure-Rust
`hayro-jpeg2000`), at most 4,096 pixels a side, in a thread bounded to 2 s, and shown at most
256 pixels a side; otherwise the sheet shows the file's icon and « Aperçu indisponible », and
the request can still be answered. A received file keeps the name Owly gave it in
« Téléchargements »; nothing received is opened, run or previewed by itself.

### No permanent listener, and Bluetooth

Nothing listens outside a window the user opened. Being woken by an Apple device's Bluetooth
advertisement (type 0x05, sent when someone nearby opens AirDrop) worked in the prototype and is
refused as a permanent mode. It may later be used **inside** a window the user opened, to delay
cutting the Wi-Fi until a device is near; it is not part of these lots.

### The firewall

The image has no firewall today. If one is added, it must let TCP 8771 in on `awdl0`, and the
lot that adds it says so.

### The name

« AirDrop » is Apple's trademark, and its icon is Apple's. SherlockOS does not take either as
its own: the feature is named for what it does and with whom, « Appareils Apple » (the tile, the
Control Room page) and « Recevoir d'un appareil Apple », « Envoyer à un appareil Apple… »;
AirDrop is named only to say what it is compatible with, in a sentence (« … t'envoyer des
fichiers par AirDrop »), and as a search word so that a user looking for it finds it. The glyph
is one of ours. The documentation says AirDrop, iPhone, iPad and Mac are Apple's trademarks and
that SherlockOS is not affiliated with Apple. The owner's « Recevoir par AirDrop » becomes
« Recevoir d'un appareil Apple » for that reason; the owner may keep his words when approving
this ADR.

### Rule 9

`owlyd` is privileged and touches the network: the lot that ships the package and adds it to
`sherlockos-hardware` (AD-02) is merged only after the owner's test on the reference laptop, with
the manual plan of `docs/apple-devices.md`. The lots that have no effect without the package (the
library, the agent, the bar, Evidence, the launcher, Control Room) are merged when green, as
usual.

## Consequences

- Lots, each with its tests and its doc page, in this order: AD-02 the package and the card's
  detection (left open for rule 9); AD-03 `owly-session` against a fake `owly`; AD-04 the agent,
  receiving with the confirmation and the request's sheets and the notifications; AD-05 the
  bar's tile, indicator and Wi-Fi line; AD-06 sending, from Evidence, the launcher and the
  screenshots, with the device picker and the progress; AD-07 Control Room's page; AD-08 the
  documentation and the manual test plan.
- Three patches to carry until upstream takes them; each pin change reruns the package's tests
  in the CI and the manual plan on the reference laptop.
- Only one card is marked working by us, the MT7921 `14c3:7961`, on one try each way. No other
  compatibility is announced.
- Evidence has no list of recent files: received files are found in « Téléchargements », the Dock's
  stack and the notification. The desktop has no share mechanism of its own: the entries are
  Evidence's menu, the launcher's actions and the screenshot's notification.
- « Qui peut m'envoyer des fichiers » is « Tout le monde » only: Owly answers in Everyone mode;
  « Contacts uniquement » needs an Apple account's certificates, which it does not have.

## What would change our mind

- Upstream adding a progress event to `receive`, a `send --json` or the preview: the parsing of
  the error output and patch 2 go.
- Owly giving up its JSON interface, or the process model costing more than linking the crates.
- Cards of the field failing more often than not in a mode: that mode's window or its sheet
  changes, or the card is marked unable.
- A neighbour able to cut the Wi-Fi or to fill « Téléchargements » inside a window: the window
  shortens, or each request costs more than one click.
