# Android phones

An Android phone linked to SherlockOS as an iPhone is (ADR 0079): its notifications with their
replies, its SMS history, its battery, its clipboard, its music, files both ways, ringing it,
the phone as a touchpad, in the same « Téléphone » application and Control Room page as the
iPhone's (ADR 0078). Through KDE Connect's protocol, implemented here, with the free KDE Connect
application on the phone; and Quick Share for files, beside AirDrop. This page grows with the
lots AN-02 to AN-16; the owner's test plan with a real phone is at its end.

« Android » and « Samsung » are trademarks of their owners; SherlockOS is not affiliated with
them. KDE Connect is KDE's.

## What others do (December 2026)

Read in their sources, documentation and issue trackers on 18 December 2026.

### Microsoft Phone Link and Link to Windows

Messages, calls with their sound, notifications, the recent photos; the applications and the
screen mirrored on select Samsung, HONOR, OPPO, ASUS and Xiaomi phones, where Link to Windows
comes preinstalled. Since July 2026 a phone flyout in Windows 11's Start menu: do not disturb,
find my phone, messages previewed and answered. Same Wi-Fi, a Microsoft account.
<https://support.microsoft.com/en-US/phone-link>,
<https://www.androidauthority.com/windows-11-phone-integration-messaging-controls-3724205/>

### Samsung Flow

Proprietary, Windows and Galaxy only: notifications, files, the clipboard, unlocking a PC.
Nothing of it is documented or reachable from Linux. <https://www.samsung.com/sk/apps/samsung-flow/>

### KDE Connect, GSConnect, Valent

KDE Connect (KDE, GPL) has a desktop daemon, `kdeconnectd` (v26.12.0, December 2026; Qt 6.9 and
KDE Frameworks 6), and the Android application (1.37.6). GSConnect (v74, October 2026) is the same
protocol inside GNOME Shell. Valent (1.0.0.alpha.49) is a GTK 4 one, in alpha, its API unstable.
Features: pairing, notifications with reply and actions, SMS history and sending, ringing calls
and muting them, the clipboard, files and links, the music both ways, the battery, ringing the
phone, the phone as touchpad and keyboard, commands the phone may run, the phone's files
(SFTP), contacts.

