# ADR 0081: AirDrop on MediaTek cards, without an mt76 of our own

- Status: accepted
- Date: 2026-12-19
- Lot: AD-10

## Context

On 19 December 2026 the owner agreed that SherlockOS would maintain a patched `mt76` driver, so
that files with Apple devices (ADR 0072) work on MediaTek cards. His desktop has an MT7925
(`14c3:7925`, Filogic 360, driver `mt7925e`). His laptop has an MT7921 (`14c3:7961`, driver
`mt7921e`). On the desktop, Control Room's « Appareils Apple » page says « La carte Wi-Fi de cet
ordinateur ne peut pas échanger de fichiers avec les appareils Apple ».

Before writing a driver, we checked what each card lacks.

### What the desktop's card says

`owly doctor` changes nothing, needs no root, and was run on the desktop (kernel 7.3.8,
`owly 0.5.0.r4.gb611c30-1`):

```
station   wlp4s0 (mt7925e, 14c3:7925), tested
mode      shared
card      phy0: ad-hoc no, AP yes, active monitor no, monitor beside the station yes
regdom    00 (the driver's own)
channels  6 ok, 44 ok, 149 ok
radio: Your Wi-Fi network is on 5300 MHz, but AirDrop can only share channel 6, 44 or 149 with
it. Moving the router to one of those makes this work.
```

- **The card is not the problem.** Owly's own table marks the MT7925 `tested` in shared mode,
  on the stock driver. It injects while associated, and the Wi-Fi stays connected. Owly's
  committed capture on that card shows up to 2 MB/s. The probe finds what shared mode needs
  here too: a monitor interface beside the station.
- **The router's channel is the problem.** Shared mode puts AWDL on the access point's channel,
  and AWDL lives only on channels 6, 44 and 149. The desktop's network is on channel 60
  (5300 MHz). Owly says `radio`, not `hardware`. The agent maps it to `network`
  (`docs/apple-devices.md`). Control Room shows one sentence for every unavailable state. That
  sentence is reworded in a separate lot.
- ADR 0072's first rule rules out asking the owner to move the router.

### What the laptop's card says

The MT7921 already works on the stock driver. It runs in exclusive mode through a hidden access
point (upstream pull request 149, our patch 0001). We mark it tested from the owner's run of
15 December (our patch 0003). It is slow, about 100 KB/s. The reason is in
`docs/apple-devices.md`, « Why the MT7921 is slow »: no Block Ack beside a hidden access point,
and fixed-rate injection.

### What a patched mt76 would buy

The reports of others running AWDL on mt76 are listed in `docs/apple-devices.md`:

- upstream issue 14: an MT7921K, active monitor, an out-of-tree rate fix, about 725 KB/s;
- upstream issue 38: OWL on an MT7921, active monitor with Block Ack, 1.4 to 1.75 MB/s;
- upstream issue 124: the stock driver no longer offers an active monitor.

So a patched mt76 would only buy **speed on the MT7921**, by bringing back the active monitor
and its Block Ack. It would make no card work that does not work already. Its cost:

- an out-of-tree Wi-Fi driver for every kernel of the set;
- the risk the owner forbade, losing the Wi-Fi;
- firmware behaviour that only his two machines can test.

## Decision

### No mt76 of our own for now

SherlockOS does not ship a patched `mt76`. Both cards get AirDrop on the stock driver:

