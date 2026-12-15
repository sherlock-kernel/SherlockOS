# ADR 0074: dynamic lock: the phone that leaves locks the session, its presence never unlocks it

- Status: proposed
- Date: 2026-12-15
- Lot: DL-01 (the lots DL-02 to DL-05 follow it)

## Context

The owner wants Windows' « Verrouillage dynamique »: the user chooses his phone, already paired
over Bluetooth, and when he walks away with it the session locks by itself. He also wants the
phone's battery and what else it says shown on the desktop. Two rules of the owner are not
discussed here:

1. Accessible, no tinkering: one switch, « Verrouiller quand mon téléphone s'éloigne », and the
   choice of the phone, in Control Room › Verrouillage. No file to write, no threshold to type;
   a « Sensibilité » with three choices at most.
2. **Lock only, never unlock.** The phone's presence never opens the session nor spares the
   password.

Windows documents its own as « an additional barrier » that « doesn't replace the need for the
user to lock the computer »: it locks when the signal of the paired phone falls below a threshold
**and** the computer is idle, with relative RSSI values (`rssiMin="-10"`, `rssiMaxDelta="-10"` by
default), and its support page says the lock comes « within a minute » of the phone leaving
(<https://learn.microsoft.com/windows/security/identity-protection/hello-for-business/hello-feature-dynamic-lock>).

### What BlueZ and the kernel give a program of the session

Read in the documentation and the sources (BlueZ `doc/org.bluez.Device.rst`, Linux
`net/bluetooth/hci_sock.c` and `mgmt.c`, as of December 2026); nothing of it was run on this
project's machines yet:

- `org.bluez.Device1.Connected` says whether the link to the phone is up, and BlueZ's signal
  `Disconnected(reason, message)` says why it went: `org.bluez.Reason.Timeout` (the link
  supervision timeout: the phone went out of range), `Remote` (the phone ended it, for example
  its Bluetooth turned off), `Local` (this computer ended it), `Authentication`, `Suspend`.
- `Device1.RSSI` exists **only during a scan** (« inquiry or advertising »): nothing for a
  connected phone.
- The management command « Get Connection Information » (what `btmgmt conn-info` sends) gives
  the RSSI of a connection, but it is not among `mgmt_untrusted_commands`: it needs
  `CAP_NET_ADMIN`.
- The HCI command « Read RSSI » (OGF `0x05`, OCF `0x0005`) **is** in the kernel's
  `hci_sec_filter` for raw HCI sockets: an ordinary user may open a raw HCI socket bound to the
  adapter, get the connection's handle with the ioctl `HCIGETCONNINFO` (no capability checked),
  send « Read RSSI » and read its answer. This is what `hcitool rssi` does.
- On a classic (BR/EDR) link, « Read RSSI » is **relative**: the distance in dB to the
  controller's « golden receive power range », 0 inside it (Bluetooth Core, Vol 4, Part E,
  7.5.4). A link may also lower its power while the signal is good. So the value stays near 0 at the
  desk and only falls once the phone is far: a coarse measure, and the reason Windows' defaults
  are small negative numbers.
- An ordinary user may open an L2CAP channel to a device (`SOCK_SEQPACKET`, `BTPROTO_L2CAP`);
  the AirPods' probe of ADR 0073 did so. Opening one to the phone's SDP (PSM 1), which every
  phone serves without an application, brings up the link; the link stays while a channel is
  open on it.
- A phone does not keep a link to a computer by itself. It does when the computer serves a
  profile it uses: hands-free (HFP, the computer as the car kit, the phone as the audio
  gateway), audio (A2DP), its hotspot (PAN). PipeWire serves the hands-free and audio roles by
  default. A phone linked that way **sends its calls and its music to the computer**.

### iPhone and Android

- Over classic Bluetooth both use their **public address**, stable, and the bond is a link key
  known to the kernel. Random addresses and their resolution by the identity key (IRK) concern
  BLE only: tracking an iPhone by its BLE advertisements would need the IRK and a continuous
  scan. Nothing here uses BLE.
- Both are connectable by a bonded computer while their Bluetooth is on, by the specification;
  that an iPhone and an Android accept an SDP channel held for hours, without showing anything,
  is expected, **not measured**.
- iOS' Control Centre switch disconnects accessories without turning Bluetooth off; Android
  makers' power savers may turn Bluetooth off. For the computer, both are « the phone left ».
