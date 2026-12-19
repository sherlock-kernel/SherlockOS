# Portal backend: screen sharing (lot D-28d) and open and save dialogs (lot D-75)

`sherlock-portal` serves two portals: screen sharing, below, and the open and save dialogs,
drawn by Evidence (see "Open and save dialogs", at the end). The other portals go to the
backends named in `sherlockos-portals.conf`: GTK's for most of them.

Discord (Vesktop), Chrome (Meet), Firefox and Teams share a screen or a window through
`xdg-desktop-portal`. In the SherlockOS session its `ScreenCast` portal goes to our own backend,
`sherlock-portal` (crate `desktop/portal`, ADR 0028): it asks the user what to share in our
picker, captures it from the compositor and pushes the frames into PipeWire, whose node the
frontend hands to the application.

```
application ──D-Bus──▶ xdg-desktop-portal ──D-Bus──▶ sherlock-portal ──spawns──▶ sherlock-portal --pick
     ▲                                                   │  ▲                      (the picker)
     └──────────── PipeWire node ◀── frames ─────────────┘  └── shell socket: ext-image-copy-capture
```

## Pieces

| File | What it does |
| --- | --- |
| `screencast.rs` | `org.freedesktop.impl.portal.ScreenCast` version 5 and its sessions (`org.freedesktop.impl.portal.Session`); `org.sherlockos.ScreenShare1` for the bar |
| `picker.rs` | The request written to the picker and its answer, bounded and checked |
| `chooser.rs` | The picker's window (`sherlock-portal --pick`) |
| `capture.rs` | The capture client on the compositor's shell socket: screens, windows, frames |
| `pipewire.rs` | A PipeWire video source, `libpipewire-0.3.so.0` loaded at run time |
| `pod.rs` | The SPA pods of the format and of the buffers, written by hand |
| `files.rs` | `org.freedesktop.impl.portal.FileChooser`: the options read into a request for `evidence --choose`, its answer turned into results, `Close`, GTK's backend when Evidence cannot start |
| `access.rs` | `org.freedesktop.impl.portal.Access`: the question written to the access sheet and its answer, `Close`, GTK's backend when the sheet cannot show (lot UX-07a) |
| `account.rs` | `org.freedesktop.impl.portal.Account`: who the user is, read from AccountsService, told once the access sheet said yes; GTK's backend when the sheet cannot show or the user cannot be read (lot UX-07b) |
| `opener.rs` | `org.freedesktop.impl.portal.AppChooser`: « Ouvrir avec », the applications named and pictured from their desktop entries, chosen in the access sheet; GTK's backend when the sheet cannot show or none of them is installed (lot UX-07c) |
| `asker.rs` | The access sheet (`sherlock-portal --ask`) |
| `session/` | `sherlockos.portal` and the D-Bus service file |

## The calls

- **`CreateSession`** puts a `Session` object at the path the frontend gives; `Close` on it,
  or the application leaving (the frontend closes the session then), stops its shares.
- **`SelectSources`** keeps what the application asks for: screens (`MONITOR`) and windows
  (`WINDOW`) only, there is no virtual screen; one source or several (`multiple`); the cursor
  hidden or drawn into the frames (`cursor_mode`: `HIDDEN` or `EMBEDDED`; `METADATA` is not
  offered and counts as drawn). `persist_mode` and `restore_data` are read: see « Se souvenir
  de ce choix » under "Remote desktop".
