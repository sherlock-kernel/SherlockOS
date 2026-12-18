# ADR 0079: Android phones: KDE Connect's protocol spoken natively, Quick Share for files

- Status: proposed
- Date: 2026-12-18
- Lot: AN-01 (the lots AN-02 to AN-16 follow it)

## Context

The owner, 18 December 2026: « on a fait beaucoup pour iPhone, ajoute aussi Android, Samsung
etc. » SherlockOS has, or is getting, for Apple devices: files through Owly (ADR 0072), AirPods
(ADR 0073), the dynamic lock (ADR 0074), iCloud (IC lots) and Phone Link for the iPhone over
Bluetooth (ADR 0078: ANCS notifications, MAP messages, HFP calls, PBAP contacts, the
« Téléphone » application). MAP, HFP and PBAP are Bluetooth profiles every Android phone serves
too, so ADR 0078 already brings an Android phone's new messages, its calls with their sound and
its contacts. What Bluetooth does not give an Android phone, and what its users expect from
Phone Link on Windows, is the rest: every notification with its reply, the whole SMS history,
the clipboard, files, the phone's music, its battery with its charging, ringing it, the phone as
a touchpad. And the AirDrop of Android phones, Quick Share.

The owner's rules for this work, not discussed here: features on by default and visible; ports
opened only where needed and on trusted networks; the phone's data kept on the computer, the
phone's input untrusted, pairing keys in the keyring; tests with fake peers, never the machine's
Wi-Fi or Bluetooth; one phone experience, not a second application. Two more, from the
coordinator the same day: **every Android notification reaches SherlockOS, no application
filtered by default, with a mute per application as KDE Connect has**; and **the phone's battery,
with its charging state, goes to the desktop's shared « Batteries » surface**, not to a drawing
of its own.

### What was compared

Read in their sources and documentation (December 2026; `docs/android.md` keeps the details and
the links):

| | Notifications, reply | SMS history, send | Calls | Files | Clipboard | Media | Battery | Ring | Remote input | Open |
| --- | --- | --- | --- | --- | --- | --- | --- | --- | --- | --- |
| Microsoft Phone Link (Link to Windows) | yes | yes | yes, with sound | photos, drag and drop | Samsung and Honor only | no | yes | 2026 flyout | app mirroring, select makers | no |
| Samsung Flow | yes | no | no | yes | yes | no | no | no | no | no, Windows and Galaxy only |
| KDE Connect (kdeconnectd), GSConnect, Valent | yes, with reply and actions | yes, whole history | ringing, mute, no answering | yes | yes | both ways | yes, charging | yes | touchpad, keyboard | yes, GPL; Android application free |
| Quick Share for Windows (Google) | | | | yes, both ways | | | | | | no; Wi-Fi and Bluetooth required |
| rquickshare, Packet (Quick Share) | | | | yes, Wi-Fi LAN only | | | | | | yes, GPL; `rqs_lib` git only |
| NearDrop (macOS) | | | | yes, Wi-Fi LAN | | | | | | yes, Unlicense; `PROTOCOL.md` |

KDE Connect is the only open way to most of the list. Its phone side is the KDE Connect
application, free on F-Droid and Google Play. Its protocol is documented
(`kdeconnect-meta/protocol.md`), at version 8 on both the desktop (26.12) and Android (1.37.6);
the desktop refuses version 7 since 26.12.

### KDE Connect's protocol, version 8, as read

- **Discovery**: a UDP broadcast on port 1716 (`deviceId`, `protocolVersion`, `tcpPort`), and
  mDNS `_kdeconnect._udp` (TXT `id`, `protocol`). The device that hears one opens TCP to the
  announced port (1716 to 1764).
- **Link**: the opener sends a hello in clear (`deviceId`, `protocolVersion`, `targetDeviceId`,
  `targetProtocolVersion`) and is **TLS's server**; the acceptor is TLS's client. Both show a
  self-signed certificate whose common name is the device id; a paired device's must be the one
  pinned at the pairing, a new one is taken on first use. Inside TLS both send their whole
  identity (name, type, the packets they send and receive); id and protocol must not change.