| Card | Where its access point is | Mode | Wi-Fi while receiving |
| --- | --- | --- | --- |
| MT7925 | on 6, 44 or 149 | shared (Owly's) | kept, 10 minutes |
| MT7925 | elsewhere (the desktop: 60), or not connected | **exclusive, hidden access point on 44** (patch 0004) | cut, 1 minute, the sheet first |
| MT7921 `14c3:7961` | anywhere | exclusive, hidden access point (patches 0001, 0003) | cut, 1 minute, the sheet first |

### Patch 0004: exclusive mode where shared mode cannot share

`distro/packages/owly/0004-the-mt7925-exclusive-off-channel.patch` adds one key to Owly's
quirks table, `exclusive_off_channel`. The key is allowed in shared mode only, and is set on
the `mt7925e` driver. The MT7927's own entry is marked broken and does not get it.

The probe and the radio's setup both choose the station's mode in `find_station`. When the
key is set and the access point is off AWDL's channels, or the station is not connected, they
run exclusive mode instead of refusing. That needs a cell the card can start:

- an ad-hoc cell;
- or a hidden access point, with hostapd installed. `owly` depends on `hostapd`.

Without one, shared mode and its message stay as before. The report's first issue says why
the Wi-Fi will be cut.

Upstream already falls back the same way in one case. Concurrent mode with no Wi-Fi connected
runs exclusive mode.

The desktop then reports `mode: exclusive`, `channel: 44` and `missing: []`. The sharing agent
needs no change: it maps that report to `ready-wifi-cut` (ADR 0072's table). So « Recevoir »,
the tile and sending appear, and the sheet warns before the Wi-Fi is cut. When the router is
on 6, 44 or 149, the same card stays in shared mode and keeps the Wi-Fi. The agent asks again
before each opening.

The MT7925's hidden access point is the plain one, as for Realtek's `rtw89_8922ae`. The MT7921's
workarounds (`tx_pae_fixrate`, `ap_peer_sta`) are not set. In shared mode the MT7925's injected
frames already reach the air on 5 GHz (about 490 kB/s sending, in Owly's table). So it does not
have the MT7921's problem of injected unicast falling back to 1 Mbit/s CCK and never leaving on
5 GHz. If the owner's test shows the MT7925 sends nothing from the hidden access point, those
two workarounds are the next thing to try.

### Tests

- **The fake card** (`crates/owly-radio/tests/injection.rs`, run by the package's `check()` in
  the CI's `packages` job):
  - the desktop's card on channel 60 runs exclusive on 44, and the report says why;
  - not connected, it runs exclusive too;
  - without hostapd it keeps shared mode and the channel's message;
  - other shared cards keep Owly's verdict;
  - up and down: the hidden access point on the station's address, mt76's power management
    off then back, everything undone, the station managed again.
- **mac80211_hwsim** (the CI's `owly-hwsim` job, on a GitHub machine whose kernel has the
  module): Owly's own scenarios of every mode on simulated radios, each in a network namespace
  of its own, plus ours. The access point moves to channel 1, the station connects there, the
  probe says exclusive on 6, the cell comes up, and the station is given back.

  This runs Owly's real nl80211 code against a kernel. It cannot show what only the MT7925's
  firmware does. That is the owner's test (`docs/apple-devices-test-plan.md`, « On the MT7925
  and the MT7921 »).

### The Wi-Fi is never lost

Nothing here touches the driver, the module or the firmware. The kernel's `mt7925e` stays as
it is. What changes runs only inside a window the owner opened, and ends with it:

- Owly's journal gives the station back, including after a crash;
- `--for` bounds the radio in `owlyd` itself;
- the agent stops it at the session's end and before sleep (ADR 0072, « Always giving the
  Wi-Fi back »).

The worst case of a wrong guess on this card is a window in which no iPhone hears the computer.
The Wi-Fi then comes back at the end of the minute.

### If a patched mt76 comes back

A patched mt76 comes back only if one of these is true:

- the owner's test shows that the MT7925's hidden access point does not carry AirDrop;
- the MT7921's 100 KB/s is judged too slow to keep.

It would then be built like the other out-of-tree modules we ship. These rules come from this
note so that they are not decided again:

- **Built in the kernel set, never on a machine.** SherlockOS has no DKMS (`docs/kernels.md`).
  The patched `mt76` modules would be built like `broadcom-wl`, in the CI's `kernels` job:
  - against the headers of both kernels (`linux`, `linux-lts`);
  - as `mt76-sherlockos` and `mt76-sherlockos-lts`;
  - each depending on its exact kernel version, and versioned with both kernels.

  The images boot every kernel of the set before it ships (ADR 0042). So a kernel move that
  breaks the patches fails in CI, and never reaches a machine.
- **Proposed, not shipped.** Only to the matching PCI IDs (`14c3:7961`, `14c3:7925`), through
  `sherlockos-hardware-packages` (ADR 0063), after the user agrees.
- **Beside the stock modules, never over them.** The modules would go in `updates/` and be
  chosen by `depmod`'s order. `/lib/modules/*/kernel/` keeps the stock `mt76`.

  Removing the package, or a kernel moving without its rebuilt module, gives the stock driver
  back at the next boot. Before any module loads, a boot check would compare the module's
  `vermagic` with the running kernel. A mismatch blacklists nothing and leaves the stock
  modules to load.
- **Secure Boot.** Arch's kernel enforces no module signature (`MODULE_SIG=y`, no
  `MODULE_SIG_FORCE`, lockdown `none`, ADR 0059). NVIDIA's and Broadcom's modules load unsigned
  today, and these would too. If the image ever enforces signatures, every out-of-tree module of
  the set gets signed at build time with a key the kernel trusts. That is one decision for all
  of them, not one for this module.
- **Minimal and upstreamable patches.** The active monitor (`NL80211_FEATURE_ACTIVE_MONITOR`)
  given back on `mt7921`, and the radiotap rate honoured on injected frames. Each is offered to
  `linux-wireless` and dropped when taken.

## Consequences

- No new driver: the desktop gets AirDrop from an `owly` update. The Wi-Fi is cut for the minute
  of a window while the router stays on channel 60.
- The MT7925's exclusive mode on a hidden access point is new on that card. The owner's test
  decides whether it stays. If it fails, `exclusive_off_channel` is removed and the card is
  unavailable off channel again.
- Four patches on Owly. 0004 is offered upstream with the owner's results.
- Owly's hwsim scenarios now run in our CI on every change to the package.

## What would change our mind

- The MT7925's hidden access point is not heard, or the Wi-Fi does not come back after it.
- A kernel that drops `mt7925e`'s AP mode or its monitor beside the station.
- Upstream Owly adds a fallback of its own. Patch 0004 then goes.
- The MT7921 too slow to keep: the patched mt76 above, as a lot of its own.
