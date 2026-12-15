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

The processes (`owly radio up`, `receive`, `browse`, `send`, started so that they die with the
agent and stopped within a bound) come with lot AD-03b, tested against a fake `owly`.

## Tests

`cargo test -p owly-session`: the reports of each mode and of each missing reason, the
owner's table, unreadable reports; the documented events, a request cleaned and bounded, its
preview, malformed lines; names with control and direction characters, paths in file names,
markup; overlong lines.

## What only a real card and an Apple device can confirm

The tests use Owly's documented output, never a radio. Only the reference laptop with an
iPhone, an iPad or a Mac shows: that the card is heard and in what time; what format the
preview really is (JPEG 2000 expected); the names an iPhone sends; how the transfers end; that
the Wi-Fi always comes back. The manual plan comes with lot AD-08; the package's own steps are in
its pull request (#1149).
