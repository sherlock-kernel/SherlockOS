# Notifications

`desktop/notifications` is the notification daemon of the desktop: the
`org.freedesktop.Notifications` server on the session bus (Desktop Notifications Specification
1.2), and its bubbles, shown top right below the bar with layer-shell (ADR 0005), written with
iced 0.14 and `iced_exwlshell` 0.21.4 like the bar and the dock (`docs/bar.md`). Batch D-23
builds it. The crate, the binary and the layer-shell namespace are all `notifications`. Its
texts stay in French, from `sherlock-ui` (`sherlock_ui::notifications`).

![Two bubbles, the newest on top](../desktop/notifications/screenshots/bubbles.png)

From the headless rendering test (`tests/render.rs`), at scale 2, on the desktop background: a
critical notification with two actions over a normal one whose body has a bold span.

The notification centre of the top bar (batch D-20b) shows that history (see History over
D-Bus).

## Architecture

| Module | Role |
| --- | --- |
| `lib.rs` | The surface (`surface`), iced settings, startup (`run`) |
| `server.rs` | The D-Bus interface, taking the name (`start`) |
| `bring.rs` | A click takes the user to the application: its window through the shell protocol, or the application started (lot Q-286) |
| `origin.rs` | Which application a notification comes from: its name and icon, its desktop entry (lot Q-292) |
| `core.rs` | The state, without D-Bus nor screen: open notifications, which show, timers, Do not disturb, history |
| `model.rs` | A notification read from the arguments of `Notify`, every field bounded: urgency, timeout, icon, actions |
| `picture.rs` | Icon files read by the daemon: regular files only, size and format checked |
| `markup.rs` | The body markup, reduced to bold and italic |
| `layout.rs` | Pure geometry of the stack: places, surface height, input region |
| `app.rs` | The bubbles: iced state, update, view, animations |

`core::Core` is what the future centre and Control Room will talk to: `history()`,
`clear_history()`, `open(id)`, `shown()`, `click(id)`, `invoke(id, key)`, `hold(id, held)`.
The bubbles receive its `Event`s (`Show`, `Close`) and report the clicks back; a test receives
the same events from a channel.

The Do not disturb setting has its own crate, `desktop/notifications-config`, standard library
and `dock-config`'s key file reader only, so that the quick settings panel and Control Room read
and write the same file without pulling iced or zbus.

## The server

| Method or signal | Behavior |
| --- | --- |
| `Notify` | Returns the id. `replaces_id` naming a notification of the same sender (its unique bus name), open or in the history, keeps its id and updates the bubble in place, timer restarted unless the pointer holds it; any other value, another application's id included, gets a new id |
| `CloseNotification` | Closes it and sends `NotificationClosed` with reason 3. An unknown or closed id, or one of another sender, gets the empty error the specification asks for (`org.freedesktop.DBus.Error.Failed`) |
| `GetCapabilities` | `actions`, `body`, `body-markup`, `icon-static`, `inline-reply` |
| `GetServerInformation` | `notifications`, `SherlockOS` (the OS has no name yet), the crate version, `1.2` |
| Signals | Each signal of a notification is addressed to its sender, the unique bus name that called `Notify` (lot Q-286): that application tells its notifications apart by id, and no other program learns which button was pressed or receives an id it could mistake for its own. A monitor (`dbus-monitor`) still sees them. Without a sender (a direct connection), sent to all |
| `NotificationClosed` | Reason 1 when it expires, 2 when the user closes it (click, action), 3 on `CloseNotification`, 4 when the daemon closes it itself (too many waiting, hidden by Do not disturb) |
| `ActionInvoked` | A button, or `default` for a click on the bubble |
| `NotificationReplied` | KDE's extension (lot AN-04b): the text typed in the bubble's reply field, then `NotificationClosed` with reason 2 unless the notification is resident |
| `ActivationToken` | Just before `ActionInvoked` for a click on a bubble: the `xdg-activation-v1` token the compositor gave for that click (lot Q-52), with which the application brings its window forward. From the bar's notification centre too, through `InvokeActivated` (lot Q-52d), with the token of the click in the centre |

**Timeout.** The application's (`expire_timeout` > 0, in ms); 0 means never; -1 takes
`notifications::DEFAULT_TIMEOUT` of sherlock-ui (6 s, a choice of this batch). A critical
notification (`urgency` 2) never expires, whatever the application asks. The timer runs in the
core, on a thread of its own that sleeps until the next deadline (no polling); a bubble only
starts its timer once it shows, and the pointer over it holds the time it has left.

**Urgency.** Low and normal look the same; critical takes a salmon border and shows even in Do
not disturb.

**Actions.** Pairs of key and label. `default` is no button: a click on the bubble invokes it.
The others are buttons, the first one primary (green), as in the board. After an action the
notification closes (reason 2), unless it has the `resident` hint. A click on a bubble without a
default action closes it, and takes the user to the application (below).

