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

## Privacy

- The conversations, the calls and the contacts are kept **in memory only**, by the session
  service, and gone at the end of the session, with « Tout effacer » or when the phone is
  forgotten.
- A message or a phone book read from the iPhone passes through a file of
  `$XDG_RUNTIME_DIR/sherlockos-phone` (0700, in memory), removed as soon as it is read.
- Everything the iPhone sends is bounded and checked before it is shown (ADR 0078, « What never
  happens »).