The protocol (`kdeconnect-meta/protocol.md`,
<https://invent.kde.org/network/kdeconnect-meta/-/blob/master/protocol.md>), version 8:

| Step | What happens |
| --- | --- |
| Discovery | UDP broadcast on 1716: `deviceId`, `protocolVersion`, `tcpPort`; mDNS `_kdeconnect._udp`, TXT `id`, `protocol` |
| Link | The device that heard opens TCP to the port (1716 to 1764), sends a hello in clear with `targetDeviceId`, and is TLS's **server**; the other is TLS's client |
| Certificates | Self-signed, common name the device id, O « KDE », OU « KDE Connect »; pinned at pairing, taken on first use before. Android: P-384 with SHA-512 (older: RSA 2048); desktop: P-384 or RSA; Valent: P-256 |
| TLS | Android pins TLS 1.2 |
| Identity | Inside TLS, both: id, protocol, name (1 to 32 characters, without `"',;:.!?()[]<>`), type, the packets received and sent. A change of id or protocol aborts |
| Pairing | `pair: true` with `timestamp` (seconds), refused 30 minutes off the clock; answered within 30 s; the eight characters both show: SHA-256 of both `SubjectPublicKeyInfo`, the larger first, and the timestamp in decimal, in capitals |
| Packets | One JSON object a line; 32 MiB at most when paired, 64 KiB before; `id` deprecated (0) |
| Payloads | The sender listens on 1739 to 1764, TLS's server; the receiver connects |

### Quick Share (formerly Nearby Share)

Google's and Samsung's (unified in 2024) file sharing between Android phones, Chromebooks and
Windows. Google's Windows application needs Wi-Fi **and** Bluetooth, the same network, the
devices within about 5 metres (<https://www.android.com/quick-share/with-windows-pc/>).

| Implementation | State | Notes |
| --- | --- | --- |
| rquickshare (Martichou, GPL) | v0.11.5, February 2025; the maintainer inactive (issue 392, January 2026), forks taking over | Core `rqs_lib`, git only; tokio multi-threaded; a fork of `mdns-sd` from git; BLE only to wake phones. Wi-Fi LAN only |
| Packet (nozwock, GPL, GTK 4) | 0.7.3, October 2026 | On a fork of `rqs_lib`. Galaxy phones (One UI 8.5): phone to Linux mostly works, Linux to Galaxy often fails (issue 103), better with « Partager avec des appareils Apple » off |
| NearDrop (grishka, Unlicense, macOS) | 2.2.2, September 2026 | `PROTOCOL.md`: mDNS `_FC9F5ED42C8A._tcp`, the endpoint's name and information, UKEY2, AES-256-CBC with HMAC-SHA256, the four-digit code. To a Galaxy, the QR code is the only way |

## Decisions

ADR 0079: KDE Connect's protocol written in Rust (`desktop/kdeconnect`) in a session service of
ours (`sherlockos-android`), not kdeconnectd nor Valent; the keys in the keyring; KDE Connect's
ports only, unpaired devices on private networks only; the Android phone in « Téléphone » as a
backend beside the iPhone's; Quick Share written in Rust too and put beside AirDrop in the same
sharing surfaces.

## Not possible

- **Samsung Flow**: proprietary, Windows and Galaxy only.
- **Link to Windows' application mirroring**: Microsoft's and the makers', closed.
- **DeX for PC**: discontinued by Samsung.
- **Samsung Notes, Samsung Cloud, Google's cross-device services**: accounts and closed
  services; nothing to speak with from Linux.
- **Answering a call through KDE Connect**: the protocol has no packet for it; answering is
  HFP's, over Bluetooth (ADR 0078).

## The library (`desktop/kdeconnect`, lot AN-02)

KDE Connect's protocol 8, with standard library threads and no async runtime: each call blocks at
most the time it is given. rustls on aws-lc-rs (sherlockd's), rcgen for the certificate.

| Module | What it does |
| --- | --- |
| `packet` | One JSON object a line. `LineReader` keeps a line begun across reads that time out and refuses one above its bound: 8 KiB for a hello in clear, 64 KiB from a device not paired, 32 MiB once paired. `Body` reads a field of the type asked or nothing; a string is cut to 64 KiB |
| `identity` | `Hello`, in clear (the broadcast's `tcpPort`, kept as said and checked against 1716 to 1764 by the service; the TCP socket's `targetDeviceId`), and `Identity`, inside TLS. Protocol 8 only. A device id is 32 to 38 of `[A-Za-z0-9_-]`, ours a UUID without dashes; a name loses `"',;:.!?()[]<>`, control and direction characters, and is cut to 32 |
| `cert` | The computer's key (ECDSA P-256) and self-signed certificate (CN the device id, O « KDE », OU « KDE Connect », from a year ago for ten years). `to_secret` and `from_secret` for the keyring, the key overwritten when dropped |
| `der` | The common name and the `SubjectPublicKeyInfo` of a peer's certificate, read by hand with bounds |
| `tls` | TLS 1.2 and 1.3; the peer's one certificate must name the device of its hello and, when paired, be the pinned one byte for byte; the handshake's signatures checked as usual; no SNI |
| `link` | `Link::open` (we connect, say hello, serve TLS) and `Link::accept` (we read the hello, check it is meant for us, are TLS's client); the identities inside TLS, the same id; then `send` and `receive` |
| `pair` | The pairing's packets and state (30 s, 30 minutes of clock skew at most, a paired phone asking again is told it is paired) and the eight characters both screens show |
| `payload` | `Offer` listens on 1739 to 1764 for one connection from the device's address, within 30 s; `fetch` takes at most the announced size and refuses above the daemon's bound |
| `discovery` | The TCP port (the first free of 1716 to 1764) and the UDP socket of 1716: our hello sent to an address, the others' heard, ours skipped |

**Tests.** The unit tests read the documentation's packets and Android's two certificates, and
find Android's verification keys (`54DC916E`, `8C07153A`). `tests/fake_phone.rs` runs a fake phone
written apart from the library, as Android's application behaves (a P-384 key, TLS 1.2 only,
any certificate taken on first use), on the loopback: links both ways over TLS 1.2, a pairing
with the same key on both sides, a paired phone with another certificate refused, a certificate
naming another device refused, a hello meant for another computer or of protocol 7 refused, a
hello or an unpaired packet too long refused, a file fetched whole and one above the bound
refused, UDP hellos heard and ours skipped.

## The service (`desktop/android-link`, lot AN-03)

`sherlockos-android`, started by the session (`sherlockos-session`, as `sherlockos-earbuds`); a
second one finds `org.sherlockos.Android1` taken and stops.

**The keys.** At its first start the service makes the computer's key and certificate
(`kdeconnect::cert`) and keeps them in the Secret Service keyring (`xdg:schema`
`org.sherlockos.Android`, `kind` `own`); each paired phone's certificate is kept there too
(`kind` `device`, `device` its id, `name` its name). Nothing is written to a file. While the
keyring is missing or locked, the service opens no port and says why (`Status`'s problem,
`keyring-missing` or `keyring-locked`), and tries again every 10 seconds.

**The ports and the networks.** UDP 1716 and the first free TCP port of 1716 to 1764; a port
another KDE Connect holds (kdeconnectd, GSConnect) is said as `port-busy`. A network is
**private** when NetworkManager has a wired connection up or a Wi-Fi with a password
(`network::private`): there the service sends its hello every minute to the broadcast addresses,
answers the phones' hellos and accepts phones not paired, at most 8 at a time. On an open Wi-Fi,
or without NetworkManager, it sends nothing and links only paired phones, whose certificate is
checked against its pin during the handshake. A phone's announced port outside 1716 to 1764 is
never connected to.

**Pairing.** From the phone: the request comes as a notification « « Galaxy S24 » veut
s'associer » with the eight characters both screens show, « Associer » and « Refuser », for the
30 seconds of the request; a request 30 minutes off the clock is refused without being shown.
From the computer: `Pair(id)`. Paired, the certificate is pinned in the keyring; `Unpair(id)`
tells the phone and forgets it. A phone not paired gets nothing read but its pairing.

**On the bus**, `org.sherlockos.Android1` at `/org/sherlockos/Android1`:

| Member | What it does |
| --- | --- |
| `Devices() → a(ssssbs)` | Each phone heard or paired: id, name, type, state (`nearby`, `requested`, `asked`, `paired`), linked now, the eight characters while a pairing is under way |
| `Status() → (bbss)` | Ports open, network private, the problem, the name the phones see |
| `Pair(s)`, `Accept(s)`, `Refuse(s)`, `Unpair(s)` | The pairing, by device id; an id that is not one does nothing |
| `Hello(s)` | A hello to an address the user typed (« Ajouter par adresse IP »): the phone there connects back |
| `Changed()` | A signal at every change |

**Tests** (`tests/service.rs`): the service on the loopback with the vault in memory, against a
fake phone made of the library's own pieces: hellos heard and answered, a pairing asked by the
phone with the same eight characters on both sides and the pin kept, the same key and pin after
a restart, an impostor with the phone's id and another key refused, an open network where
nothing is said and only the paired phone is let in, a locked keyring that holds everything
until it opens, an unpairing told to the phone, a request refused or 31 minutes off the clock,
a pairing asked by the computer; then the bus on a private `dbus-daemon`.

## Notifications (lot AN-04)

The service's parts are plugins (`service::Plugin`): each says the packets it receives and sends
(added to the identity), gets the packets of paired phones of its kinds, and answers with
`Command::Send`. A phone not paired never reaches a plugin.

`notifications` shows **every** notification the phone sends; no application is filtered. The
user mutes one in `phone.conf`'s `muted`, the list the iPhone's uses (ADR 0078), by its Android
package (`com.whatsapp`), read again at each notification; the switches are in Control Room's
page (AN-05). `notifications = false` there stops them all.

| From the phone | On the desktop |
| --- | --- |
| `kdeconnect.notification` | A notification: the application's name, the title, the text, the phone's actions as buttons (8 at most), the picture; the same key replaces the one shown |
| `silent` (already there when the link came up) | Low urgency, no sound: a reconnection does not ring |
| `isCancel` | Closed |

| On the desktop | To the phone |
| --- | --- |
| Linked once paired | `kdeconnect.notification.request` `request`: all the phone has |
| A button | `kdeconnect.notification.action` with the key and the action's label |
| Dismissed by the user (`NotificationClosed` reason 2) | `kdeconnect.notification.request` `cancel`, when the phone says it can be cleared; an expired one stays on the phone |
| The phone unpaired | Its notifications closed |

The phone's texts are untrusted: control and direction characters dropped, cut (title 256 bytes,
text 4 KiB, actions 32 characters), the markup escaped. At most 64 notifications open per phone,
the oldest closed first. A picture is fetched only up to 512 KiB, from the phone's address with
its pinned certificate, kept only if it is a PNG, in `$XDG_RUNTIME_DIR/sherlockos-android`
(mode 700) named by its hash. An Android phone has no ANCS, so the Bluetooth path of ADR 0078
never shows the same notification twice.

**« Répondre »** (lot AN-04b): a notification the phone can answer (`requestReplyId`, the
messaging applications') gets the desktop's reply field first, before the phone's own buttons,
when the daemon has `inline-reply` (ours does, `docs/notifications.md`). The text typed goes back
as `kdeconnect.notification.reply` (`requestReplyId`, `message`, cleaned, 4 KiB at most); the
phone's application sends it as if typed on the phone. The desktop's notification then closes,
the phone's stays: the plugin forgets it before the dismissal comes. As Phone Link's toasts on
Windows, the text is typed in place, no window opens.

**Tests** (`tests/notifications.rs`): the fake phone paired with the service, a fake notification
daemon on a private bus: the request for all at the link, a message shown with its text cleaned
and escaped, its button sent back with the phone's key, the same key replacing, `isCancel`
closing, a dismissal sent back, a quiet one, an application muted in `phone.conf` while the others
still show, a picture fetched over TLS and kept by its hash, a reply typed on the desktop sent
with the phone's reply id and the phone's notification left alone, everything closed at the
unpairing.

## Control Room › « Téléphone », Android (lot AN-05)

The page of ADR 0078 (PL-08) with an Android branch, not a page of its own: at its top,
« iPhone » and « Android ». Without a choice, the page shows Android once an Android phone is
paired and no iPhone is; the search's Android settings (« Téléphone Android », « Ajouter par
adresse IP », « Presse-papiers du téléphone », « Faire sonner le téléphone », « Oublier le
téléphone Android ») open that branch. Everything comes from `org.sherlockos.Android1`
(`control-room/src/android.rs`), read when the page opens and every 2 seconds while it is open;
the service is never started from the page.

- **The set-up**, while no phone is paired, in three steps with their states: install KDE
  Connect (two QR codes, F-Droid and Google Play, dark on white in both themes); open it on the
  same Wi-Fi (the phones heard, each with « Associer »; a phone that asks, with its eight
  characters, « Refuser » and « Accepter »; « Ajouter par adresse IP », a field that refuses
  what is not an address and calls `Hello`); check the eight characters on both screens. What
  stands in the way is said: an open Wi-Fi (the computer does not show itself there), the
  port held by another KDE Connect, a locked or missing keyring, the service not answering.
- **The paired phone**: its name, « Connecté par le Wi-Fi » or what to do, its mobile signal
  (« LTE · 3 barres sur 4 »), « Ouvrir Téléphone », « Faire sonner » (while linked),
  « Oublier ce téléphone » (asked first, then `Unpair`). A phone asking to pair while another
  is paired still shows, above.
- **The parts**, with their switches in `phone.conf`, shared with the iPhone's: notifications,
  messages, calls, and the clipboard (`clipboard`, AN-07b). The service reads them at each
  packet: a part off drops what the phone sends for it.
- **The applications**: those whose notifications came since the session started, by package,
  each with « Muet » (`muted`, as the iPhone's), and those muted not seen yet.

**The signal.** The `signal` plugin asks `kdeconnect.connectivity_report.request` at the link and
keeps the phone's `kdeconnect.connectivity_report`: of its SIMs (`signalStrengths`), the
strongest, its network's kind cleaned (16 characters) and its bars bounded to 0 to 4; nothing
without a SIM; forgotten when the link ends. On the bus, `Signals() → a(ssy)` (id, network,
bars) and `Apps() → a(ss)` (package, name, 256 at most), with `Changed()` at each change.

**Tests.** `tests/signal.rs`: the request at the link, a report kept, a stronger one, no SIM,
the phone gone; `tests/service.rs`: `Signals` and `Apps` on the private bus. Control Room's
scenarios: the branch chosen, the three steps with a phone heard and one asking, an open
Wi-Fi, a wrong address, the paired phone with its signal, parts and applications, the clipboard
and an application written to `phone.conf`, « Oublier » asked first, the branch taken by
itself and by the search; against a fake `Android1` on a private bus, its phones read and
cleaned, a state not known left out, the signal bounded, each button reaching the service.
Captures `phone-android-setup-tall-dark`, `phone-android-tall-<theme>`.

## The battery and « Faire sonner » (lot AN-06)

The phone's battery is not shown by a surface of ours: the `battery` plugin gives it to the
desktop's shared « Batteries » (`docs/batteries.md`) as `org.sherlockos.BatterySource.KdeConnect`.
The bar, the notifications at 20 % and 10 % and Control Room then show it with the other
devices. From `kdeconnect.battery`, which the phone sends at the link and at each change:
`currentCharge` (0 to 100; `-1`, no battery, and anything else is not listed) and `isCharging`.
The device's kind is the phone's identity's (`phone`, `tablet`). A phone is listed while it is
linked: out of reach or unpaired, it leaves the list. KDE Connect gives no Bluetooth address, so a
phone also connected over Bluetooth (BlueZ's `Battery1`) can be listed twice; KDE Connect's level
is the one with the charging state.

« Faire sonner »: `Ring(id)` on `org.sherlockos.Android1` sends `kdeconnect.findmyphone.request`;
the phone rings at full volume, even silenced, until it is touched. The button is in Control
Room's page (AN-05).

**Tests** (`tests/battery.rs`): the fake phone paired, its level and charging given on a private
bus as the surface reads them, a change, a level of -1 left out, the ring received by the phone,
the phone gone from the list when its link ends.

## The phone's music (lot AN-07)

The `media` plugin asks the phone for its players at each link (`kdeconnect.mpris.request`
`requestPlayerList`), then for each one's state, and merges the `kdeconnect.mpris` packets the
phone sends at each change (they carry only what changed). The phone's player that plays, else
the one heard last, is an MPRIS player of the session, `org.mpris.MediaPlayer2.kdeconnect_<device>`
at `/org/mpris/MediaPlayer2`, its identity « Spotify (Galaxy S24) »: the bar's media card, the
media keys and the earbuds' buttons show and drive it as any other player.

| MPRIS | To the phone |
| --- | --- |
| `PlayPause`, `Play`, `Pause`, `Stop`, `Next`, `Previous` | `action` |
| `Seek(µs)` | `Seek`, in microseconds |
| `SetPosition(track, µs)` | `SetPosition`, in milliseconds |
| `Volume` set | `setVolume`, 0 to 100 |

`Position` runs on from the last position the phone said while it plays, never past the length.
Out of reach or unpaired, the player's connection closes and its name leaves the bus. The phone's
texts are cleaned and bounded, 16 players a phone at most; the album art is a path on the phone
and is not shown. Android's KDE Connect gives its players once its notification access is granted
(the same access the notifications need).

The other way, the desktop's players on the phone, is AN-07b's below.

**Tests** (`tests/media.rs`): the fake phone paired, its two players listed and each asked for,
Spotify playing shown on a private bus with its title and identity, `PlayPause`, `Next`, `Seek`
and the volume sent back, a pause kept on the same player, the other player shown when it starts,
the name gone when the link ends.

## The clipboard both ways (lot AN-07b)

As KDE Connect's clipboard plugin and Phone Link's « copy and paste across devices » (which
Microsoft gives only to some Samsung and HONOR phones): a text copied on the
desktop is on the phone, a text copied on the phone is on the desktop, with nothing in between
but the paired link. **On by default**; `phone.conf`'s `clipboard = false` stops it both ways
(read again at each copy; the switch goes in Control Room's « Téléphone » page with AN-05). The
`clipboard` plugin, KDE Connect's packets (kdeconnect-kde `plugins/clipboard/clipboardplugin.cpp`,
kdeconnect-android `plugins/clipboard/ClipboardPlugin.kt`, read on 18 December 2026):

| Packet | Way | What |
| --- | --- | --- |
| `kdeconnect.clipboard` `{content}` | both | A text copied: to every paired phone linked; from the phone, the desktop's clipboard, and the other linked phones' |
| `kdeconnect.clipboard.connect` `{content, timestamp}` | both | At the link, the clipboard and when it changed (ms); taken only when newer than the desktop's, never when 0 |

The desktop's side is the compositor's (`docs/compositor.md`, « Clipboard history »): the
service follows the text copied on the shell socket (`sherlock_clipboard_history_v1` version 2,
`shell_protocol::clipboard_text`) and gives the phone's there. So the history's rules hold:
**never a secret** (a password manager's copy, KeePassXC's mark; where kdeconnect-kde sends
passwords by default), nothing while the session is locked, and the phone's text taken neither.
The phone's text is an item of Super + V's history, its application the phone's name. Text only,
up to 1 MiB, never cut; pictures and files copied (`kdeconnect.clipboard.file`) are not shared.

Android 10 and later let only the application in front read the clipboard: a text copied on the
phone reaches the computer when KDE Connect is opened, or through its persistent notification's
« send clipboard » button and its quick setting tile, as with kdeconnectd.

**Tests**: `tests/clipboard.rs` of the service (the fake phone, a fake desktop clipboard): the
clipboard at the link with its time, a copy each way with the phone's name, no echo, the link's
older, unknown or newer clipboard, too long or not text dropped, the switch off both ways. The
compositor's `tests/clipboard.rs` tests the other half against the real compositor.

## The desktop's players on the phone (lot AN-07b)

As KDE Connect's multimedia control: every MPRIS player of the session (a browser, Rhythmbox,
Spotify, mpv…) is listed in the phone's KDE Connect, which shows the title, artist, album, cover,
position and volume, and drives it; the phone also shows it in its own media notification and
lock screen. The `players` plugin, KDE Connect's packets (kdeconnect-kde
`plugins/mpriscontrol/mpriscontrolplugin.cpp`, kdeconnect-android `plugins/mpris/MprisPlugin.kt`):

| From the phone, `kdeconnect.mpris.request` | On the desktop |
| --- | --- |
| `requestPlayerList` | `playerList` (by identity, « Rhythmbox [2] » for a second one), `supportAlbumArtPayload` |
| `requestNowPlaying`, `requestVolume` | `title`, `artist`, `album`, `albumArtUrl`, `url`, `length` and `pos` (ms), `isPlaying`, `can…`, `loopStatus`, `shuffle`, `volume` |
| `action` | `Play`, `Pause`, `PlayPause`, `Stop`, `Next`, `Previous` only (kdeconnect-kde calls any method the phone names) |
| `Seek` (µs), `SetPosition` (ms), `setVolume` (0–100), `setLoopStatus`, `setShuffle` | The player's `Seek` and properties, bounded |
| `albumArtUrl` | The cover as a payload, only the player's own `mpris:artUrl`, a local regular file of 8 MiB at most, to the phone's address with its pin |

A player's changes (`PropertiesChanged`, `Seeked`) are sent at once, its position with them; a
player that comes or goes sends the list again. The phone's own players, which AN-07 puts on the
session, are not sent back to it, nor playerctld.

**Tests**: `tests/players.rs`: fake players on a private bus, the phone's own left out, what
plays as the phone asks, its buttons, an action that is not one refused, the volume bounded,
`Seek` and `SetPosition`, a pause reaching the phone, a cover not the player's refused and its own
fetched over TLS, a second player with the same name, then gone.

## Messages (lot AN-08)

As Phone Link's « Messages » for Android: the phone's SMS and MMS, their history, the group
conversations and the photos, read and answered in « Téléphone » (`docs/phone.md`), beside the
iPhone's. The `messages` plugin speaks KDE Connect's `sms` and `contacts` packets and serves
`org.sherlockos.Android1.Phone` on the service's object, shaped as `org.sherlockos.Phone1` (lot
PL-04) so that the window reads both phones the same way.

The packets, as kdeconnect-android (`SMSPlugin.kt`, `SmsMmsUtils.kt`, `ContactsPlugin.kt`,
master `b5bdeedc`) and kdeconnect-kde (`plugins/sms/conversationsdbusinterface.cpp`,
`plugins/sms/smsplugin.cpp`, `plugins/contacts/contactsplugin.cpp`, master `4468596f`) write them,
December 2026:

| Packet | Fields | When |
| --- | --- | --- |
| `kdeconnect.sms.request_conversations` | none | At each link: the phone answers with the last message of each conversation |
| `kdeconnect.sms.request_conversation` | `threadID`, `numberToRequest` (200), `rangeStartTimestamp` | A conversation opened the first time in the link: its history, the newest first |
| `kdeconnect.sms.messages` | `version` 2, `messages`: `addresses` (`[{address}]`), `body`, `date` (ms, a number or a string), `type` (1 received, 2 sent, 4 outbox, 5 failed, 6 queued), `read` (0/1 or a bool), `thread_id`, `_id`, `sub_id`, `event`, `attachments` (`part_id`, `mime_type`, `encoded_thumbnail`, `unique_identifier`) | The answers, and each message the phone receives or sends afterwards (Android sends those only once the computer has asked once, which the request at the link does) |
| `kdeconnect.sms.request` | `version` 2, `addresses`, `messageBody` | « Envoyer »: there is no acknowledgement; the message comes back as `sms.messages` with `type` 2 once the phone filed it |
| `kdeconnect.sms.request_attachment` | `part_id`, `unique_identifier` | « Enregistrer » under an MMS's picture |
| `kdeconnect.sms.attachment_file` | `filename`, the payload | The file, fetched as AN-10's files into « Téléchargements », « Fichier reçu » |
| `kdeconnect.contacts.request_all_uids_timestamps` → `response_uids_timestamps` | `uids` | At each link |
| `kdeconnect.contacts.request_vcards_by_uid` → `response_vcards` | `uids`, each uid's vCard | The names and numbers, read with PL-04's vCard reader, kept in memory only |

**What the service keeps.** In memory only, per phone, and forgotten at the unpairing: 500
conversations, 200 messages each, a thumbnail of 64 KiB at most (PNG or JPEG only, as Android
sends a 100 × 100 PNG). The link gone, the conversations stay shown and sending waits. A
conversation's key is `android:` and its numbers' keys (PL-04's, the last nine digits) sorted and
joined, so that a reply to a new number meets the thread the phone opens for it and a group is one
conversation. A message sent is « Envoi… » until the phone's echo is matched (the same conversation, the
same text, a reply not yet matched), « Échec » if the phone says so (`type` 5) or says nothing
for two minutes, with « Réessayer ».

| `org.sherlockos.Android1.Phone` | |
| --- | --- |
| `Device` | The phone it holds (linked last), `""` without one |
| `Messages`, `Contacts` | `on`, or `waiting` until the phone answered once |
| `ContactsCount` | The contacts read |
| `Conversations() → a(ssssxbu)`, `MessagesOf(key) → a(txbssa(xsay))` | As `Phone1`'s, the messages with their attachments (part, type, thumbnail) |
| `Send(number, text)`, `Retry(id)`, `MarkRead(key)`, `SaveAttachment(id, part)` | `number` is one or several, separated by commas; a phone not linked is an error |
| `SearchContacts(query)`, `ListContacts()`, `ContactName(number)` | From the contacts read, as `Phone1`'s |
| `Changed` | At each change, coalesced |

**Why a backend in « Téléphone » and not a window of its own.** Phone Link and Link to Windows
show one phone at a time in one window, whatever the phone; GSConnect and KDE Connect's own
SMS application are separate windows that duplicate a messaging client. « Téléphone » already
has the conversations, the bubbles, the reply and the contacts (PL-07): the Android phone is a
second source of the same shapes, read through the same calls, and the window shows the one
chosen in its column, the other a card away. KDE Connect cannot dial nor answer (« Not
possible » above): calls stay HFP's, so the same phone paired over Bluetooth too (its name the
same) is one card, its messages KDE Connect's and its calls HFP's; an Android phone not paired
over Bluetooth says how to do it in « Appels ». iOS' limits are not said for the Android phone,
which has none of them.

