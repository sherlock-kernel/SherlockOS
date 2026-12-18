# ADR 0078: Phone Link: an iPhone through Bluetooth's own profiles, nothing installed on it

- Status: proposed
- Date: 2026-12-18
- Lot: PL-01 (the lots PL-02 to PL-08 follow it)

## Context

The owner uses an iPhone with SherlockOS and wants what Microsoft's Phone Link and Intel's
Unison gave Windows: the iPhone's notifications on the desktop, its SMS and iMessages read and
answered, its calls taken and made from the computer, with the names of its contacts, all over
the Bluetooth pairing he already makes. Three rules of the owner are not discussed here:

1. **On by default and visible**: once the iPhone is paired, each part works without a setting;
   a « Téléphone » application of its own, at Phone Link's level, and a guided set-up in Control
   Room.
2. **Private**: messages and contacts are private data. As little as possible kept, on the
   computer only, with « Tout effacer ». Everything the phone sends is untrusted input.
3. **Honest**: what iOS does not give is said in the interface, never hidden behind an empty
   list.

### What iOS gives an accessory without an application

Apple lets no application read other applications' notifications, messages or calls: a
companion application on the iPhone (KDE Connect's, Intel Unison's) cannot do it. What iOS
gives is the set of profiles a car kit uses, over Bluetooth, gated by switches of the device's
line in « Réglages › Bluetooth › (i) »:

| Part | Profile | Transport | iOS' switch | Role of the computer |
| --- | --- | --- | --- | --- |
| Notifications | ANCS (Apple Notification Center Service) | BLE, GATT | « Afficher les notifications » | GATT client (Notification Consumer) |
| Messages | MAP 1.x (Message Access Profile), MNS for the new ones | BR/EDR, OBEX | « Afficher les notifications » | MAP client (MCE) |
| Calls | HFP 1.7+ (Hands-Free Profile) | BR/EDR, RFCOMM and SCO | none (the car-kit case) | Hands-Free unit (HF) |
| Contacts | PBAP (Phone Book Access Profile) | BR/EDR, OBEX | « Synchroniser les contacts » | PBAP client (PCE) |

What Microsoft's support pages and the reviews of Phone Link say iOS' MAP gives, and what this
design takes as given until the owner's test says otherwise:

- **Only the messages received while connected**: no history, no older conversation.
- **No group conversation** (a group message arrives as a notification only), **no picture,
  video, voice message, reaction or Memoji**, no read receipt.
- A reply leaves as the iPhone chooses: iMessage or SMS, as from the phone.
- MAP lists no message the phone did not report while connected; ANCS gives the notifications of
  the moment, not their past.

### Benchmark

| | Notifications | Messages | Calls | Contacts | What it needs on the iPhone | Its limits |
| --- | --- | --- | --- | --- | --- | --- |
| **Microsoft Phone Link for iPhone** (Windows 11, since 2023) | ANCS, dismiss only on most | MAP: only while connected, history gone when the link ends, no group, no media | HFP, through the PC's audio | PBAP | « Lien avec Windows » to pair (QR code), then the switches | Windows only; « notification-first »; no photos, no mirroring |
| **Intel Unison** (2022 to 30 June 2025) | ANCS | MAP: no group, no media; threads lost when the session ended | HFP | PBAP | Its application, for photos and files over Wi-Fi | Discontinued on 30 June 2025; Intel Evo PCs first |
| **KDE Connect** (Linux, Windows) | Android only; nothing from an iPhone (iOS forbids it to its application) | Android only (SMS through its application) | Android: shows calls, no audio | Android only | Its iOS application: clipboard, files, remote input, battery | On iPhone, nothing of this request |
| **ancs4linux** (Linux, Python, unmaintained) | ANCS over BlueZ, with actions | none | none | none | Pairing from the iPhone's Bluetooth list | Notifications only; a system service and a group to join |

SherlockOS takes Phone Link's model (the profiles, nothing to install on the iPhone), adds what
Phone Link lacks on Linux (the notifications' positive and negative actions where ANCS gives
them), and keeps its limits in plain words.

### What the computer's stack gives (Arch Linux, December 2026)

Read in the sources and the packages, nothing run on an iPhone yet:

