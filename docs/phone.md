# Phone Link: the iPhone on the desktop

The iPhone paired over Bluetooth shows its notifications on the desktop, its SMS and iMessages
are read and answered in « Téléphone », its calls are taken and made from the computer, with the
names of its contacts (ADR 0078). Nothing is installed on the iPhone: these are the profiles a
car kit uses (ANCS, MAP, HFP, PBAP). This page grows with the lots PL-02 to PL-08; the owner's
test with his iPhone is at its end.

## What iOS gives, and what it does not

| Part | What works | What iOS does not give |
| --- | --- | --- |
| Notifications | Every one that arrives while the iPhone is linked, from every application unless muted in Control Room, with their buttons where the application gives them (« Accepter », « Effacer »…) | Pictures; the notifications already on the iPhone come without a sound |
| Messages | SMS and iMessages received while the iPhone is connected; a reply, sent as the iPhone chooses (iMessage or SMS) | The history; group conversations (a group message arrives as a notification only); photos, videos, voice messages, reactions, read receipts |
| Calls | Incoming calls with « Répondre » and « Refuser », dialling, « Muet », the keypad, the computer's speakers and microphone or the AirPods | Video calls (FaceTime); a call already under way on the iPhone keeps its audio there until « Utiliser l'ordinateur » |
| Battery | The iPhone's level, in the desktop's « Batteries » | Whether it charges |
| Contacts | The names on messages and calls, the dial pad's search | Contacts' pictures; anything written back to the iPhone |

The same limits as Microsoft's Phone Link for iPhone (ADR 0078, « Benchmark »).

## The library (`desktop/phone`, lot PL-02)

Standard library only, no Bluetooth: what the phone sends is read by hand, with bounds, and
given back as plain values. `cargo test -p phone` runs it on frames and files written as an
iPhone writes them (`desktop/phone/tests/fixtures`).

| Module | What it reads or writes | Its bounds |
| --- | --- | --- |
| `ancs` | The Notification Source's 8-byte events (added, modified, removed; flags « silent », « important », « pre-existing », positive and negative action; the category; the UID); the Control Point's commands (a notification's attributes, an application's name, Perform Notification Action); the Data Source's answers, put back together across GATT notifications for one command at a time (`Answers`) | 4 KiB per answer, an answer to another command or to none refused; title and subtitle asked at 128 bytes, the message at 1 KiB, the actions' labels kept at 64 |
| `bmessage` | MAP's bMessage 1.0: the type, the status, the folder, the originator's name and number, the recipients, the text (several `MSG` parts joined); a reply written for `PushMessage` (`TYPE:SMS_GSM`, UTF-8, `LENGTH` counted) | 64 KiB read, 8 KiB of text kept, 8 levels of blocks; a reply of 4 KiB at most, its number checked (`number::dialable`), a line of its text that could end a block indented |
| `vcard` | PBAP's vCards 2.1 and 3.0: `FN`, else `N` as « Given Family », and `TEL`; folded lines, quoted-printable, escapes; nothing else read | 8 MiB, 5 000 contacts, 16 numbers each, 4 KiB per line (a photo's line is skipped) |
| `number` | Numbers compared on their last nine digits (`06 12 34 56 78` is `+33 6 12 34 56 78`), a number made dialable (`+`, digits, `*`, `#`), the book of names by number (`Book`) | 32 characters dialled |
| `text` | A text of the phone before it is shown: invalid UTF-8 replaced, control characters and bidirectional overrides dropped, at most two line breaks in a row, cut with « … »; the markup of the desktop's notifications escaped | Its caller's |

## The service (`sherlockos-phone`, lot PL-03)

A program of the session, started and kept by `sherlockos-session` in the desktop mode, as the
user, without privilege; a second one finds `org.sherlockos.Phone` taken and stops. One loop
(`phone::service`) follows BlueZ's signals on the system bus, the desktop's notifications, the
setting and the readers' requests, with a tick of 250 ms for time and BlueZ's bursts.

**The setting**, `$XDG_CONFIG_HOME/sherlockos/phone.conf` (`desktop_config::phone`), read again
when it changes:

| Key | Default | Meaning |
| --- | --- | --- |
| `phone` | none: the first paired device whose icon is `phone` | The phone, by its Bluetooth address |
| `notifications`, `messages`, `calls`, `contacts` | `true` | Each part on or off |
| `muted` | empty | The iPhone's applications whose notifications are dropped, bundle identifiers, comma-separated |

**Notifications (ANCS).**

1. While notifications are on and no ANCS link is up, an LE advertisement is registered with
   BlueZ (`/org/sherlockos/phone/advertisement`: `peripheral`, the adapter's name,
   `SolicitUUIDs` = ANCS's service), so that the iPhone lists the computer and connects to it
   over BLE; it is withdrawn once BlueZ notifies (`Notifying` true on both sources) or the
   switch is off.
2. The ANCS characteristics of a connected device: the one BlueZ notifies, else one on an LE
   link (`Bearer.LE1.Connected`; over BLE an iPhone may be a device object of its own, at a
   private address), else the phone's own (BlueZ keeps its GATT services from an earlier link,
   even when it is bonded over BR/EDR only). When it is **paired**, `StartNotify` on the Data
   Source, then on the Notification Source, on a thread. BlueZ answers it without an LE link
   and only queues it: the link is **on** only once the characteristics' `Notifying` is true
   (read again on their `PropertiesChanged`). `org.bluez.Error.InProgress` (BlueZ holds the
   ask already) is pending, not a failure. When `Notifying` drops or the LE link comes back,
   asked again. When it is **not paired**, or on an LE link without an LE bond
   (`Bearer.LE1.Bonded` false: BlueZ then pairs the LE bearer), `Device1.Pair` once: the
   session's agent shows the code, nothing pairs without « Confirmer ».
3. Each event (`phone::center`): its attributes asked, then its application's name once per
   application, one command at a time, an answer given up after 2 s. Every application is
   shown, none filtered; a muted one is dropped and listed (`Apps`). Pre-existing ones show
   without sound and at low urgency; an incoming call is urgent and stays after a button.
4. The desktop's notification: the application's name as the sender, the title as the summary
   (the application's name without one), the subtitle and the message as the body (markup
   escaped), the iPhone's icon (`phone`), the actions' labels as buttons `positive` and
   `negative`, which send Perform Notification Action. Removed on the iPhone, closed on the
   desktop; at most 64 open, the oldest closed first.

**`org.sherlockos.Phone1`** at `/org/sherlockos/Phone` on the session bus:

| Member | What |
| --- | --- |
| `Phone`, `Address`, `Connected` | The phone's name, address, whether it is linked |
| `Notifications` | `off`, `waiting` (no ANCS link yet), `pairing`, `classic` (bonded and connected over BR/EDR only: no LE link, no ANCS), `allow` (LE link up, BlueZ not notifying: the iPhone's « Partager les notifications système »), `on` (BlueZ notifies), `unavailable` (no adapter) |
| `Battery` | BlueZ's `Battery1` of the phone (or of its BLE device), 0 to 100; -1 unknown |
| `Apps()` | The iPhone's applications seen since the session began: bundle identifier and name, by name |
| `ClearAll()` | « Tout effacer »: the phone's notifications closed, everything the service holds forgotten |
| `Changed` | A signal: something changed, read again |

**Tests** (`cargo test -p phone`), on a private bus of their own (`tests/common`): a fake BlueZ
(an adapter and its advertising manager, the iPhone's device and battery, its ANCS service whose
Control Point answers on the Data Source in parts of 20 bytes, as an iPhone with a small MTU),
and a fake notification daemon. The advertisement registered with its solicitation, the
subscriptions in Apple's order, a message shown with its button, the button sent back, a muted
application listed and not shown, a removal closing, « Tout effacer »; an unpaired iPhone asked
to pair once and not listened to; nothing advertised nor listened to with notifications off.

## Messages (MAP through obexd, lot PL-04)

1. While the phone is connected, paired and messages are on, a MAP session with it, on a
   thread: `org.bluez.obex.Client1.CreateSession(address, {Target: map})`, then
   `SetFolder("telecom/msg")`. obexd registers for the phone's events itself. Failed, it is
   tried again after 15 s; the phone gone, the session is removed.
2. A message obexd announces under the session (`InterfacesAdded`, `Message1`) in a folder of
   `inbox` or `sent` is fetched with `Get` into a new file of
   `$XDG_RUNTIME_DIR/sherlockos-phone` (0700; emptied when the service starts); when its
   transfer is `complete`, the file is read (64 KiB at most) and removed at once, then parsed
   (`bmessage`) and filed in its conversation (`messages`), with the computer's time.
3. **Shown**: a message of the inbox gets a notification, « Messages », the correspondent's
   name or number, the text, « Répondre ». With the desktop's daemon (`inline-reply`, lot
   AN-04b), « Répondre » opens a field in the bubble and the text typed is sent as `Send` would
   send it; a click on the bubble starts « Téléphone » on the conversation
   (`sherlockos-phone-app --conversation <key>`, beside the session's programs). Under a daemon
   without it, « Répondre » starts « Téléphone » instead. While ANCS is up, the iPhone's own
   notification of Messages is the one shown, with the same « Répondre » added before its
   buttons (its conversation found by its title; not found, « Téléphone » opens on the list);
   MAP's is then not shown, so nothing comes twice. A message of `sent` (typed on the iPhone) is filed as sent, without a notification.
4. **A reply** (`Send(number, text)`, checked at once: a number that can be written to, a text of
   1 byte to 4 KiB): filed « sending », its bMessage written to a file of the runtime folder
   (0600), pushed with `PushMessage(file, "outbox", {Charset: utf8})`, the file removed when the
   transfer ends; « sent » or « failed », and `Retry(id)` sends a failed one again.

**Kept in memory only** (`messages::Store`): 200 messages per conversation, 2 000 in all, 500
conversations, the oldest dropped; filed by number compared on its last nine digits, so that a
reply and the answer to it meet. `ClearAll` empties it and closes its notifications.

`org.sherlockos.Phone1` gains:

| Member | What |
| --- | --- |
| `Messages` | `off`, `waiting` (no MAP session yet), `on`, `unavailable` (no runtime folder or no adapter) |
| `Conversations()` | The most recent first: key, number, title (the contact's name or the number), last time (seconds since the epoch), last text, whether it went out, unread count |
| `MessagesOf(key)` | The oldest first: id, time, whether it went out, text, status (`received`, `sending`, `sent`, `failed`) |
| `Send(number, text)` | A reply through the phone; `InvalidArgs` when it cannot be written |
| `Retry(id)`, `MarkRead(key)` | A failed reply sent again; a conversation read |

**Tests**: `tests/messages.rs` (the store: filed by number, bounded, cleaned) and `tests/map.rs`
on a private bus with a fake obexd (sessions, new messages, transfers that end 50 ms after they
start, pushes that can fail): a message fetched, shown with « Répondre », its file removed;
« Répondre » starting a fake « Téléphone » with the conversation's key; a reply pushed to the
outbox then sent; a refused one failed then sent again; a message typed on the iPhone filed as
sent; a reply typed in the bubble pushed to the outbox (lot AN-04b); « Tout effacer ».

## Contacts (PBAP through obexd, lot PL-05)

1. Once per connection of the phone (paired, connected, contacts on), on a thread:
   `CreateSession(address, {Target: pbap})`, `Select("int", "pb")`, then
   `PullAll(file, {Format: vcard30, Fields: [VERSION, FN, N, TEL]})`: names and numbers only.
2. When the transfer is `complete`, the file (8 MiB at most) is read and removed at once, the
   session removed, the vCards parsed (`vcard`, 5 000 contacts at most) **into memory only**.
   The conversations take their names (`messages::Store::name_with`), and so will the calls.
3. Failed, it is tried again after 60 s. obexd's `Forbidden` (« Synchroniser les contacts »
   off in the iPhone's Bluetooth settings for this computer) makes the state `refused`, which
   Control Room explains (lot PL-08).
4. The switch off, or « Tout effacer », forgets them; they come back at the next connection.

`org.sherlockos.Phone1` gains `Contacts` (`off`, `waiting`, `on`, `refused`, `unavailable`),
`ContactsCount`, `SearchContacts(query)` (name holding the query, case ignored, or number holding
its digits, by name, at most 50 lines of name and number), `ListContacts()` (every contact, by name:
its name, numbers and e-mail addresses, `a(sasas)`, for « Contacts »' whole list) and
`ContactName(number)`. The cards' `FN`, `N`, `TEL` and `EMAIL` are read, nothing else.

**Tests**: `tests/map.rs`, `contacts_are_read_once_named_and_forgotten`: the book pulled once,
its file and session removed, the search by name and by digits, a number named in another form,
« Tout effacer » forgetting them without reading them again.

## Calls (HFP through PipeWire, lot PL-06)

PipeWire's Bluetooth backend plays HFP's hands-free role for the phone (`hfp_hf`, on by
default) and publishes its calls on the session bus, `org.pipewire.Telephony`: one
`AudioGateway1` per phone at `/org/pipewire/Telephony/agN`, each an object manager of its
`Call1` objects (`LineIdentification`, `Name`, `State`). The call's audio is a PipeWire stream of
the « Communication » role, which WirePlumber routes to the default output and input: the
laptop's speakers and microphone, or the AirPods when they are connected. No oFono, no BlueZ
change.

1. The service reads PipeWire's gateways and calls (`telephony::look`) at start, at each of its
   signals (objects added or removed, properties, the name's owner) and when the phone comes or
   goes, and keeps the gateway whose `Address` is the phone's.
2. **A call rings** (`incoming` or `waiting`): a critical, resident notification, « Téléphone »,
   the contact's name (PBAP), else the phone's, else the number, else « Numéro masqué »,
   « Appel entrant » and the number, « Répondre » and « Refuser ». `Call1.Answer` or
   `Call1.Hangup`; once answered, « Téléphone » opens on the call
   (`sherlockos-phone-app --call`). The call no longer ringing, the notification closes.
3. **With ANCS up**, the iPhone's own notification of the call rings instead (unless its calls'
   app is muted), so it does not come twice; its « Accepter » and « Refuser » go through
   PipeWire while it has the call, so that the audio comes to the computer, and through ANCS
   otherwise.
4. **From « Téléphone »**: `Dial(number)` (checked: `+`, digits, `*`, `#`), `Answer(call)`,
   `Hangup(call)`, `HangupAll()`, `SendTones(tones)` (the keypad, at most 32 of `0`–`9`, `*`,
   `#`), `SetMuted(bool)` (`wpctl set-mute @DEFAULT_AUDIO_SOURCE@`, given back when the last
   call ends), `MoveAudioHere()` (the transport's `Activate`, when the iPhone kept the audio).
5. `Phone1` gains `Calls` (`off`, `waiting`: no hands-free link with the phone yet, `on`,
   `unavailable`: no PipeWire telephony), `CallList()` (path, number, title, state), `Muted`,
   `AudioHere`.

**Tests**: `tests/calls.rs` against a fake of PipeWire's telephony (a gateway with the fake
iPhone's address, calls that ring, are answered, hung up, dialled) and a fake `wpctl`: a call
rings with its buttons, is answered from the notification and opens the call window, muted,
its tones sent, its audio brought here, hung up with the microphone given back; a number
dialled, a hidden number refused; with ANCS up, one notification for one call and its
« Accepter » through HFP, nothing written to ANCS.

## « Téléphone » (the application, lot PL-07)

`sherlockos-phone-app` (crate `desktop/phone-app`), the desktop entry `phone.desktop` (« Téléphone »,
app id `phone`), in `sherlockos-shell` with a link in `/usr/bin`. A window of its own, as the Lab's
(an `xdg_toplevel` with its title bar), at Phone Link's level: everything is on and shown, nothing
to set. **It keeps nothing**: it reads `org.sherlockos.Phone1` whole when it starts and at each
`Changed` (and when the service's name changes owner), off the interface thread, and asks the
service for everything it does.

| Part | What it shows and does |
| --- | --- |
| The column | The phone's card: its name and « Connecté » or « Non connecté » (its battery is the desktop's « Batteries », lot PL-09); « Messages » with the unread count, « Appels » with the calls under way, « Contacts » with their count (Ctrl + 1 to 3); « Réglages du téléphone » at the foot, Control Room's page |
| « Messages » | The conversations, the most recent first: avatar, name or number, the last text on one line (« Toi : » before a reply), its time (the hour today, « Hier », the weekday this week, the date before), the unread count; « Nouveau message » (Ctrl + N). A conversation: its bubbles (received on the left, sent on the right with « Envoi… », « Envoyé » or « Échec » and « Réessayer », `Retry`), a time over the messages after a quarter of an hour without one, « Appeler », the reply field and « Envoyer » (`Send`). Opened, it is marked read (`MarkRead`); a message arriving while it is on screen too. « Nouveau message »: « À » searches the contacts (`SearchContacts`) or takes a number typed; once sent, its conversation opens when the service files it |
| iOS' limits | Said where they matter, in the words of the table above: over the list (« Seuls les messages reçus pendant que l'iPhone est connecté s'affichent. »), in full when no conversation is open (no history, no group conversation, no photo, video or voice message), at the top of a conversation, under « Nouveau message » (one recipient; iMessage or SMS is the iPhone's choice) |
| « Appels » | The keypad: the number, the contacts it matches from two digits, the twelve keys with their letters, « Appeler » (`Dial`); under it, « Pas d'historique d'appels : iOS ne le partage pas avec l'ordinateur. ». The call under way replaces it: the name, the number, its state (« Appel… », « Sonnerie… », the duration once active, « En attente »), « Muet » (`SetMuted`), « Clavier » (`SendTones`, a key at a time), « Audio sur l'ordinateur » while the iPhone keeps it (`MoveAudioHere`), « Raccrocher » (`Hangup`); a call that rings: « Répondre » and « Refuser » (`Answer`, `Hangup`); a second call below the first |
| A call elsewhere | Over « Messages » and « Contacts », a strip: « Répondre » and « Refuser » while it rings, « Afficher l'appel » and « Raccrocher » once under way |
| « Contacts » | As the iPhone's Contacts and Phone Link's « Contacts »: the whole list at once (`ListContacts`, read again whenever `ContactsCount` changes), by name under its section letter, a round avatar with the initials, an index of the letters on the right that jumps to one; the search above it filters the list as it is typed (name, number by its digits, e-mail). On the right, the contact chosen (the first by default): its large avatar, its name, « Appeler » and « Message » for its first number, then every number with « Appeler » (`Dial`) and « Message » (its conversation, or a new message to it, `Send`) and every e-mail address; « read from the phone at each connection and kept in memory only » said under the list. The Android phone's contacts are shown the same |
| States | Each said with what to do, never an empty list: the service not answering; no iPhone chosen; the iPhone not connected (the conversations of the session stay shown, sending and calls wait, a line says so); a part `off`, `unavailable`, `refused` (« Synchroniser les contacts ») or `waiting` (« Afficher les notifications » for messages). Where the answer is in the settings, « Ouvrir les réglages du téléphone » runs `control-room --page phone` (the page is lot PL-08) |

**The Android phone** (lot AN-08, `docs/android.md`). The window reads `org.sherlockos.Android1`
too: its phone, the one KDE Connect holds, is a second card in the column under the iPhone's, and
a click shows it; alone, it is the only card. Its « Messages » are the phone's SMS and MMS with
their history and groups, a photo's thumbnail in its bubble with « Enregistrer » (into
« Téléchargements »), a group without « Appeler »; its « Contacts » are the phone's; iOS' limits
are not said. Its « Appels » are HFP's when the same phone is paired over Bluetooth too (then it
is one card, named as both name it), else they say to pair it over Bluetooth. Its conversations'
keys start with `android:`, so `--conversation` shows the right phone.
Its calls (lot AN-09): the phone's call that rings, as KDE Connect says it, shows as a call of the
window with « Couper la sonnerie » and is answered on the phone (or by HFP's « Répondre » when HFP
has it too, then one call named as the phone names it); « Appels » lists the calls since the phone
was linked, « Manqué », « Reçu » or « Émis », beside the keypad.

**Arguments.** `--conversation <key>` opens a conversation (the service's « Répondre »),
`--messages` the conversations, `--call` the call (a call answered from its notification). One
window at a time: the first owns `org.sherlockos.PhoneApp` on the session bus; a second one calls
its `org.sherlockos.PhoneApp1.Open(args)` at `/org/sherlockos/PhoneApp` and leaves, and the first
shows what was asked. The toolkit cannot raise its own window yet (no `xdg_activation` from a
toplevel of `iced_exwlshell`): the window changes its page, the compositor keeps the focus where
it is.

**Tests** (`cargo test -p phone-app`): the state without a bus (`src/app/tests.rs`: a reply given
back when refused, nothing sent while the phone is away, a new message's conversation opened once
filed, the keypad's characters, the call shown and its duration, a message on screen marked read
once); `tests/bus.rs` on a private bus against a fake `Phone1`, the buttons pressed in iced's
headless simulator: `--conversation` opening and marking read, a reply sent and a failed one sent
again, a new message to a contact, a number dialled, a call answered from the strip, muted, its
tones, its audio brought here, hung up, a second one declined, the contacts searched, called and
written to, the service away then back through its signals, a second window handing its
arguments to the first. `tests/captures.rs` writes the references `phone-<screen>-<theme>`:
`conversation`, `messages`, `new-message`, `keypad`, `call`, `incoming`, `incoming-strip`,
`contacts`, `not-connected`, and the Android phone's `android-conversation` (an MMS's photo) and
`android-messages` (beside the iPhone's card), `android-calls` (the calls of the session) and
`android-incoming` (its call that rings), dark and light. `tests/bus.rs` against a fake
`Android1` too: the Android phone alone (its history, a photo saved, a reply, a group, its
contacts, « Appels » said), with an iPhone (each card shows its phone, `--conversation` the right
one, the Android phone unpaired), and over Bluetooth too (one card that dials and answers); its
call that rings silenced from the strip and said under way without « Raccrocher », the same call
over HFP answered with the phone's name for the caller.

## Battery (lot PL-09)

The iPhone's level goes to the desktop's « Batteries » (`docs/batteries.md`), with no display of
its own: the service serves `org.sherlockos.BatterySource1` as
`org.sherlockos.BatterySource.PhoneLink` and gives one device, `iphone`, kind `phone`, named as
the phone is, with the phone's Bluetooth address so that it is one entry with BlueZ's view of
it. The level is BlueZ's `Battery1` of the phone while connected (HFP's `battchg` indicator,
which PipeWire's hands-free role reports, in steps of 20 %), else of its LE side, which has an
address of its own (the Battery Service). iOS gives the charging over neither link: it is given
as not charging. The phone away, the list is empty.

**Test**: `tests/service.rs`, `the_iphones_battery_goes_to_the_desktops_batteries`.

## Control Room › « Téléphone » (lot PL-08)

The page has two branches, « iPhone » and « Android », chosen at its top; this section is the
iPhone's, the Android one is in `docs/android.md` (lot AN-05).

The page `phone` of Control Room (`control-room --page phone`; the empty states of
« Téléphone » open it), in « Connexions » after « Bluetooth ». Its code is
`desktop/control-room/src/phone_link.rs` (what it reads and asks) and `src/pages/phone.rs` (the
cards); its texts are the `phone-settings` domain of `sherlock-ui`. While it is open it reads
the paired phones from BlueZ without a scan, as « Verrouillage » does, and the service every
2 s: `GetAll` on `org.sherlockos.Phone1` and `Apps()`, only when the name has an owner (the page
never starts the service).

**Set-up**, while no phone is known or the link is not up: three numbered steps, each with
« Fait », « À faire » or « En attente ».

1. « Choisis ton iPhone »: the menu of the paired phones (`phone` in `phone.conf`); without a
   choice, the one the service took, else the first paired phone. Without a paired phone, a
   note; « Ouvrir Bluetooth » always leads to the pairing.
2. « Autorise cet ordinateur sur l'iPhone »: « Réglages › Bluetooth », the info button beside
   the computer's name (its host name, which BlueZ gives the adapter), « Afficher les
   notifications » and « Synchroniser les contacts », and the question iOS asks once at the first
   connection. Done once `Notifications` is `on` and `Contacts` is not `refused`.
3. « Connexion »: whether the iPhone is connected, then a row per part, its state in words and
   its switch. When the service does not answer, the step says so.

**Linked**: the iPhone (its menu and « Connecté par Bluetooth »), « Ouvrir Téléphone » (runs
`sherlockos-phone-app`, from `$SHERLOCKOS_BIN` when it is there), then « Fonctions »: a row per
part, the state in words and the switch.

| State | Said |
| --- | --- |
| switch off | « Désactivé. » |
| `waiting` | « En attente de l'iPhone. » |
| `pairing` | « Confirme le code affiché sur l'iPhone et sur l'ordinateur. » |
| `on` | « Actif. »; contacts: « Actif. 312 contacts lus sur l'iPhone. » |
| `unavailable` | « Indisponible. Cet ordinateur n'a pas d'adaptateur Bluetooth en marche. »; calls: « Indisponible. PipeWire ne prend pas en charge les appels Bluetooth sur cet ordinateur. » |
| `refused` (contacts) | « Refusé par l'iPhone. Active « Synchroniser les contacts » dans ses réglages Bluetooth. » |
| `classic` (notifications) | « Pas encore reçues : l'iPhone n'est appairé qu'en Bluetooth classique […] » and the steps on the iPhone: forget this computer, tap it in « Autres appareils », confirm the code, turn on « Partager les notifications système » |
| `allow` (notifications) | « Relié à l'iPhone, qui n'envoie pas encore ses notifications. […] active « Partager les notifications système ». » |

**Applications de l'iPhone**: every application the service saw (`Apps()`), by name, and those
muted in `phone.conf` it has not seen this session, so that they can be unmuted; each with
« Muet », which writes `muted`. Every one is shown and none is muted by default.

**« Données de l'iPhone » › « Tout effacer »** asks first (« Effacer », « Annuler »), as Control Room
does before forgetting a device or a network, then calls `ClearAll()`: the messages, the
contacts and the notifications the service keeps in memory. Nothing is erased on the iPhone; the
contacts come back at the next connection, the messages do not.

**Limites d'iOS**: the lines of the table at the top of this page. The iPhone's battery is not
on this page: it goes to the desktop's « Batteries » (lot PL-09).

The switches write `phone.conf` as every other file of Control Room (`settings_files::File::Phone`,
only the keys that change, the rest of the file kept); the service reads it again when it
changes. The search finds « iPhone », « Notifications de l'iPhone », « Messages de l'iPhone »,
« Appels de l'iPhone », « Contacts de l'iPhone », « Applications de l'iPhone » and « Données de
l'iPhone ».

**Tests** (`cargo test -p control-room phone`): `scenarios/phone.rs` drives the page without a
paired phone (the way to Bluetooth), with an iPhone paired and not linked (the steps), then
linked (the parts in words, an application muted, a part switched off, the contacts refused),
and checks `phone.conf`; on a private bus with a fake `org.sherlockos.Phone1`, the service read,
said absent before it runs, and « Tout effacer » asked, cancelled, then called once.
`settings-files` writes and reads back `phone.conf`. Captures, in CI's `screenshots-diff`
artifact and as references: `control-room-phone-setup-tall-dark`,
`control-room-phone-tall-dark`, `control-room-phone-tall-light`,
`control-room-phone-muted-tall-dark`, `control-room-phone-contacts-refused-tall-dark`.

![« Téléphone », the set-up](../desktop/visual-check/references/control-room-phone-setup-tall-dark.png)
![« Téléphone », linked, an application muted](../desktop/visual-check/references/control-room-phone-muted-tall-dark.png)

## Privacy

- The conversations, the calls and the contacts are kept **in memory only**, by the session
  service, and gone at the end of the session, with « Tout effacer » or when the phone is
  forgotten.
- A message or a phone book read from the iPhone passes through a file of
  `$XDG_RUNTIME_DIR/sherlockos-phone` (0700, in memory), removed as soon as it is read.
- Everything the iPhone sends is bounded and checked before it is shown (ADR 0078, « What never
  happens »).

## Test with the iPhone

The owner's test, on his laptop (MediaTek MT7921 for Wi-Fi and Bluetooth) with his iPhone, on a
system updated with every lot of Phone Link. Note for each step what happened and how long it
took; keep the log of the session (below) when something fails.

**Before**: the iPhone unlocked, near the computer, its Bluetooth on. On the computer,
`bluetoothctl show` gives a controller that is `Powered: yes`.

1. **Pair.** Control Room › Bluetooth: the iPhone is found (its name), « Appairer »; the same
   code shows on the iPhone and in the session's sheet: « Jumeler » on the iPhone,
   « Confirmer » on the computer. The iPhone is listed as paired and connected.
2. **Choose it.** Control Room › « Téléphone »: step 1 lists the iPhone in its menu and says
   « Fait »; `phone.conf` holds `phone = <its address>` once it is chosen
   (`cat ~/.config/sherlockos/phone.conf`).
3. **The iPhone's switches.** On the iPhone, « Réglages › Bluetooth », the info button beside
   the computer's name: turn on « Afficher les notifications » and « Synchroniser les
   contacts ». At the first connection iOS asks to allow the notifications: « Autoriser ».
   The page goes to the linked view within a few seconds; « Notifications », « Messages »,
   « Appels » and « Contacts » say « Actif. » (the contacts with their count).
4. **A notification.** Have a notification sent to the iPhone (a message in WhatsApp, an
   invitation in Calendrier). It shows on the desktop with the application's name, its title,
   its text and its buttons; a button (« Effacer », « Accepter ») acts on the iPhone. Removed on
   the iPhone, it closes on the desktop.
5. **A muted application.** Control Room › « Téléphone » › « Applications de l'iPhone »: that
   application is listed; « Muet » on. A new notification of it does not show on the desktop;
   another application's does. « Muet » off again: it shows again.
6. **An SMS or an iMessage.** Have one sent to the iPhone: a notification « Messages » with
   « Répondre »; « Répondre » opens « Téléphone » on the conversation, the sender named by the
   contacts. Answer from the computer: the answer is « Envoyé » and arrives on the other phone.
7. **A call received.** Call the iPhone: the notification « Appel entrant » rings with
   « Répondre » and « Refuser ». « Répondre »: the call window opens, the voice is in the
   computer's speakers (or the AirPods) and the microphone is the computer's; « Muet » mutes it
   for the other side; « Raccrocher » ends it on both.
8. **A call placed.** In « Téléphone », dial a number (or search a contact): the iPhone calls
   it, the audio is on the computer; hang up from the computer.
9. **A contact's name.** A message or a call from a number in the iPhone's contacts shows the
   contact's name, not the number.
10. **« Tout effacer ».** Control Room › « Téléphone » › « Données de l'iPhone » › « Tout effacer », then
    « Effacer »: the conversations of « Téléphone » are empty, the phone's notifications are
    closed, « Contacts » counts again at the next connection. Nothing changed on the iPhone.

**When something fails**:

| Look at | Command |
| --- | --- |
| The service's log (its standard error, kept with the session's) | `grep -iE 'phone' ~/.local/state/sherlockos/session.log \| tail -50`, or `tail -f ~/.local/state/sherlockos/session.log` while trying |
| What the service says | `busctl --user introspect org.sherlockos.Phone /org/sherlockos/Phone` (the parts' states, `Connected`, `Apps()`) |
| The service runs | `pgrep -a sherlockos-phone` (the session starts it again when it stops) |
| PipeWire's telephony, for the calls | `busctl --user tree org.pipewire.Telephony` (a gateway `/org/pipewire/Telephony/agN` for the iPhone, its calls under it) |
| obexd, for messages and contacts | `pacman -Q bluez-obex`, and `busctl --user list \| grep org.bluez.obex` (activatable, or running once asked) |
| BlueZ's view of the iPhone | `bluetoothctl info <address>` (`Paired`, `Connected`, its profiles; `LE.*` lines only once bonded over LE) |
| ANCS really notified | `busctl --system get-property org.bluez <char path> org.bluez.GattCharacteristic1 Notifying` |
| The setting | `cat ~/.config/sherlockos/phone.conf` |

« Contacts » saying « Refusé par l'iPhone » means step 3's « Synchroniser les contacts » is off
on the iPhone; « Appels » saying « Indisponible » means PipeWire gives no telephony (no
gateway in the tree above); « Notifications » staying « En attente de l'iPhone » after the
pairing means the iPhone has not connected over BLE yet: turn the iPhone's Bluetooth off and
on, then reopen the page.