**Contacts.** Android's KDE Connect sends them once « Contacts » is allowed for the computer in
its settings of the device; until then, « Nouveau message » takes a number typed and the
conversations show the phone's numbers.

**Tests** (`tests/messages.rs`, the fake phone and a fake notification daemon on a private bus):
the requests at the link and the parts `waiting` then `on`, the contacts' uids then vCards, three
conversations (a name, a group MMS whose last message is a photo, a sender's name), a history
asked once, `MarkRead`, a reply matched with its echo, a new number's conversation kept one, a
failure from the phone and from silence each sent again, invalid sends refused, the thumbnail
given, `SaveAttachment` fetching the file into the downloads, the link gone and the unpairing,
`Changed` heard. The window's in `docs/phone.md`.

## Calls (lot AN-09)

As Phone Link's calls for Android, within what KDE Connect gives: a call that rings is shown on
the computer with the caller's name, « Couper la sonnerie » mutes the phone, and « Téléphone »
lists the calls of the session. **Answering stays HFP's** (« Not possible » above): the same phone
paired over Bluetooth too answers and dials from the computer (PL-06), and its call is then
named as the phone names it. The `calls` plugin, on the same `org.sherlockos.Android1.Phone` as
the messages.

The packets, as kdeconnect-android's `TelephonyPlugin.kt` (master `b5bdeedc`) sends them and
kdeconnect-kde's `plugins/telephony/telephonyplugin.cpp` (master `4468596f`) reads them,
December 2026:

| Packet | Fields | When |
| --- | --- | --- |
| `kdeconnect.telephony` `ringing` | `phoneNumber`, `contactName` (the phone's contact; the number itself without the contacts' permission), `phoneThumbnail` (the contact's photo, Base64) | A call rings |
| `kdeconnect.telephony` `talking` | the same; often no number for a call dialled | Answered or dialled on the phone |
| the last packet again, `isCancel` `"true"` | Android writes a string; kdeconnect-kde reads a boolean, so both are read | The call is over |
| `kdeconnect.telephony` `missedCall` | `phoneNumber`, `contactName` | After the cancel of a call that rang |
| `kdeconnect.telephony.request_mute` | `action` `mute` | « Couper la sonnerie »: Android mutes its ringer until the call ends |

**The notification.** A call that rings is a critical, resident notification from
« Téléphone »: the caller's name (else the number, else « Numéro masqué »), « Appel entrant sur
« Galaxy S24 » » and the number, « Couper la sonnerie » (then « Sonnerie coupée », without the
button), a click opens « Téléphone » on the call. It closes when the call is answered, ends or the
link goes. It shows only after 1.5 s in which `sherlockos-phone` does not ring the same number over
HFP: then HFP's notification, which answers, is the one shown, never both. Android's own
notification of the call does not come (KDE Connect's `NotificationsPlugin.kt` does not forward
ongoing notifications, and the dialer's ringing one is). **No notification of a missed call** from here: the phone's
dialer posts one, which AN-04 shows; a second would double it.

**In « Téléphone ».** `CallList() → a(sssbxay)` (number, name, `ringing` or `talking`, whether its
ringer was muted from here, since, the photo) and `Recent() → a(sssx)` (number, name, `missed`,
`incoming` or `outgoing`, time), `SilenceRinger()`. The phone's call shows as a call of the window:
over the other sections a strip with « Couper la sonnerie » and « Afficher l'appel »; in « Appels »
the caller, « Appel entrant » and « Couper la sonnerie », with « Réponds sur le téléphone » and how
to answer here (pair it over Bluetooth too); under way, « En communication sur le téléphone » then
its duration, without « Raccrocher », which KDE Connect cannot do. When HFP has the same call, it
is one call: HFP's « Répondre » and « Refuser », the phone's name for the caller, and « Couper la
sonnerie ». « Appels » lists the calls of the session beside the keypad (or « Appels par
Bluetooth »): the name or number, « Manqué » in red, « Reçu » or « Émis », the time; a click writes
to the number, « Appeler » when HFP dials this phone. KDE Connect gives no call history, so the
list starts when the phone is linked; 50 calls a phone are kept, in memory only, forgotten at the
unpairing.

**Not yet**: the contact's photo is read and served (`CallList`) but neither the notification nor
the window shows it.

**Tests** (`tests/calls.rs`, the fake phone, a fake notification daemon and a fake
`sherlockos-phone` on a private bus): a call that rings with its name, its notification critical
with « Couper la sonnerie », the click sending `request_mute` and the notification replaced without
the button, the call answered (the notification closed) then over and listed as answered, a call
without a name missed with the cancel and `missedCall` (no notification of ours for it), the same
call ringing over HFP shown by HFP's notification only, `SilenceRinger` from « Téléphone », the
link lost ending the call and keeping the list. The window's in `docs/phone.md`.

## Files both ways (lot AN-10)

As Phone Link's « Fichiers » and KDE Connect's sharing: what the phone shares with « Partager ›
SherlockOS » (KDE Connect's target in Android's share sheet) comes to the computer, and the
computer's files go to the phone from the same « Envoyer à un appareil… » as AirDrop's. The
`files` plugin, `kdeconnect.share.request` both ways.

| From the phone | On the computer |
| --- | --- |
| A file (`filename`, its payload) | Fetched from the phone's address with its pinned certificate into « Téléchargements » (`XDG_DOWNLOAD_DIR`), first as a hidden `.part` renamed once whole; a bar in a notification from 4 MiB; then « Fichier reçu » with its name, a click or « Afficher dans Evidence » shows it |
| A text (`text`) | « Texte reçu », the text in the notification |
| A link (`url`) | « Lien reçu », opened in the browser only on « Ouvrir le lien », `http` and `https` only; anything else is not shown |

The name the phone gives loses its folders, control and direction characters and a leading dot,
is cut to 255 bytes with its extension kept, and never replaces a file (`photo (2).jpg`). A file
above 64 GiB, or larger than the disk's free room, is refused before anything is fetched; one
that does not come whole is removed and said (« Fichier non reçu »).

**Sending.** Evidence's « Envoyer à un appareil… » (and the desktop's items, the launcher's
action on a file) opens the sharing agent's picker (`docs/apple-devices.md`), where the paired
phones linked now come first. Picked, the agent calls `SendFiles(device, files)` on
`org.sherlockos.Android1.Files` (the same object as `org.sherlockos.Android1`): each file is
offered on a port of 1739 to 1764 to the phone's address only, inside TLS with its pin, the phone
told its name and size; a notification shows the bar, then « Envoyé à « Galaxy S24 » » or what
went wrong. `Linked() → a(ss)` lists the phones. The phone puts what it receives in its own
« Download » folder, as KDE Connect does.

**Where the menus look.** `$XDG_RUNTIME_DIR/sherlockos-android/linked` exists while a paired
phone is linked: Evidence, the desktop and the launcher show « Envoyer à un appareil… » then, as
they do for the sharing agent's card, without waking anything.

**Tests** (`tests/files.rs`, the fake phone and a fake notification daemon on a private bus): the
marker while linked, a photo with a path for a name fetched whole into the downloads folder, the
same name again kept beside it, a text and a link shown, a script's link not, files sent with
`SendFiles` fetched by the phone over TLS with the computer's pin, nothing sent that is not a file
or to a phone not linked, the marker gone at the unpairing. The share agent's tests: a phone
offered alone when the radio would cut the Wi-Fi, picked and handed over; the Apple devices
looked for when asked; a phone alone enough to send.

## The phone as touchpad and keyboard (lot AN-11)

As KDE Connect's « Remote input », which Phone Link has not: the phone's touchpad screen moves
the pointer, taps click (one finger, two for the right button, three for the middle), a long
press drags, two fingers scroll; its keyboard types on the desktop. The `mousepad` plugin takes
`kdeconnect.mousepad.request` and tells the phone at the link that the keyboard is taken
(`kdeconnect.mousepad.keyboardstate`, `state: true`).

| From the phone | On the desktop |
| --- | --- |
| `dx`, `dy` | The pointer moves |
| `singleclick`, `doubleclick`, `rightclick`, `middleclick` | A click, two 20 ms apart, the right or middle button |
| `singlehold`, `singlerelease` | The left button pressed, released; released too when the phone goes |
| `scroll` with `dx`, `dy` | A scroll, as two fingers on the touchpad |
| `key` | The text typed with the layout in use, 256 characters a packet |
| `specialKey` (1 to 32) | KDE Connect's keys: Backspace, Tab, the arrows, Page Up and Down, Home, End, Return, Delete, Escape, Print, Scroll Lock, Control, Alt, Shift, Super, F1 to F12 |
| `ctrl`, `alt`, `shift`, `super` | Held around the key or the text |

Everything goes through the compositor (`sherlock_remote_input_v1` on the shell socket,
`shell_protocol::remote`), never uinput; the compositor refuses it all while the session is
locked or Sherlock asks for consent, and refuses the session's keys (Control + Alt with F1 to
F12, Backspace or Delete): `docs/compositor.md` › « Input from a paired phone ». Without the
compositor (another session), the service tries again every 2 seconds.

## The commands the phone runs (lot AN-11)

As KDE Connect's « Run command »: the phone lists the commands the user chose on this computer
and runs one with a touch, its output shown on the phone. The `commands` plugin
(`kdeconnect.runcommand`, `.request`, `.output`).

The commands are in `$XDG_CONFIG_HOME/sherlockos/phone-commands.conf`
(`desktop_config::phone_commands`), **none by default**, one a line, the name the phone shows,
then the command:

```text
# The name on the phone = the command.
Verrouiller l'écran = loginctl lock-session
Mettre en veille = systemctl suspend
```

The phone's « add a command » button makes the file when it is missing, with its explanation in
the user's language and an example commented out, and opens it on the computer (`xdg-open`). The
list goes to each phone at the link and again within 2 seconds of a change of the file. At most
64 commands, names of 64 bytes, commands of 4096.

The phone sends only a name: a name not listed runs nothing (the log says so), and no command
line from the phone is ever run. A command runs as the user, with `/bin/sh -c`, in the home
folder, without input, in its own process group; its lines go back 5 a packet (2000 lines at
most, 1000 characters each), then its exit code. The phone's « stop » ends that phone's commands
and what they started (`SIGTERM` to the group); the service's end ends them all.

**Tests** (`tests/mousepad.rs`, `tests/commands.rs`, the fake phone on the loopback): the
keyboard state at the link; a step, a click, a scroll, a text, Backspace, Alt + F1, Ctrl + V and
a drag given to a recording input, the drag released when the phone goes; the list empty by
default, « add a command » making the explained file and opening it, the list sent again once
written, keyed by name; a command run in the home folder with its output and errors, 12 lines in
packets of 5, an exit code of 3, a name not listed and a command line not run, a long command
stopped by the phone (`SIGTERM`, exit code 143). The compositor's own test covers the input
path (`docs/compositor.md`).

## Quick Share: the library (`desktop/quick-share`, lot AN-12)

Quick Share over Wi-Fi LAN, written from NearDrop's `PROTOCOL.md` and Google's protocol buffers
(ADR 0079), as `kdeconnect` is: standard library threads, no runtime, each call bounded.
The messages are Rust structures with prost's derive (`proto.rs`, only the fields used, no
`protoc`); P-256 on aws-lc-rs, the rest on RustCrypto's crates the workspace already builds.