- **`Start`** lists the screens and the windows from the compositor, starts the picker and
  waits for the user, off the bus's thread. Cancelled: answer 1. Chosen: one PipeWire stream per
  source, each answered with its node, `source_type` and `size`. A picker that cannot show or
  ends in failure (a panic included) fails the request at once: answer 2, and the log says why
  (`screen share: the picker failed (…)`, after the picker's own line).

## Capture and PipeWire

- **Access.** The compositor offers the capture protocols to the program `sherlock-portal` alone
  (ADR 0028, `docs/compositor.md`, "Screen capture"); the picker is the same program.
- **Frames.** Each share has a thread and a connection of its own: a capture session on its
  source (`paint_cursors` if the cursor is wanted), a `xrgb8888` buffer in a memfd, then one
  frame after another, each copied into a PipeWire buffer. The compositor gives a frame when the
  source shows a new picture, at most once per vertical blank: a still screen sends nothing. The
  thread waits 100 ms at most at a time, so a stop is seen at once. A source that changes size
  gives new constraints: a new buffer, and the format is offered again to PipeWire. A source
  gone (`stopped`), or PipeWire that stops reading, ends the share; within a second the session
  ends (`reap`), the frontend tells the application, and the bar's indicator goes.
- **PipeWire.** A `Video/Source` node that drives its graph (`PW_STREAM_FLAG_DRIVER`), in its own
  thread loop. It offers raw video in `BGRx` (blue first, as `xrgb8888`), at the source's size,
  a variable rate up to 60 frames per second; the buffers are 2 to 8 in shared memory that
  PipeWire allocates and maps (`MemFd` or `MemPtr`). A frame is dropped when the application
  holds every buffer. The library is loaded with `dlopen` (ADR 0028, amended): nothing to build
  against, no headers, no `bindgen`; without PipeWire, `Start` fails and nothing else does.
- **Bounds.** Sizes beyond 16384 pixels a side are refused; the picker's answer is read up to
  4 KiB and must name sources offered; the request's fields are cut at 512 characters, without
  tabs nor line ends.

## The picker

`sherlock-portal --pick` reads the request on its standard input and writes the numbers of the
sources chosen on its standard output, nothing to cancel. Its window covers the screen as a
layer-shell overlay with the keyboard: a veil, and in the middle a glass panel. Its glass asks the
compositor for the blur behind it (lot UI-12).

The picker takes the theme and the Accessibility settings of the appearance file when it
opens (`chooser::apply_theme`; the settings since lot UX-03: under « Réduire les
animations » its panel is there at once). It lives for one question, so it does not follow
the file.

The picker opens its window on the compositor's shell socket (`shell_protocol::connect`), the
only one that offers `zwlr_layer_shell_v1` (lot D-46, ADR 0021), as the bar and the launcher do:
the portal, started by the bus, and so the picker keep the session's `WAYLAND_DISPLAY`, the
ordinary socket. It checks the layer shell is there before drawing anything; without it, it
ends with `picker: the compositor offers no zwlr_layer_shell_v1 …` and status 1. Before lot
Q-233 it asked the ordinary socket and the runtime panicked (« We need layershell here »): no
application could share anything.

- The title says who asks: « Que veux-tu partager avec Discord ? » (the last part of the
  `app_id`; « cette application » without one, as for an X11 application).
- « Écran » and « Fenêtre », a segmented control when both may be shared (Tab goes from one to
  the other); the screens first.
- A grid of tiles, each with its thumbnail (taken at start, side by side, 1.5 s at most; a tile
  whose picture came late shows without it), the screen's description or the window's title
  ending with « … » when long, and the screen's name or the window's application below. The
  chosen tile has the ring of the chosen wallpaper in Control Room; hover and press veil it.
  The grid takes as many columns as fit (`sherlock_ui::screen_share::columns`) and scrolls past
  86 % of the screen's height.
- « Annuler » and « Partager », disabled until something is chosen. A single screen is chosen
  already. Enter shares, Escape or a click beside the panel cancels, the arrows move the choice.
- It grows from 0.92 and fades in on the panels' spring, and shrinks and fades out the same way
  before it answers.

Seen in the nested compositor (software rendering, so the glass is opaque), Discord asking:
screens and windows on a screen of 1280 × 800, then windows only on a screen of 640 × 800 at
scale 1.5, with Evidence's window as thumbnail.

![The picker, screens](../desktop/portal/screenshots/picker-screens.png)

![The picker, windows](../desktop/portal/screenshots/picker-windows.png)

## Remote desktop: AnyDesk, RustDesk (lot RD-01)

`org.freedesktop.impl.portal.RemoteDesktop` (`remote.rs`): an application the user lets
control the desktop sees the screen through a screen share of the same session and drives the
pointer and the keyboard. AnyDesk 8 (Flatpak `com.anydesk.Anydesk`), RustDesk and Chrome Remote
Desktop ask for it; before this lot the portal had none, GTK's backend has none either, and
they could only show the screen.

What GNOME and KDE do, and what we kept:

| | GNOME (mutter, xdg-desktop-portal-gnome) | KDE (KWin, xdg-desktop-portal-kde) | SherlockOS |
| --- | --- | --- | --- |
| Asking | The screen chooser, with « Allow Remote Interaction » | A dialog « Remote control requested », the devices listed | The picker, with « Laisser AnyDesk contrôler la souris et le clavier », on by default; without a screen, « AnyDesk veut contrôler cet ordinateur » and « Autoriser » |
| Remembering | `persist_mode` honored without a box | « Allow restoring on future sessions » | « Se souvenir de ce choix », checked, shown when the application asks |
| Input | mutter's own D-Bus API, then EIS (libei, `ConnectToEIS`, GNOME 46) | KWin's fake input protocol, then EIS (Plasma 6.1) | `sherlock_remote_input_v1` version 2 on the compositor's shell socket; no EIS yet |
| Shown while active | The screen-sharing indicator | The same | « Arrêter le partage » in the bar, which ends the session |

The calls:

- **`CreateSession`** opens a session of the same kind as the screen shares (`Close`, the
  indicator), asking for the keyboard and the pointer until `SelectDevices` says otherwise.
- **`SelectDevices`** keeps the devices asked among `KEYBOARD` (1) and `POINTER` (2); a touch
  screen (4) is not offered (`AvailableDeviceTypes` is 3). `persist_mode`, `restore_data`.
- **`ScreenCast.SelectSources`** on the same session selects the screens to show, as for a
  screen share.
- **`Start`** asks in the picker (below), or takes the choice remembered. It answers
  `devices` (those the user let the application drive: 0 when the switch was off),
  `clipboard_enabled` false, `streams` when a screen is shared, and `persist_mode` with
  `restore_data` when the choice is kept. The devices granted open a connection to the
  compositor's `sherlock_remote_input_v1`, version 2; a compositor without it grants none.
- **`NotifyPointerMotion`**, **`NotifyPointerMotionAbsolute`** (the point of a stream of the
  session: the compositor scales it to that screen's, or window's, logical place),
  **`NotifyPointerButton`** (`BTN_LEFT` to `BTN_TASK`), **`NotifyPointerAxis`** (pixels, as
  two fingers), **`NotifyPointerAxisDiscrete`** (wheel steps), **`NotifyKeyboardKeycode`**
  (Linux codes, held until released), **`NotifyKeyboardKeysym`** (the key of the layout in use
  that gives the symbol, with Shift or AltGr when its level asks): sent at once when the
  device was granted, ignored otherwise or once the session is closed. The compositor refuses
  them while the session is locked, on the login screen and under Sherlock's consent window,
  the session's keys (Control + Alt with F1 to F12, Backspace or Delete) and the power keys;
  what the portal holds is released when its session ends (`docs/compositor.md`, « Input from
  a paired phone » and its version 2).
- **`ConnectToEIS`** (version 2 of the interface) is not offered: the interface says version 1,
  and the frontend tells an application that asks; AnyDesk and RustDesk use the `Notify…`
  calls.

**« Se souvenir de ce choix »** (`persist.rs`), for a screen share as for a remote desktop.
When the application asks (`persist_mode` 1 or 2), the picker shows the box, checked; kept, the
answer carries `restore_data`, `("sherlockos", 1, {screens, windows, devices})`, which
`xdg-desktop-portal` stores in its permission store under the application's id and hands back
to that application's next session only. The screens are kept by output name, the windows by
application id, the devices granted. Handed back, it is taken without asking when every screen
and window it names is there again and the devices asked are among those it names; otherwise
the picker asks. Another backend's data, or another version's, is not read. To forget it:
`flatpak permission-remove screencast <app id>` or `remote-desktop`, as on GNOME.


While an application shares, the bar shows « ● Arrêter le partage » before the status pill; one
click stops every share. The portal announces the applications sharing on the session bus
(`org.sherlockos.ScreenShare1` at `/org/sherlockos/ScreenShare`, signal `Changed(as)`, method
`StopAll`, method `Sharing`); the bar listens to that signal and to the portal leaving the
bus, and calls `StopAll` without starting the portal. It grows in and fades in, and out.

## Languages (I-10)

The picker and the bar's « Arrêter le partage » speak the session's language (ADR 0047): the
service calls `sherlock_ui::i18n::init()` and the picker it starts inherits the session's
environment. The texts are `desktop/sherlock-ui/locales/{fr,en}/screen-share.ftl`, the name of
the PipeWire stream (« Partage d'écran », "Screen sharing") included.
`the_picker_speaks_french_and_english_in_both_themes` captures it in both languages and both
themes (`<target>/tmp/portal-i18n-*`).

## Installation

`just install-session` builds `sherlock-portal` and prints where its files go:

- the program in `/usr/local/libexec/sherlockos/`;
- `sherlockos.portal` in `/usr/share/xdg-desktop-portal/portals/`, where `xdg-desktop-portal`
  reads its backends;
  Its `UseIn=SherlockOS` is for older readers of portal files, such as `flatpak-portal`, which
  log an error without it; `sherlockos-portals.conf` is what `xdg-desktop-portal` 1.20 follows
  (lot D-28g).
- the D-Bus service file in `/usr/local/share/dbus-1/services/`, so the bus starts it;
- `sherlockos-portals.conf` gives it `org.freedesktop.impl.portal.ScreenCast`, in the SherlockOS
  session only (`XDG_CURRENT_DESKTOP=SherlockOS`).

PipeWire must run (`pipewire`, `wireplumber`, which `sherlockos-desktop` installs). The session already sets
`XDG_SESSION_TYPE=wayland` and passes `WAYLAND_DISPLAY` to the bus's services.

### What each application needs

- **Firefox** (Wayland): nothing.
- **Chrome and Chromium** (Wayland, or X11 with `XDG_SESSION_TYPE=wayland`): nothing since
  Chrome 110, where `WebRTCPipeWireCapturer` is on by default.
- **Discord, Vesktop and other Electron applications**: under XWayland, Chromium also takes the
  portal when `XDG_SESSION_TYPE=wayland`, which the session sets. If an older Electron shows its
  own list of X11 windows instead, start it with
  `--enable-features=WebRTCPipeWireCapturer`, or on Wayland with `--ozone-platform-hint=auto`
  (Vesktop: its setting « Native Wayland »). Push to talk under XWayland works without the
  portal: the compositor gives the X server the keys Discord needs while another window has the
  keyboard (lot J-16, « Keys for X11 applications » in `docs/compositor.md`).

### When nothing happens (lot D-28f)

An application whose « share the screen » does nothing usually reached no ScreenCast portal:
`xdg-desktop-portal` exports the interface only when a backend in `sherlockos-portals.conf` has a
`.portal` file, and it reads both once, when it starts. The session therefore stops a
`sherlock-portal` left by an earlier session and, on the shared bus, restarts
`xdg-desktop-portal` (`systemctl --user try-restart`) once it has given the bus its environment:
one started by Plasma, or before the session, keeps KDE's or GTK's backends, which cannot capture
here. The backend logs each request (« screen share asked ») and why it failed. To look:

```sh
# 1. The files are there, and the session's name:
ls -l /usr/share/xdg-desktop-portal/portals/sherlockos.portal \
  /usr/local/share/dbus-1/services/org.freedesktop.impl.portal.desktop.sherlockos.service \
  /usr/local/share/sherlockos/xdg-desktop-portal/sherlockos-portals.conf
systemctl --user show-environment | grep -E 'XDG_CURRENT_DESKTOP|WAYLAND_DISPLAY|XDG_DATA_DIRS'
# 2. The frontend offers ScreenCast (prints its version, an error otherwise):
busctl --user get-property org.freedesktop.portal.Desktop /org/freedesktop/portal/desktop \
  org.freedesktop.portal.ScreenCast version
# 3. What the portals said since the last share attempt:
journalctl --user -b -u xdg-desktop-portal --since -10min; journalctl --user -b --since -10min | grep -i -E 'sherlock.portal|screen share'
```

## What an application is allowed (lot UX-07a)

When an application asks for the microphone, the camera, the speakers or the position,
`xdg-desktop-portal` asks its backend the question (`org.freedesktop.impl.portal.Access`,
`AccessDialog`). GTK's backend drew it in a GTK dialog, in its own words. `sherlock-portal`
now serves it with the access sheet, a process of its own (`sherlock-portal --ask`) drawn as
the password sheet is (`docs/auth-agent.md`): a surface of the layer `overlay` that covers the
screen and takes the keyboard (namespace `sherlock-portal-access`), a sheet of glass in its
middle.

![The microphone asked, in the dark theme](../desktop/portal/screenshots/access-dark.png)
![A question in the portal's own words, in the light theme](../desktop/portal/screenshots/access-other-light.png)

- **What is asked** is told from the icon the portal names with its question
  (`sherlock_ui::access::Kind`). For the microphone, the camera, the speakers and the position
  the title and the sentence are ours, in the session's language: « Accès au micro »,
  « Appels demande à utiliser le micro. », with « Refuser » and « Autoriser ». For anything
  else the portal's own title, sentences and labels are shown, on one line each, without
  hidden characters, 300 characters at most.
- **Who asks** is the application's name, from its identifier as the screen picker names it;
  « Une application » when it gives none.
- **Only a click on « Autoriser » allows**, and not at once: the button comes alive 0.6 s after
  the sheet shows (`access::ARMING`, the consent window's delay), since the sheet comes over
  what the user was doing. « Refuser » and Escape answer at once. Enter is no answer unless Tab
  put the focus on a button.
- **The answer** is the word `allow` on the sheet's standard output. Nothing, or anything else,
  is a refusal (answer 1). A sheet that ends in failure allows nothing, whatever it wrote.
- **`Close`** on the request (the application gave up) stops the sheet.

The question is never dropped: a sheet that cannot start or cannot show (no compositor, no
layer shell) hands the call to GTK's backend, which stays installed, and so does a question
with choices to tick, which the sheet does not draw. `sherlockos-portals.conf` names GTK's
backend after ours for this portal, so that `xdg-desktop-portal` takes it by itself on a
system whose `sherlock-portal` does not serve `Access`.

## Who the user is (lot UX-07b)

An application that asks who the user is (a chat program that offers the session's name and
picture for a profile) goes through `org.freedesktop.impl.portal.Account`,
`GetUserInformation`. GTK's backend drew a GTK dialog; `sherlock-portal` now asks in the
access sheet, the same process and the same rules as above.

![The account's information asked, in the dark theme](../desktop/visual-check/references/access-sheet-account-dark.png)

- **What is asked**: « Informations de ton compte », « Appels demande ton nom et ta photo de
  profil. »
- **Who would be told** is on the sheet before anything is told: « Sera partagé : Camille
  Martin (camille) ». It is read from AccountsService (`org.freedesktop.Accounts`, the user of
  this session's number), where Control Room writes the full name and the picture.
- **Why**, when the application gives a reason, in its own words and said as its own, on one
  line, without hidden characters, 300 characters at most.
- **« Refuser » and « Partager »**, ours whatever labels come with the call. As for every
  question of the sheet, only a click on « Partager » tells, 0.6 s after the sheet shows at
  the earliest; Escape refuses.
- **The answer** holds `id` (the login name), `name` (the full name, or the login name when
  the account has none) and `image`, the `file://` address of the picture, only when its file
  is there. Refused, closed or failed, the answer holds nothing.
- The name and the picture are told as they are: the sheet does not let them be changed for
  one application, which GTK's dialog did.

A sheet that cannot show, and a user that cannot be read (no AccountsService), hand the call
to GTK's backend, named second for this portal in `sherlockos-portals.conf`.

## « Ouvrir avec » (lot UX-07c)

An application that opens a file or a link through the portal (`OpenURI`; every Flatpak
application does) lets `xdg-desktop-portal` pick the application. When several can take it
and none has been chosen often enough, the frontend asks its backend
(`org.freedesktop.impl.portal.AppChooser`, `ChooseApplication`). GTK's backend drew a GTK
dialog; `sherlock-portal` now asks in the access sheet, with a list.

![« Ouvrir avec », in the dark theme](../desktop/visual-check/references/access-sheet-open-dark.png)

- **What is opened** is named: « Choisis l'application qui ouvre « rapport.pdf ». » A link
  shows its scheme and its host (`https://example.org`), never its whole address, which can
  hold what should not be read over a shoulder; a file its name, never its folder.
- **The applications** are the ones the frontend offers, in its order, each with its icon and
  its name in the user's language, read from the desktop entries and the icon themes of the
  session. One the machine has no entry for is left out. Six rows show; a longer list
  scrolls, 48 at most.
- **The last choice** for this kind of file is the chosen row when the sheet shows.
- **Choosing**: a click on a row, or the arrows (the list follows). « Ouvrir » and Enter open
  with the chosen row, 0.6 s after the sheet shows at the earliest, as every answer of the
  sheet; « Annuler » and Escape open nothing. Enter still answers no permission.
- **The answer** is the id of an application of the list, and nothing else: the sheet's word
  is checked against what was offered.

The sheet keeps the list it was started with: an application installed while it shows
(`UpdateChoices`) is in the next one. A sheet that cannot show, and a list of which nothing
is installed here, hand the call to GTK's backend, named second for this portal in
`sherlockos-portals.conf`.

Left to GTK's backend, as before: printing. Screenshots are still served by nobody, and a
share is not remembered. They are the next parts of lot UX-07.

## Tests

- `access.rs`: a question reads back on one line each, without what hides, bounded; only the
  sheet's own word allows; a sheet that fails or cannot start is an error, never an allowance.
- `asker.rs`: what we know is asked in our words and the rest in the portal's; allowing waits
  for the sheet to have been seen, refusing never does, Enter is no answer; the captures
  `access-sheet-*`, written in the target's `tmp` folder; the two of the account's question
  are compared, the others are not (the pictures of lot UX-07a above are two of them).
- `tests/access.rs`: `sherlock-portal`'s `Access` on a private bus, with a script in the place
  of the sheet: the question reaches it whole and its word allows; `Close` stops it; a sheet
  that cannot show, and a question with choices, go to another backend whose answer is the
  answer; without one the call fails.
- `account.rs`: who is told as the sheet names it, the three fields of the answer, a file's
  address. `tests/account.rs`: `Account` on a private bus with a stand-in for AccountsService
  and a script in the place of the sheet: the user is told only once the sheet said its
  word, with the picture's address; an account without a full name or a picture tells what
  it has; a user that cannot be read and a sheet that cannot show go to another backend;
  without one the call fails and tells nothing. `asker.rs`: the account's question in our
  words, in both languages; its captures `access-sheet-account-*` are compared
  (`desktop/visual-check/references`).
- `opener.rs`: the applications in the portal's order, what is not installed left out, the
  list bounded; what is opened named by a file's name or a link's host, never its whole
  address. `tests/opener.rs`: `AppChooser` on a private bus with fictitious applications and
  a script in the place of the sheet: the choice is the sheet's word and one of the list
  (the word of a permission, an application that was not offered, two words choose
  nothing); a sheet that cannot show and a list of which nothing is installed go to another
  backend, the second without the sheet being started; without one the call fails.
  `asker.rs`: the list with the last choice chosen, a click and the arrows, « Ouvrir » and
  Enter after the delay, the word that names the application; captures `access-sheet-open-*`,
  compared. `access.rs`: the list reads back in its order and is bounded.
- `pod.rs`: the format laid out word by word as SPA writes it; the buffers padded to 8 bytes.
- `picker.rs`: a request reads back without tabs nor line ends; the answer chooses among what
  is offered, one unless several are allowed; a picker that fails fails the request, one that
  answers nothing cancels it.
- `tests/picker.rs`: the real `sherlock-portal --pick` against the compositor without a screen,
  with the session's ordinary socket in `WAYLAND_DISPLAY`: its surface shows on the overlay;
  without a shell socket it ends in failure, says why, and does not panic (lot Q-233).
- `screencast.rs`: the options keep what can be shared; a stream says its kind and size.
- `chooser.rs`: screens first and windows after Tab; one choice or several, the arrows; sharing
  needs a choice; labels; thumbnails shrunk into RGBA. Lot RD-01: a remote desktop's switch
  on by default and its box checked, each answered only when on, a screen share never
  answering them, the control alone allowed by « Autoriser » and nothing on Escape; the French
  texts, captures `portal-remote-desktop` and `portal-remote-control`.
- `picker.rs` (lot RD-01): the devices, the box and the control alone read back; the answer's
  `control`, `remember` and `allow` count only when asked, a control alone never with a source.
- `persist.rs`: what is remembered reads back as `(suv)`, as the frontend hands it in the
  options; another backend's or version's is not read; every screen and window must be there
  again; nothing is answered unless asked for and chosen.
- `remote.rs`: the devices asked are those we have; nothing driven without the device
  granted. `tests/remote_desktop.rs`: `RemoteDesktop` and `ScreenCast` on a private bus, a
  script in the place of the picker and a recorder in the place of the compositor, as
  AnyDesk calls them: cancelled or the control refused, nothing driven; allowed and
  remembered, the picker asked the devices without a screen, `devices`, `persist_mode`,
  `restore_data` answered, the indicator lists the application, each `Notify…` reaches the
  input in order and a button no mouse has nor a stream not shared does not; closed, the
  indicator goes and nothing is driven; remembered, a later session is not asked; the
  keyboard alone granted, the pointer drives nothing; more devices than remembered, asked
  again; `SelectSources` on a remote desktop's session.
- `files.rs`: the options of each method become the picker's request (what each method takes,
  the filter in use added to the list when missing, the names of `SaveFiles`); the answer
  becomes the results (`uris` as many as asked, the choices asked only, `writable`); a picker
  that fails fails, one that answers nothing cancels, one that failed once shown cancels.
- `tests/file_chooser.rs`: `sherlock-portal`'s `FileChooser` on a private bus, with a fake
  picker: `OpenFile` answered with its files, a picker closed with nothing cancels and `Close`
  on the request stops it, a picker that cannot start hands the call to another backend.
- Not tested in CI: PipeWire itself (no daemon there) and the bus with `xdg-desktop-portal`;
  see the pull requests for the trial on the machine.

## Open and save dialogs (lots D-55, D-75)

**Which dialog.** Evidence's (lot D-75). `sherlockos-portals.conf` gives
`org.freedesktop.impl.portal.FileChooser` to `sherlock-portal` (`files.rs`), which starts
`evidence --choose` (beside it in `/usr/lib/sherlockos`, else in the `PATH`) for each call,
writes the request on its standard input and reads the answer on its standard output
(`desktop/file-chooser`; the window itself is described in `docs/evidence.md`, « File picker of
the portal »). `OpenFile`, `SaveFile` and `SaveFiles` are served, with their options:

| Option | What the picker does with it |
| --- | --- |
| `accept_label`, the title | The button's label, its mnemonic (`_`) taken out; the window's title |
| `multiple`, `directory` (`OpenFile`) | Several files; a folder instead of files |
| `filters`, `current_filter` | « Type : », globs whatever their case and MIME types with their parents; the filter in use added to the list when the application left it out, as GTK does |
| `choices` | A list, or a check box when it has no options; the values chosen come back in `choices` |
| `current_folder`, `current_name`, `current_file` | Where it opens; the name proposed (`SaveFile`); the file saved again, selected (`SaveFile`) |
| `files` (`SaveFiles`) | The names to save under in the folder chosen, a free name (`name (2).ext`) for each name taken |
| `modal` | True unless the application says otherwise: its window does not take the keyboard while the picker is open, a click on it or on its dock icon brings the picker forward (lot Q-316) |

The parent window (`wayland:<handle>`) is imported with xdg-foreign: the compositor (which
offers `zxdg_exporter_v2` and `zxdg_importer_v2` since lot D-75) opens the picker centered over
the application's window, on its workspace. The answer is `uris` (`file://` paths of the host),
`choices`, `current_filter` and `writable`: false when « Ouvrir en lecture seule » is checked,
the check box GTK's backend leaves in English, here in French.

**Whose window the picker is (lot Q-316).** The picker is a window of Evidence's process, and
the dock found it by its process: an Evidence icon of its own came beside Firefox's for its
file dialog. It now belongs to the application that asked, as a sheet belongs to its window on
macOS (`beginSheet`, attached to the window's title bar, the window inert under it) and a
common dialog to its owner on Windows (`hwndOwner` of `GetOpenFileName` or
`IFileDialog::Show`: no taskbar button of its own, always above its owner, minimized with it,
the owner disabled while it is open). The compositor gives the picker an owner
(`compositor::foreign`, `docs/compositor.md`), found from what the portal knows:

| What the application gives | How the owner is found |
| --- | --- |
| `wayland:<handle>` (Firefox, Zen, Chromium and Electron under Wayland, GTK 4, Qt 6) | Evidence imports the handle with `zxdg_importer_v2` and sets its window's parent |
| `x11:<xid>` (Chromium, Electron, a Qt 5 or GTK 3 program under XWayland) | The backend claims the picker's process on the shell socket (`sherlock_dialog_owner_v1`, `portal::owner`); the compositor finds the X11 window of that XID |
| Nothing (`""`): a Flatpak that gives no parent, a program of Wine or Proton, a script | The same claim: the most recently active window of the calling process (the peer of the D-Bus connection that made the request, read from the request's handle, `/request/1_42/…` for `:1.42`), else of the app id the frontend gave (a Flatpak's, its connection being its D-Bus proxy's), else the window that was active when the dialog was asked for |

The claim lasts as long as the picker runs, and only covers the windows of its process that
show after it. GTK's backend, when it takes the call, is claimed the same way for the call's
length: its dialog too belongs to the application when GTK cannot import the parent (an `x11:`
handle under Wayland). In the dock and App Expose (Ctrl + Down) the picker is a window of its
owner's application: no icon of its own, its preview with the application's windows, the
application's dot lit. It opens centered over its owner, stays above it, minimizes and changes
workspace with it, comes back with it from the dock, and closes when its owner's window closes
(the frontend's `Close` then ends the call). A modal picker (`modal`, the default) keeps the
keyboard from its owner.

The other dialogs of the backend never had an icon: the screen-share picker (`--pick`), the
access sheet and « Ouvrir avec » (`--ask`), who the user is, and the password sheets of polkit
and of the keyring (`sherlockos-auth`, `docs/auth-agent.md`) are anchored surfaces of the
overlay layer, not windows: they cover the screen above the application, the dock and the bar,
and name the application that asked in their text. The `Print` portal is not ours: GTK's
backend draws its dialog, owned as above.

**Sandboxed applications.** The backend answers with paths of the host; the frontend,
`xdg-desktop-portal`, puts each one in the document portal for an application of Flatpak or
Snap (`/run/user/<uid>/doc/...`), writable unless `writable` is false, as a file to create for
the saves, as a folder for `directory`. An application outside a sandbox gets the paths as
they are. The frontend also turns the `current_folder` and `current_file` of a sandboxed
application into paths of the host before the backend sees them.

**Cancelling.** « Annuler », Escape or closing the window: answer 1. The application giving up
(the frontend calls `Close` on the request): the picker is stopped, answer 1.

**GTK's backend stays.** When Evidence cannot start (not installed, no display, a failure
before its window shows), the call goes to `xdg-desktop-portal-gtk` as it came, its request
closed with ours: the user still gets a dialog. The picker writes `shown` once its window is
up; a picker that fails after that cancels instead, so that a second dialog never comes after
the user closed the first. The log says which: `file chooser asked`, `file chooser answered`,
`file chooser: the file picker failed (…)`, `file chooser handed to GTK's backend`. GTK's
backend also keeps the color scheme (`Settings`) and choosing an application (`AppChooser`).

**Every toolkit goes through the portal.** The session exports:

| Toolkit | How it takes the portal |
| --- | --- |
| GTK 3 (`GtkFileChooserNative`), Firefox | `GTK_USE_PORTAL=1`, which the session exports. An application that builds a `GtkFileChooserDialog` itself keeps it |
| GTK 4 (`GtkFileDialog`) | By default, when the portal is there |
| Chromium, Chrome, Electron | By default when the portal offers `FileChooser` in recent versions (balenaEtcher 2.1 does); older ones draw GTK's dialog in their own process, with the session's theme |
| Qt through qt6ct or qt5ct | `standard_dialogs=xdgdesktopportal` in the settings `just install-themes` writes |
| Qt without our themes | `QT_QPA_PLATFORMTHEME=xdgdesktopportal`, unless the user set another platform theme before the session |

**Theme and language.** The backend is started by the bus, not by the session: before lot D-55 it
had neither the session's `DCONF_PROFILE` nor its language, read the user's dconf database (Plasma's
theme, light) and drew a light dialog on a dark desktop. The same backend answers the
`color-scheme` of the `Settings` portal (`org.freedesktop.appearance`), which Electron, Chromium,
Firefox and GTK 4 under Wayland read: they too saw Plasma's. The session now hands the bus
`DCONF_PROFILE` (when our themes are installed) and `LANG`, `LANGUAGE` and the `LC_*` it set, and
restarts `xdg-desktop-portal-gtk.service` with `xdg-desktop-portal.service`, so that a backend left by
an earlier session is not kept. `toolkit-theme follow` writes `gtk-theme` and `color-scheme` in
that database: the dialog follows dark and light, and the portal signals the change to
applications. On the shared bus, the session takes `DCONF_PROFILE` back from systemd's environment
when it ends; Plasma's services started meanwhile on that bus read the session's database too.

**Strings left in English.** In GTK's dialog, now the fallback only, « Open files read-only »
is the backend's own choice (`xdg-desktop-portal-gtk` 1.15): its French translation does not have
it, it stays English upstream. « OS Images » and other filter names are the application's
(balenaEtcher's), not ours, in either dialog.

Tests: `cargo test -p portal --test portals_conf` (which backend serves each interface, and
`sherlock-portal` serving each one given to it); `cargo test -p compositor --test session`
(`the_portals_draw_the_dialogs_in_the_theme_and_language_of_the_session`, and Qt's platform theme
left alone when the user set one); `cargo test -p toolkit-theme` (`qt_takes_its_dialogs_from_the_portal`).
`cargo test -p portal files` and `--test file_chooser` (above); `cargo test -p evidence --test
picker` (the real `evidence --choose` against the compositor: a file chosen with the keyboard,
the window closed by the compositor) and `pick` (the scenarios and captures);
`cargo test -p compositor --test foreign` (a dialog of another program's window opens centered
over it, on its workspace; lot Q-316: the picker of an application that exported its window is
told to the shell as that application's window, stays above it, takes the keyboard in its
place, minimizes, comes back and closes with it; without a parent, the claim with the
application's app id gives it to the right window, not to the one in front);
`cargo test -p portal owner` (the caller read from the request's handle);
`cargo test -p dock --test identity` (the picker under its application's icon, one icon holding
both windows). Not checked on a screen: the picker of Chromium under XWayland (`x11:`), of a
Flatpak without parent and of a game of Proton; GTK's dialog drawn dark in the session,
Qt's dialogs through qt6ct (not installed on the machine), and Evidence's picker from Zen,
Firefox or a Flatpak through the real `xdg-desktop-portal` and the document portal.
