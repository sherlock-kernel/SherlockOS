# Dynamic lock

The session locks by itself when the user walks away with his phone (ADR 0074). The phone's
presence never unlocks: the password is asked as for any lock.

This page grows with the lots DL-02 to DL-05.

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
- `radio` (lot DL-03a): the link and the signal, as an ordinary user, with no helper.
  - `Channel` is an L2CAP channel to the phone's SDP (PSM 1). Its security level is « medium »,
    so the kernel authenticates the link with the bond's key. It connects no profile, so calls
    and music stay on the phone.
  - `signal` sends HCI « Read RSSI » on a raw HCI socket bound to the adapter. It takes the
    connection's handle from `HCIGETCONNINFO` and reads the answer through a filter on that one
    command. The kernel's `hci_sec_filter` lets a user send this command.
  - The channel's errors are sorted by the kernel's errors: `EACCES` and `EBADE` mean the bond
    was forgotten; `ENETDOWN` and `ENODEV` mean no adapter; anything else means away.
- `bluez` (lot DL-03a): the adapter and the phone, read with `system_services::bluetooth` at
  each of BlueZ's signals, when BlueZ's name changes hands (it starts or stops), and every 5 s.
  The first read waits until the bus sends both to the watcher (Q-301): a link that ends just
  after the phone was seen is never missed. Also `Device1.Disconnected`'s reason:
  - `Local` while the service held its channel is the user's « Déconnecter »;
  - `Authentication` is a forgotten bond;
  - `Suspend` is the sleep;
  - the rest means away.
- `notice` (lot DL-03a): the urgent notification (`urgency` 2) with « Annuler » (action
  `cancel`). Only a click on its own notification counts; it is withdrawn with
  `CloseNotification`.
- `service` (lot DL-03a): the setting, BlueZ, the channel, the lock mark, the sleep and
  « Annuler » become the presence machine's events. It runs the locker and the notifier, and
  logs the signal whenever it moves by 3 dB (`dynamic-lock: signal -12 dB`). Another phone
  chosen starts everything again.

## The program `sherlockos-dynamic-lock` (lot DL-03b)

`sherlockos-session` starts it with the desktop, as the companion, under `keep`. The game mode
does not start it. It runs as the user, with no privilege, no polkit action and no system unit.
Its threads feed `service::Service`, which decides alone:

- BlueZ's watch;
- the setting file and the lock mark (`$SHERLOCKOS_LOCK_MARK`), read every second;
- logind's `PrepareForSleep`;
- the link kept to the phone: opened while the service wants it, its signal read every 2 s,
  opened again at once when the phone closes it, else every 5 s.

`status` serves its state on the session bus:

- name `org.sherlockos.DynamicLock`, path `/org/sherlockos/DynamicLock`;
- interface `org.sherlockos.DynamicLock1`, property `State` (the keys of `presence`).

A second instance finds the name taken and stops. Its log goes to the session log, at `info`
by default: each move of the signal by 3 dB or more (`dynamic-lock: signal -12 dB`), the
notification and the lock.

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
| Lock | at the end of the 10 s, through logind (`LockSession`), then unarmed until the phone is near again |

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
- `tests/bluez.rs`, against a fake BlueZ on a private bus: the adapter and the phone read, the
  phone connected and gone, the reasons of `Disconnected`.
- `tests/notice.rs`, against a fake notification daemon: urgent, « Annuler » clicked on this
  notification only, the withdrawal.
- `tests/service.rs`, with a fake locker and notifier:
  - the phone gone, then the notification, then the lock;
  - « Annuler »;
  - a forgotten bond;
  - another phone chosen;
  - the session locked.
- `radio`'s unit tests: the HCI command and its answers, built and read by hand.
- `tests/status.rs`: the state read on a private bus, and a second service that stops.
- The compositor's `the_dynamic_lock_starts_with_the_desktop_only`: started with the desktop
  and knowing the lock mark, not with the game mode.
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
   s'éloigne », choose the phone. Expected: the state says « <phone> est à proximité. » within a
   few seconds; the phone shows « Connecté » in the Bluetooth lists; no sound, call or music moves
   to the computer; nothing shows on the phone.
2. **Walk away.** Leave the room with the phone, at « Moyenne ». Expected: the notification within
   about 30 s of the link dropping (at most about a minute after leaving), then the lock. Note the
   time from leaving to the lock, and the signals in the session log (`dynamic-lock: signal`) at
   the desk, at 3 m and at 10 m.
3. **Come back.** Unlock with the password. Expected: the password is asked, the phone near changes
   nothing to it; the state goes back to « <phone> est à proximité. ».
4. **« Annuler ».** Walk away again, come back and click « Annuler » in the notification. Expected:
   no lock; nothing locks again until the phone has been near once more.
5. **An hour at the desk.** Work an hour with the phone in a pocket, then on the desk, then behind
   the screen. Expected: no notification, no lock. Note the phone's battery before and after.
6. **Bluetooth off on the computer.** Turn Bluetooth off in the control centre. Expected: no lock;
   the state says « Bluetooth est désactivé ». Turn it back on: « <phone> est à proximité. » again.
7. **Bluetooth off on the phone.** Expected: the notification, then the lock, as in step 2. After
   the unlock, with the phone's Bluetooth still off: no other lock.
8. **Disconnect.** « Déconnecter » the phone in the Bluetooth page. Expected: no lock; the state
   says the phone was disconnected from this computer. « Connecter »: « <phone> est à proximité. »
   again.
9. **Sleep.** Close the lid with the phone near, leave it 5 minutes, open it. Expected: the
   ordinary lock for the sleep; after the unlock, « <phone> est à proximité. » and no second lock.
10. **Full screen.** Play a video in full screen and walk away. Expected: the notification shows
    over the video, then the lock.
11. **Earbuds.** With earbuds playing music, repeat step 5 for 10 minutes. Expected: no cut in the
    sound.
12. **Battery.** Look at the phone in the control centre's devices and in Control Room › Bluetooth.
    Note whether a battery level shows, and whether it matches the phone's.
