# The desktop

The files of the desktop folder (`~/Bureau`, `XDG_DESKTOP_DIR`) on the wallpaper, as on macOS
and Windows 11: their pictures and names on a grid, each where the user put it, selected with the
pointer and the keyboard, opened, renamed, moved to the trash, copied and dragged to and from
Evidence and the applications. The program is `desktop-icons` (`desktop/desktop-icons`), a
layer-shell client of the background layer (ADR 0076). This page grows with the lots DK-01 to
DK-06 (ROADMAP, "Desktop").

## Benchmark

What the four references do, read on their current versions (macOS 26 Tahoe, Windows 11 24H2,
GNOME 47 with Desktop Icons NG, Plasma 6.2's Folder View). The last column is what SherlockOS
takes, and in which lot.

### Surface and folder

| | macOS | Windows 11 | GNOME (DING) | KDE (Folder View) | SherlockOS |
| --- | --- | --- | --- | --- | --- |
| What is shown | `~/Desktop`, plus disks, servers and CDs if chosen | `%USERPROFILE%\Desktop` merged with the public desktop, plus system icons if chosen | `XDG_DESKTOP_DIR`, plus home, trash, drives if chosen | Any folder, `~/Desktop` by default | `XDG_DESKTOP_DIR` (`~/Bureau`), plus home, trash, disks and servers if chosen (DK-01, DK-04) |
| Drawn by | The Finder, a window under all others | Explorer's `Progman`/`WorkerW` window | A GJS program's window, kept below by the extension | The shell (plasmashell), on the desktop containment | A layer-shell client on the background layer, over the compositor's wallpaper (ADR 0076, DK-01) |
| Several screens | Icons on the main screen only | Icons on the main screen; positions per resolution | One grid across all screens | One Folder View per screen | The main screen, following it; places kept per grid shape (DK-01) |
| Live | FSEvents | `ReadDirectoryChangesW` | `Gio.FileMonitor` (inotify) | KDirWatch (inotify) | inotify through Evidence's watcher, arrivals animated (DK-01) |

### Icons and names

| | macOS | Windows 11 | GNOME (DING) | KDE (Folder View) | SherlockOS |
| --- | --- | --- | --- | --- | --- |
| Pictures | Previews of the content (Quick Look), photos upright | Thumbnails of photos and videos | freedesktop thumbnails | Previews by plugin, on by default for pictures | Evidence's thumbnails (freedesktop cache, EXIF orientation, HEIC), asked lazily, the type icon meanwhile (DK-01) |
| Sizes | 16 to 128, grid spacing, text 10 to 16 | Small, medium, large, Ctrl + wheel | Tiny, small, standard, large | Slider, label width, lines of text | Icon size and label size (DK-04); Ctrl + wheel (DK-04) |
| Label | Two lines, cut in the middle; the whole name when selected | Two lines; whole name when selected; tooltip with type, size, date | Two or three lines; whole name on hover | Lines set by the user; tooltip | Two lines with an ellipsis; the whole name when selected or under the pointer (DK-01) |
| Label legibility | Text shadow on the wallpaper, a pill when selected | Text shadow, a blue box when selected | Shadow, a rounded selection | Shadow, a selection frame | White over a shadow in the dark theme, dark over a white halo in the light one; a pill of the accent under a selected name, a rounded backdrop under the picture (DK-01) |

### Arranging

| | macOS | Windows 11 | GNOME (DING) | KDE (Folder View) | SherlockOS |
| --- | --- | --- | --- | --- | --- |
| Free places | Anywhere; « Aligner sur la grille » optional | Snapped to a grid; free if « Align to grid » off | Snapped to a grid | Snapped to a grid, can be locked | Snapped to a grid, the place of each file kept (DK-01); anywhere when « Aligner sur la grille » is off (DK-04) |
| Sort | Name, kind, date (modified, created, added, opened), size, tags; « Ranger » once or kept | Name, size, type, date; auto-arrange kept | Name, date, size, type, kept | Manual, name, size, type, date | « Ranger par » name, kind, date, size, kept until moved by hand; « Aligner » (DK-01) |
| New items go | Next free place from the top right | Next free place from the top left, a column downwards | A corner chosen in the settings, top left by default | Next free place from the top left, a column downwards | Next free place from the top left, a column downwards, under the bar, the places first (Q-318; the top right of DK-01 before) |
| The room | The whole screen less the menu bar and the Dock | Edge to edge, the leftover shared between the cells | Edge to edge less a margin | The cells spread over the whole area | Edge to edge, 12 points of margin, the leftover shared between the cells in whole pixels (Q-318) |
| Groups | Stacks by kind, date or tags, unfolded in place | None | Stacks by type (option) | None | Not yet: a later lot (see "What is not done yet") |

### Selection and keyboard

| | macOS | Windows 11 | GNOME (DING) | KDE (Folder View) | SherlockOS |
| --- | --- | --- | --- | --- | --- |
| Mouse | Click, Cmd, Shift, rubber band | Click, Ctrl, Shift, rubber band | Click, Ctrl, Shift, rubber band | Click, Ctrl, Shift, rubber band, hover markers | Click, Ctrl, Shift, rubber band (DK-01) |
| Keyboard | Arrows, type-select, Cmd+A, Return renames, Cmd+O opens | Arrows, type-select, Ctrl+A, F2, Enter opens | Arrows, Ctrl+A, F2, Enter | Arrows, Ctrl+A, F2, Enter | Arrows with a focus ring, Shift + arrows, Home, End, type-select, Ctrl+A, Escape (DK-01); F2, Enter, Delete (DK-02) |

### Actions

| | macOS | Windows 11 | GNOME (DING) | KDE (Folder View) | SherlockOS |
| --- | --- | --- | --- | --- | --- |
| Open | Double-click, Cmd+O | Double-click, Enter | Double-click or single, Enter | Single or double click, Enter | Double-click, Enter, the default application of `mime-apps` (DK-02) |
| Rename | In place, Return | In place, F2 | A popover, F2 | In place, F2 | In place, F2, the extension left out of the first selection (DK-02) |
| Trash | Cmd+Backspace, Cmd+Z undoes | Del, Ctrl+Z undoes | Del, a toast with « Annuler » | Del, Ctrl+Z | Del, a toast with « Annuler », Ctrl+Z (DK-02) |
| Clipboard | Copy, paste (Cmd+Option+V moves) | Cut, copy, paste | Cut, copy, paste, with Nautilus | Cut, copy, paste, with Dolphin | Cut, copy, paste, the same clipboard as Evidence (DK-02) |
| Drag and drop | Out to any app, in from any app, spring-loaded folders, to the Dock | Out, in, onto the taskbar | Out, in, with Nautilus | Out, in, with Dolphin | Out and in, with Evidence, the Dock and applications; onto folders, spring-loaded, and the trash (DK-03) |
| Downloads | Safari's « Emplacement des téléchargements » can be « Bureau »; AirDrop always lands in Downloads | The browser's folder, Downloads by default | The browser's folder | The browser's folder | « Fichiers AirDrop sur le bureau » and « Téléchargements sur le bureau » (Firefox), off by default (DK-05) |
| New items | No mark on the desktop; a blue dot on a new application in Launchpad | None | None | None | A dot of the accent until the item is selected, a ring as it lands (DK-05) |

### Menus

| | macOS | Windows 11 | GNOME (DING) | KDE (Folder View) | SherlockOS |
| --- | --- | --- | --- | --- | --- |
| On the background | New Folder, Get Info, Change Desktop Background, Use Stacks, Sort By, Clean Up, Show View Options | View, Sort by, Refresh, Paste, New, Display settings, Personalize | New Folder, New Document, Paste, Undo, Select All, Arrange, Show Desktop in Files, Open in Terminal, Change Background, Display Settings, Desktop Icons Settings | Create New, Paste, Undo, Refresh, Select All, Icons, Configure Desktop | « Nouveau dossier », « Nouveau document », « Coller », « Ranger par », « Aligner », « Tout sélectionner », « Afficher dans Evidence », « Changer le fond d'écran… », « Réglages d'affichage… » (DK-02); « Réglages du bureau… » (DK-04) |
| On items | Open, Open With, Move to Trash, Get Info, Rename, Compress, Duplicate, Quick Look, Copy, Share, Tags | Open, Open with, Cut, Copy, Rename, Share, Delete, Properties | Open, Open With, Cut, Copy, Rename, Move to Trash, Properties, Show in Files | Open, Open With, Cut, Copy, Rename, Move to Trash, Properties | « Ouvrir », « Ouvrir avec », « Renommer », « Copier », « Couper », « Mettre à la Corbeille », « Envoyer à un appareil Apple… », « Demander à Sherlock », « Afficher dans Evidence », « Lire les informations » (DK-02) |

### Reaching the desktop

| | macOS | Windows 11 | GNOME (DING) | KDE (Folder View) | SherlockOS |
| --- | --- | --- | --- | --- | --- |
| Shortcut | Cmd+F3, Fn+F11: the windows pushed to the screen's edges | Win+D: every window minimized, Win+D again restores them; Win+M minimizes only | Super+D (some setups) | Meta+D (Peek at Desktop) | Super+D: the windows slide off the sides, the same keys bring them back (DK-06) |
| Pointer | Hot corner « Bureau » (none by default), a click on the wallpaper (Sonoma) | The sliver at the right end of the taskbar, bottom right | None by default | Screen edges | A hot corner, bottom right by default, any corner or none in Control Room (DK-06) |
| Gesture | Spread with thumb and three fingers | Four fingers down | None | None | Not in these lots |

### Settings

| | macOS | Windows 11 | GNOME (DING) | KDE (Folder View) | SherlockOS |
| --- | --- | --- | --- | --- | --- |
| Where | Finder settings, View Options, Desktop & Dock | Desktop icon settings, View menu | Extension settings | Desktop settings, Icons tab | Control Room › « Bureau » (DK-04) |
| What | Show items (disks, servers, media), icon size, text size, label position, previews | Which system icons; sizes | Size, corner for new icons, home, trash, drives, network | Size, arrangement, sorting, previews, filter | Icons on or off (on by default), icon size, label size, home, trash, disks, servers (DK-04) |

## Architecture (lot DK-01)

`desktop-icons` is started by the session with the bar and the dock (`keep`, started again if it
stops), never in the game mode. It covers its screen on the **background layer**, over the
compositor's wallpaper and under the windows, with a neutral exclusive zone: the room the bar and
the dock leave (`docs/compositor.md`, "Anchored surfaces"). Its namespace, `desktop`, is one of
the compositor's `MAIN_SCREEN_LAYERS`: it lies on the main screen and follows it. Why a client
and not the compositor: ADR 0076.

| File | Role |
| --- | --- |
| `src/lib.rs` | The surface (`surface()`: four anchors, background layer, keyboard on demand), the daemon on the shell socket |
| `src/items.rs` | The folder (`XDG_DESKTOP_DIR` from `user-dirs.dirs`, else `~/Bureau`), read with Evidence's `listing::read_dir`, hidden files left out unless the settings show them; the orders of « Ranger par » |
| `src/places.rs` | The home folder, the trash, the disks and the servers shown beside the files (DK-04) |
| `src/grid.rs` | The grid: cells from the icon and label sizes, sharing the work area, slots counted from the left edge, placing kept slots first then the others on the nearest free cell, a group moved together, the arrows |
| `src/positions.rs` | The places kept between sessions, in `$XDG_STATE_HOME/sherlockos/desktop-icons`; a place between cells when the grid is off (DK-04) |
| `src/launchers.rs` | The launchers (`.desktop`): their name and digest read off the interface thread, those allowed to run, in `$XDG_STATE_HOME/sherlockos/desktop-launchers` (Q-318) |
| `src/label.rs` | Names on two lines, cut after a space, a dash, an underscore or a dot, the last line shortened in its middle (`sherlock_ui::ellipsis`); measured once and cached |
| `src/pictures.rs` | Type icons from the icon theme (Evidence's `TypeIcons`), folder faces, thumbnails from Evidence's `thumbs` |
| `src/app.rs` | The state: entries, slots, selection, pointer and keyboard, the watcher, arrivals |
| `src/view.rs` | The drawing: tiles, labels, lasso, dragged copies |
| `sherlock-ui/src/desktop.rs` | The tokens: sizes, spacings, colours of labels and backdrops |

**The grid.** A cell is the icon (64 points by default) with its padding, and two lines of label (12
points); its width is the icon plus 44 points, at least 84. Cells fill **from the top left, a
column downwards**, then the next column to the right, as on Windows and KDE (lot Q-318): the home
folder, the trash, the disks, then the files, in one order, none split to another side. DK-01
filled from the top right, as macOS; the owner's desktop of 16 December had the trash and
`steam.desktop` against the right edge, the home folder he had moved at the left. The grid starts
12 points inside the room left by the bar and the dock, and its cells share all that room: as many
as fit, each widened by the rest divided between them, in whole pixels, as KDE spreads them. DK-01
counted the cells from the right and left the rest of a cell on the left, 68 points on a screen of
1,920, so an icon dragged to the left stopped 80 points from the edge. The grid is the surface's
size as the compositor gives it, in logical points (the screen's scale applied); before that size
comes, nothing is written.

**Places.** Every file keeps its slot, column and row, written for each shape of the grid (columns ×
rows) as Windows keeps one per resolution: a screen of another size gets its own places, and starts
from those of the last shape used, brought inside. A slot outside the grid comes back to the nearest
free cell; a full grid piles what is left on its last cell. A new file takes the first free cell.
The file is written atomically, readable by the user only, at most 2 MiB and 8 shapes:

```text
version ⇥ 2
17x8 ⇥ 0 ⇥ 0 ⇥ Notes.txt
17x8 ⇥ 2.25 ⇥ 0.5 ⇥ Photo.jpg
17x8 ⇥ 0 ⇥ 1 ⇥ /trash
```

The columns count from the left since lot Q-318 (`version ⇥ 2`). A file without that line comes
from DK-01, its columns counted from the right; it also held the place of every item, those never
moved included, so read as it was it would have kept the trash and the files against the right
edge: its places are left once, the items fill from the top left, and every place is kept again
from then on.

A name is written with `%` before the bytes that would break its line, so any name of the file
system reads back, UTF-8 or not. A column or a row with decimals is a place between cells, left
there with the grid off (DK-04); the places beside the files are kept under a key that starts
with `/`, which no file name can: `/home`, `/trash`, `/disk<id>`, `/server/<address>`.

**« Ranger par ».** Name, kind, date (newest first) or size (largest first), folders first, in the
order of the grid: the order is kept, new files come in it, until an icon is moved by hand. «
Aligner » packs the icons from the first cell in their current order, and keeps the places. Both
come in the desktop's menu with DK-02. The order chosen is a setting of `desktop.conf` (DK-04),
the same in the menu and in Control Room; the places beside the files come first, in their own
order.

**Pictures.** The type icon of the theme, or the folder's face (Documents, Downloads…), at once from
a cache, found on a thread in batches of 500 for the visible items only. Photos and videos get
Evidence's thumbnails (the freedesktop cache shared with Evidence, EXIF orientation, HEIC), three at
a time, only for the items on screen, 400 kept in memory.

**Names.** Two lines at rest. Under the pointer or selected, the whole name, on as many lines as the
screen has room for below the icon, drawn over the neighbours. In the dark theme white text over a
dark shadow, in the light theme dark text over a white halo: the wallpapers have a variant per
theme, and each label reads on its own; a selected name sits on a pill of the accent colour, its
picture on a rounded backdrop.

**Selection.** A click selects; Ctrl adds or removes; Shift takes the range in the grid's order from
the last item clicked; a click on the desktop clears it. A press on a selected item keeps the group,
so that it can be dragged; released without moving, the item is selected alone. A drag from the
desktop draws a lasso (Evidence's style), which selects what it crosses, added to the selection with
Ctrl or Shift. A click on the desktop also leaves every window inactive, as macOS does with a click
on the wallpaper.

**Keyboard.** The desktop has the keyboard after a click on it. The arrows go to the nearest item
their way, with a focus ring (Shift extends the selection); Home and End go to the first and last
items; Ctrl+A selects all; Escape clears; typing a name's beginning selects it, accents aside,
within a second between letters.

**Moving.** An item dragged past 4 points follows the pointer with the selection, the originals left
faded; dropped on the grid, the group keeps its shape, around the items already there.

**Live.** Evidence's watcher (inotify) reads the folder again when it changes, 100 ms after the last
change. A new file fades and slides in, one leaving fades out (`motion::Appear::ROW`, a stagger
between several), and nothing moves with reduced motion. The selection follows the files by their
paths; a file renamed by the desktop keeps its place (DK-02).

**Performance.** The folder is read off the interface thread; placing 5,000 items takes well under
200 ms; only the items on the screen are drawn, measured and given pictures. A desktop of 3,000
files is laid at once (`tests/desktop.rs`).

## Actions and menus (lot DK-02)

The desktop does what Evidence does to the same files, with Evidence's own operations
(`evidence::ops`, `trash`, `undo`, `transfer`), off the interface thread (`src/actions.rs`).

| File | Role |
| --- | --- |
| `src/actions.rs` | Rename, the trash, paste (copied, or moved when cut, a taken name kept as « nom (copie) »), « Nouveau dossier », « Nouveau document », undo; each gives the step that undoes it |
| `src/commands.rs` | Opening and the programs started, the rename, the toast, the clipboard, the menus and their popups |
| `src/menu.rs` | The lines of the two menus and of their submenus, and the keyboard's way through them |
| `sherlock-ui/locales/*/desktop.ftl` | The desktop's words |

**Open.** A double click, Enter or Ctrl+O opens what is selected: a folder in Evidence, a file
with the default application of its type (`mime-apps`, the same associations as Evidence and
Control Room’s default applications page), the files sharing an application in one launch, a file
of no known type with `xdg-open`. A program is never run this way (audit I-14); a launcher runs
once allowed (below).
Each program starts in a systemd scope of its own with an activation token of the desktop's
surface: its window comes forward. « Ouvrir avec » lists the applications of the selection's
type, the default first, at most eight.

**Launchers (lot Q-318).** A `.desktop` file on the desktop is shown as its application: the
`Name` of its `[Desktop Entry]` in the session's language (`Name[fr_FR]`, `Name[fr]`, then `Name`)
and its `Icon` from the icon themes, never its file name; `steam.desktop` reads « Steam » under
Steam's icon. A double click starts its application (`Exec`, its field codes expanded without
files, in a terminal when it asks, from its `Path`), with the trust GNOME asks for: a launcher
never allowed asks first, in the middle of the screen, « Lancer « Steam » ? », what it will run
shown, « Annuler » or « Autoriser et lancer »; Escape or a click beside it says no, Enter never
says yes. Allowed, it is remembered by the SHA-256 of its content in
`$XDG_STATE_HOME/sherlockos/desktop-launchers`, and starts at once from then on. A launcher rewritten
is another one and asks again, where GNOME's `metadata::trusted` stays on a rewritten file; the
file is read once at the double click and what starts is what those bytes say, so nothing changes
between the question and the start. « Autoriser le lancement » in its menu allows it, or no longer,
as GNOME's « Allow Launching ». A file named `.desktop` that is no application (a link, hidden, no
`Exec`) keeps its file name and is never run; any other program still never runs by a double
click (audit I-14).

| | macOS | Windows 11 | GNOME (DING) | KDE (Folder View) | SherlockOS |
| --- | --- | --- | --- | --- | --- |
| Launcher shown as | An alias: its name, its target's icon | A shortcut (`.lnk`): its name without `.lnk`, its target's icon, a small arrow | `Name` and `Icon` once trusted, the file name and a generic icon before | `Name` and `Icon` | `Name` in the session's language and `Icon` (Q-318) |
| Double click | Opens the target; an app downloaded is asked about once by Gatekeeper | Runs the target; a file from the internet (Mark of the Web) asks once, « Always ask » unticked | Untrusted: « Untrusted Desktop File », « Trust and Launch » sets `metadata::trusted` and the executable bit | Not executable: « Untrusted Program », run anyway or make it executable | Not allowed yet: asked once, remembered by its content's digest; asked again once rewritten (Q-318) |
| Remembered by | The quarantine attribute removed | The Zone.Identifier stream removed | A gvfs attribute on the file | The executable bit | A digest in the desktop's state, the file untouched |

**Rename.** F2, or « Renommer », opens a field in place of the name, wider than the cell and
kept inside the screen, the name selected without its extension; Enter or a click elsewhere
gives the name, Escape leaves it. The item keeps its place on every grid shape: the places'
file follows the new name (`Positions::rename`).

**The trash.** Delete (or Ctrl+Backspace) puts the selection in the user's trash
(freedesktop Trash 1.0, as Evidence); a toast at the bottom of the screen says what went, with
« Annuler », for six seconds. Ctrl+Z undoes the last step (a rename, a trash, a paste, a new
item) and Ctrl+Shift+Z does it again, fifty steps deep. Nothing is ever deleted for good: on a
disk without a trash, the toast says so and nothing goes.

**The clipboard.** Ctrl+C and Ctrl+X give the files to the session's clipboard as Evidence does
(`x-special/gnome-copied-files`, `text/uri-list`, the paths as text), through Evidence's thread
on the desktop's own Wayland connection (`evidence::dnd`); Evidence, Files, Dolphin and the
applications paste them, and Ctrl+V on the desktop pastes what they copied. A toast says what was
copied. A cut item is pasted once.

**New items.** « Nouveau dossier » (Ctrl+Shift+N) and « Nouveau document » › « Document texte »
or a template of `XDG_TEMPLATES_DIR` (`~/Modèles`, as GNOME's) make the item where the menu was
opened, as macOS does, and open its rename at once.

**The menus.** A right click on an item opens the items' menu (the item selected alone if it
was not); beside the items, the desktop's menu. The menu key and Shift+F10 open them from the
keyboard, at the item under the cursor. They are Evidence's context menus: glass, shortcuts on
the right, submenus beside their line (« Ouvrir avec », « Demander à Sherlock », « Nouveau
document », « Ranger par » with the order in effect checked), the arrows, Enter and Escape.
« Changer le fond d'écran… » and « Réglages d'affichage… » open Control Room on « Apparence »
and « Écrans »; « Afficher dans Evidence » and « Lire les informations » start Evidence with
`--select` and `--properties` (`docs/evidence.md`, « Start »).

**Over the windows.** The menus are `xdg_popup`s of the desktop's surface, which lies under the
windows. The compositor draws the menus of the bottom and background anchored surfaces with the
windows' menus, in front of the windows and the bar, and gives them the pointer there
(`render::push_low_popups`, `State::low_popup_hit`): a menu opened on the desktop beside a
window shows over it, as on macOS. The toast is a popup too, which does not take the keyboard.

## Drag and drop (lot DK-03)

The desktop drags and drops as Evidence does, with Evidence's thread on its own Wayland
connection (`evidence::dnd`, `text/uri-list` and `x-special/gnome-copied-files`), so that
everything that takes files from Evidence takes them from the desktop (`src/drop.rs`).

**Out.** Items pressed and moved past the threshold go out as a Wayland drag: the selection
whole when the item pressed is in it, else that item alone, shown by the picture of Evidence's
drags (the first three cards fanned, their icons or a photo's thumbnail, the count). They stay
in their cells, dimmed, while the drag lasts. Dropped on Evidence, a folder of it or one of its
places, they are moved or copied there; on the dock, an application opens them and the trash
takes them; any application that takes files (a browser, a mail, a document) gets their paths.

**Back on the desktop.** Dropped on the desktop itself, they land under the pointer, the group
keeping its shape, as a move on the grid does: the files are not touched. With Ctrl they are
copied there (« nom (copie) »), with Alt or Ctrl+Shift linked.

**In.** Files dragged in from Evidence or another application land in the desktop's folder,
from the cell they are dropped on, the nearest free cells after it, and are selected; the
others keep their places. A move from another disk is a copy, as on macOS, unless Shift is held.
Ctrl+Z takes them back.

**Onto a folder.** A folder of the desktop under the pointer is lit, ringed with the accent,
and takes the files: moved, copied or linked into it, said in a toast with « Annuler ». A folder
is never dropped into itself. Held over it for `SPRING_DELAY` (0.8 s), the folder opens in
Evidence under the pointer, where the drag goes on, as the Finder's spring-loaded folders.

## Settings (lot DK-04)

Control Room has a page « Bureau », in « Personnalisation » after « Apparence »
(`control-room --page desktop`), found by its search (« bureau », « icônes », « corbeille »,
« clé USB », « fichiers cachés »…). The desktop's menu ends with « Réglages du bureau… », which
opens it, as GNOME's « Desktop Icons Settings » and the Finder's « Show View Options ».

| Setting | Default | What it does |
| --- | --- | --- |
| « Afficher les icônes sur le bureau » | On | Off, the wallpaper alone: no icon, a menu of « Changer le fond d'écran… », « Réglages d'affichage… » and « Réglages du bureau… » |
| « Taille des icônes du bureau » | 64 points | 32 to 128, by 4; Ctrl + the wheel on the desktop changes it by 8 a notch, as on Windows, and writes it |
| « Taille des noms du bureau » | 12 points | 10 to 16, as the Finder's text size |
| « Afficher l'aperçu des fichiers » | On | Photos, PDFs and videos show their content; off, their type icon |
| « Ranger les icônes par » | « Aucun ordre » | Name, kind, date or size, as « Ranger par » in the desktop's menu; an icon moved by hand comes back to « Aucun ordre » |
| « Aligner sur la grille » | On | Off, an icon stays where it is dropped, between cells, as on macOS: it holds the cell nearest to it, which new files leave free; dropped onto another icon, it takes the free cell nearest |
| « Afficher les fichiers cachés du bureau » | Off | The files whose name begins with a dot |
| « Dossier personnel », « Corbeille sur le bureau », « Disques externes », « Serveurs connectés » | On | The places shown beside the files, below |

The file is `$XDG_CONFIG_HOME/sherlockos/desktop.conf` (`desktop_config::desktop`), lines of
`key = value` that Control Room and the desktop both write, each only the keys it changed:

```text
icons = on
icon-size = 64
label-size = 12
arrange = none
snap = on
previews = on
hidden = off
home = on
trash = on
disks = on
servers = on
```

The desktop follows the file live, by Evidence's watcher on its folder: a change in Control Room
shows at once, the grid laid again for new sizes. What the desktop writes itself (« Ranger par »,
an icon moved by hand, Ctrl + the wheel) is not read back while it is being written.

**The places beside the files.** As GNOME's desktop icons and the Finder's « Afficher ces
éléments sur le bureau », with the pictures of SherlockOS's theme:

- « Dossier personnel » opens the home folder in Evidence; « Corbeille » opens Evidence on
  `trash:///`, its picture full or empty as the trash is (watched); files dropped on it go to the
  trash, with « Annuler », and it never springs open.
- The disks Evidence's sidebar shows as external (USB keys, external disks, memory cards, CDs),
  mounted and unlocked, from UDisks live: they come when plugged in and go when ejected. Their
  menu has « Éjecter » (or unmount when they cannot be ejected), as the Finder's.
- The servers gvfs has mounted (Evidence's « Se connecter à un serveur »), with « Se
  déconnecter ».

A place opens, takes files dropped on it, can be moved on the grid and selected with the files;
it is never renamed, copied, cut, sent nor put in the trash, nor dragged out of the desktop. Its
menu is « Ouvrir », « Éjecter » or « Se déconnecter », « Lire les informations ».

## What arrives (lot DK-05)

**Benchmark.** macOS lets Safari save its downloads on the desktop (« Emplacement des
téléchargements »), but AirDrop always lands in Downloads; GNOME leaves the folder to the
browser, and neither marks what lands on the desktop (macOS only marks a new application in
Launchpad, with a blue dot). SherlockOS offers both on the desktop, chosen in one place, and
marks what lands.

Control Room › « Bureau » has a card « Ce qui arrive »:

| Setting | Default | What it does |
| --- | --- | --- |
| « Fichiers AirDrop sur le bureau » | Off | The sharing agent (`share-agent`) reads `desktop.conf` as each receiving window opens and gives `owly receive` the desktop folder (`XDG_DESKTOP_DIR`) instead of « Téléchargements »; the notification « Afficher » shows the file there. Control Room › « Appareils Apple » shows the folder chosen |
| « Téléchargements sur le bureau » | Off | Firefox, SherlockOS's browser, saves its downloads on the desktop from its next start: the desktop writes a marked block in the `user.js` of each of the owner's profiles (`~/.mozilla/firefox` and `$XDG_CONFIG_HOME/mozilla/firefox`, from their `profiles.ini`), the rest of the file untouched; turned off, the block sets Firefox back on its default folder (`src/downloads.rs`) |
| « Signaler les nouveaux éléments » | On | A file that lands on the desktop while it shows gets a dot of the accent at the top right of its picture, and a ring that fades over 1.6 s as it lands (none with reduced motion); the dot goes once the item is selected or opened. The first read of the folder, the places and what the desktop makes itself (selected at once) are not marked |

The keys of `desktop.conf` are `airdrop-on-desktop`, `downloads-on-desktop` and `mark-new`.

## Showing the desktop (lot DK-06)

**Benchmark.** Windows' Win + D minimizes every window and the same keys restore them; its
« Afficher le bureau » is the sliver at the bottom right of the taskbar. macOS's « Afficher le
bureau » (F11, or a hot corner when chosen) pushes the windows to the screen's edges, keeping
their places, and brings them back the same way or when a window is chosen. SherlockOS takes
the gesture of each: Super + D as Windows, a corner at the bottom right as Windows' sliver, and
the windows moved aside as macOS does, not minimized, so that each comes back to its place,
size and order without going through the dock.

- **Super + D**, or the pointer pushed into the **hot corner**: the windows of the active
  workspace slide off the screens, each to the side it is nearer (the snap spring), and leave
  the keyboard; the desktop and its icons are free to click and to drop on. A file dragged to
  the corner shows the desktop too, to be dropped there, as on macOS.
- **Again** (Super + D, or the corner after the pointer left it): they slide back, and the
  keyboard goes to the window that had it.
- **A window brought to the front** meanwhile (the dock, a click on a preview, a window that
  opens) and **Mission Control** bring them all back, as on macOS.
- The windows are not moved for the clients: they are drawn shifted (`State::workspace_shift`)
  and take no click while aside, so no application is told to move or to resize.
- Control Room › « Bureau » › « Afficher le bureau » › « Coin actif »: bottom right by default,
  any other corner, or none (`hot-corner` in `desktop.conf`, read by the compositor every 2 s).
  The keyboard page lists Super + D. The game mode and the lock screen take neither.

The code is `desktop/compositor/src/show_desktop.rs` (`docs/compositor.md`, "Showing the
desktop").

## Accessibility

- Every action of the pointer has its keys: the arrows, Home, End, Ctrl+A, type-select, Escape
  (DK-01); Enter, F2, Delete, the menu key and Shift+F10 (DK-02).
- Reduced motion (`motion::reduced`): arrivals and departures are instant.
- Both themes: the labels are white over a shadow in the dark theme, dark over a white halo in the
  light one; the accent, the focus ring and the backdrops follow the theme (captures in both).
- The screen reader: iced 0.14 exposes nothing to AT-SPI yet, as for the rest of the shell; each
  item's name is its accessible name once the toolkit does (`docs/sherlock-ui.md`).
- The lock screen covers the desktop, which is not drawn under it; the game mode does not start
  it.

## Tests

- `desktop/desktop-icons/src/*.rs`: the grid (fill order, kept places, a smaller screen, a full
  grid and 5,000 items, a group moved, the arrows, the hit areas), the places file (any name, a
  new shape, broken lines), the labels, the folder, the pictures asked a few at a time.
- `desktop/desktop-icons/tests/desktop.rs`: the desktop from a real folder, without a screen:
  the fill order, clicks with Ctrl and Shift, a group pressed, the lasso, a move kept for the
  next session, a group dropped around another item, « Ranger par » and « Aligner », the
  keyboard, arrivals and departures, 3,000 files; and the captures.
- `desktop/desktop-icons/src/actions.rs`, `menu.rs`: a rename and its undo, the trash and back,
  a paste that keeps both names and a cut that moves, new items' names and the templates; the
  lines each menu offers, the keyboard through them.
- `desktop/desktop-icons/tests/desktop.rs` (DK-02): a double click and Enter open, F2 renames and
  the item keeps its place, Delete and the toast's « Annuler », the menus on a right click and
  their keys, a new folder where the menu was opened, Ctrl+C; and the captures of the menus, the
  rename field and the toast.
- `desktop/desktop-icons/tests/desktop.rs` (DK-03): a drag out of the selection or of the item
  pressed alone, dropped back where the pointer is; a drop on a folder, its toast and its spring,
  a folder never dropped on itself; files dropped from elsewhere in the cell of the drop, copied,
  linked; and the capture of a drag over a folder.
- `desktop/desktop-icons/tests/desktop.rs` (DK-04): the settings followed live (sizes, hidden
  files, icons off and their menu, « Réglages du bureau… » opening Control Room on « Bureau »),
  Ctrl + the wheel, an icon off the grid kept where it was dropped in the next session and back
  on its cell with the grid on, the places (their order, a USB key mounted, the trash opened on
  `trash:///`, never renamed nor copied nor dragged out, their menus, the trash never springing
  open); and the capture of the places, `desktop-icons-places` (the home folder, the full trash, a
  USB key, larger icons, a document left off the grid), written by the tests but not yet among the
  references, as Control Room's `control-room-desktop-*`. `desktop/desktop-config/src/desktop.rs`: the file's
  defaults, a write that keeps the other keys, sizes kept to their steps.
  `desktop/control-room/src/search.rs`: the page and its settings found.
- `desktop/desktop-icons/tests/desktop.rs` (DK-05): a new file marked until selected, nothing
  marked with the setting off, the arrival's ring; « Téléchargements sur le bureau » written in
  a Firefox profile and set back; the capture `desktop-icons-new`. `src/downloads.rs`: the
  profiles read, the block added, replaced and set back with the rest kept.
  `desktop/share-agent/src/controller.rs`,
  `the_files_land_on_the_desktop_when_the_owner_chooses_it`.
- `desktop/compositor/tests/show_desktop.rs` (DK-06): Super + D moves the windows aside, none
  takes a click, the keyboard leaves them, and again brings them back where they were with the
  keyboard; a window activated or Mission Control brings them back; the hot corner triggers
  once per visit, and never when it is off. `src/show_desktop.rs`: the side each window goes
  to, the corner's last pixels.
- Lot Q-318: `src/grid.rs`, `the_cells_reach_every_edge_of_the_work_area` (1920 × 980 and
  four other screens and sizes: the first column at the left margin, the last within a pixel a
  column of the right one, each corner cell under the pointer, a drop past an edge in the cell
  along it); `src/positions.rs`, the file of DK-01 left once; `src/launchers.rs`, the name in the
  session's language, the files that are no application, the launchers allowed kept and asked
  again once changed. `tests/desktop.rs`: `everything_fills_from_the_top_left_and_every_edge_cell_is_reachable`
  (the owner's desktop: home, trash, `steam.desktop` in the first column, dragged to the right
  edge, the bottom right corner and back to the left edge), `a_launcher_shows_its_applications_name_and_icon`,
  `a_launcher_asks_once_then_starts_its_application`, and the capture `desktop-icons-launcher`.
- `desktop/compositor/tests/window_menus.rs`,
  `a_desktop_menu_over_a_window_is_drawn_in_front_and_takes_the_click`.
- `desktop/compositor/tests/headless.rs`, `a_neutral_surface_mapped_first_leaves_the_bars_zone`:
  the desktop mapped before the bar is given the room the bar leaves.
- `desktop/compositor/tests/session.rs`: the session starts `desktop-icons` with the desktop,
  not with the game mode.

| Capture | |
| --- | --- |
| At rest: a document, a folder, a PDF, a photo's thumbnail, a long name on two lines | ![](../desktop/visual-check/references/desktop-icons-rest.png) |
| Two items selected, the keyboard's ring, the pointer over a long name | ![](../desktop/visual-check/references/desktop-icons-selected.png) |
| On a white wallpaper, light theme | ![](../desktop/visual-check/references/desktop-icons-white-light.png) |
| The lasso | ![](../desktop/visual-check/references/desktop-icons-lasso.png) |
| Two items dragged | ![](../desktop/visual-check/references/desktop-icons-drag.png) |
| The items' menu, « Ouvrir avec » open (DK-02) | ![](../desktop/visual-check/references/desktop-icons-menu.png) |
| The desktop's menu, « Ranger par » open, light theme | ![](../desktop/visual-check/references/desktop-icons-desktop-menu-light.png) |
| A rename in place, and the toast with « Annuler » | ![](../desktop/visual-check/references/desktop-icons-rename.png) |
| A document dragged out, dimmed in its cell, over a folder lit to take it (DK-03) | ![](../desktop/visual-check/references/desktop-icons-drop.png) |
| `steam.desktop` shown as « Steam », and the question before it first runs (Q-318) | ![](../desktop/visual-check/references/desktop-icons-launcher.png) |

## The lots

| Lot | What |
| --- | --- |
| DK-01 | The surface, the folder, pictures and names, the grid with kept places, « Ranger par » and « Aligner » in the code, selection with the pointer and the keyboard, moving icons, the live watch, the main screen |
| DK-02 | Actions and menus: open (double-click, Enter, « Ouvrir avec »), rename in place (F2), the trash with a toast and « Annuler », cut, copy and paste with Evidence's clipboard, « Nouveau dossier », « Nouveau document »; the desktop's menu and the items' menu |
| DK-03 | Drag and drop out of the desktop and into it, with Evidence, the dock and the applications; onto a folder and the trash |
| DK-04 | Control Room › Bureau: icons on or off (on by default), icon size, label size, home, trash, disks and servers on the desktop; `desktop.conf` |
| DK-05 | AirDrop and downloads landing on the desktop, when the user chooses it |
| DK-06 | « Afficher le bureau »: Super+D and a hot corner, in the compositor |

## What is not done yet

- Stacks (macOS's piles by kind or date) and Windows' auto-arrange are left for after these
  lots.
- A desktop on each screen: the icons stay on the main screen, as on macOS and Windows.