| Module | What it does |
| --- | --- |
| `endpoint` | The service `_FC9F5ED42C8A._tcp` (SHA-256 of « NearbySharing »); the instance name, URL-safe base64 of `23`, the four-character endpoint id, `FC 9F 5E`, two zeros; the endpoint info (a byte of version, « hidden » and kind, sixteen random bytes, the name's length and the name) and its TXT record `n`. A peer's info read with bounds, its name cleaned and cut to 64 bytes |
| `ukey2` | The handshake, both sides: `ClientInit` (version 1, 32 random bytes, the SHA-512 commitment of `ClientFinished`, `AES_256_CBC-HMAC_SHA256`), `ServerInit`, `ClientFinished` checked against its commitment; a refusal goes as a `Ukey2Alert`. The shared secret (the point's x, 32 bytes) hashed with SHA-256, then HKDF-SHA256 with the two first messages: the authentication string (« UKEY2 v1 auth ») and the next secret (« UKEY2 v1 next »). Public keys in two's complement (a zero before a coordinate whose high bit is set); a peer that drops leading zeros is read too. The four digits: each byte, signed, times 31 to its place, modulo 9973 |
| `secure` | The keys (HKDF-SHA256, salts SHA-256(« D2D ») then SHA-256(« SecureMessage »), « client » and « server », « ENC:2 » and « SIG:1 »); each `SecureMessage` an AES-256-CBC body with a random IV and an HMAC-SHA256 over the header and the body; each direction numbered from 1, a message replayed or out of order refused |
| `wire` | Frames with their length on four bytes, refused from 5 MiB; a reading thread four frames ahead at most; the keep-alives answered and sent after 10 s of silence; bytes payloads put back together, 1 MiB at most, 16 at once |
| `receive` | The computer as receiver: the connection request (who sends), UKEY2, the connection responses, the paired keys (random, then « unable »: no contacts), the introduction. The offer (sender, kind, four digits, files and texts) goes to the program, which answers within its time: accepted, refused, or « not enough room ». Files are written only then, each as a hidden `.part` renamed once whole beside the others (`photo (2).jpg`); a chunk out of place, a file larger or shorter than offered, a payload not offered end it and remove what was written. A Wi-Fi network's password or an application alone is answered « unsupported » and never shown |
| `send` | The computer as sender: the same steps as the client, then the introduction (name, size, MIME type and kind of each file), the answer awaited, the files in chunks of 512 KiB, each ended by an empty last chunk; the receiver's cancel and keep-alives read between chunks |

**Tests.** The unit tests check the service against SHA-256(« NearbySharing »), the salts against
their hashes, the four digits and the HKDF chains against values worked apart in Python, the
two's complement coordinates, UKEY2 both ways and its refusals (another key than the committed
one, no P-256, another next protocol, another version, a short random), the secure channel
(a replay, a changed byte, the other side's keys). `tests/loopback.rs` runs the sender against
the receiver on the loopback (1.3 MiB and an empty file, a name already taken, the same four
digits on both sides, the progress; a refusal, a full disk and no answer said to the sender; the
sender stopping while waiting), then a fake phone written from the pieces: a link received as
text, its control characters gone; a chunk past the file's size, a file not offered, a file that
ends short, each refused with nothing left; a Wi-Fi password alone answered « unsupported »; a
frame announced at 5 MiB; a `ClientInit` without P-256 answered by an alert.

## Quick Share: receiving (lot AN-13)

As Quick Share's « Tout le monde pendant 10 minutes » on a phone, and as Google's Quick Share
for Windows: the computer is visible to the Android devices of its network while the user
asks, never all the time. It is the same « Recevoir » as AirDrop's (`docs/apple-devices.md`),
in the sharing agent (`sherlockos-share`, `nearby.rs`, `beacon.rs`).

- **The tile.** « Recevoir », in the control centre beside « Ne pas déranger », on every
  computer: Quick Share needs no card of its own, so the bar starts the agent when the control
  centre opens, Wi-Fi or not (it asks Owly's card only where there is a Wi-Fi interface). Its
  lines are AirDrop's (« Désactivé », « Visible · 9:42 », « Réception… »); the bar's indicator
  says « Réception · 9:42 ».
- **The window.** A click opens it for 10 minutes: a TCP port the system gives, on every
  address; the service `_FC9F5ED42C8A._tcp` announced by mDNS (`mdns-sd`, no runtime) with the
  window's own endpoint id, its port and its TXT `n` (a laptop, the computer's name); the host
  name announced is `sherlockos-<id>.local`, not the computer's. Then nothing new is accepted
  and the announcement says goodbye; what was accepted may still come for 5 minutes, then it
  is stopped. « Arrêter » (the tile, the indicator) stops it, and asks first while files come.
- **With AirDrop.** A card that keeps the Wi-Fi opens both windows at once, shown as one (the
  later end counted). **A card that would cut the Wi-Fi** Quick Share needs (one card, one
  radio: Owly's exclusive modes) asks first, « Recevoir de quel appareil ? »:
  « Téléphone ou tablette Android » (the Wi-Fi kept, 10 minutes) or « iPhone, iPad ou Mac »
  (the Wi-Fi cut for AirDrop's minute, its own sheet not asked again); « Annuler », or nothing
  after 30 s. Without a card that can, Quick Share opens alone.
- **BLE.** While the window is open, the advertisement Quick Share's senders listen for is
  registered with BlueZ: a broadcast with the service data of `FE2C` that rquickshare sends,
  its `Timeout` the window's length so that BlueZ withdraws it whatever happens, withdrawn at
  the end. Without a powered adapter nothing is advertised: the network is enough.
- **A request.** Its sheet, drawn as AirDrop's: who sends (« Un appareil Android » when the
  phone hides its name), the four digits as large as a Bluetooth code, « Vérifie que l'appareil
  affiche le même code. », the first four names, where they go; « Refuser » at once,
  « Accepter » once the sheet has shown for `access::ARMING`. Unanswered for 60 s, the phone is
  told « timed out ». Files larger than the disk's free room are answered « not enough room »
  without a sheet, and « Pas assez d'espace » is said. Eight devices at most at once.
- **What comes.** Files into « Téléchargements » (or the desktop, as AirDrop's, when
  `desktop.conf` says so), each written only after « Accepter », as a hidden `.part` renamed
  once whole (the library); « Fichier reçu » with « Afficher dans Evidence ». Links: « Lien
  reçu », shown and never opened. A text, an address, a phone number: « Texte reçu », the text
  escaped and cut to 400 characters. A transfer that breaks or that the phone stops after
  « Accepter »: « Réception interrompue ». A Wi-Fi network's password or an application is
  never shown (the library answers « unsupported »).
- **On the bus.** `Available` is true wherever the agent runs (Quick Share); `State`, `Until`,
  are both windows as one. The marker `$XDG_RUNTIME_DIR/sherlockos-share/available`, which
  Evidence's « Envoyer à un appareil… » and Control Room's « Appareils Apple » follow, still
  says the card can do AirDrop.

**What Google's Quick Share for Windows does that this does not yet:** « Vos appareils » (the
same Google account, accepted without asking) and « Contacts », which need Google's servers;
sending (AN-14); a progress bar for what comes (the notification says the end).

**Tests.** `controller.rs`, on the loopback with the library's sender as the phone: without a
card, the window announced and open, a request with its name, its file and the same four digits
on both sides, accepted and the file whole in the folder, then stopped with its beacon; a
refusal and a disk too full, each told to the phone, nothing written; a card that cuts the
Wi-Fi asking which devices, Android keeping the Wi-Fi and taking no radio, Apple cutting it
without its own sheet, the question going after its wait; a card that keeps the Wi-Fi opening
both; the window ending by itself. `beacon.rs`: the mDNS record read back as a phone reads it
(type, instance name, port, TXT). `tests/ble.rs`, a fake BlueZ on a private bus: the broadcast
registered with Quick Share's service data and the window's timeout, withdrawn at the end;
nothing without a powered adapter. `tests/sheets.rs`: the choice answering by its rows once
armed, a request accepted and refused, the captures `share-sheet-choose-*` and
`share-sheet-quick-share-*`. The bar: `control-centre-receive`. Nothing touches the machine's
Wi-Fi or Bluetooth: the real mDNS daemon and BlueZ are only started in the session.

## Quick Share: sending (lot AN-14)

The same « Envoyer à un appareil… » as AirDrop's and KDE Connect's (Evidence, the desktop's
items, the launcher's action on a file): one picker for every device, as Phone Link's « Envoyer
à mon téléphone » and Quick Share for Windows' device list together.

- **Offered everywhere.** The agent runs from the start of the session (the bar wakes it) and
  writes `$XDG_RUNTIME_DIR/sherlockos-share/nearby` while Quick Share works, so
  `sherlock_ui::share::send_offered` offers the entry on every computer, card or not, phone
  paired or not.
- **The picker.** The paired phones linked through KDE Connect first, then the Android devices
  whose Quick Share is visible on the network, with a phone's icon, then the Apple devices.
  Quick Share's devices are looked for 45 s (`outgoing::BROWSE`): the mDNS service
  `_FC9F5ED42C8A._tcp` browsed (each one resolved read from its TXT `n`: its name and kind, an
  IPv4 address; one visible to its contacts only gives no name and is not listed; this
  computer's own receiving window is left out), while the BLE `FE2C` advertisement tells the
  phones nearby that a device wants to share. A device gone is removed. « Chercher de nouveau »
  looks again. A card whose AirDrop mode would cut the Wi-Fi keeps its radio for
  « Chercher les appareils Apple », as for a linked phone.
- **Picked.** `quick_share::send` on a thread: « Envoi à Pixel 9 », « En attente de l'accord
  de … », the four digits the device shows too with « Vérifie que l'appareil affiche le même
  code. », then the bar; « Annuler » stops it (the device is told). The end: « Envoyé à … »,
  « … a refusé », or « Envoi impossible ».
- **The texts** say « un appareil »: « Envoyer 2 fichiers à un appareil »; nothing found:
  « Déverrouille l'appareil : sur un téléphone Android, rends Quick Share visible par tout le
  monde ; sur un iPhone, ouvre son partage AirDrop. »

**Tests.** `controller.rs`: without a card, the picker looks for Quick Share devices; one found
(a receiver of the library on the loopback, as a phone) is listed, picked, its four digits shown
and the same as the phone's, the file whole on the phone's side, « Envoyé à Pixel 9 »; a device
that refuses is said, one gone leaves the list; with a card that would cut the Wi-Fi the radio
waits and Quick Share is looked for, again after its time on « Chercher de nouveau ».
`nearby_send.rs`: a service read as a device, IPv4 only, a hidden one or another service not.
`sherlock-ui`: the entry offered by any of the three markers. Captures:
`share-sheet-picker-android-*`, `share-sheet-sending-code-*`.

**Galaxy phones.** Sending to a Galaxy fails often in every open implementation (Packet issue
103); Samsung's own way for a computer is the QR code (AN-15).

## Quick Share: the QR code for Galaxy phones (lot AN-15)

Samsung's phones often do not show a computer in their Quick Share, and sending to them by the
list fails in every open implementation (Packet issue 103). Samsung's own way, and Google's for a
phone visible to its contacts only, is a QR code the computer shows: the picker has it as its last
row, « Afficher un code QR · Pour un Galaxy, ou un téléphone qui n'apparaît pas ».

- **The code** (`quick_share::qr`, from NearDrop's `PROTOCOL.md`): a new P-256 key pair each
  time, `https://quickshare.google/qrcode#key=` then, in URL-safe base64, two bytes of version
  zero and the public key compressed (its parity byte right, where NearDrop always writes 2:
  the cause of its « sometimes the prompt still appears »). Dark cells on white in both themes,
  error correction medium, 208 px.
- **The phone that scans it** opens Quick Share and announces its mDNS service with a record of
  type 1 after its endpoint info: the advertising token (HKDF-SHA256 of the key,
  « advertisingContext », 16 bytes) when it is visible, its name sealed with AES-128-GCM (key:
  HKDF « encryptionKey »; the token as associated data; 12 bytes of nonce, then the tag) when it
  is hidden. The agent keeps looking as long as the code is shown, recognizes it, reads the hidden
  one's name, and sends at once: the sheet goes to « Envoi à Galaxy S24 ».
- **Without a question on the phone**: the paired-key frame carries UKEY2's authentication
  string signed with the code's private key (ECDSA P-256 SHA-256, R and S, 64 bytes), which tells
  the phone it scanned this computer's code.
- « Retour » goes back to the list; « Annuler » ends the sending. A device that scanned another
  computer's code is not taken.

**Tests.** `quick_share::qr`: the code's form, a key per code; a visible phone recognized by its
token, a hidden one by its sealed name, another code's not, a broken record not; the signature
verified with the compressed key, not over another string nor with another key.
`tests/loopback.rs`: a sending signed with the code is recognized by the phone that scanned it and
not by one that scanned another. `controller.rs`: the code shown and looked for past the usual
45 s; a device of another code ignored; a hidden Galaxy that scanned it sent the file at once,
accepting only because the signature is the code's; « Retour » back to the list. Capture:
`share-sheet-code-*`, and the row in `share-sheet-picker-android-*`.

**On a real Galaxy** (the owner's test, AN-16): same Wi-Fi, « Envoyer à un appareil… » on a file,
« Afficher un code QR », the Galaxy's camera (or Quick Share › « Scanner le code QR ») on it: the
file arrives without a question.

## Samsung's extras, and what stays closed (lot AN-16)

**The phone's screen.** « Écran du téléphone » in the paired phone's card shows the phone in a
window, driven with the mouse and the keyboard, through `scrcpy` (Apache-2.0, with
android-tools' `adb`; a dependency of `sherlockos-shell`). « Afficher l'écran » runs
`scrcpy --stay-awake --window-title=<the phone's name>` over USB; « Sans fil » adds `--tcpip`,
which switches a phone plugged in to adb over TCP and connects to its address, after which the
cable can be unplugged. Once and for all, the user turns on USB debugging in the developer
options (the page says how: seven taps on « Numéro de build », on a Galaxy under « Informations
sur le logiciel ») and allows the computer's key on the phone. Without scrcpy the page says so.
scrcpy's own menu entries are hidden (`NoDisplay` in `/usr/share/sherlockos/applications`):
alone, without a phone, scrcpy opens no window, and the page gives it the phone's name.
This is a choice the user makes on the phone: nothing is turned on from the computer.

**One UI.** A Galaxy puts KDE Connect to sleep and the link drops after some minutes in the
background. The set-up says, and a paired phone whose name is a Galaxy's (« Galaxy », `SM-`)
says it again: « Paramètres › Batterie › Limites d'utilisation en arrière-plan › Applications
jamais en veille », add KDE Connect.

**What stays closed**, said in a card of the page: Samsung Flow and Link to Windows (Windows
only, nothing published); an application of the phone alone in a window (scrcpy shows the whole
screen); DeX for PC (discontinued); Samsung Notes and Samsung Cloud (Samsung's devices only);
Google's cross-device services (a Google account, Google's own devices).

**Tests.** Control Room's scenario: the screen's row, the advice for a Galaxy and not for a
Pixel, the five lines; « Afficher l'écran » and « Sans fil » with scrcpy's arguments (a program
given, nothing started), scrcpy missing said. Capture `phone-android-galaxy-tall-dark`.

## The owner's test plan, with an Android phone and a Galaxy

Nothing here can be tested with a real phone; these steps measure what the tests cannot. Each
with a recent Pixel (or another Android phone) and a Galaxy (One UI 8), the computer on a Wi-Fi
with a password.

1. **Set-up.** Control Room › « Téléphone » › « Android »: scan a QR code, install KDE Connect,
   open it. The phone appears under « Ouvre KDE Connect sur le même Wi-Fi » within a few
   seconds; « Associer »; the same eight characters on both screens; accept on the phone. The
   page shows the phone, « Connecté par le Wi-Fi », its signal.
2. **From the phone.** Pair from KDE Connect instead: the notification « « Pixel » veut
   s'associer » and the page's row, both with the code; « Accepter » on the page.
3. **By address.** On a network that blocks broadcasts (a guest Wi-Fi), « Ajouter par adresse
   IP » with the phone's address: the phone appears.
4. **Notifications.** A WhatsApp message: shown with its picture, « Répondre » typed on the
   desktop arrives; WhatsApp listed under « Applications du téléphone »; « Muet » hides the next
   one; « Notifications » off hides them all.
5. **Messages and calls.** The SMS history in « Téléphone », a text sent; a call rings on the
   desktop, « Couper la sonnerie »; « Messages » and « Appels » off stop them.
6. **The clipboard, the music, files.** A text copied each way; the phone's player in the bar;
   a photo sent from the phone into « Téléchargements », a file sent from Evidence.
7. **Touchpad and commands.** KDE Connect's « Contrôle à distance » moves the pointer; a command
   listed in `phone-commands.conf` runs.
8. **Quick Share.** « Recevoir » in the control centre, a photo shared from the phone with Quick
   Share, the four digits on both sides; a file sent to the phone from the picker; on the
   Galaxy, the QR code.
9. **The screen.** USB debugging on, the phone plugged in: « Afficher l'écran » shows it,
   typing works; « Sans fil », then unplug: it stays.
10. **The Galaxy's sleep.** Without the One UI advice applied, note when the link drops; with
    it, the link holds for an hour with the screen off.
11. **Forget.** « Oublier ce téléphone », asked first: the phone leaves the page, its
    notifications leave the desktop, KDE Connect on the phone shows it unpaired.
12. **« Faire sonner ».** The phone silenced rings until it is touched.

Write down for each step what happened, the phone's model and Android or One UI version.
