# Screenshots

Lots D-35c, D-35e, D-76 and D-78. The compositor takes screenshots itself, whatever window has the keyboard.

| Keys | What is taken |
| --- | --- |
| Print Screen | The screen under the pointer, as it shows, without the cursor |
| Super + Shift + S, or Shift + Print Screen | Opens the screenshot tool (below) |
| Alt + Print Screen | The window that has the keyboard, as at rest: its title bar, border and round corners included, the corners transparent |

Print Screen is taken in the real session only: nested (`--nested`), the host session keeps it,
and the tool opens with Alt + Shift + S, the nested gesture key.

## The screenshot tool (lot D-35e)

A toolbar of glass at the bottom of the screen under the pointer, above the dock, rises and
fades in; it goes the other way on Escape, the right button or « Annuler ».

| Group | Buttons |
| --- | --- |
| What | « Zone », « Fenêtre », « Écran entier » (Tab goes to the next one) |
| « Minuteur » | « Non », « 3 s », « 10 s » |
| « Options » | A menu above it: « Enregistrer dans » « Captures d'écran », « Bureau » or « Documents »; « Montrer le curseur » |
| | « Annuler », « Capturer » (disabled until there is something to take; hovered, a tooltip above it says « Entrée pour enregistrer, Ctrl + C pour copier ») |

**Save or copy (lot D-76).** Enter or « Capturer » (and a click in « Fenêtre » or « Écran
entier ») saves the PNG in the chosen folder and puts it in the clipboard. Ctrl + C puts it in
the clipboard only: no file is written, and the notification says « Capture d'écran copiée ».
Ctrl + C takes what Enter would: the area drawn in « Zone », the screen under the pointer in
« Écran entier », the window under the pointer in « Fenêtre ». With a timer, Ctrl + C starts the
countdown, and the image is copied at its end, without a file.

- **« Zone ».** The cursor is a cross. The screen is dimmed around the area (the scrim color at 60 %).
  Press and drag draws it, with its size in pixels of the screen beside the pointer; once let go
  it keeps eight handles to adjust it, and its inside moves it. Space held while drawing moves
  the area being drawn. Dragged past the edge of the screen, it stretches less and less, as a
  rubber band, and springs back inside once let go. Enter or « Capturer » takes it. While it is
  drawn or pulled, and before it, a loupe beside the pointer shows the 15 × 15 pixels around it,
  8 times larger, the pointer's one outlined: taken from the frozen screen (below).
- **« Fenêtre ».** The window under the pointer is outlined in the accent color; a click takes it,
  with its shadow, as it showed on the desktop when the tool opened (`with_shadow`, on the
  worker thread).
- **« Écran entier ».** The screen is outlined; a click or Enter takes the screen under the pointer.
- **Timer.** With « 3 s » or « 10 s », the tool goes and a countdown shows in the middle of the
  screen; the image is taken at its end, without the countdown.
- The image always goes to the clipboard; Ctrl + C writes no file and notifies « Capture
  d'écran copiée ». « Montrer le curseur » draws the arrow of the house theme where
  the pointer is (screen and area only). The choices stay while the session lasts.

## The frozen screens (lot D-78)

As with Windows' Snipping Tool, the screen stops when the tool opens: the image is what was on
the screen at the shortcut, not what came after.