- **The battery.** BlueZ shows a device's battery as `org.bluez.Battery1`, from the BLE Battery
  Service or from what a battery provider (PipeWire's hands-free code) gives it. PipeWire's
  provider reports the battery of **headsets**, where the computer is the audio gateway; a phone
  is the gateway, and whether anything in BlueZ or PipeWire reports its level (the `battchg`
  indicator, 0 to 5, of HFP) is **not established**. An iPhone serves the Battery Service over
  BLE to its bonded accessories; whether BlueZ reads it from a phone bonded over classic is not
  established either. So: no promise of a phone's battery.

## Decision

### A session service, `sherlockos-dynamic-lock`

A program of the session, `sherlockos-dynamic-lock` (crate `desktop/dynamic-lock`), started and
kept by `sherlockos-session` in the desktop mode, like the earbuds' service (ADR 0073). It runs
as the user, **with no privilege, no helper and no polkit action**: everything above is open to
an ordinary user. With the setting off, it only watches its setting file.

- **Its setting**: `$XDG_CONFIG_HOME/sherlockos/dynamic-lock.conf`
  (`desktop_config::dynamic_lock`), written by Control Room only: `enabled`, `phone` (its
  Bluetooth address) and `sensitivity` (`low`, `medium`, `high`). A file of its own, not
  `lock.conf`, whose reader refuses unknown keys.
- **It keeps the link itself, without a profile**: while the setting is on, it holds an L2CAP
  channel to the phone's SDP (PSM 1), with the security level « medium » so that the kernel
  authenticates and encrypts the link with the bond's key, and opens it again at once when the
  phone closes it. A phone that is not the bonded one cannot hold that link. It never connects
  a profile, so the calls and the music stay on the phone. While the link is down it tries
  again every 5 s (an attempt waits at most for the page timeout, about 5 s).
- **It reads the signal** every 2 s while the link is up: « Read RSSI » on a raw HCI socket, as
  above. Nothing else is sent on that socket: the kernel's filter refuses the rest to a user
  anyway.
- **It locks through logind**: `org.freedesktop.login1.Session.Lock` on its own session, the
  call of `loginctl lock-session` that the bar and the launcher send, which logind allows the
  session's owner. The compositor locks on logind's signal (ADR 0023). The lock screen and the
  password are unchanged.
- **It publishes its state** on the session bus, `org.sherlockos.DynamicLock1` at
  `/org/sherlockos/DynamicLock`, read-only: `State` (below) and the phone's signal as a word
  (`strong`, `weak`, `none`). Control Room reads it; nothing can be asked of it.

### When it locks

The phone is **near** when the link is up and, at sensitivities `medium` and `high`, its last
signal is above the threshold. It is **away** when the link is lost (`Timeout`, `Remote`, or the
channel's failure) and attempts to bring it back fail, or, at `medium` and `high`, when every
signal read for 20 s (5 readings at least) is at or below the threshold.

| Sensitivity | Label | Away when | Threshold |
| --- | --- | --- | --- |
| `low` | « Basse » | the link is lost | none |
| `medium` (default) | « Moyenne » | the link is lost, or the signal is weak | −20 dB |
| `high` | « Haute » | the link is lost, or the signal is weak | −10 dB (Windows' default) |

The thresholds are starting values taken from Windows' defaults, not measurements: the owner's
test (`docs/dynamic-lock.md`) reads the signal the service logs at the desk and a few metres
away, and a later lot moves them. The user never types one.

Timings: **away for 20 s** (the 20 s of weak signal, or 20 s of failed attempts after the link
went), then **a notification for 10 s**, then the lock. Counted from the moment the link drops,
that is 30 s, like Windows' « within a minute »; the link itself needs up to its supervision
timeout to drop (20 s, the specification's default) when the phone goes out of range without a weak signal
first.

**The notification** is urgent, so it shows over a window in full screen:
« Ton téléphone s'est éloigné. » « La session se verrouille dans 10 s. » with « Annuler ».
« Annuler » or the phone coming back near withdraws it and nothing locks.

### What never happens

- **It never unlocks.** The crate calls `Lock` and nothing else of logind, never touches the lock
  screen nor the lock mark, and has no code path from « near » to anything but its own state.
  A test runs it against a fake logind and checks that `Lock` is the only method ever called,
  and another reads the crate's sources for any other method of logind's session. Proximity
  unlock is out of scope: Bluetooth presence can be relayed or imitated, and a session opened
  by a radio signal is a session opened to whoever relays it. An attacker who imitates the
  phone can only **keep the session from locking by itself**: the inactivity lock
  (`lock.conf`) still applies, and dynamic lock is, as on Windows, a net for a forgotten lock,
  not a guard.
- **No loop.** The service is **armed** only once the phone was near since the session was last
  unlocked, since « Annuler », and since the setting was turned on. After a dynamic lock, after
  « Annuler », after an unlock with the phone away, it waits for the phone to come back near
  before it can lock again. Nothing is counted while the session is locked
  (`$SHERLOCKOS_LOCK_MARK`, the file the compositor holds while locked).
- **The computer's Bluetooth off, or no adapter**: no lock, the service waits. Turning Bluetooth
  off is done at the desk; the state says « Bluetooth est désactivé » and Control Room shows it.
- **The phone's Bluetooth off**, its flight mode, its battery flat: the link is lost with
  `Remote` or `Timeout`, which looks like leaving. **It locks**, after the notification, as
  Windows does. The documentation says so.
- **The user disconnects the phone from the computer** (« Déconnecter », BlueZ's `Local` while
  the service held its channel): the service stops holding the link and waits, unarmed, until the
  phone links again by itself or through « Connecter ». The state says so.
- **A phone that no longer knows the computer** (`Authentication` failure, the bond forgotten on
  the phone): no new attempt, which could make the phone ask to pair, until the phone is paired
  again. The state says « Appaire de nouveau ton téléphone ».
- **Sleep**: on logind's `PrepareForSleep(true)` the service drops its counts and unarms; the
  compositor locks for the sleep anyway. A link that ends with `Suspend` counts for nothing.
- **A presentation, a video, a game in full screen**: a lock is a lock. The idle inhibitors
  (video, presentation) hold back the inactivity lock, not this one: the user walked away with
  the phone. The notification shows over the full screen and « Annuler » is a click away. Unlike
  Windows, the lock does not wait for the computer to be idle: someone who sits down at once
  would otherwise keep the session open by typing. The game mode, a session of its own
  (ADR 0062), does not run the service.

### The phone in the desktop

- **The picker** lists the paired devices whose BlueZ `Icon` is `phone` (`bluetooth::Kind::Phone`)
  by their name; without one, it says « Appaire d'abord ton téléphone » with a button to the
  Bluetooth page.
- **The state** shows under the switch in Control Room › Verrouillage: the phone's name, « À
  proximité », « Signal faible », « Hors de portée », « En attente de ton téléphone »,
  « Bluetooth est désactivé », « Déconnecté depuis cet ordinateur », « Appaire de nouveau ton
  téléphone ».
- **The battery** is `org.bluez.Battery1`, the same reading as every Bluetooth device
  (`system_services::bluetooth::Device::battery`): the control centre's devices row and Control
  Room's Bluetooth page show it already for any device that gives it; the Verrouillage page shows
  it beside the phone's name. When BlueZ has none, nothing is shown, never « 0 % » nor a guess.
  The earbuds' model of ADR 0073 is for earbuds; a phone needs no other model than BlueZ's.
- **Not on the lock screen**: it reads no bus by design (`docs/lock.md`), so that nothing can
  hang it.
- The phone's signal strength is shown only as the state's words, never in dB.

## Consequences

- One more program in the session, which holds one idle Bluetooth link while the setting is on.
  What it costs the phone's battery is **not measured**; the owner's test reads the phone's
  battery after an hour at the desk.
- The phone shows as « Connecté » in the Bluetooth lists while the setting is on: the link is
  real. The page says the link is kept for the dynamic lock.
- No profile is connected for it: the phone's battery shows only when BlueZ has it from the
  phone's own connections, which may be never. A reliable battery, the phone's notifications,
  its messages and its calls need an application on the phone (KDE Connect's protocol): a later
  lot, outside this ADR.
- The service writes nothing outside its file and logs, adds nothing to the system's security
  surface, and needs no migration: the update brings it, off.
- Rule 9 applies: this touches the lock. Each pull request says what was not tried on real
  hardware, and `docs/dynamic-lock.md` holds the owner's manual test with an iPhone and an
  Android phone.

The lots: DL-02 the setting and the state machine, with a fake clock, a fake BlueZ and a fake
logind; DL-03 the service: the link, the signal, BlueZ's reasons, the lock mark, sleep, the
notification, the session bus, its start in the session; DL-04 Control Room › Verrouillage:
the switch, the picker, the sensitivity and the state; DL-05 the phone's battery and state in
the desktop.

## What would change our mind

- The owner's test showing false locks at the desk with the thresholds tuned, or the signal
  useless on his phones: then `medium` and `high` go, and only the link counts.
- An iPhone or an Android phone that refuses or closes the held SDP channel in a way that brings
  the link down: then the service holds the link another way (a short channel every few seconds)
  and says what it costs.
- A phone's battery reported by BlueZ for phones (HFP's `battchg` as a battery provider, or the
  BLE Battery Service read for a classic bond): then it shows, with nothing to change here.
- BlueZ giving the RSSI of a connection on D-Bus: then the raw HCI socket goes.