## A click takes the user to the application (lot Q-286)

The owner's report: a click on a notification took him neither to the application nor to the
right place in it. What the click did was right by the specification (`ActivationToken`, then
`ActionInvoked` with `default`, then `NotificationClosed` with reason 2), and the compositor
honoured the token (`compositor/tests/shell.rs`, see `docs/compositor.md`, Activation). But
only an application that reads `ActivationToken` and hands it to `xdg_activation_v1.activate`
could come forward: an X11 program, an older toolkit, a portal backend or an application that
ignores the signal asked to come forward without the right, and only got the `attention`
state. And a click on a bubble without a default action only closed it.

Now a click on the bubble (`Core::click_activated`, on a thread of its own, `app.rs`) first
brings the application forward, as GNOME does (`bring.rs`):

- **Which application.** The desktop entry found for the notification (lot Q-292, below: its
  hint, its name, or the process that sent it), else the `desktop-entry` hint
  (`org.mozilla.firefox`, `.desktop` taken off; only letters, digits, `.`, `-`, `_`, 255 bytes
  at most, anything else dropped), else the application name when it is one word (`Firefox`). Its desktop file, found among the
  `applications` folders of the session, adds its `StartupWMClass` and the program of its
  `Exec` (not `env`, `flatpak` nor `sh`).
- **Its window.** The daemon connects to the shell socket (it is a shell program), lists the
  windows with `sherlock_shell_manager_v1`, and picks the application's the way the dock
  matches a window to its icon (`app_id` or X11 class equal to one of the names, ignoring case,
  or the last part of a reverse-DNS name equal to the other, short, one): its active window,
  else the last one shown, else the last one minimized. `sherlock_shell_toplevel_v1.activate`
  raises it, out of its minimized state and on its workspace, with the keyboard, then a
  roundtrip: the compositor did it before the application hears of the click.
- **Then the signals.** An application that uses the token brings forward the window it
  chooses (the message, the tab) with it, after: it has the last word.
