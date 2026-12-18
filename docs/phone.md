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
   over BLE; it is withdrawn once the link is up or the switch is off.
2. The ANCS characteristics of a connected device (the phone's own, else any connected one:
   over BLE an iPhone may be a device object of its own): when it is **paired**, `StartNotify`
   on the Data Source, then on the Notification Source, on a thread (the first may wait for
   the pairing the user confirms). When it is **not paired**, `Device1.Pair` once: the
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
| `Notifications` | `off`, `waiting` (no ANCS link yet), `pairing`, `on`, `unavailable` (no adapter) |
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

## Privacy

- The conversations, the calls and the contacts are kept **in memory only**, by the session
  service, and gone at the end of the session, with « Tout effacer » or when the phone is
  forgotten.
- A message or a phone book read from the iPhone passes through a file of
  `$XDG_RUNTIME_DIR/sherlockos-phone` (0700, in memory), removed as soon as it is read.
- Everything the iPhone sends is bounded and checked before it is shown (ADR 0078, « What never
  happens »).