- **Freeze.** Once the key's event is handled, before any other frame, every screen is drawn as
  it shows, without the tool and the cursor, into a texture kept on the GPU (`Target::Screen`
  through the backend's `Freezer`), and so is every window shown, as at rest (`Target::Window`):
  on the active workspace, not minimized, with content, on a screen; X11 menus and tooltips
  are not windows to take. The anchored surfaces shown then (the dock, the bar, the
  notifications, an open menu, the clipboard panel) are in the screens' images.
- **Shown.** While the tool is open, each screen shows its frozen frame under the tool's dim,
  area and handles; only what stays in front of the tool is live (the rings of the clicks,
  Sherlock's consent window, the curtain). A window that opens,
  moves or closes in the meantime, a dock that would slide away, change nothing on the screen.
  When the tool goes on Escape, the right button or « Annuler », the frozen frame fades out with
  the tool, over the live screen.
- **Taken.** « Zone » and « Écran entier » read back from the frozen frame only the pixels they
  take (`Target::Frozen` with its region); « Montrer le curseur » draws the arrow where the
  pointer was at the shortcut. « Fenêtre » takes the window under the pointer as it was frozen:
  its own image, with its shadow and transparent corners, what other windows hid of it
  included, where it was at the shortcut (the outline and the click follow the frozen places,
  not the live ones). The loupe reads back the 15 × 15 pixels around the pointer, at most once
  each 8 ms.
- **The pixels outlined, and only them (lot Q-309).** An area is taken in the pixels of its
  screen's picture, counted from that screen's top left corner, whatever its place among the
  screens and its scale: both corners are rounded as the scene rounds the outline it draws
  (`View::rect`, `State::screenshot_area_pixels`). Enter, « Capturer », Ctrl + C and the timer
  take this same rectangle. The frozen texture is drawn with `Transform::Normal`, so its top
  row is GL's row 0 and a region is read at its own rows. Read from the other end before Q-309,
  an area came back mirrored top to bottom: a card low on the screen copied the subtitle line
  above it. The loupe read its pixels the same wrong way.
- **The timer is live.** With « 3 s » or « 10 s », the tool goes, its frozen frames with it, the
  screen is live during the countdown (to open a menu or bring the dock first), and the image is
  drawn at its end, as before.
- **The shell holds still.** No client hears of the pointer while the tool is open, not even that
  it left: the compositor moves the pointer without a `wl_pointer` event (motion, leave, button,
  axis, gesture). The dock hides only on `wl_pointer.leave`, so it stays revealed; the bar, their
  menus (whose grab would close on a click elsewhere) and the clipboard panel stay as they
  were. The surfaces of the top layer brought over a fullscreen window by the pointer at the
  edge stay out, and none comes out (`refresh_reveals` waits). The keyboard focus does not move.
  The release of a button pressed for the tool goes nowhere either, even once the tool has
  gone: a click in « Fenêtre » or « Écran entier » takes the image on the press. A button held
  from before the tool still gets its release.
- **Memory and time.** The textures go with the tool: at the capture, or once its fade out
  ends. Nothing crosses from the GPU at the freeze. On the RTX 3060 Ti of the test machine, a
  3840 × 2160 screen with six windows and the dock freezes in 2 to 3 ms, and an area of
  1000 × 700 is read back in about 2 ms (`bench_freeze_at_4k`).
- Without the backend's freezer (tests without a renderer), nothing is frozen: the tool takes
  the live screen, as before the lot.

## The thumbnail (lot D-35e)

After every screenshot, its thumbnail (180 logical pixels on its longest side, rounded, with a
border) slides in at the bottom right corner of the screen of the image, and fades out after
5 s, unless it is held.

- A click opens the file with `xdg-open`, and the thumbnail goes. After Ctrl + C there is no
  file: the click opens nothing, and the thumbnail goes.
- Sherlock's button (lot A-49), his logo in a disc of 28 logical pixels in the thumbnail's top
  left corner (smaller on a thin image, `screenshot_tool::thumbnail_ask`), opens his
  application with the file attached to the next request (`sherlock-app --attach`, as
  Evidence's « Ouvrir avec » does), and the thumbnail goes. After Ctrl + C there is no file:
  no button; the image is in the clipboard, which his application takes pasted (lot A-58).
- A drag to the right moves it, resisting as a rubber band to the left; let go past 35 % of its
  width, it slides out of the screen; short of it, it springs back.
- A drag in any other direction carries the image into the application under the pointer: a
  drag and drop the compositor starts (`start_dnd` of smithay), offering `image/png` and, when
  the file was written (not after Ctrl + C), its `text/uri-list`. X11 applications do not take it (no XDND, lot
  D-29c).
- Hover and press of a button come in the time of a hover; the chosen button of a group has
  the soft accent; a disabled one has the disabled color and takes no click.
- Every measure follows the screen: the toolbar keeps its size from 1920 logical pixels up (a
  little larger on a wider screen, at most 1.25 times), and shrinks to fit a narrower one.

The PNG goes into the `Captures d'écran` folder of the pictures folder: `XDG_PICTURES_DIR` of
`~/.config/user-dirs.dirs`, or `~/Images` when it is not set. Its name carries the local date
and time, `Capture d'écran du 2026-11-26 à 18.40.12.png`, with ` (2)`, ` (3)`… when that second
already has one. The image then goes into the clipboard as `image/png`, and a notification
says « Capture d'écran enregistrée », with the file name.

No client gets the pointer or the keyboard while the tool is open. No board draws it: the
measures of `sherlock_ui::screenshot_tool` are choices of the lot, to review with the design.

## How

| File | Role |
| --- | --- |
| `desktop/compositor/src/capture.rs` | The keys, the area, the drawing offscreen and the reading back, the worker that writes and notifies, the clipboard |
| `desktop/compositor/src/screenshot_tool.rs` | The tool: its keys, pointer and drawing, the frozen screens and windows, the loupe, the timer |
| `desktop/compositor/src/screenshot_thumbnail.rs` | The thumbnail: its motion, click, throw and drag and drop |
| `desktop/compositor/src/picture.rs` | The thumbnail, the loupe and the cursor drawn on the processor, and their textures |
| `desktop/sherlock-ui/src/screenshot.rs` | The folder and file names, the notification texts |
| `desktop/sherlock-ui/src/screenshot_tool.rs` | The tool's choices, texts, measures and geometry: toolbar and menu layout, handles, rubber band, thumbnail place |
| `desktop/system-services/src/notify.rs` | `org.freedesktop.Notifications.Notify` on the session bus |

- **Drawn by the compositor.** The backend gives a `Capturer`, as it gives the `Snapshotter`
  of the closing windows (lot D-34): it has the renderer. A screen is drawn with the scene of a
  frame (`Scene::screens`, with damage identities of its own), filled with the desktop color,
  into a texture of its size in pixels; a window with `window_anim::snapshot`. The texture is
  read back (`copy_framebuffer`), rows put from the top, alpha made straight. An area is the
  screen of its start, cut to the rectangle. This happens between two frames: the loop runs one
  source at a time. The backend also gives a `Freezer` (lot D-78), which draws the same way
  into a texture it keeps on the GPU; a frozen texture is read back in its region only
  (`Target::Frozen`, `read_region`).
- **Leaving the console gives up the area.** The real session forgets the keys and the area
  being chosen when the console is left (`forget_intercepted_keys`, which `pause` calls): back
  on it, the screen is not dimmed any more.
- **Never in the loop.** Encoding the PNG, writing it and sending the notification run on a
  thread of their own (`screenshots`). The notification goes through one more thread
  (`screenshot-notify`, Q-42), each call limited to 5 s: a notifications daemon that no longer
  answers never holds the next screenshots back. Past 4 confirmations waiting, the next ones
  are left out (logged), and the connection is made again after an error. The PNG comes back to the loop, which makes it the
  selection of the seat. A client that pastes it gets it written by the loop, into its pipe made
  non-blocking, as the pipe takes it: no thread per paste, and at most 8 pastes under way
  (`MAX_PASTES`); past them a paste is refused, so that a client that asks without reading
  holds nothing more.
- **Clipboard.** The selection the compositor sets carries its bytes (`SelectionUserData`);
  the one it sets for XWayland carries none, and only that one is cleared when the X11 client
  lets it go. X11 applications do not see the screenshot in the clipboard yet.

## Tests

- `cargo test -p compositor capture`: the keys, the pictures folder read from `user-dirs.dirs`,
  the crop, a PNG written under a new name and read back, a paste larger than a pipe written as
  it is read and the bound on pastes, the area given up when the console is left.
- `cargo test -p compositor --test screenshots`, lot D-78: with a client of the test's own, the
  dock goes and a window opens after Shift + Print Screen, and the area taken has the dock and
  not the window; the tool opened again, the window moves, and « Écran entier » has it where it
  was; the textures go with the tool. While the tool is open, the dock's surface hears nothing
  of the pointer (no leave, motion or button), nor of the press that takes the screen and its
  release; once the tool has gone, it hears the pointer leave.
- `cargo test -p compositor --test screenshots the_area_taken`, lot Q-309: a window drawn in a
  pattern of its own (no two places alike) under an area high on a screen; the screen to the
  right of the first and lower, at 1, 1.25, 1.5 and 2, then the first screen. Ctrl + C's image
  and Enter's file are both the screen as drawn just before, cut where the area's corners fall,
  pixel for pixel. `cargo test -p compositor --lib an_area_takes` checks the same rectangle
  without a renderer.
- `cargo test -p compositor --test headless the_bar_brought`: the bar brought over a fullscreen
  window stays out while the tool is open, and goes back once it has gone.
- `cargo test --release -p compositor --test screenshots -- --ignored --nocapture bench_freeze`:
  the time of the freeze and of the read back of an area on a 4K screen, on the machine's GPU.
- `cargo test -p compositor --test screenshots`: on Mesa's software renderer, Print Screen
  writes an 800 × 600 PNG of the desktop into a folder of the test's own, notifies a fake
  notification server on a private bus and puts the same bytes in the clipboard; Shift + Print
  Screen gives up with Escape, then takes a 200 × 150 area drawn with the pointer, on Enter.
  Ctrl + C in the tool (lot D-76) puts a 200 × 150 area, then the whole screen, in the clipboard
  with « Capture d'écran copiée » and writes no file; its thumbnail's click opens nothing; Enter
  then writes one.
- `cargo test -p sherlock-ui --no-default-features --lib screenshot_tool`: the toolbar laid out
  from 640 × 480 to 3840 × 2160, its buttons, the menu and its folders, the tooltip of the keys
  above « Capturer » kept on screen, the handles,
  the turn over of an area, the rubber band, the thumbnail's place, the shadow of a window.
- `cargo test -p compositor --lib picture`: the thumbnail rounded, the loupe's large pixels,
  the cursor drawn at its point.
- The integration test also checks the thumbnail after Print Screen, sprung back after a short
  drag and thrown away after a long one, and draws the loupe while an area is drawn, and the
  tooltip of the keys over « Capturer » at 1920 × 1080 and 640 × 480.

## Manual test

In the real session: each of the three keys, the file in `~/Images/Captures d'écran`, the
notification, a paste into an application that takes images (`wl-paste -t image/png > a.png`).
Super + Shift + S: each mode, the handles, Space while drawing, a drag past the edge, the timer,
the other folders, and Ctrl + C in each mode (the clipboard filled, no new file), with a timer too.
The freeze (lot D-78): a video playing stops under the tool; with the dock hiding by itself,
the pointer on the dock, Super + Shift + S then an area over the dock: the dock stays, and is
in the image; a menu of the bar open, then the tool: the menu stays open, and is in the image.