- **BlueZ 5.88** (`bluez`, already in `sherlockos-hardware`): `org.bluez.LEAdvertisingManager1`
  with `SolicitUUIDs` (so that the iPhone offers ANCS to this computer), the GATT client of a
  connected device as `org.bluez.GattService1` and `GattCharacteristic1` objects
  (`StartNotify`, `WriteValue`, the values as `PropertiesChanged`). The session's agent
  (`system_services::bluetooth_agent`, lot UX-06) asks the user for the code of a pairing the
  phone starts, and trusts the device once paired.
- **obexd** (`bluez-obex`, not yet in the lists): `org.bluez.obex` on the session bus, started
  by D-Bus as the user. `Client1.CreateSession(address, {Target: "map" | "pbap"})`;
  `MessageAccess1` (`SetFolder`, `ListMessages`, `UpdateInbox`, `PushMessage`); obexd
  registers for MNS events itself (`set_notification_registration` in `obexd/client/map.c`) and
  publishes each new message as an `org.bluez.obex.Message1` object under the session
  (`InterfacesAdded`), whose `Get` writes the bMessage to a file; `PhonebookAccess1`
  (`Select`, `PullAll`) writes the vCards to a file.
- **PipeWire 1.6** (`spa/plugins/bluez5/telephony.c`): its native backend serves the HFP **HF
  role by default** (`bluez5.roles` holds `hfp_hf`) and, since 1.4, **a telephony service on the
  session bus**, `org.pipewire.Telephony` (`bluez5.telephony-dbus-service`, true by default):
  an `AudioGateway1` per connected phone at `/org/pipewire/Telephony/agN` with `Dial`,
  `HangupAll`, `SendTones`, `SwapCalls`, `HoldAndAnswer`, `ReleaseAndAnswer`,
  `SpeakerVolume` and `MicrophoneVolume`; a `Call1` per call with `Answer`, `Hangup`,
  `LineIdentification`, `Name`, `State` (`dialing`, `alerting`, `incoming`, `waiting`,
  `active`, `held`, `disconnected`), as `ObjectManager` signals. The call's audio: the phone's
  voice is a `Stream/Output/Audio` node with the role `Communication`, the computer's voice a
  stream into the phone, so WirePlumber links them to the default output (the speakers or the
  AirPods) and the default microphone (the computer's, ADR 0073) without any routing of ours.
- **oFono** is not packaged by Arch any more and needs a modem daemon of its own; BlueZ's own
  telephony (`org.bluez.Telephony1`, experimental) is not built in Arch's package and would
  fight PipeWire for the HF profile. PipeWire's service is the one already running.

### ANCS in a few lines (Apple's specification)

The iPhone is the GATT server. Service `7905F431-B5CE-4E99-A40F-4B1E122D00D0`; Notification
Source `9FBF120D-…` (8 bytes per event: event, flags, category, count, the notification's UID),
Control Point `69D1D8F3-…` (commands: Get Notification Attributes, Get App Attributes, Perform
Notification Action), Data Source `22EAC6E9-…` (the answers, possibly over several GATT
notifications). Flags say whether a notification has a positive and a negative action; Get
Notification Attributes gives their labels (« Accepter », « Effacer »…). The characteristics
need an encrypted, bonded link: reading them is what makes the iPhone ask « Demande de
jumelage Bluetooth ».

## Decision

### A session service and an application

- **`sherlockos-phone`** (crate `desktop/phone`, a library and the program), a session service
  started and kept by `sherlockos-session` in the desktop mode like the earbuds' (ADR 0073). It
  runs as the user, without privilege: BlueZ, obexd and PipeWire's telephony are all open to the
  session's user. It publishes **`org.sherlockos.Phone1`** at `/org/sherlockos/Phone` on the
  session bus: the phone, the state of each part, the conversations, the calls, and the methods
  the application and Control Room call (`Send`, `Dial`, `Answer`, `Hangup`, `SetMuted`,
  `ClearAll`…). A second instance finds the name taken and stops.
- **« Téléphone »** (`sherlockos-phone-app`, crate `desktop/phone-app`), the application: the
  conversations and a reply field, the calls and a dial pad, the call window. It keeps nothing:
  it asks the service.
- **Control Room › « Téléphone »**: the guided set-up and the state of each part, the switches,
  « Tout effacer ».

### Which phone

The phone is the one chosen in Control Room (`phone.conf`, `desktop_config::phone`: `phone`, its
Bluetooth address). Without a choice, the first paired device whose BlueZ icon is `phone`, so a
paired iPhone works without a setting. Each part has a switch in `phone.conf`
(`notifications`, `messages`, `calls`, `contacts`), **all on by default**.

### Notifications: ANCS

- While no ANCS link is up and notifications are on, the service registers **an LE
  advertisement** (`peripheral`, the computer's name, `SolicitUUIDs` = ANCS) through BlueZ, so
  that the iPhone lists the computer and connects to it over BLE; it withdraws it once the ANCS
  characteristics of a paired device are reached, and when the switch goes off.
- On the characteristics of a **paired** device: `StartNotify` on Data Source, then on
  Notification Source (Apple's order). For each notification, Get Notification Attributes (application, title 64 bytes, subtitle
  64, message 512, date, the actions' labels) and, once per application, Get App Attributes
  (its display name), then a notification of the desktop: the application's name and « iPhone »
  as its origin, the title, the message, the actions' labels as buttons. Those the iPhone marks
  « pre-existing » (already in its centre when the link comes up) are shown too, without sound
  and at low urgency, so that a reconnection brings them without ringing. A button sends Perform
  Notification Action; a notification removed on the iPhone closes the desktop's.
- **Every notification the iPhone sends reaches the desktop, no application filtered by
  default** (the owner, 18 December). Where another part does better, the notification stays and
  its buttons go there: a notification of Messages (`com.apple.MobileSMS`) gets « Répondre »,
  which opens the conversation in « Téléphone » (MAP's own notification of the same message is
  then not shown, so nothing comes twice); an incoming call's « Accepter » and « Refuser »
  answer and refuse through HFP while its link is up, so the call's audio comes to the computer
  (HFP's own incoming-call notification is then not shown). Without ANCS, MAP and HFP show
  their own.
- **Muted per application**, as Phone Link: Control Room lists the iPhone's applications seen
  (their display names from ANCS) with a switch each; a muted application's notifications are
  dropped by the service. The muted bundle identifiers are kept in `phone.conf` (`muted`), the
  only trace of the phone's applications on the disk; nothing is muted by default.
- **Untrusted input**: every length bounded (an attribute 1 KiB, an answer 4 KiB in all,
  reassembly dropped after 2 s or on a mismatch), UTF-8 checked with replacements, no markup
  passed (the desktop's notifications reduce it to bold and italic anyway, and the service
  escapes `<` and `&`), at most 64 notifications open from the phone.

### Messages: MAP through obexd

- When the phone is connected and messages are on, a MAP session (`CreateSession` with `map`);
  obexd registers for the phone's events. A new message under `telecom/msg/inbox` is fetched
  (`Get` into a file of `$XDG_RUNTIME_DIR/sherlockos-phone`, 0700, read then removed at once),
  parsed as bMessage (bounded: 64 KiB, 8 KiB of text), filed in its conversation (by the
  sender's number, normalised), shown as a notification « Répondre » that opens the
  conversation.
- **A reply**: a bMessage (`TYPE:SMS_GSM`, the recipient's number, UTF-8) written to the same
  folder and pushed with `PushMessage` to `telecom/msg/outbox`; the conversation shows it as
  « Envoi… », then « Envoyé » or « Non envoyé » with « Réessayer ».
- **Kept in memory only**, in the service: the conversations of the session, at most 200
  messages per conversation and 2 000 in all, the oldest dropped. Nothing on the disk; logging
  out, « Tout effacer » or forgetting the phone erases them. This is what Phone Link does
  (« all message history will disappear » when the link ends), one step kinder: a disconnection
  of the phone keeps them until the end of the session.
- The interface says the limits where they matter: the empty state and a line above the
  conversations, « Seuls les messages reçus pendant que l'iPhone est connecté s'affichent.
  Les conversations de groupe, les photos et les vidéos restent sur l'iPhone. »

### Contacts: PBAP through obexd

When the phone is connected and contacts are on, a PBAP session, `Select("int", "pb")`,
`PullAll` (vCard 3.0, fields `FN`, `N`, `TEL`) into a file of the same runtime folder, read and
removed; the call history of the phone is not pulled. **Kept in memory only**: number to name,
at most 5 000 contacts and 8 MiB of vCards, read again at each connection. Names on messages,
calls and the dial pad's search; without contacts, the number.

### Calls: HFP through PipeWire's telephony

- The service follows `org.pipewire.Telephony` (`ObjectManager`) for the phone's audio gateway.
  **An incoming call**: an urgent notification « Appel entrant », the caller's name or number,
  « Répondre » (`Call1.Answer`) and « Refuser » (`Call1.Hangup`). Answered from it or from the
  phone, the application opens on the call window.
- **The call window**: name, number, duration, « Muet », « Clavier » (`SendTones`), « Haut-parleur »
  shows the output used (the computer's or the AirPods'), « Raccrocher »; dialling from the dial
  pad, a contact or a conversation (`AudioGateway1.Dial`).
- **The audio** is PipeWire's and WirePlumber's own routing (above): the default output, the
  computer's microphone (ADR 0073 keeps the AirPods in listening quality). « Muet » mutes the
  call's stream into the phone (`wpctl set-mute`), never the microphone of other applications.
- No oFono, no second HF implementation: if PipeWire's telephony is off on a machine
  (`bluez5.telephony-dbus-service = false`), the calls part says « Appels indisponibles » and
  the rest works.

### The phone's battery

The iPhone's level is BlueZ's `org.bluez.Battery1` on its device: PipeWire's HF role reports
HFP's `battchg` indicator there (0 to 5, so steps of 20 %), and BlueZ's battery plugin the BLE
Battery Service when the iPhone serves it over the ANCS link (to the percent). The service
publishes it on `org.sherlockos.Phone1` (`Battery`) and feeds the desktop's shared « Batteries »
surface, the one every device's battery goes through, with no battery drawing of its own.
Neither source says whether the phone charges: the charging state is « unknown », never
guessed.

### The set-up, in Control Room › « Téléphone »

Steps with their state checked live, each with what to do: 1. « Jumelle ton iPhone » (opens the
Bluetooth page's pairing, or shows the paired phone); 2. on the iPhone, « Réglages › Bluetooth ›
(i) à côté de cet ordinateur »: turn on **« Afficher les notifications »** and **« Synchroniser
les contacts »**; 3. « Autorise les notifications » when the iPhone asks; then a line per part,
« Notifications », « Messages », « Appels », « Contacts », with « Actif », « En attente de
l'iPhone » or what is missing, and its switch; under « Notifications », the iPhone's
applications seen, each with its switch. « Tout effacer » empties the conversations, the
calls and the contacts the service holds, and closes the phone's notifications.

### What never happens

- Nothing is sent to the phone but a user's action (a reply, a call, an action of a
  notification) and the protocol's own requests.
- Nothing of the phone is written to the disk outside `$XDG_RUNTIME_DIR` (a tmpfs, the user's
  only), and a file there lives for the time of one read.
- No other device than the paired phone is served: ANCS from a device that is not paired is
  ignored; obexd sessions go to the chosen phone only.

## Consequences

- `bluez-obex` joins `sherlockos-hardware`'s dependencies (`docs/hardware.md`); no migration:
  the next update installs it, and obexd is started by D-Bus when the service first asks.
- The dynamic lock (ADR 0074) kept the link without a profile so that calls stay on the phone.
  With Phone Link, a paired iPhone connects its profiles: its calls ring on the computer, as
  the owner asks. The calls' switch off stops the service from showing them; PipeWire still
  serves the HF role, as it already did for every phone before this ADR.
- The tests never use the machine's Bluetooth: a private bus with fakes of BlueZ (adapter,
  device, advertising manager, an iPhone's ANCS characteristics), of obexd (MAP and PBAP
  sessions, messages, transfers) and of PipeWire's telephony.
- iOS' behaviour (MAP's event reports, ANCS over a pairing made over BR/EDR first, the
  switches) is expected from the documentation and the reviews, **not measured**: the owner's
  test (`docs/phone.md`) measures it, and the lots change what it contradicts.

## What would change our mind

- iOS refusing ANCS to a computer paired over BR/EDR first: the set-up would pair over BLE
  first, from the iPhone's list, as ancs4linux does.
- MAP's events not reaching obexd from iOS: the messages would come from ANCS's notification
  of Messages (title and text), reply through MAP still.
- PipeWire dropping its telephony service, or a second program on the machine taking the name:
  BlueZ's own telephony interface, once Arch builds it.
- An iOS release that opens message history or group conversations to MAP: shown at once, the
  lines of limits updated.