- **No window.** With no default action (the click runs nothing of the application's), the
  application starts from its desktop entry, in a scope of its own as the dock starts
  applications (`mime_apps::launch`), with the token of the click (`XDG_ACTIVATION_TOKEN`,
  `DESKTOP_STARTUP_ID`). With one, nothing starts: the application, which is running, answers
  the action.

A button runs the application's action and brings nothing forward: « Marquer comme lu » must
not.

**Portal notifications** (`org.freedesktop.portal.Notification`, Flatpaks that use it). The
session's `sherlockos-portals.conf` gives every portal without a line of its own to GTK's
backend (`default=gtk`), Notification included. Without GNOME Shell there is no
`org.gtk.Notifications`, and xdg-desktop-portal-gtk (1.15.3 on the author's machine) falls back
to `org.freedesktop.Notifications`: the sender is then the backend, which sets `desktop-entry`
to the Flatpak's application id, hears `ActivationToken` and `ActionInvoked` on its own
connection, and activates the application through `org.freedesktop.Application.ActivateAction`
or `Activate` when it is D-Bus activatable, else through the portal's own `ActionInvoked`. The
daemon brings the Flatpak's window forward by that id. Discord's Flatpak itself talks to
`org.freedesktop.Notifications` directly (Electron), often with an empty name: the daemon
finds `com.discordapp.Discord` by its process (lot Q-292), which matches its windows.

**What the applications expect.** Firefox, Thunderbird, Electron (Discord) and Steam send a
`default` action with their notifications and focus their window when it is invoked; libnotify
0.8 and later reads `ActivationToken` for them (`notify_notification_get_activation_token`).
Steam runs under XWayland: its `_NET_ACTIVE_WINDOW` after the click is granted by the token the
click created (`docs/compositor.md`, Activation, X11). Whatever each of them does with the
token, its window is now brought forward by the daemon first.

**Icons.** In the order of the specification: `image-data` (also `image_data`, `icon_data`),
then `image-path` (also `image_path`), then `app_icon`.

| Given as | Shown |
| --- | --- |
| Raw pixels `(iiibiiay)` | Yes: 8 bits per sample, RGB or RGBA, 256 per side at most (`notifications::MAX_PIXELS_SIDE`; more is refused) |
| An absolute path or a `file://` URI | PNG and SVG, read by the daemon when the notification comes (below). A URI with `%` escapes is not decoded |
| An icon name of the theme (`firefox`) | Looked up by `icon-theme` (D-23d) among the applications' icons: SherlockOS's theme, hicolor, then the user's (lot E-20), at 40 px, then read with the same checks as a path; not found or refused, the initial of the application on a blue tile |

The picture shows in the 20 px tile of the header, as on the board.

**Files.** A path comes from any program of the session: the daemon reads it itself, off the
interface thread, and iced only ever gets bytes (`picture.rs`). The file is opened with
`O_NONBLOCK` (a FIFO opens at once instead of blocking), then checked on the open descriptor:
only a regular file, so no device (`/dev/zero`), no FIFO, and a link to one is refused the same
way. A PNG is at most 512 KiB, starts with its signature and declares at most 512 pixels per
side in its header, so that its decoding stays small; it is drawn through an SVG that embeds it
as a `data:` URI. A PNG whose `eXIf` chunk asks for a turn (lot Q-304) is turned by that SVG
(`picture::exif_orientation`, its chunks walked up to its pixels, then
`sherlock_ui::photo::unit_box_transform`): resvg does not read the tag. An SVG is at most 256 KiB, in UTF-8, with no document type (no entity) and
every `href` pointing inside itself (`#…`): it cannot make resvg read a file or a picture of its
own. It also holds 4,096 elements and 16 `<use>` at most (`picture::MAX_SVG_ELEMENTS`,
`MAX_SVG_USES`, Q-38): `<use>` copies what it names, and a few kibibytes of nested `<use>` make
hundreds of thousands of shapes, which resvg would draw on the bubbles' interface thread
(262,144 shapes took 1.1 s in a debug build; the worst SVG accepted, 4,000 shapes, under 0.1 s,
and a blur as wide as can be asked 36 ms, measured by `tests/svg_cost.rs`). Anything else, JPEG included, shows the initial. The longest path taken is 4,096 bytes.

**Limits.** Every field is bounded when the notification is read, so that neither a bubble nor
the history holds much, whatever a client sends: the application name to 48 characters, the
title to 120, the body to 300 after markup (only its first 16 KiB are read), an action label to
24; 32 actions at most, a key longer than 256 bytes dropping its action (a cut key would no
longer be the application's), ten buttons shown (two and « Options » on the row, eight in its
list); an icon name to 255 bytes. The limits of
what shows are in `sherlock_ui::notifications`, the others are named constants of `model.rs`
and `picture.rs`. Control characters and the invisible bidirectional formatting characters
(U+200E, U+200F, U+061C, U+202A to U+202E, U+2066 to U+2069) are dropped from every text: they
could make a text read differently from what it holds.

**Markup.** `<b>` and `<i>` become bold (weight 600) and italic spans, nested as written. Every
other tag is dropped and its text kept (`<a href>`, `<u>`, `<img>`, `<script>`); `<br>` breaks
the line; the five XML entities and numeric ones are decoded into text. What comes out is a list
of styled spans, never markup: nothing a client sends is interpreted as HTML. A `<` not followed
by a letter or `/` is text (« a < b »), and so is a tag longer than 256 bytes. The reading is
linear: a tag or an entity is looked for within a few bytes. The body is cut at 300 characters
(`notifications::MAX_BODY_CHARS`). sherlock-ui embeds no italic face of Inter: italic spans are
asked for, and come out upright until one is added (see Differences).

**One daemon at a time.** The name is requested with `DO_NOT_QUEUE` and without
`REPLACE_EXISTING`. If another daemon owns it (Plasma, mako, dunst), `notifications` logs
`another notification daemon owns the name on the session bus: stopping` and exits with status
0, before any surface: a supervisor that restarts it on failure does not loop. Nothing is taken
from the other daemon.

## Which application a notification comes from (lot Q-292)

The owner's report: Discord's notifications said « Application » instead of « Discord ». The
bubble, its pile and the centre showed the application name of `Notify` alone, and « Application »
when it was empty; Electron and Chromium often send an empty one, `Electron` or `chromium`, and
xdg-desktop-portal-gtk, which notifies for every Flatpak that uses the portal, sends none, only
the `desktop-entry` hint. Only a click (lot Q-286) read the hint.

Now `origin::Resolver` finds the application of each notification, in this order:

1. **The `desktop-entry` hint**, unless it is Electron's: the desktop file it names, by its id
   (`org.telegram.desktop` stays whole, `firefox.desktop` names `firefox`), its
   `StartupWMClass`, the last part of a reverse-DNS id (`discord` names
   `com.discordapp.Discord`, as the dock matches windows: `mime_apps::identity`), or its `Name`.
   This is the portal's case: the hint is the Flatpak's id.
2. **The application name**, unless it is generic (`Electron`, `electron…`, `chromium`,
   `notify-send`, `libnotify`, `node`, `python`, `java`, `gdbus`, `dbus-send`, `Application`,
   empty), the same way.
3. **The process that sent it**, asked once per sender with `GetConnectionUnixProcessID` (the
   server awaits it, never blocking its executor): its Flatpak (`[Application] name` of
   `/.flatpak-info` in its root, else its cgroup `app-flatpak-<id>-<n>.scope`; a Flatpak's
   connection goes through its D-Bus proxy, which runs in its sandbox), then the dock's rules
   (the scope SherlockOS started it in, its AppImage, its program), then the scope another
   launcher started it in (`app-<launcher>-<id>-<n>.scope`, `app-<launcher>-<id>@<n>.service`,
   when the process is the one started there, not a shell of a terminal). A relay that notifies
   for others (`xdg-desktop-portal-*`, `notify-send`, `gdbus`, `dbus-send`, `busctl`, `qdbus`,
   `dunstify`, `kdialog`) is never the application. A Flatpak without a desktop file is named
   after the last part of its id.
4. **The application name as it came**, written sensibly: the last part of a reverse-DNS name,
   a capital to a name all in lower case (`spotify` gives « Spotify »).
5. **« Application »** (`notifications-unknown-app`), only then.

The desktop files are those of the session's data folders, the Flatpak exports
(`~/.local/share/flatpak/exports/share`, `/var/lib/flatpak/exports/share`) added when the session
lacks them; their `Name` and `Icon` in the user's language (`LC_ALL`, `LC_MESSAGES`, `LANG`).
They are read on the first notification, again when one of their `applications` folders changed
(looked at every 2 s at most). The answers are kept by sender, hint and name (128 at most), the
process of a sender once (64 senders at most); then all are forgotten and asked again. A unique
bus name is never given twice, so an answer never goes to another program.

What it found is used everywhere the application shows:

- **The bubble**: its name in the header; its icon when the notification has no picture of its
  own (`image-data`, `image-path`, `app_icon` read, or a theme name found), else the initial.
- **Its pile**: the bubbles pile up under the name found, so the portal's notifications and the
  application's own (`Electron`, no hint) make one pile « Discord ».
- **The notification centre**: `List` gives the name found (empty when none: the bar writes
  « Application ») and the `Icon` of its desktop file, which the bar looks up in the session's
  themes (`tray::icon::Finder::application`) off its interface thread; the card shows that icon,
  else the initial, and groups by the name.
- **A click** (lot Q-286): the desktop entry found is the one brought forward or started.
- **Sherlock** (`lire_notifications`): the name found, so `application: "discord"` finds them.

Control Room has no per-application notification settings yet: nothing lists the applications
there.

Checked for Firefox, Chromium, Google Chrome, Slack, Signal, Telegram, Spotify, Steam, Visual
Studio Code, Thunderbird and Discord, native and as Flatpaks, with the names and hints they send
(`origin.rs`, `the_usual_applications_are_found_native_or_flatpak`).

## A reply typed in the bubble (lot AN-04b)

KDE's extension of the specification, which Plasma's server and KDE Connect speak: an
application that sees `inline-reply` among the capabilities gives its notification the action
`inline-reply`, labelled as it likes (« Répondre »). The bubble shows it as a button; pressed,
the buttons give their place to a text field and « Envoyer » (as Windows' toasts and macOS's
banners do for a message). The surface takes the keyboard while the field is open
(`OnDemand`, given back after), the field has it at once, the bubble's time stops running even
when the pointer leaves it. Enter or « Envoyer » sends the text in `NotificationReplied(id,
text)` to the application, trimmed, without control characters but line breaks, cut to 4 KiB;
an empty text sends nothing. Escape closes the field, nothing sent. KDE's hints
`x-kde-reply-placeholder-text` and `x-kde-reply-submit-button-text` change the field's hint
(« Ta réponse… ») and the button (« Envoyer »), 48 characters at most. The text clipboard is
served as the bar's (Ctrl+V, the middle button).

The notification centre has no text field: `List` leaves `inline-reply` out of the actions, and
a reply is typed in the bubble. Who uses it: the Android phone's notifications that can be
answered (`docs/android.md`) and the iPhone's messages (`docs/phone.md`).

Tests: `a_reply_typed_in_the_bubble_goes_back_to_the_application` (the signal, the cleaning, the
closing, the centre), `a_message_is_answered_from_its_bubble` (the field, Enter, Escape, the
held timer; `notifications-reply`).

## Bubbles

The board draws no bubble: a bubble is one card of the notification centre of the Panels board,
standing alone on the panel glass (`rgba(16,26,44,0.82)`, border `rgba(255,255,255,0.10)`),
with the card radius 14 and padding 12, 320 wide like the centre. Header: the 20 px tile and the
application name in 12 px secondary text; the title in weight 600; the body in secondary text;
the action buttons 28 high with radius 8, 6 apart. Every value comes from
`sherlock_ui::notifications`, and the colors from the palette of the active theme: the daemon
follows the appearance file live, like the gallery.

**A task under way (lot UX-18a).** A notification with the `value` hint (an integer from 0 to
100, any integer type, held to those bounds; the hint KDE's and Dunst's servers read) shows
the kit's progress bar under its body and its share on the right (« 40 % »). The application
moves it by replacing its notification (`replaces_id`): the same bubble shows the new value.
Tests: `the_value_hint_is_a_progress`, `a_task_under_way_shows_its_progress`
(`notifications-progress`).

**Placement.** One layer-shell surface, on the `Top` layer, anchored top and right, exclusive
zone 0: the compositor places it below the area the bar reserves (its margin of 10 and height of
36), plus a margin of 8. The first bubble starts at y = 54, where the board puts the centre,
12 from the right edge (the bar's side margin). The surface reaches the screen edge so that a
bubble slides out there. It takes no keyboard, and its input region is the bubbles alone: clicks
between or beside them reach the window below. It exists only while a bubble shows.
Its height is the stack's, plus 16 below (`notifications::STACK_SLACK`) so that a spring
passing its target never squeezes the last bubble, and plus 480 (`MEASURE_ROOM`) while a new
bubble is being laid out out of sight: in a surface of the stack's height, it would be measured
squeezed. It shrinks back once everything settled.

**Text and actions** (D-23c). The application name and the title stay on one line each,
ending with « … » (`sherlock_ui::ellipsis`). The body wraps on words, and a word wider than the
bubble (an address) breaks where it must (`Wrapping::WordOrGlyph`); four lines show at most
(`notifications::BODY_LINES`), the rest is cut by the card. Up to three actions share the row
of buttons in equal widths, each label on one line with « … »; with more, the first two stay and
« Options » opens the others in a list under the row, as on macOS (`notifications::action_row`,
shared with the notification centre of the bar). The bubble grows with the list, its neighbours
moving down on their spring.

![A crowded bubble: name and title cut, an address broken, two actions and « Options »](../desktop/notifications/screenshots/crowded.png)
![« Options » open](../desktop/notifications/screenshots/options.png)

**Stack.** The newest on top, 8 apart (the board's gap), four at most
(`notifications::MAX_VISIBLE`), fewer on a short screen: the daemon learns the logical height
of its screen from iced_exwlshell and shows as many as fit between the bar and the dock
(`notifications::visible_for`: 128 a bubble, 100 kept for the dock), one at least. 1280 × 800
at 1.5 shows two, 1366 × 768 at 1.25 three, 1920 × 1080 at 1.5 four. A taller screen shows the
waiting ones at once; a shorter one lets those shown finish. The others wait, in the order they came, and show as room
frees up. Their timer starts when they show. At most 50 wait (`notifications::MAX_WAITING`):
beyond, the oldest waiting one closes (reason 4, critical ones last) and stays in the history.
Open notifications are thus never more than 54, and every walk over them stays short.

**Between the core and the bubbles** the events are merged, never queued without end: a newer
`Show` of a bubble takes the place of the one still pending, and a bubble the interface never
got needs no `Close`. The core never waits on the interface.

**Animations.** A bubble is laid out out of sight, measured (`sensor`), then slides in from the
right edge; it slides out the same way, and the bubbles below close up. Both follow
`notifications::SPRING`, the `motion::OPEN_SPRING` of an opening window (stiffness 450, damping
34, 2 % overshoot, settled in under 300 ms). Frames are asked for only while something moves.
It fades as it slides (lot UX-18b), as macOS's banners do: its opacity is the share of the way
still to go (`layout::slid_opacity`), whole in place and in the spring's overshoot, half seen
half way, gone out of sight; a bubble swiped away fades the same way, its blur with it. Under
« Réduire les animations » it is in place or gone at once, as before.

**Pointer.** A click closes the bubble or runs its default action; a button runs its action. The
click counts on release, after a press on the bubble, and the press darkens it: the hover and
press veils of `animated::hoverable` fade in over the glass, under the text (D-23d).

**Closing** (D-23d, D-23f). Under the pointer a bubble shows « × » as on macOS, the author's
choice: a round badge of 16 on its top left corner, its centre on the curve of the corner, half
outside the bubble, fading in and out over 120 ms (`notifications::close_badge`). It closes the
notification, dismissed (reason 2), with no action. The surface keeps 8 of room for it on the
left and above (`CLOSE_OUTSET`, taken from the gap under the bar: the bubbles stay where they
were), and its input region takes the badge's square besides the bubble, nothing more: the
pointer over the badge stays over the bubble, and beside them it goes to the window below. Swiped to the right with two fingers, the
bubble follows them, held back to a quarter of the way to the left; once they rest 120 ms
(`SWIPE_END`), past a third of its width (`SWIPE_DISMISS`) it slides on out and is dismissed,
else it springs back.

**Piles** (D-23d). The bubbles of one application pile up behind its newest one, as on macOS:
each one behind is an empty card the height of the one in front, 6 lower (`PILE_STEP`), two
levels showing (`PILE_DEPTH`), so that no text shows through the glass. The newest says
« 2 autres notifications »; a click on it, or on an edge of the pile, opens it into a plain
stack, its newest bubble then saying « Afficher moins ». A pile of one closes by itself.

![A pile of three bubbles above another application](../desktop/notifications/screenshots/pile.png)
![The pile opened](../desktop/notifications/screenshots/pile-open.png)
![« × » under the pointer](../desktop/notifications/screenshots/hover.png)
![« × » on a bubble with its actions](../desktop/notifications/screenshots/hover-actions.png)

The pointer over a bubble holds its timer, which goes on with the time it had left once it leaves;
a replacement meanwhile does not restart it. A bubble on its way out takes no click: its
messages name the bubble, not the id, which a replacement may already have reused.

## Do not disturb

`$XDG_CONFIG_HOME/notifications/notifications.conf`, a key file like the dock's:

```ini
[Notifications]
DoNotDisturb=true
```

While it is `true`, only critical notifications show. The others go to the history like every
notification, and are closed at once (reason 4), whatever their timeout: nothing stays open out
of sight. A notification already on screen is still updated in place. A value that cannot be read gives `false`
and a warning in the log. The daemon reads the file again whenever its modification time, size
or inode changed, when a notification comes in: there is no watch, since the value is only used
then. Bubbles already on screen when it is switched on stay until they close.
`NotificationsConfig::save` writes the file atomically and keeps its other lines, for the quick
settings panel and Control Room.

**For a time** (D-23e). `DoNotDisturbUntil`, in seconds since 1970, ends it by itself
(`NotificationsConfig::active_at`): the daemon reads the end with the rest, and lets the
notifications show once it passed. Empty or absent, Do not disturb lasts until switched off; a
value that cannot be read is ignored with a warning, as if absent. The tile of the control
centre (`bar/src/quick/focus.rs`) switches it on until switched off, or off; its chevron
(« Durées ») offers « Pendant 1 heure », « Jusqu’à ce soir » (19:00, offered before then) and
« Jusqu’à demain matin » (8:00), the duration in force checked, and the tile then says
« Jusqu’à 19:00 ». The bar reads and writes the file on a thread of its own, never on the
interface's, and reads it again each minute: while it holds, a moon shows among the indicators
of the bar, set from Control Room too, gone at its end.

![The moon among the indicators](../desktop/bar/screenshots/bar-do-not-disturb.png)
![The durations](../desktop/bar/screenshots/do-not-disturb-durations.png)

## History

The 100 newest notifications (`notifications::HISTORY`), in memory, newest first, whatever
became of them: shown, hidden by Do not disturb, expired, closed. A replacement takes the place
of the old entry. `Core::history()` and `Core::clear_history()` are the API for the centre, which reaches them
through D-Bus (below). The
history is lost when the daemon stops.

## History over D-Bus

The notification centre of the top bar (`docs/bar.md`, Panels) reads the history through a
small private interface of the daemon, `org.sherlockos.Notifications.History`, served under the
same well-known name, `org.freedesktop.Notifications`, at `/org/sherlockos/Notifications`
(`history.rs`).

| Member | Behavior |
| --- | --- |
| `List() → a(usssa(ss)bxbs)` | The history, newest first: id, application (the one found, lot Q-292; empty when unknown), title, body as plain text (markup spans joined), actions as key and label, whether it is still open, the time it came (seconds since 1970), whether it is critical, the icon of the application (the `Icon` of its desktop file, a theme name or a path; empty without one) |
| `Clear()` | Empties the history (« Tout effacer »). Open notifications stay on screen |
| `Remove(au ids)` | Takes these notifications out of the history (« × » in the centre, D-23d); those still on screen close, dismissed (reason 2). 100 ids read at most |
| `InvokeAction(u id, s key)` | Runs the action of a notification still open, as its button would: `ActionInvoked`, then it closes (reason 2) unless it is resident. An id no longer open, or a key it does not have, gets `org.freedesktop.DBus.Error.Failed` |
| `Open(u id, s token)` | A click on the notification in the centre (lot Q-286): while it is open, what a click on its bubble does. Closed (expired, dismissed), its application is still brought forward, and, when it declared a default action and its sender is still on the bus (`NameHasOwner`), it hears `ActivationToken` and `ActionInvoked` with `default` again (no second `NotificationClosed`); its sender gone, the application starts from its desktop entry, with the token. The bar then takes it out of the history. An id the history no longer has gets `org.freedesktop.DBus.Error.Failed`. Runs on a thread of its own, never the bus's executor |
| `InvokeActivated(u id, s key, s token)` | `InvokeAction`, preceded by `ActivationToken` with `token`, the `xdg-activation-v1` token the bar asked for the click in the centre (lot Q-52d). An empty token, or one longer than `MAX_TOKEN_BYTES` (256), is not passed on: the action still runs |
| `Changed` (signal) | The history changed: a notification came or was replaced, closed, or the history was emptied. A listener reads `List` again |

`Changed` is sent by the expiry thread, like the signals of the notifications the daemon closes
itself: never from inside the method call that changed the history.

Anyone on the session bus can call it, as anyone there can already watch the notifications go
by: the session bus is the user's. The centre shows what applications sent, as plain text.

`InvokeAction` too is open to every client of the session bus: any of them can press a button of
another application's open notification, among the keys that application declared, and the
application receives `ActionInvoked` as if the user had clicked. Before this interface, only the
bubbles of the daemon could. Hence a rule for the consent broker of Sherlock: no consent is ever
taken through a notification action; consents go through the window the compositor draws.

## Running and checking by hand

**Never on the author's session bus**: Plasma owns the name there, and the daemon would only
stop (that is its behavior); taking the name from Plasma would break its notifications. Every
check runs on a private bus and a nested compositor:

```sh
cargo build -p notifications
mkdir -p /tmp/notif-test
dbus-daemon --session --nofork --print-address --address=unix:dir=/tmp/notif-test > /tmp/notif-test/address &
export DBUS_SESSION_BUS_ADDRESS=$(head -1 /tmp/notif-test/address)
Xephyr :23 -screen 1440x900 -br -nolisten tcp &
DISPLAY=:23 kwin_wayland --x11-display :23 --width 1440 --height 900 \
  --no-lockscreen --no-global-shortcuts --socket wayland-notif &
WAYLAND_DISPLAY=wayland-notif XDG_CONFIG_HOME=/tmp/notif-test RUST_LOG=notifications=debug \
  target/debug/notifications &
notify-send -a Sherlock "Build terminé" "compositeur a compilé <b>sans erreur</b>."
notify-send -u critical -A restart=Relancer -A logs="Voir les logs" "front-next s'est arrêté" "Le conteneur ne répond plus."
```

1. The bubble slides in at the top right, below the bar, and leaves after 6 s.
2. The pointer over it holds it; it leaves 6 s after the pointer left (minus the time it had
   already shown).
3. The critical one has a salmon border, stays, and its buttons print the action key in
   `notify-send`'s output.
4. `printf '[Notifications]\nDoNotDisturb=true\n' > /tmp/notif-test/notifications/notifications.conf`:
   the next normal notification does not show, a critical one does.
5. A second `target/debug/notifications` on the same bus stops with the message above.

Checked during this batch without a screen: a private bus, a headless KWin
(`kwin_wayland --virtual`, 1440 × 900) and `gdbus` for the notifications. Protocol log
(`WAYLAND_DEBUG=client`), a normal notification of 1.5 s then a critical one with an action,
then `CloseNotification` on the critical one from another `gdbus` call, so another connection:

```text
zwlr_layer_shell_v1#19.get_layer_surface(new id zwlr_layer_surface_v1#25, wl_surface#24, nil, 2, "notifications")
zwlr_layer_surface_v1#25.set_anchor(9)                 # top and right
zwlr_layer_surface_v1#25.set_exclusive_zone(0)
zwlr_layer_surface_v1#25.set_margin(8, 0, 0, 0)
zwlr_layer_surface_v1#25.set_size(332, 480)            # room to lay out the first bubble
wl_region#68.add(0, 0, 320, 90)                        # the first bubble, 90 high
zwlr_layer_surface_v1#25.set_size(332, 570)            # the second one is being laid out
wl_region#55.add(0, 0, 320, 126)                       # the critical one on top
wl_region#55.add(0, 133, 320, 91)                      # the first one pushed down
zwlr_layer_surface_v1#25.set_size(332, 142)            # the first one expired
```

The `CloseNotification` got the empty error: each `gdbus` call is a connection of its own, and
only the sender of a notification may close it. Before that rule, the same call closed the
critical one and the surface went (`zwlr_layer_surface_v1#25.destroy()`).

A second daemon on the same bus logged its message and exited with status 0.

In the real session (batch D-14), Plasma is not running: the session starts `notifications`
with the bar and the dock.

## Tests

`just verify` runs everything, without a screen and without the user's bus:

- **D-Bus** (`tests/dbus.rs`): each test starts its own `dbus-daemon` with a configuration of
  its own (a socket in a temporary folder, no service activation). `Notify` and its events,
  `CloseNotification` and its signal, the capabilities and the server information; replacement
  by `replaces_id`, an unknown id not taken over; expiry (reason 1), the default timeout,
  critical never expiring; actions (`ActionInvoked` then reason 2), the default action on a
  click, a click without one, `resident`; the history interface (`List`, `Changed`,
  `InvokeAction` on an open and a closed notification, `Clear`); Do not disturb (only critical shows, all in the
  history, the hidden ones closed with reason 4, switched off at once); `CloseNotification` of
  an unknown id is an error; two clients: the second cannot replace nor close the first one's
  notification; the name already taken.
- **Core**: four bubbles at most, two on a screen 533 high, the next one shows when one closes; at most 50 waiting, the
  oldest non-critical closing first; the pointer holds the timer and gives back the time left,
  a replacement keeps it held; only the sender replaces or closes; the history keeps 100, a
  replacement takes its entry.
- **Model**: timeouts, urgency, actions in pairs, icons from pixels (more than 256 refused), a
  path to `/dev/zero` and a name too long refused; a request with an application name, a title
  and a body of megabytes, 10,000 actions with long labels and a key too long, all bounded.
- **Pictures** (`picture.rs`): `/dev/zero`, a FIFO without a writer and a link to `/dev/zero`
  refused at once; a PNG too large in bytes or in pixels, a file that is no PNG; an SVG pointing
  to `/dev/zero` or a `file://` URI, with a `data:` picture, an entity, invalid UTF-8.
- **Markup**: bold and italic nested, injected HTML neutralized (script, event attributes,
  links, pictures, escaped tags that stay text), entities, stray characters, cut bodies, bidi
  overrides dropped, megabytes of unclosed tags and entities read in a few milliseconds.
- **Layout**: the stack and its gap, the surface height, the input region through the gaps; the
  surface below the bar against the right edge, the first bubble at y = 54 on the reference
  screen (`lib.rs`).
- **Settings** (`notifications-config`): reading, defaults, a bad value, saving with the other
  lines kept, the follower seeing a write, a rename and a deletion.
- **Contrast** (`sherlock-ui`): titles, bodies and button labels on the bubble glass over each
  desktop disc, in both themes.

- **A click takes the user to the application** (lot Q-286). `tests/dbus.rs`: the target brought
  forward (desktop entry, start or not, token), the signals in their order to the sender, none
  to another client of the bus; `Open` from the centre on an open, a closed and a gone
  application's notification. `tests/click.rs`: a test application with a default action, a
  fake compositor serving the shell protocol: its window shown (not the minimized one, not
  another application's) gets `activate` before the application hears `ActivationToken`.
  `bring.rs`: the names of Firefox, Thunderbird, Steam and Discord's Flatpak matched to their
  windows, which window is picked. `model.rs`: the hint kept or dropped.
- **Which application** (lot Q-292). `tests/dbus.rs`, on a private `dbus-daemon`, with fixture
  desktop files, a hicolor icon and a folder laid out as `/proc` (never the session's): an empty
  name and an `Electron` one with the hint (the desktop file's name, in French, and its icon,
  in the bubble and in `List`); a Flatpak sender without name nor hint, known by a fixture
  `/.flatpak-info`, and one known by its cgroup alone; an unknown sender (empty, `Electron`,
  `notify-send`) still « Application », `spotify` written « Spotify »; the portal's
  notifications and the application's own in one pile « Discord ». `origin.rs`: generic names,
  names written sensibly, systemd units, the usual applications native and as Flatpaks, the
  answers bounded. The bar: the centre groups by the name found and says « Application » for
  an empty one.

`dbus-daemon` is needed by the D-Bus tests: Arch's package `dbus`.

## Languages (I-10)

The bubbles speak the session's language (ADR 0047): `main` calls `sherlock_ui::i18n::init()`,
and their few texts (« Options », « Fermer », « Afficher moins », the count under a pile) are
`desktop/sherlock-ui/locales/{fr,en}/notifications.ftl`. The count is the bubbles' own message
now, no longer the bar's panel's. What an application sends (its name, title, body, actions)
is shown as sent. `tests/languages.rs` captures a pile, closed and open, in both languages and
both themes (`notifications-i18n-*`).

## Differences from the design board

- **Bubbles**: no board draws them (see Bubbles). The time of the board's cards is not shown on
  a bubble, which is always new; the history keeps the time each notification came.
- **Blur and shadow**: the glass is a translucent tint; blur is the compositor's job; the panel
  shadow would need room around the surface, so bubbles have none.
- **Application icons**: the board draws a tile per source (« Sherlock », « Conteneurs »,
  « Mises à jour »). The bubble and the centre show the icon of the application's desktop file
  when one was found (lot Q-292), its initial otherwise.
- **Italic**: no italic face is embedded; italic spans show upright.
- **Screen reader labels**: iced 0.14 exposes nothing (`docs/bar.md`).

## What this batch does not do

- Muting in game mode: there is no game mode yet; it will set Do not disturb, or a state of its
  own in the same file.
- Sound, `x-` and `category` hints: read and ignored, but KDE's reply hints (lot AN-04b). (`ActivationToken` came with lot Q-52,
  `desktop-entry` with lot Q-286.)
- Several outputs: the surface opens on the active output.

## Sherlock (lot A-27)

Sherlock reads the history through `List` and sends a notification as « Sherlock » through
`Notify`, each only with the user's consent (for a notification, on its exact title and text)
(`docs/sherlockd.md`, « The notifications server »; ADR 0054).