- **Pairing**: `{"pair":true,"timestamp":T}`, refused 30 minutes off the clock, answered within
  30 s by `{"pair":true}` or `{"pair":false}`. Both screens show eight characters: the SHA-256 of
  both public keys (`SubjectPublicKeyInfo`, the larger first) and of T, in capitals. Android's
  own test vectors pass on our implementation.
- **Packets**: one JSON object a line; 32 MiB at most on a paired link, 64 KiB before.
  **Payloads** (files, icons): the sender listens on 1739 to 1764 and is TLS's server.
- Android pins **TLS 1.2**; its new keys are ECDSA P-384 signed with SHA-512, older ones RSA
  2048. The phone's packets this work uses: `notification` (with `.request`, `.reply`,
  `.action`), `sms.*`, `telephony` (ringing, talking, missed; no answering),
  `clipboard`, `share.request`, `mpris`, `battery`, `findmyphone.request`, `mousepad.request`,
  `runcommand`, `ping`, `connectivity_report`, `contacts.*`.

## Decision

### KDE Connect's protocol, implemented in Rust, in a session service of ours

**Not kdeconnectd, not Valent.** kdeconnectd brings Qt 6 and about twenty KDE Frameworks
(KIO, Kirigami, KNotifications, KStatusNotifierItem…), shows its own notifications, pairing
dialogs, tray icon and application, and its D-Bus interface is internal, not a stable API: we
would hide most of it and follow its changes blind. Valent is in alpha (1.0.0.alpha.49, its API
marked unstable), on GTK 4, libadwaita, libpeas, evolution-data-server and tinysparql, and its
bus interface is GTK's actions and menus, made for its own window. Either would be a second
desktop's stack beside ours, for a protocol of a few dozen JSON packets.

**What we write instead** is small and follows how the earbuds were done (ADR 0073: AirPods'
protocol in Rust, bounded, tested on recorded frames):

- **`kdeconnect`** (crate `desktop/kdeconnect`, lot AN-02): packets, the hello and the identity,
  the computer's certificate, TLS with the peer checked by its pin, links both ways, the pairing
  and its verification key, payloads, the UDP hellos. Standard library threads, no async
  runtime; rustls on aws-lc-rs, the TLS sherlockd already ships (ADR 0075), with TLS 1.2 kept for
  Android; rcgen for the certificate. Every read bounded, every packet checked; nothing but the
  pairing is done with a device not paired.
- **`sherlockos-android`** (crate `desktop/android-link`, lot AN-03): the session service. It
  listens, announces, links, pairs, keeps the keys, and serves `org.sherlockos.Android1` on the
  session bus. Each part of the phone (notifications, messages, battery…) is a module of it, a
  lot each. Started by the session like `sherlockos-earbuds`.
- **Security**: the computer's key and certificate, and each paired phone's pinned certificate,
  are kept in the **Secret Service keyring** (the attribute `xdg:schema`
  `org.sherlockos.Android`), never in a file; while the keyring is locked, the service waits and
  pairs nothing. A link whose certificate is not the pinned one ends during the handshake.
  Everything the phone sends is untrusted: lengths bounded, names cleaned of control and
  direction characters, text escaped before any markup, nothing opened or run by itself.
- **Kept on the computer, and little**: notifications live as the desktop's notifications;
  messages and conversations are in the service's memory (as ADR 0078's MAP), asked again of the
  phone when wanted. Nothing of the phone is sent elsewhere.

### Ports and networks

The image has no firewall, so no zone exists. The service opens only KDE Connect's ports: UDP
1716 and the first free TCP port of 1716 to 1764 while it runs, and a port of 1739 to 1764 for
the time of one file. **Trusted networks**: it announces itself, answers hellos, and accepts a
device **not paired** only on a network NetworkManager calls private: a wired connection, or a
Wi-Fi with a password. On an open Wi-Fi (a coffee shop's, a station's) it stays silent and accepts only
paired phones, which prove themselves by their pinned certificate. A firewall added later lets
these ports in only in its trusted zone, and the lot that adds it says so.

