# Dynamic lock

The session locks by itself when the user walks away with his phone (ADR 0074). The phone's
presence never unlocks: the password is asked as for any lock.

This page grows with the lots DL-02 to DL-05; until DL-03 is merged, nothing runs.

## The setting

`$XDG_CONFIG_HOME/sherlockos/dynamic-lock.conf` (`desktop_config::dynamic_lock`, lot DL-02),
written by Control Room only; a missing file is off:

```text
enabled = true
phone = 00:11:22:33:44:55
sensitivity = medium
```

`sensitivity` is `low` (the link lost only), `medium` (or a signal at or below −20 dB from the
golden range) or `high` (−10 dB). A wrong line is left out and logged, the rest still counts.

## The crate `desktop/dynamic-lock`

- `presence` (lot DL-02): the state machine of ADR 0074. It has no clock: each call gives the
  time, and the service ticks it every second. It answers with actions (notify, withdraw, lock;
  there is no other) and a state for Control Room (`off`, `no-adapter`, `bluetooth-off`,
  `not-paired`, `forgotten`, `disconnected`, `waiting`, `near`, `weak`, `out-of-range`,
  `leaving`).
- `locker` (lot DL-02): logind's `LockSession` on `$XDG_SESSION_ID`, or on the caller's own
  session without one. Nothing else of logind is called.

## What the user sees

- Control Room › Verrouillage: « Verrouiller quand mon téléphone s'éloigne », the choice of the
  phone among the paired phones, « Sensibilité » (« Basse », « Moyenne », « Haute ») and the
  state of the phone.
- When the phone has left: an urgent notification « Ton téléphone s'est éloigné. », « La
  session se verrouille dans 10 s. », with « Annuler ». Then the ordinary lock screen.

## How it decides

| Step | When |
| --- | --- |
| Armed | the phone was near since the setting was turned on, since the last unlock and since « Annuler » |
| Away | the link lost and not back for 20 s; or, at « Moyenne » and « Haute », every signal read for 20 s at or below the threshold |
| Notification | at once once away, for 10 s; the phone near again or « Annuler » withdraw it |
| Lock | at the end of the 10 s, through logind (`Session.Lock`), then unarmed until the phone is near again |

Never counted: the session locked, the computer's Bluetooth off or missing, the phone
disconnected from this computer by the user, the time around a sleep.

## Control Room (lot DL-04)

The « Verrouillage » page has a card « Verrouillage dynamique » (`pages/lock.rs`,
`src/dynamic_lock.rs`). It shows:

- the switch;
- then, once the switch is on, the phone and « Sensibilité »;
- one line for the service's state, said with the phone's name (« Pixel de Camille est à
  proximité. »);
- the phone's battery, when BlueZ gives one.

Only paired devices that BlueZ classes as phones are offered. When no phone is paired, the card
says « Aucun téléphone appairé. Appaire d'abord ton téléphone dans Bluetooth. » and shows
« Ouvrir Bluetooth ».

## The phone in the desktop (lot DL-05)

- The bar's device list (« Appareils » in the control centre) shows a paired phone with its
  glyph, « Connecté » and its battery when BlueZ gives one (`Battery1`), as for a headset. It
  uses the same `system_services::bluetooth` reading; the earbuds' model (ADR 0073) is for
  earbuds and is not used for a phone.
- Control Room's Bluetooth page adds « Verrouillage dynamique » after the line of the phone that
  the dynamic lock watches: its link is kept on purpose.
- The battery is BlueZ's only. Whether a phone gives it to a computer is not established
  (ADR 0074): it depends on the phone, on its system and on BlueZ. Nothing is made up when
  BlueZ has none: the line says « Connecté » alone. The lock screen shows none.

## Tests

- `tests/presence.rs`, with the clock moved by hand:
  - the 20 s then the 10 s;
  - the phone back in time, and « Annuler »;
  - a weak signal at `medium` and `high`, never at `low`;
  - no loop after an unlock with the phone away;
  - nothing at all while the session is locked, the phone coming and going;
  - the computer's Bluetooth off or missing;
  - the user's « Déconnecter », in either order of BlueZ's signals;
  - a forgotten bond tried again only once paired again;
  - the sleep, turned off and on, a phone never seen.
- `tests/locker.rs`, against a fake logind on a private `dbus-daemon`:
  - `LockSession` with the session's id, or the caller's;
  - the error without logind;
  - the unlocking methods served but never called;
  - a scan of `src/` for anything that could unlock.
- Control Room's `the_dynamic_lock_takes_a_paired_phone` (lot DL-04):
  - only paired phones are offered;
  - the note and « Ouvrir Bluetooth » show when no phone is paired;
  - the file is written;
  - the state, the battery, and the silent service show;
  - the captures `lock-dynamic-*`.
- The bar's `a_phone_shows_its_battery_when_bluez_gives_one` and Control Room's
  `the_bluetooth_page_names_the_phone_the_dynamic_lock_watches` (lot DL-05).

## Manual test (rule 9)

On the reference laptop, with an iPhone, then with an Android phone, each paired from
Control Room › Bluetooth. Note the phone's model, its system's version and the results in the
pull request that changes the thresholds.

1. **Choose the phone.** Control Room › Verrouillage: turn on « Verrouiller quand mon téléphone
   s'éloigne », choose the phone. Expected: the state says « À proximité » within a few seconds;
   the phone shows « Connecté » in the Bluetooth lists; no sound, call or music moves to the
   computer; nothing shows on the phone.
2. **Walk away.** Leave the room with the phone, at « Moyenne ». Expected: the notification
   within about 30 s of the link dropping (at most about a minute after leaving), then the lock.
   Note the time from leaving to the lock, and the signals in the session log
   (`dynamic-lock: signal`) at the desk, at 3 m and at 10 m.
3. **Come back.** Unlock with the password. Expected: the password is asked, the phone near
   changes nothing to it; the state goes back to « À proximité ».
4. **« Annuler ».** Walk away again, come back and click « Annuler » in the notification.
   Expected: no lock; nothing locks again until the phone has been near once more.
5. **An hour at the desk.** Work an hour with the phone in a pocket, then on the desk, then
   behind the screen. Expected: no notification, no lock. Note the phone's battery before and
   after.
6. **Bluetooth off on the computer.** Turn Bluetooth off in the control centre. Expected: no
   lock; the state says « Bluetooth est désactivé ». Turn it back on: « À proximité » again.
7. **Bluetooth off on the phone.** Expected: the notification, then the lock, as in step 2. After
   the unlock, with the phone's Bluetooth still off: no other lock.
8. **Disconnect.** « Déconnecter » the phone in the Bluetooth page. Expected: no lock; the state
   says the phone was disconnected from this computer. « Connecter »: « À proximité » again.
9. **Sleep.** Close the lid with the phone near, leave it 5 minutes, open it. Expected: the
   ordinary lock for the sleep; after the unlock, « À proximité » and no second lock.
10. **Full screen.** Play a video in full screen and walk away. Expected: the notification shows
    over the video, then the lock.
11. **Earbuds.** With earbuds playing music, repeat step 5 for 10 minutes. Expected: no cut in
    the sound.
12. **Battery.** Look at the phone in the control centre's devices and in Control Room ›
    Bluetooth. Note whether a battery level shows, and whether it matches the phone's.
