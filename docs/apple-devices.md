# Files with Apple devices

Sending files to and receiving files from iPhones, iPads and Macs, over the link they share with
each other (AirDrop), through [Owly](https://github.com/t4t5/owly). The decisions are ADR 0072;
the lots are AD-01 to AD-08 (`ROADMAP.md`). AirDrop, iPhone, iPad and Mac are trademarks of
Apple Inc.; SherlockOS is not affiliated with Apple, and names AirDrop only to say what it is
compatible with.

## The pieces

| Piece | Where | What it does | Lot |
| --- | --- | --- | --- |
| `owly`, `owlyd` | `distro/packages/owly`, in `sherlockos-hardware` | The radio service (root, sandboxed, started by D-Bus) and the command, from upstream with three patches | AD-02 |
| `owly-session` | `desktop/owly-session` | The session's side: the card, the events, the processes and their time limits; no interface | AD-03 |
| `sherlockos-share` | `desktop/share-agent` | The sharing agent: `org.sherlockos.Share1` on the session bus, the sheets, the notifications | AD-04, AD-06 |
| The bar, Evidence, the launcher, Control Room | their crates | Clients of `org.sherlockos.Share1`; none runs `owly` | AD-05 to AD-07 |

Nothing calls `owly` while `/usr/bin/owly` is missing, and nothing is offered unless
`owly doctor --json` says the card can (ADR 0072, « When the feature is there »).

## `owly-session`

A library without an interface, driven by the agent. Everything it reads from `owly` is
bounded and validated; what comes from the network through it is cleaned before anyone shows
it.

**The card** (`card.rs`). `Report::parse` reads `owly doctor --json`: the mode (`shared`,
`concurrent`, `exclusive`, `active-monitor`), the interface, the driver, the PCI or USB ID and
the channel, bounded and cleaned. The feature is offered (`Availability::Ready(mode)`) only when
`missing` is empty, `hardware` is true and the mode is one of the four. Otherwise
`Availability::Unable` says why, from `missing`'s first identifier, never from Owly's English
sentence:

| Owly | `Unable` | What Control Room will say |
| --- | --- | --- |
| `hardware` (no card it can use, or untested, or broken) | `NoCard` | The card cannot |
| `radio`, « Wi-Fi is turned off… » | `WifiOff` | Turn the Wi-Fi on |
| `radio`, « Wi-Fi isn't connected… » (shared mode) | `NotConnected` | Connect to a network |
| `radio`, anything else (the network's channel, the country) | `Network` | Not on this network |
| `backend` (`owlyd` unreachable), or `owly` failing or silent | `Service` | Restart the computer |
| An unreadable report, an unknown mode or identifier | `Unreadable` | The same as `Service` |

`Mode::policy` is ADR 0072's table: a mode that keeps the Wi-Fi opens for 10 minutes without
asking; a mode that cuts it asks first and opens for 1 minute. Both give a transfer under way
5 more minutes, and `owly radio up --for` gets the window plus that grace, so `owlyd` gives the
radio back then whatever happens to the session.

**The events** (`event.rs`). `event::parse` reads one line of `owly receive --json` or
`owly browse --json` (upstream's `docs/cli-json.md`): `ready`, `request`, `withdrawn`,
`received`, `urls`, `failed`, `receiver`. Extra fields and unknown events are ignored; a line
that is not one of them is an error the caller logs and skips. A request keeps its first 50
items and counts the others; its waiting time is bounded to 60 s; its preview (`icon`, the
package's patch 0002) is decoded from Base64 only up to 256 KiB, and is not decoded as a picture
here. `event::answer` writes `{"id":N,"accept":true}` for the receiver's input.

**Cleaning** (`clean.rs`). Names (64 characters), file names (128, the last component only, so
that `../../x` reads `x`), links (2,048) lose their control characters and the invisible ones
that reorder or join text (bidirectional overrides and isolates, zero-width characters, the byte
order mark); white space runs become one space; a cut text ends with « … ». `clean::markup`
escapes `&`, `<`, `>` and quotes for the notifications' bodies.

**The lines** (`lines.rs`). A pipe is read line by line, 512 KiB a line at most (a request with
its preview and fifty names fits); a longer line is dropped whole, never held in memory.

**The processes** (`process.rs`, lot AD-03b). `Owly::installed()` is `/usr/bin/owly`, or
nothing: without the package nothing is offered. Every process is started with
`PR_SET_PDEATHSIG` (SIGTERM, from a thread that lives as long as the agent, with the bar's check
that the parent did not die before), in the C locale, from an argument array: a name, a folder
or a device is one `--name=…`, `--dir=…`, `--to=…` argument, and files come after `--`, so that
nothing from the network or from a file name reads as an option.

| Call | Runs | Bound |
| --- | --- | --- |
| `doctor(limit)` | `owly doctor --json`, its report read even with a failing status | `limit` (`DOCTOR_LIMIT`, 10 s), then `Unable::Service` |
| `radio(bound)` | `owly radio up --json --for SECONDS` | `owlyd` gives the radio back at `bound` |
| `receive(folder, name)` | `owly receive --json --dir=… --name=…`, its input piped for the answers | none of its own: the radio's |
| `browse(seconds)` | `owly browse --json --seconds N` | `seconds` |
| `send(to, seconds, files)` | `owly send --seconds N --to=ID -- FILES` | `seconds` to find the device, then the radio's |

`Running` reads the output on a thread of its own, line by line within `LINE_MAX`, into
`Item::Event`, `Item::Malformed` (logged) and `Item::Ended`; `ready(limit)` waits for `ready`
and fails as `Late` or `Ended`; `answer` writes a decision; `close_input` refuses what was not
answered. `stop(bound)` closes the input, sends SIGTERM, waits `bound` at most, then SIGKILL,
and reaps the process; it **never waits for the output to close**, which may stay open after
`owly receive` ended. A `Running` dropped without `stop` is stopped the same way within 2 s: a
radio is never left held by a forgotten value.

`Sending` reads `owly send`, which has no JSON: `accepted` and `SENT / TOTAL bytes` from its error
output (rewritten after `\r`), an indication only, and the outcome from its last line,
`delivered`, `declined` or `failed: …`; no outcome is a failure.

**The receiving window** (`window.rs`, lot AD-03c). A state machine without a clock of its own:
the agent gives it each input with the time (`Window::handle(input, now)`) and does what it
returns. Its phases are `Closed`, `Asking` (the sheet before the Wi-Fi is cut), `Starting`,
`Open`, `Finishing` (the window ended, a transfer goes on) and `Restoring` (the Wi-Fi coming
back).

| Input | In | Becomes | Does |
| --- | --- | --- | --- |
| `Open` | `Closed` | `Asking` if the mode cuts the Wi-Fi, else `Starting` | `AskConfirm`, or `StartRadio(window + grace)` |
| `Confirm(yes)`, or 30 s without an answer (`Tick`), or `Stop` | `Asking` | `Starting`, or `Closed` | `CloseConfirm`, then `StartRadio` on yes |
| `RadioReady`, `ReceiverReady` | `Starting` | `Open`, the window counted from then | `StartReceiver` |
| `Event(Request)` | `Open` | | `ShowRequest`, one at a time, the others waiting in turn |
| `Event(Request)` | `Finishing` | | `Answer(false)` at once |
| `Answer { accept }` | `Open` | | `CloseRequest`, `Answer`; an acceptance makes it « Réception… » |
| `Event(Withdrawn)`, or Owly's wait plus 2 s (`Tick`) | | | `CloseRequest`, and a refusal written; the next request shown |
| `Event(Received)`, `Urls`, `Failed` | | | `Notify` the files, the links, the failure |
| `Tick` at the end of the window | `Open` | `Finishing`, or stopped when nothing is under way | the waiting requests refused |
| `Tick` at the radio's bound | any | stopped | `Notify(Interrupted)` if a transfer was cut |
| `Stop` during a transfer | `Open` | | `AskStop`; `Stop { confirmed }` stops it |
| `Sleep`, `Broken` | any | stopped | `Notify(Interrupted)` if a transfer was cut, `NotStarted` while starting |
| `WifiBack(back)` | `Restoring` | `Closed` | `Notify(WifiBack(back))` |

Stopping is always `StopAll` (the receiver, then the radio), every shown request closed, then
`WatchWifi` in a mode that cuts the Wi-Fi, so that the notification says when it is back. A
request waiting past its time when its turn comes is refused without a sheet. `left(now)` is
the time shown in the tile and the bar, `receiving()` is « Réception… », `wifi_cut()` the Wi-Fi
menu's line.

## `sherlockos-share`

The sharing agent of the session (`desktop/share-agent`), as `sherlockos-auth` is its polkit
agent. The session bus starts it on the first call (`session/org.sherlockos.Share1.service`);
it ends with the session, its Wayland connection gone. It exits at once, offering nothing, when
there is no compositor to show its sheets on or another agent holds the name: without its
sheets nothing could be accepted.

**On the bus** (`bus.rs`), `org.sherlockos.Share1` at `/org/sherlockos/Share1`:

| Member | What |
| --- | --- |
| `Receive()` | Opens a window; a sheet asks first when the mode cuts the Wi-Fi |
| `Stop()` | Stops it; a sheet asks first when a file is under way; stops a sending |
| `Send(as)` | Sends these files: the picker of the devices nearby, then the progress (AD-06) |
| `Refresh()` | Asks the card again (not within 10 s of the last time, nor during a window) |
| `Available` (b) | Receiving is offered: the card can, or Quick Share (lot AN-13, `docs/android.md`), so wherever the agent runs |
| `State` (s) | `checking`, `unavailable`, `closed`, `asking`, `starting`, `open`, `receiving`, `finishing`, `restoring`, `sending` |
| `Until` (t) | The end of the window, seconds since the epoch, while `open` or `receiving`; 0 otherwise |
| `WifiCut` (b) | The Wi-Fi is cut because of the window (the bar's Wi-Fi menu says so) |
| `Card` (s) | `checking`, `ready` (the Wi-Fi kept), `ready-wifi-cut`, `no-card`, `wifi-off`, `not-connected`, `network`, `service`, `unreadable` (Control Room) |

Each property is announced by `PropertiesChanged` when it changes.

**Its thread** (`controller.rs`) holds the `Window` and runs `owly`: `radio up` then `receive`
into the user's downloads folder (`XDG_DOWNLOAD_DIR`, « Téléchargements », where the dock's
downloads stack shows what comes), named with the host name. `radio up` must be ready within
30 s and `receive` within 15 s, or receiving « could not start ». Stopping gives the receiver
2 s and the radio 10 s, then kills them; the processes die with the agent
(`PR_SET_PDEATHSIG`). While the radio is lent it holds a logind delay inhibitor: the window
ends before sleep. After a window that cut the Wi-Fi it follows NetworkManager for 60 s, then
says whether the Wi-Fi is back.

The card is asked once the agent starts, then on `Refresh()`. **Without any Wi-Fi interface**
(`/sys/class/net/*/wireless`) it is never asked, so `owlyd` is never started: the card is
`no-card`.

**The sheets** (`app.rs`), drawn as the password sheet (`sherlock_ui::access`): before a window
that cuts the Wi-Fi, « Recevoir d'un appareil Apple ? » with « Annuler » and « Activer »; for
each request, who sends how many items, the preview, the first four names and how many more,
where they go, « Refuser » and « Accepter »; before stopping with a file under way, « Arrêter la
réception ? ». The main button answers only once the sheet has shown for
`access::ARMING`; Escape and the other button refuse at once. One sheet shows at a time.

**Sending** (`outgoing.rs`, lot AD-06). `Send(as)` on the bus, or `sherlockos-share --send --
FILES`, which calls it and ends: what Evidence's « Envoyer à un appareil… » (files only,
not in the trash nor on a server), the desktop's items and the launcher's action on a file run.
Only absolute paths of regular files are kept, 100 at most; nothing starts while a window is
under way, nor when the card cannot and no Android phone is linked. The radio is held for 6 minutes at most (`SEND_BOUND`), the sleep inhibited; `owly
browse` looks for 45 s and the picker lists the devices as they answer, « Chercher de
nouveau » once it ends; the device picked is sent the files with `owly send --seconds 30`, its
progress shown (« En attente de l'accord de … », then a bar); « Annuler » stops everything. The
end is a notification (sent, declined, failed; nothing when cancelled), then, in a mode that cut
the Wi-Fi, the Wi-Fi's return. In a mode that cuts the Wi-Fi the picker says so: choosing a
file to send is already the user's request, so no other sheet asks. `State` is `sending`
meanwhile, `WifiCut` true in such a mode.

**Android phones in the same picker** (lot AN-10, `android.rs`, `docs/android.md`). The paired
Android phones linked now (`org.sherlockos.Android1.Files.Linked`) are listed first, with a
phone's icon, before the Apple devices; picked, the files go to `sherlockos-android`
(`SendFiles`), the picker closes and the phone's service shows the progress and the end. When
looking for Apple devices would cut the Wi-Fi the phone needs, the radio is not taken at first:
the picker says it, and « Chercher les appareils Apple » takes it. Without a card that can, a
linked phone alone is enough to send.

**Where the menus look.** Evidence, the desktop's items and the launcher read
`$XDG_RUNTIME_DIR/sherlockos-share/available`, which the agent writes while the card can and
removes otherwise, `nearby` beside it, which the agent writes while Quick Share can send (lot
AN-14: wherever it runs, and the bar starts it with the session), and
`$XDG_RUNTIME_DIR/sherlockos-android/linked`, which the Android service writes while a paired
phone is linked (`sherlock_ui::share::send_offered`): they never wake
anything, and show the entry only then. The screenshot
thumbnail has no menu to put the entry in, and the desktop has no share target yet: neither
offers it.

**The preview** (`preview.rs`) comes from anyone nearby: it is decoded in a process of its own,
`sherlockos-share --preview`, bounded to 512 MiB of address space and 3 s of processor, killed
after 2 s, 4096 pixels a side at most, JPEG, PNG or JPEG 2000 (`hayro-jpeg2000`, pure Rust),
then made 256 pixels at most and turned as its EXIF tag says (lot Q-304, `sherlock_ui::photo`):
a JPEG of a photo taken upright shows upright. A HEIC preview is decoded by libheif's
`heif-dec`, started by the decoder process and bound as it is, which turns it itself (lot Q-307,
`sherlock_ui::photo::heif`). Anything else is « Aperçu indisponible ».

**The notifications** (`notice.rs`): files received, listed (three names and how many more),
a click shows the first in Evidence; only files really in the downloads folder are named or
opened. Links received, shown as text, never opened. A transfer failed, receiving interrupted
or that could not start, the Wi-Fi back or not.

## The bar

`desktop/bar/src/apple.rs` (lot AD-05) follows the agent: its properties read with `GetAll`
only when the agent runs (`NameHasOwner` first), then `PropertiesChanged` and
`NameOwnerChanged`. The bar never starts the agent by following it. Opening the quick settings
calls `Refresh()`, which starts the agent through the bus, on every machine since Quick Share
needs no card (lot AN-13): the agent itself asks `owlyd` only where there is a Wi-Fi interface
(`/sys/class/net/*/wireless`); a machine with a card Owly cannot use runs it once for one
report, and `owlyd` holds nothing (it has no idle exit).

- **The tile.** « Recevoir » (« Appareils Apple » before lot AN-13, which added Android devices
  through Quick Share to the same window), in the half slot beside « Ne pas déranger », only
  while `Available`: « Désactivé », « Confirmation… », « Activation… », « Visible · m:ss »,
  « Réception… », « Reconnexion du Wi-Fi… », « Envoi… » while files go to a device (AD-06). A
  click calls `Receive()`, or `Stop()` when lit (which also stops a sending).
- **The indicator.** While devices may send (`starting`, `open`, `receiving`, `finishing`): a
  dot and « Réception · m:ss » (« Réception… » while a file comes), before the pinned
  item, unfolding as the screen-share indicator; a click calls `Stop()`.
- **The Wi-Fi.** While `WifiCut`, the Wi-Fi tile's line is « Coupé pendant la réception » and
  its menu says « Wi-Fi coupé pendant la réception ».

The time is rounded up to the second, from `Until`.

## Control Room: « Appareils Apple »

The page (`desktop/control-room/src/apple.rs`, `pages/apple.rs`, lot AD-07) sits in
« Connexions » after Bluetooth, and is shown, like « Ventilateurs », only on a machine that can:
while the agent's file `$XDG_RUNTIME_DIR/sherlockos-share/available` is there, read without
waking the agent nor `owlyd` (the agent writes it once `owly doctor` says the card can, after the
quick settings opened once). The launcher offers the page under the same condition. While it
is open it reads the agent's properties every few seconds, only when the agent runs
(`NameHasOwner` first: never started from Control Room), each call limited to 5 s:

| Card | Row | What |
| --- | --- | --- |
| « Réception » | « Recevoir des fichiers d'un appareil Apple » | Closed, or open for so many minutes; « Recevoir » calls `Receive()` (the agent's sheet asks first when the Wi-Fi is cut), « Arrêter » `Stop()` |
| | | Whether the Wi-Fi is cut while receiving (1 minute) or stays (10 minutes), from `Card` |
| « Cet ordinateur » | « Nom vu par les appareils Apple » | The host name, the one `owly receive` gives |
| | « Qui peut t'envoyer des fichiers » | « Tout le monde, pendant la réception »: each request is asked |
| | « Dossier des fichiers reçus » | « Téléchargements », or « Bureau » when Control Room › « Bureau » › « Fichiers AirDrop sur le bureau » is on (lot DK-05) |

Nothing is chosen here that the agent does not already decide: Owly has no contacts-only mode
(ADR 0072). The folder is the desktop's choice (`desktop.conf`, `airdrop-on-desktop`), read by
the agent as each receiving window opens (`docs/desktop.md`, "What arrives"). Searched by « airdrop », « iphone », « partager »...

## Tests

`cargo test -p owly-session`: the reports of each mode and of each missing reason, the
owner's table, unreadable reports; the documented events, a request cleaned and bounded, its
preview, malformed lines; names with control and direction characters, paths in file names,
markup; overlong lines. Against a fake `owly` (`tests/fixtures/fake-owly`, a shell script that
plays what each test wrote and logs what it was asked; no radio, no network): the report of
each case, a `doctor` that hangs or is missing, the radio given back on `stop`, on a drop and
**when the thread that started it ends** (`PR_SET_PDEATHSIG`), a radio that never gets ready,
requests answered in order with malformed and unknown lines skipped, the end of the input
refusing the rest, a receiver whose output stays open stopped in time, `browse`'s devices,
`send`'s progress and each outcome, file names starting with `-`. The window: the sheet first,
no answer or « Annuler » as a refusal, 10 minutes without a sheet when the Wi-Fi is kept,
requests in turn and expiring, the radio kept through a transfer past the window and refusing
new requests then, the bound cutting even a transfer, a stop asked during a transfer, the sleep,
a broken start, links notified.

`cargo test -p share-agent`: against the same fake `owly`, a request shown, answered and its
files announced, then the radio given back and the Wi-Fi followed; a mode that keeps the Wi-Fi
opening without a sheet; a radio late; the sleep and the end of the session giving the radio
back; the card never asked without a Wi-Fi interface, nor during a window. The sheets: the main
button waiting for the arming, Escape refusing, sheets in turn. The preview: PNG, an
`opj_compress` JPEG 2000 (`tests/fixtures/preview.jp2`), what is not a picture, too big, and
the decoder's output checked. The notifications: names escaped, files outside the folder
neither shown nor opened, links as text. Sending: files sent to the device picked, the radio
given back and the Wi-Fi's return told; relative and missing files left out; nothing received
meanwhile; a sending cancelled; the picker picking once armed, « Chercher de nouveau » keeping
it, « Annuler » at once; the end of a sending told unless cancelled.

## Where the time goes, and the speed

Each step of a receive is one line of the agent's journal (`journalctl --user -b`), with its
duration (lot AD-09):

| Line | What it measures |
| --- | --- |
| `owly started` / `owly said` (`after_ms`) | Each `owly` process and each event it prints, from its start |
| `receiving: the radio is up` (`took_ms`) | `owly radio up` until `ready`: the station released, the hidden access point and the monitor made |
| `receiving: listening` (`took_ms`, `since_opened_ms`) | `owly receive` until `ready`, and from « Recevoir » |
| `receiving: a request, its sheet shown` (`since_listening_ms`, `preview_bytes`) | The iPhone's request reaching the sheet |
| `receiving: the preview decoded` (`took_ms`) | The preview's decode, after the sheet is shown; « Accepter » never waits for it |
| `receiving: answered` (`after_ms`) | The user's answer, from the sheet |
| `receiving: files whole in the folder` (`bytes`, `seconds`, `kb_per_s`) | **The transfer**: from the answer to Owly's `received`, after its last rename |
| `notification: sent` | The notification, right after |
| `owly stopped` (`took_ms`), `receiving: closed` (`open_ms`) | Each stop, and the whole window |

The agent's loop wakes on each line of `owly` (`Owly::with_wake`), not on its 200 ms tick:
each hop (radio, receiver, request, file) is handled at once.

### The first measurement: the radio path, not the desktop

The owner's first receive of one photo (iPhone, MT7921 `14c3:7961`, exclusive mode on channel
44, before these lines existed) is visible in owlyd's own counters:

- The radio was up in about 1 s.
- The phone's data frames came at about 90 a second at best (`rx_data` +917 in 10 s).
- That makes about 2,300 frames in about 30 s for a photo of about 3.5 MB: **about 120 KB/s**.
- Owly's own row for this card says 3.6 MB received in about 50 s (`drivers.toml`), so about
  72 KB/s.

Nothing of ours is on that path. The preview is decoded after the sheet is shown. Owly streams
the upload into the folder in 64 KiB blocks with no `fsync`. It says `received` before its 200
response.

### Why the MT7921 is slow in exclusive mode

These facts are read from Owly's code at the pinned commit:

- **Our slots are not the limit.** Owly advertises channel 44 in all 16 slots (`Presence::Fixed`,
  `Sequence::fixed`). It sends unicast only in the slots where the phone is on 44. The phone is
  the master: its sequence decides.
- **No Block Ack and no A-MPDU.** On the stock kernel the MT7921 runs AWDL beside a hidden
  access point (`owlyap0`, hostapd, 20 MHz HT). An access point cannot answer the phone's Block
  Ack request on AWDL's BSSID (upstream issue 82). The phone then sends one MPDU at a time.
- **Owly's frames go out single-shot.** Every frame Owly injects goes through mac80211's
  control-port path (`tx_pae_fixrate`). That means one fixed 24 Mbit/s OFDM rate, with no
  hardware retry. This includes the TCP acknowledgments of a receive: about one per data frame,
  since `awdl0` has no GRO.
- **One userspace round trip per frame**, both ways (monitor socket, TAP), with no batching.

Speeds reported for comparable setups:

| Setup | Speed | Source |
| --- | --- | --- |
| MT7921, hidden AP, channel 44, stock kernel (ours) | about 70–120 KB/s | owner's logs, Owly's `drivers.toml` |
| RTL8852BU, hidden AP, channel 44 | 85–250 KB/s; `tx_rate`, `aggregation`, `tx_amsdu` did not help | upstream issue 134 |
| MT7921K, active monitor, out-of-tree mt76 rate fix, channel 149 at 80 MHz | 7.25 MB in 10 s (about 725 KB/s) | upstream issue 14 |
| MT7921, active monitor, Block Ack accepted, VHT80 (OWL, before Owly) | 1.4–1.75 MB/s from an iPhone | upstream issue 38 |
| AX211, ad-hoc cell answering Block Ack, channel 149 | about 2–2.5 MB/s | upstream issue 82 |
| MT7925, shared mode, channel 44 (Owly's committed capture) | up to 2 MB/s, 1,358 frames/s | `tests/captures/receive-ios26.x-mt7925e-ch44-1.pcap` |

So on the stock kernel the MT7921 is in the hidden-access-point class, at about 100 KB/s. The
large gains elsewhere come from Block Ack, which needs an ad-hoc cell or an active monitor.
On this card both need an out-of-tree mt76 driver. Upstream's `main` has nothing newer than our
pin (b611c30), and `owly` has no option for the channel, the width or the rate. The
`/etc/owly/radio.toml` keys that could still matter on this card (`channels`, `aggregation`,
`tx_amsdu`) are untried on it. The test plan's step 9 tries them, one at a time.

## The MediaTek cards (ADR 0081)

Both MediaTek cards run on the kernel's own driver. SherlockOS does not patch `mt76`.

| Card | Its access point | Mode | Wi-Fi while receiving |
| --- | --- | --- | --- |
| MT7925 (`mt7925e`) | on channel 6, 44 or 149 | shared, Owly's own `tested` entry | kept, 10 minutes |
| MT7925 (`mt7925e`) | on any other channel (the owner's desktop: 60, 5300 MHz), or not connected | exclusive: a hidden access point on 44, the package's patch 0004 | cut, 1 minute, the sheet first |
| MT7921 `14c3:7961` | anywhere | exclusive: a hidden access point (patches 0001 and 0003) | cut, 1 minute, the sheet first |

**Before patch 0004.** The desktop's MT7925 is connected on channel 60. Owly refused it with
`radio` (« Your Wi-Fi network is on 5300 MHz… »), and the agent's `Card` was `network`.

**With patch 0004.** The probe and the radio's setup choose exclusive mode for that card when
shared mode cannot share. The quirks table's `exclusive_off_channel` allows it on `mt7925e`
only. The agent reads `mode: exclusive` as for any card that cuts the Wi-Fi, and offers
receiving. If the router later moves to 6, 44 or 149, the next report says `shared`, and the
Wi-Fi stays up during a window.

A patched `mt76` would bring back the MT7921's active monitor, and its speed. It is not
shipped: it would make no card work that does not work already. ADR 0081 says when it would
come back, and how it would be built, signed and kept: in the kernel set, beside the stock
modules, proposed to those cards only.

The owner's checks are in the test plan, step 10.

## What only a real card and an Apple device can confirm

The tests use Owly's documented output, never a radio. Only the reference laptop with an
iPhone, an iPad or a Mac shows: that the card is heard and in what time; what format the
preview really is (JPEG 2000 expected); the names an iPhone sends; how the transfers end; that
the Wi-Fi always comes back. The manual plan for the reference laptop is
`docs/apple-devices-test-plan.md`.
