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

## Privacy

- The conversations, the calls and the contacts are kept **in memory only**, by the session
  service, and gone at the end of the session, with « Tout effacer » or when the phone is
  forgotten.
- A message or a phone book read from the iPhone passes through a file of
  `$XDG_RUNTIME_DIR/sherlockos-phone` (0700, in memory), removed as soon as it is read.
- Everything the iPhone sends is bounded and checked before it is shown (ADR 0078, « What never
  happens »).