### One phone experience: the iPhone's, with another backend

ADR 0078 builds `sherlockos-phone` (`org.sherlockos.Phone1`), « Téléphone » and Control Room
› « Téléphone ». An Android phone appears in **the same** application and pages, as another
backend; there is no second application.

- **Notifications** (AN-04): every notification the phone sends (`kdeconnect.notification`)
  becomes a desktop notification, its application's name and the phone's as its origin;
  « Répondre » when the phone gives a reply id (sent back as `notification.reply`), the phone's
  actions as buttons, closed on the computer when dismissed on the phone and the other way
  round. **No application filtered by default**; Control Room lists the applications seen, each
  with « Muet », kept in `phone.conf` as the iPhone's `muted` (Android's entries by application
  name, the only name KDE Connect gives). A notification already shown by ADR 0078's
  Bluetooth path for the same message is not shown twice.
- **Messages** (AN-08): the whole SMS and MMS history (`sms.request_conversations`,
  `sms.request_conversation`), sending (`sms.request`), in « Téléphone » once PL-07 is on
  `main`; the Bluetooth path's limits do not apply to an Android phone with KDE Connect.
- **Calls** (AN-09): KDE Connect says a call rings, is answered or missed, and can mute the
  ringer; it cannot answer. Answering, hanging up and the sound stay HFP's (ADR 0078); KDE
  Connect adds the caller's name and « Couper la sonnerie ».
- **The battery** (AN-06): the level and whether it charges (`kdeconnect.battery`) fed into the
  shared « Batteries » surface once it lands.
- The rest, each a lot: the clipboard both ways (AN-07, on by default for paired phones, a
  switch); files sent and received (AN-10); the phone's music and the computer's both ways
  through MPRIS (AN-07); « Faire sonner » (AN-06); the phone as touchpad and keyboard, and the
  commands the phone may run (AN-11, the commands listed by the user only).
- Addendum (AN-11, December 2026): the phone's touchpad and keyboard go through the compositor,
  never uinput: `sherlock_remote_input_v1` on the shell socket, its checks in the compositor
  (nothing while locked or while the consent window shows, the session's keys refused, bounded
  steps, a short list of keys); see `docs/compositor.md`. The commands are listed in
  `phone-commands.conf`, none by default, run by their name only.

### Pairing, in Control Room › « Téléphone »

The « Téléphone » page of ADR 0078 (PL-08) gets an Android branch rather than a page of its own
(AN-05): « Android » beside « iPhone » in its set-up. The steps, in French: install KDE Connect
on the phone (a QR code to its F-Droid and Google Play pages), open it on the same Wi-Fi, choose
this computer or « Associer » here; both screens show the same eight characters, « Accepter ».
The phones heard nearby are listed with their names; « Ajouter par adresse IP » when the network
blocks broadcasts. A paired phone shows its state, its parts with their switches, « Faire
sonner », « Oublier ce téléphone ». Pairing requests from a phone come as a sheet with the
eight characters. If PL-08 is not on `main` when AN-05 starts, the page starts with the
Android branch and PL-08 adds the iPhone's.

### Quick Share: implemented in Rust, beside AirDrop in the same surfaces

Quick Share (formerly Nearby Share) sends files between Android phones and computers.
**rquickshare's `rqs_lib` is not used**: it is not published (git only), runs on tokio's
multi-threaded runtime, needs a fork of `mdns-sd` from git, and its maintainer has been
inactive since mid-2025. The protocol is documented by NearDrop's `PROTOCOL.md` (Unlicense) and
its messages by Google's protocol buffers (Apache-2.0): we write it (crate `desktop/quick-share`,
AN-12) with `prost`'s derive on hand-written messages (no `protoc` at build time), the UKEY2
handshake and the secure channel on RustCrypto's crates the workspace already builds (P-256,
HKDF, AES-CBC, HMAC), `mdns-sd` (no runtime) for the service `_FC9F5ED42C8A._tcp`.

