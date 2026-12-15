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

## What only a real card and an Apple device can confirm

The tests use Owly's documented output, never a radio. Only the reference laptop with an
iPhone, an iPad or a Mac shows: that the card is heard and in what time; what format the
preview really is (JPEG 2000 expected); the names an iPhone sends; how the transfers end; that
the Wi-Fi always comes back. The manual plan comes with lot AD-08; the package's own steps are in
its pull request (#1149).