- **Receiving** (AN-13) follows AirDrop's model (ADR 0072): never a permanent listener; the same
  « Recevoir » of the control centre opens a window during which the computer is visible to
  everyone on the network; each request shows the sender, the files and its four-digit code
  before « Accepter » or « Refuser »; files go to « Téléchargements ». The window advertises over
  BLE (service `FE2C`) through BlueZ so that phones look for it: a few minutes of advertising,
  never more.
- **Sending** (AN-14): the same picker as AirDrop's (`sherlockos-share`, Evidence's menu, the
  launcher, the Dock) lists Android devices beside Apple ones; « Envoyer à un appareil… ».
- **Samsung**: Galaxy phones send to the computer when « Partage rapide » is visible to
  « Tout le monde » on the same Wi-Fi; sending **to** a Galaxy fails often in every open
  implementation (Packet issue 103), and Samsung's own path for computers is a QR code
  (`https://quickshare.google/qrcode#key=…`), which AN-15 adds after the rest works.
- Only Wi-Fi LAN: no Wi-Fi Direct, no hotspot. Both on the same network.

### Samsung, and what is not possible

Open and reliable: KDE Connect on every Galaxy phone (with KDE Connect excluded from One UI's
« Applications en veille », which the set-up says), Quick Share as above, Galaxy Buds through
Fast Pair (ADR 0073, EB-08), and the phone's screen on the computer through `scrcpy` over USB or
Wi-Fi with the developer options (AN-16, a choice the user makes). **Not possible**: Samsung
Flow (proprietary, Windows and Galaxy only), Link to Windows and its app mirroring (Microsoft's
and the makers', closed), DeX for PC (discontinued by Samsung), Samsung Notes and Samsung
Cloud, Google's cross-device services (Google accounts and Android 17 devices only). The
documentation says so where a user would look for them.

### The names

« Android » and « Samsung » are their owners' trademarks; the feature is named for the user's
phone (« Téléphone », « Appareils Android ») and KDE Connect is named as the application to
install. « Quick Share » is named only to say what is compatible, as « AirDrop » is in ADR 0072.

## Consequences

- Lots, each with its tests and its documentation, in this order: AN-02 the library; AN-03 the
  service with its discovery, links, pairing and keyring; AN-04 notifications; AN-05 pairing in
  Control Room; AN-06 battery, ringing the phone, its signal; AN-07 clipboard and media; AN-08
  messages; AN-09 calls; AN-10 files over KDE Connect; AN-11 remote input and commands; AN-12 to
  AN-15 Quick Share; AN-16 Samsung's extras and the owner's test plan.
- AN-08 and AN-09 plug into « Téléphone » once PL-04, PL-06 and PL-07 are on `main`; until
  then they build their protocol side and wait.
- New crates: `rcgen` (MIT or Apache-2.0); later `prost` and `mdns-sd` (Apache-2.0 or MIT).
  rustls and aws-lc-rs are already built for sherlockd.
- Nothing can be tested with a phone here: the tests run a fake KDE Connect phone (TLS 1.2, a
  P-384 key, as Android's) and a fake Quick Share peer on the loopback. The owner's test with a
  real Android phone and a Galaxy (`docs/android.md`) measures what the tests cannot.
- A computer that already runs kdeconnectd or GSConnect holds port 1716: the service says so in
  Control Room rather than fighting for it.

## What would change our mind

- KDE Connect's Android application refusing our TLS (a cipher, a key type) in the owner's
  test: the certificate or the configuration changes; if it cannot, kdeconnectd is packaged and
  driven through its bus as the fallback.
- KDE Connect moving to a protocol 9 that breaks version 8.
- A maintained, published, runtime-free Quick Share library appearing: ours goes.
- A firewall in the image: the ports above, its trusted zone only.
