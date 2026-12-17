# Evidence

Evidence is the file manager of the desktop (lot D-27). It browses folders, copies, moves,
renames, sends to the trash and restores, previews files, shows the git state of each file,
and lists disks, USB keys and cards. The design board `docs/design/planches/Fichiers.dc.html` is the
reference for its look. Its interface texts are French and live in `sherlock_ui::texts::evidence`.

```sh
cargo run --release -p evidence            # opens the home folder
cargo run --release -p evidence -- ~/Projets   # opens a folder
```

Use `--release`: in a debug build, iced and tiny-skia are not optimised and the software
renderer is several times slower (see Performance). Evidence logs the renderer it chose at start
(ADR 0018); `ICED_BACKEND=tiny-skia` forces software rendering.

## Runtime (ADR 0029, lot E-02a)

On Wayland (`WAYLAND_DISPLAY` set), Evidence runs on `iced_exwlshell`, like the shell programs.
Its window is an `xdg_toplevel` made with `NewBaseWindow` (app id `evidence`, client-side
decorations, title « Evidence »), and its daemon starts in `StartMode::Background`, without any
layer surface. This is what lets its menus be real `xdg_popup`s.

The right-click menu and its submenu are popups of their own (lot E-02b), so they leave the
window, as on macOS. The menu's popup is larger than the menu by the room of its shadow, its input
region the menu only. Every surface of Evidence starts transparent (`shell::surface_style`, lot
Q-57): iced's default fills a surface with the theme's background, which painted the room of
the shadow around the menu black. The window paints its own body instead (`theme::window`,
the same color, so it looks the same, under winit too). A capture of the menu's popup on a
transparent background checks that its corner stays clear and the menu itself is painted. Its anchor rectangle is chosen so that the menu's corner lands on the
clicked point both ways: below right, or above left when the compositor flips it at the
screen's edge (`flip_x`, `flip_y`, `slide_x`, `slide_y`). The submenu is a child popup anchored
beside its entry, which the compositor flips to the left the same way. The popups grab the
pointer and the keyboard: the arrows, Enter and Escape drive the menu as before, and a click
outside closes it (`popup_done`). The menu unfolds and folds back inside its popup, which goes
once it has faded out. Under winit, both are still drawn inside the window. The menu of the folders folded behind
« … » in the path bar is a popup the same way, under « … » (lot E-04d): a click outside closes
it at once, Escape or a choice let it fade out first. Under X11, it keeps iced's own runtime on winit. The title
bar's buttons work on both: moving, maximizing and minimizing become `xdg_toplevel` requests, and
closing the window, from its button or from the compositor, ends the program.

The path field's completion list and the tooltips of the toolbar's buttons (back, forward,
search, preview) are popups too (lot E-02c), but without a grab: they leave the keyboard where it
is, so the field keeps typing, Tab, the arrows and Escape while the list follows what is typed.
This uses the `grab` option of `IcedNewPopupSettings`, which the published `iced_exwlshell`
lacks: the repository carries a patched copy in `third_party/iced_exwlshell/`, through
`[patch.crates-io]` (`third_party/iced_exwlshell/SHERLOCKOS.md` says what changed; the change is
proposed upstream). The list's popup is made again when its number of rows or its width changes.
A tooltip waits 600 ms under the pointer, fades in, and goes when the pointer leaves its button;
its input region is empty, so it never takes the hover. Under winit, both stay drawn inside the
window; the other tooltips (title bar, sidebar, tabs) are still iced's, inside the window.

Before choosing, Evidence reads the compositor's globals: `iced_exwlshell` needs `xdg_wm_base` 2
at least, and an older compositor (WSLg's Weston offers version 1) gets the winit runtime
instead, rather than a crash at start.

In SherlockOS's compositor (nested, software rendering): ![](evidence/exwlshell-nested.png)

Differences with winit, found while moving (the ADR's spike): `iced_exwlshell` 0.21.4 sets no
smallest size on the window (`xdg_toplevel.set_min_size`), so `MIN_WINDOW` holds only under
X11, and it has no resize from the edges of a client-side decorated window
(`xdg_toplevel.resize`); winit had none either for a window without decorations.


Glass blurred behind (lot UI-12a): Evidence takes sherlock-ui's `layer-shell` feature, so that
its glass asks the compositor for the blur behind it (`ext_background_effect_v1`, lot D-37):
every popup over its shadow (the right-click menu and its submenu, the menu of « … », the
completion list) and the tooltips' popups, over their rounded shape; and the sidebar, glass of
the palette (`theme::sidebar_glass`) over the desktop blurred behind the window, as the
Finder's: the window's body is painted around it, not under it, in one piece right of it
under the line and the listing (`sherlock_ui::glass::sidebar_window`, lots E-22 and Q-289; test
`no_desktop_shows_between_the_sidebar_and_the_listing`, at 100, 125, 150 and 200 %). Its list
scrolls over the whole glass, its foot fading into opaque glass while more lies below, as Control
Room's (`sherlock_ui::glass::sidebar_list`, lot Q-290). With « Réduire la
transparence », without alpha (software rendering) or on a chip too slow, the glass is opaque or
the compositor lays its veil, as everywhere. The sheets and dialogs (connection, « Aller
au dossier », copy conflicts, emptying the trash, « Autre application… », Quick Look) are, on
Wayland, a popup as large as the window, over it (lot UI-12b): their veil darkens the window and
their glass asks for the window blurred behind it, as macOS's sheets. The popup takes the
keyboard (a grab), as a modal sheet; it is made again when the window's size changes, goes
with the last sheet, and a click in another application (`popup_done`) closes the sheets as
« Annuler » would. Under winit they are drawn in the window. Test:
`the_sheets_are_a_popup_over_the_window` (captures of the sheet's popup at 1366 × 768 and
720 × 460). Test:
`the_sidebar_and_the_popups_ask_for_the_blur` (the regions declared, captures at 1366 × 768 and
720 × 460).
## Architecture

| Module | Role | iced |
| --- | --- | --- |
| `listing` | Reads a folder, kind of each entry (folder, file, link, special), labels of each row (date, size, kind), sort by column | no |
| `ops` | Copy, move, rename, duplicate, new folder, on raw (`OsStr`) names. Never overwrites, even in a race; typed errors with French messages | no |
| `trash` | freedesktop Trash 1.0 in `$XDG_DATA_HOME/Trash`: put, list, restore, remove | no |
| `git` | Runs `git status --porcelain=v2` with a locked-down configuration and reads it | no |
| `preview` | First lines of a text file with light highlighting, decoded image, or information | no |
| `devices` | Reads UDisks2 objects, chooses and names volumes, `DeviceSource` trait | no |
| `udisks` | The real `DeviceSource`: UDisks2 on the system bus through zbus, and its watcher | no |
| `icons` | Application icons (hicolor, pixmaps, absolute paths), decoded off the interface thread | no |
| `places` | Favourites from `user-dirs.dirs` | no |
| `clock` | Local time (`localtime_r`, `mktime`) | no |
| `probe` | `--measure`: smoothness measurement | no |
| `log_file` | Its own log beside the session's, `evidence.log`, moved aside past 2 MiB (lot E-21) | no |
| `remote` | Servers by address (lot E-33): addresses read and written, `gio mount` on a pseudo-terminal, its questions, the FUSE folder | no |
| `hosts` | The servers saved in the desktop's vault (`desktop/remote-hosts`), every protocol, shared with Inquiry (lots E-35, E-38) | no |
| `saved_servers` | The old file of servers saved (one address per line), folded into the vault once (lot E-38) | no |
| `selection` | Selected items, cursor and anchor; clicks with Ctrl and Shift, ranges, the lasso and its scrolling at the edges | no |
| `app` | State, messages, keyboard, commands, animations | yes |
| `view` | The window, after the design board | yes |
| `scenarios` | End-to-end tests driven by the keyboard, headless capture | tests |

Started with `trash:///` as its argument (what the dock's trash asks, lot D-21j), Evidence opens
on the trash instead of a folder.

Installed applications, file types and default applications come from the workspace crate
`mime-apps` (`docs/mime-apps.md`), which Control Room will reuse.

No file system access runs in `update` or `view`. Reading a folder (with one `stat` per
entry and the item count of each subfolder), checking which favourites exist, the git
state, the preview (text read and image decoding), the trash listing, copies, moves,
renames, new folders, restoring, emptying the trash, launching programs, reading the
applications and their icons, writing `mimeapps.list` and every device action are tasks on
iced's thread pool. A folder read carries a generation number, so a slow read overtaken by a
newer navigation is dropped. `view` only reads what those tasks cached.

The list is virtualised: only the visible rows and four more above and below are in the
widget tree, between two spacers. Row labels are computed once when the folder is read, icons
are built once (`sherlock_ui::component::icon` caches the SVG handles).

## Safety

- **Special files.** A named pipe, a socket or a device is listed as « Fichier spécial » and
  never opened: the preview opens regular files only, checks the type again on the open
  descriptor, opens with `O_NONBLOCK`, and gives up after 2 s on its own thread. A copy
  recreates named pipes (`mkfifo`) without reading them, and leaves sockets and devices aside
  with a message.
- **git.** Listing a folder must not run code, even from a repository found on a USB key or
  in an archive. Evidence runs git with `GIT_CONFIG_NOSYSTEM=1`, `GIT_CONFIG_GLOBAL=/dev/null`,
  none of the caller's `GIT_*` variables, `--no-optional-locks`, and forced settings that win
  over the repository's `.git/config` and the files it includes: `core.fsmonitor=false`,
  `core.untrackedCache=false`, `core.hooksPath=/dev/null`, no pager, no ask-pass, no external
  diff. It first reads (without running anything) the filter drivers the repository declares,
  then empties each one (`filter.<name>.clean=`, `.smudge=`, `.process=`, `.required=false`),
  which git treats as no filter. Submodules, each with its own configuration, are not entered
  (`--ignore-submodules=all`). A test builds a trapped repository (fsmonitor, clean and process
  filters, an included file) and checks that no command ran while the state is still read.
  Asking the user to trust each repository was the alternative; it adds a question for every
  project folder, for no more safety once the configuration is locked down.
- **No overwrite, even in a race.** Copies create files with `create_new`; renames and moves
  use `renameat2(RENAME_NOREPLACE)` (a plain check then rename on filesystems without it).
- **Failures clean up.** A copy, or a move between disks, that fails removes what it created
  at the destination; the source is untouched. Modification times are kept from one disk to
  another.
- **The path field.** Completion and the check of a typed path run on a thread of their own,
  never on the interface thread nor on iced's pool: a folder that hangs (a network share
  gone) holds that thread only, and no more than four such threads run. A completion reads at
  most 20 000 entries within 500 ms, offers 200 folders at most, and leaves out names that are
  not UTF-8 or hold a control character. A stale read, overtaken by a newer one, is dropped.
  A typed path longer than 4096 bytes, or with a control character, is refused.
- **Images.** The preview reads an image's size from its header before decoding it: beyond
  32 million pixels or 16 384 on a side, only its information shows (a 420 KB PNG can hold
  12000 × 12000 pixels, 430 MB decoded). The decoder may hold 192 MB at most. A decode that is
  no longer the last one asked for, or that ran out of time, stops at its next read, so that
  images run through with the arrows never pile up. That read fails with an error no reader
  retries; `Interrupted` was retried, and the decode spun on its thread (lot Q-91). Application icons: 1 MB per file, 1024
  pixels on a side.
- **Disguised files.** The preview reads the first bytes of the selected file. A program (ELF,
  Windows, `#!`) named like a document, or an image, PDF or ZIP named as another of these
  kinds, gets a warning in salmon above the preview: « Attention : malgré son nom en .pdf, ce
  fichier est un programme. »
- **No program through xdg-open.** A file opened without an application chosen for its type
  goes to `xdg-open`, which on some desktops runs launchers. An executable file, a `.desktop`
  launcher, or a file that starts like a binary or a script, is never handed to it: Evidence
  says it does not run programs. A file that cannot be read in time counts as one.
- **Copies drop setuid and setgid**, as `cp` without `-p` does; the sticky bit of a folder
  stays.
- **Small files stay small.** Trash records and `user-dirs.dirs` are read up to 64 KB, a named
  pipe in their place is never waited on.
- **Renames refuse control characters** (a line feed, an escape, a tab), as they refuse « / ».
- **Names shown safely.** In the listing, the preview and the breadcrumb, a control character
  of a name shows as its picture (␊ for a line feed, ␛ for an escape) and a direction mark
  (U+202E and its kin, which can make a name read « exe.txt » for an `.exe`) as �.
- **Names are bytes.** Copy, move and conflict names keep the exact bytes of a name that is not
  UTF-8; only the display is lossy.

## Languages

Evidence speaks French and English (ADR 0047, lot I-01b): the session's language, French
otherwise, its dates and numbers in the region's formats. Its texts are in
`desktop/sherlock-ui/locales/{fr,en}/evidence.ftl`; see `docs/i18n.md`.

## What it does

- Sidebar: Favourites (home, Desktop, Documents, Downloads, Projets when `~/Projets` exists,
  Pictures, from xdg-user-dirs), Devices, System (system disk, trash). The favourite that
  contains the current folder is active; Home only for the home folder itself.
- Folders are filled (lot E-16, `sherlock_ui::folder`), everywhere: grid, list, columns,
  gallery, preview, sidebar, the completions and the folded crumbs of the path bar, the picture
  of a drag. The home, the folders of xdg-user-dirs (desktop, documents, downloads, pictures,
  music, videos, `places::faces`) and the trash carry their pictogram engraved; any
  other folder is plain. Same square as the glyph they replace, centered, at every scale.
  When SherlockOS's icon theme (lot UI-13) holds a picture of the folder (`folder`,
  `user-home`, `user-desktop`, `folder-documents`, `folder-download`, `folder-pictures`,
  `folder-music`, `folder-videos`, `user-trash`: `Folder::theme_name`), that picture is shown
  instead; no other theme is looked in (lot E-20). They are looked up once per catalog read, off
  the interface thread.
- Colour tags, as the Finder's (lot E-18, `src/tags.rs`): seven colours (red, orange, yellow,
  green, blue, purple, grey), each with a name (by default the colour's, in French). A file's
  tags are names, kept in the extended attribute `user.xdg.tags`, a list separated by commas,
  as the freedesktop "Common Extended Attributes" say: Dolphin and other file managers read
  them. A file system without extended attributes (`ENOTSUP`, `EPERM`) gets them in
  Evidence's file instead, `$XDG_DATA_HOME/evidence/tags` (a path, a tab, the tags). The names
  of the colours are in `$XDG_CONFIG_HOME/evidence/tags`, one per line; a name is trimmed,
  without a comma, 40 characters at most. The tags are read with each item, off the
  interface thread. The menu of the selection has a row of seven dots, before « Mettre à la
  corbeille »: a dot gives its tag to every selected item, or takes it from them all when each
  has it (the Finder's rule); its ring says so. The items change at once, the files are written
  off the interface thread; those that refuse are said in the status bar. An item's tags show
  as dots, overlapping, ringed in the window's colour: after the name in the list, the columns
  and the gallery, before it in the grid.
  The sidebar's « Étiquettes » section (lot E-18b) lists the seven colours, a dot and a name
  each: a click searches the tag through the home folder and its subfolders (the search of lot
  E-15, scope « Sous-dossiers aussi », with the tag's token); the walk reads a file's tags
  before reading the file, so that its bounds keep the tagged items. A right click renames the
  colour in place: the name is checked (no comma, not another colour's), kept, and the files under
  the home folder that had the old name get the new one, off the interface thread. The search's
  « Étiquette » token keeps the items with one of the colours chosen, from a row of dots as
  the menu's. Tags given by another program under a name that is not a colour's are kept on
  the file but not shown. The sidebar scrolls when the sections no longer fit.
- Files show the icon of their type (lot E-16b): the type comes from the name
  (shared-mime-info, as « Ouvrir avec »), the icon from SherlockOS's theme alone
  (`icon_theme::sherlockos::lookup`, lot E-20), in its `MimeTypes` folders: never Adwaita's,
  breeze's or the theme chosen in GTK's or Plasma's settings, even installed.
  The names tried, in order (`MimeDb::icon_names`): the type's own icon (`mime/icons`, else
  `application-pdf` for `application/pdf`), the same for each type it derives from
  (`text/x-csrc`, then `text/plain`), then its generic icon (`mime/generic-icons`, else
  `text-x-generic`, `image-x-generic`, `audio-x-generic`, `video-x-generic`), the first the theme
  has, else its `unknown` (`sherlockos::find_first`). A `.desktop` file shows its application's
  icon (its `Icon` key, `Applications` folders of SherlockOS's theme, then `hicolor`, then the
  user's theme). Until the
  icon is known, the glyph of the family (picture, music, video, else a page). The thumbnails of the
  grid and the gallery (E-14) still come first. Everywhere a file shows: grid, list, columns,
  gallery and its strip, preview tile, front card of a drag. The type of each name and the icon
  of each type are found off the interface thread, 2000 names a pass (`app/type_icons.rs`), and
  kept for the window's life: one file read per type, not per file. A picture icon is decoded
  to 160 px at most, with the bounds of the application icons, once per picture: the types that
  share one (`unknown`) share its handle. The lookup lists each folder of the theme once and
  keeps its answers (`docs/icon-theme.md`, lot E-20).
- Toolbar: back, forward, path bar, git branch, search in the current folder, and at its right
  end the button of the preview (lot E-08). The button, Ctrl+Alt+P (the Finder's Alt+Cmd+P)
  or « Aperçu » in the bar's menu hide the preview and show it again: it slides out to the right
  edge and back in 220 ms, the button lit while it shows. The choice is remembered in
  `$XDG_CONFIG_HOME/evidence/settings` (`preview=on` or `off`, beside the tabs' choices of lot
  E-37), written whole to a temporary
  file then renamed, off the interface thread, and read before the first frame.
- Path bar (lot E-04, after Finder and Nautilus): a breadcrumb as wide as the toolbar allows;
  each segment opens its folder. A name wider than `CRUMB_MAX_WIDTH` keeps its start and its end
  around « … » (`sherlock_ui::ellipsis::fit_middle`); when the segments do not fit the bar,
  those after the first fold behind « … » until the rest fits, so the bar follows the window's
  width; « … » opens the deepest folded folder. Back and forward: the buttons, Alt+← and Alt+→,
  the side buttons of the mouse; parent folder: Alt+↑ or Backspace.

  Ctrl+L, a click on the empty part of the bar, or typing « / » or « ~ » in the listing turn
  it into a text field, the current folder selected (empty in the trash); Maj+Ctrl+G
  (« Aller » menu, « Aller au dossier… ») opens the same field in a sheet under the toolbar, as
  on macOS. In the field:
  - the subfolders that complete the name being typed show in a list under it (hidden ones
    once a dot is typed or when the listing shows them; case ignored); Tab completes to the
    picked one, the only one, or as far as they all agree; the arrows pick; a click opens;
  - `~` is the home folder, a relative path starts from the current folder, `.` and `..` fold,
    a pasted `file://` link is decoded and the blanks around a paste are dropped;
  - Enter opens a folder; a file opens in its default application and is selected in its
    folder;
  - a path that leads nowhere, or where Evidence may not go, shakes the field (450 ms, three
    swings that die out) and says why in the status bar; the field stays open;
  - Escape, a click in the listing, or a navigation give the breadcrumb back.

  « … » opens a menu of the folders it folds, as Finder's path bar does. The sheet lists the
  last 10 folders reached by the field while nothing completes (for the session). The arrows
  scroll the completion list to keep the picked folder in sight. Below 1000 px, the search
  folds to its icon until it is used (a click, or Ctrl+F); Escape or a new folder folds it
  back, and the path bar takes its room (lot E-04c).

  The breadcrumb and the field cross-fade (160 ms each way); the list fades and slides in and
  out; the sheet comes down and fades, over a dimmed window.

  | 1920 × 1080 | Smallest window |
  | --- | --- |
  | ![](evidence/path-field-1080p.png) | ![](evidence/path-field-small.png) |
  | ![](evidence/path-sheet-1080p.png) | ![](evidence/path-sheet-small.png) |

  | 1920 × 1080 | Smallest window | In a WSLg window |
  | --- | --- | --- |
  | ![](evidence/path-crumbs-1080p.png) | ![](evidence/path-crumbs-small.png) | ![](evidence/path-wslg.png) |
- The window follows its width (lot E-05, after the Finder and Nautilus). The name of a file
  always keeps `NAME_MIN_WIDTH` (220): when the room runs short, the Git column folds first,
  then Type, the preview, Size, Modified, and last the sidebar (`layout::Panes`). The preview
  folds at half a 1080p screen; « Aperçu » brings it back at that width, and the columns fold
  instead. Names, the origin of a trash item and the preview's title end with « … » where the
  shaped text stops fitting (`sherlock_ui::ellipsis`), not after an estimated count of
  characters.

  | 720 × 460 | 944 × 1048 (half of 1080p) | 1366 × 768 | 1920 × 1080 |
  | --- | --- | --- | --- |
  | ![](evidence/width-720.png) | ![](evidence/width-944.png) | ![](evidence/width-1366.png) | ![](evidence/width-1920.png) |
- List: name with an icon per kind, modified date, size (item count for folders), kind, git
  state (modified, new, ignored). Click a column header to sort, again to reverse. Folders
  stay first. Hidden files with Ctrl+H. A double click opens an item, selected or not: the
  application recognises it (`sherlock_ui::click`, within `decorations::DOUBLE_CLICK`, 400 ms,
  and 6 px), not the row widget, whose state iced drops when the first click reshapes the view
  (the selection highlight wraps the rows in a stack). Lot Q-13.
- Title bar: the icon of Evidence (`sherlock_ui::app_icon`, D-03) at 18 px, where the design
  board has its badge (it was a plain tile until Q-13): `docs/evidence/header-dark.png` and
  `header-light.png`.
- Preview: header with tile, size and git state; first lines of a text file in JetBrains Mono
  with keywords and comments coloured (Dockerfile, Rust, TOML, shell, Python); PNG and JPEG
  images; date, kind and place for the rest. Buttons: Open, Copy path (Restore in the trash).
- Activation token (lot Q-52d): everything Evidence starts (opening a file, « Ouvrir avec », the
  terminal, xdg-open) gets the `xdg-activation-v1` token of the click, in
  `XDG_ACTIVATION_TOKEN` and `DESKTOP_STARTUP_ID`, so that an application already open brings
  its window forward. On Wayland Evidence runs on `iced_exwlshell`, whose runtime asks for one on
  any of its surfaces, the window included (`RequestActivationToken`, with the serial of the
  last press). Under X11 there is no surface to ask on: the program starts at once, without
  one. Without a token (no protocol, the window gone) it starts all the same.
- « Demander à Sherlock » (lot A-32), a submenu under « Ouvrir avec » on a selection: « Expliquer
  ce fichier », « Résumer » (when a document is selected: pdf, txt, md, rtf, doc, docx, odt, epub,
  html, ods, odp), « Ranger ce dossier » (one folder), « Renommer la sélection », « Convertir… »
  (files), « Trouver les doublons ». Each opens Sherlock's panel beside the files with the
  request written in its field and the paths named in it (`sherlock_ui::ask::About`,
  `src/ask.rs`); nothing is read or changed by Evidence, and nothing is done before the user
  sends the request and accepts the plan in the consent window (`docs/sherlock-everywhere.md`).
- Sherlock's panel (lot SH-10, `src/sherlock.rs`), at the right edge in the preview's place
  (the preview comes back when it closes), shown and hidden by Ctrl+Maj+S or opened by an entry of « Demander à Sherlock ». It says what it is about (the
  selection, else the folder open: « 2 éléments : a, b »), offers as chips the quick actions that
  fit the selection of now, each writing its request in the field to read or change, and sends
  it to the conversations' service (`docs/sherlock-conversations.md`) as a conversation of its
  own, the selected files attached. The conversation is drawn as in Sherlock's application
  (`sherlock_app::view::thread`): his words, his calls as cards with their result, a file he
  wrote with its diff. He reads the files with his own tools, and anything he changes waits for
  the consent window of the system: no button in the panel accepts anything (ADRs 0031, 0058).
  The next requests go on in the same conversation; closing the panel forgets it, still in
  Sherlock's list. Tested against a fake `sherlockd`
  (`sherlock_s_panel_asks_about_the_selection_and_shows_his_answer`).
- Context menu as on the design board. « Ouvrir avec » lists the installed applications that open the
  file's type (from their `.desktop` files, with their icon, the default first and checked),
  then « Terminal, dans ce dossier », « Ouvrir dans un bac à sable » for one file when the sandboxes'
  command is installed (lot L-19, `docs/sandboxes.md`: the file in a throwaway microVM with its
  network cut, in Inquiry), « Autre application… » (a chooser of every application, with
  a search), and the switch "Toujours ouvrir ce type ainsi". With the switch on, the chosen
  application becomes the default in `~/.config/mimeapps.list` (and in `kde-mimeapps.list`
  when that file already names a default for the type); opening a file then uses the default
  application of its type (xdg-open when there is none). The switch applies to one choice
  only: it goes back off after that choice, and when the menu or the chooser closes, so an
  "open once with" never changes the defaults shared with the desktop. `Terminal=true`
  applications open in the terminal (see `docs/mime-apps.md`). In the trash: restore, empty.
  On a device: open or mount, unmount, eject.
  The chooser keeps its rows whole (lot E-01, the author found it « toute écrasée dans
  certains cas »): every row is one line of `MENU_ITEM_HEIGHT`, a long name ends with « … »
  (`sherlock_ui::ellipsis`), an application without an icon gets an empty square of the icon's
  size so that names line up, icons of any size are drawn at 16 px; the list scrolls, as high
  as the design (300) or as the window allows, never less than four rows. « Ouvrir avec »
  lists no more applications than the window's height holds. The window cannot be made
  smaller than 720 × 460 (`sherlock_ui::evidence::MIN_WINDOW`), where the menu and the
  chooser fit.

  | 30 applications | Long names, light | Smallest window | « Ouvrir avec » in a corner |
  | --- | --- | --- | --- |
  | ![](evidence/chooser-many.png) | ![](evidence/chooser-long-light.png) | ![](evidence/chooser-small.png) | ![](evidence/open-with-small.png) |
- The menu, as in Finder and Dolphin (lot E-01). On an item or a selection: « Ouvrir »,
  « Ouvrir avec » (for several files of one type, the application gets them all), « Copier »,
  « Couper », « Coller », « Renommer », « Dupliquer », « Compresser », « Copier le chemin »,
  « Propriétés », « Mettre à la corbeille ». A copy changes nothing on screen, so the status
  bar says it: « 2 éléments copiés. », « Chemin copié. » (lot UX-33). On the background: « Nouveau dossier », « Coller »,
  « Fichiers cachés » (checked when shown), « Trier par » (name, modified, size, kind, git; the
  checked one again reverses the order, like a column header), « Vue » (« Liste » checked).
  « Coller » is greyed while nothing is copied. **Greyed because Evidence cannot do it yet**:
  the « Grille » and « Colonnes » views.
  The keyboard passes over greyed entries. A submenu opens on the left when the window has no
  room on the right, and moves up to stay inside; the menu stays inside the window. A right
  click while the menu is open opens it again on the row or background under the pointer
  (it used to close only).

  | Dark | Light |
  | --- | --- |
  | ![Menu on three items](evidence/menu-selection-dark.png) | ![Menu on three items, light](evidence/menu-selection-light.png) |
  | ![Menu on the background, Trier par open](evidence/menu-background-dark.png) | ![Menu on the background, light](evidence/menu-background-light.png) |

  Halfway through unfolding, software renderer: ![Menu unfolding](evidence/menu-opening.png)
- Tabs (lot D-27b), as in the Finder. Ctrl+T opens a tab on the folder shown; Ctrl+W closes
  the active one (the last one closes the window); Ctrl+Tab and Ctrl+Maj+Tab go from tab to
  tab; the middle button on a folder opens it in a tab behind; Enter on several folders opens
  each in a tab, the first shown. From two tabs on, a bar under the toolbar shows them, coming in
  and out with a fade and its height: each with its folder's name (« … » when long) and a close
  button; a press shows a tab and drags it over the others to reorder them; the middle button
  closes it. Each tab keeps its folder, its history, its selection and its search; one listing
  is live, the active tab's, and switching reads the other folder again off the interface
  thread. At most 24 tabs.
- Tabs found and complete (lot E-37), as in the Finder and Nautilus:
  - In the bar's menus (lot D-36c): « Fichier » has « Nouvel onglet » (Ctrl+T), « Ouvrir dans
    un nouvel onglet » and « Fermer l'onglet » (Ctrl+W, the window with the last tab);
    « Présentation » has « Afficher la barre d'onglets », which becomes « Masquer la barre
    d'onglets » once chosen; « Fenêtre » has « Onglet précédent » (Ctrl+Maj+Tab), « Onglet
    suivant » (Ctrl+Tab), « Déplacer l'onglet vers une nouvelle fenêtre », « Rouvrir les
    onglets au lancement » (a check mark) and « Fermer la fenêtre », now Ctrl+Maj+W as in the
    Finder. Ctrl+Page Up and Ctrl+Page Down go from tab to tab too, as in Nautilus.
  - « Afficher la barre d'onglets »: the bar shows with a single tab too. Off by default, as
    in the Finder, and remembered in `$XDG_CONFIG_HOME/evidence/settings` (`tab_bar=on`).
  - The bar ends with a « + » (« Nouvel onglet »), as the Finder's. No toolbar button: the
    Finder has none by default, and its toolbar is already full.
  - A right click on a tab: « Nouvel onglet », « Dupliquer l'onglet » (beside it, with its
    history, shown), « Déplacer vers une fenêtre » (another Evidence opens on its folder
    and the tab leaves this window; the longer « Déplacer vers une nouvelle fenêtre » did not
    fit the menu's width), « Fermer l'onglet », « Fermer les autres
    onglets ». With one tab the last two of moving and closing the others are greyed.
  - « Ouvrir dans un nouvel onglet » in the right-click menu of a folder (each folder
    selected, the first shown), of a favourite, of « Disque système » and of the trash (their
    right click opens a menu of « Ouvrir » and that entry), of a disk mounted and of a server
    connected. The middle button on a place opens it in a tab behind, as on a folder of the
    listing. Ctrl+click on a place opens it in a new tab; on a folder of the listing, Ctrl+click
    still adds it to the selection, as in every file manager of Linux, so the Finder's
    Cmd+double-click is Ctrl+double-click there.
  - The tabs come back at launch (`session.rs`), as the Finder reopens its windows: started
    without a folder (from the dock or the launcher), Evidence opens the tabs it had, the one
    shown last shown again, and keeps its own as they change in `$XDG_CONFIG_HOME/evidence/tabs`
    (`active=<n>`, then `folder\t<path>` or `trash` per tab), written atomically off the
    interface thread when they change. A folder gone since (a disk unplugged, a server no longer
    connected) is left out; a folder whose path holds a tab or a line break, or is not UTF-8, is
    not kept. A window opened on a folder (by another application, or by « Déplacer vers une
    fenêtre ») never touches the file. « Rouvrir les onglets au lancement » in
    « Fenêtre » turns it off (`restore_tabs=off` in the settings file); it is on by default.
  - The folders of the servers (SFTP, FTP, WebDAV, SMB) are folders of their mount, so they
    open in tabs as any other, and reopen at launch while the server is still connected.
- Undo and redo (lot E-10, `undo`): Ctrl+Z undoes the last rename, move, move to the trash,
  new folder, copy or duplicate; Ctrl+Maj+Z (or Ctrl+Y) redoes it; both are in the bar's
  « Édition » menu, greyed when there is nothing to do. Each step undone gives the step that
  redoes it: a rename or a move goes back, an item from the trash comes back to its place, and
  what Evidence made goes to the trash, never deleted for good (without a trash it is not
  undone). A new step forgets what was undone. Each list keeps 50 steps, for the session; the
  work runs off the interface thread, and the items concerned are selected afterwards.
- The folder shown is watched (lot E-09, `watch`): inotify on the folder, on a thread of its
  own, so that a file downloaded, made in a terminal or removed by another program shows or goes
  without F5. Changes closer than 100 ms are one, and the folder is read again at most every
  400 ms, so that a build or a download never floods the interface. The selection is kept; while
  a menu, a rename or a lasso is under way, the reading waits for it to end.
- Space opens a large preview of the item under the cursor, after the Finder's Quick Look
  (lot E-12): its name and its content (the text, the picture fitted to the room, or its
  information) on a glass panel of 80 % of the window, over a dimmed window. It zooms in from
  0.85 and fades in 200 ms, and zooms out the same way. The arrows go to the item before or
  after, and the preview follows; Space, Escape or a click outside close it. It opens on one
  item only. The side panel is shown or hidden from « Aperçu » in the bar's menu.

  ![](evidence/quick-look.png)
- Copies and moves (lot E-11, `transfer_job`): a paste first looks, off the interface
  thread, for the names already taken where it goes. If any, a dialog asks once for all of them:
  « Remplacer » (the item there goes to the trash, never deleted for good), « Garder les deux »
  (« nom (copie) »), « Ignorer », or « Annuler ». While it runs, the status bar shows its share
  done, on the kit's progress bar (lot UX-13), and an « Arrêter » button: the size is counted first (200 000 entries at most), the
  files are copied by chunks of 1 MB that count and check for a stop, and a copy stopped or
  failed leaves nothing half-written behind.
- The queue of transfers (lot E-40, `transfer_queue`, `app/transfers.rs`): a paste, a drop or
  F6 asked while a copy runs waits its turn; one transfer runs at a time, its bar in the status
  bar as before. « Transferts » (the status bar's button from the first one asked,
  « Fenêtre », Ctrl+J) opens their list over the bottom right corner, Escape or a press
  outside closing it: each with what it carries and where (« Copie de 3 éléments vers
  « photos » »), its bar and its bytes (« 20,2 Mo sur 48 Mo ») while under way, its state in
  words (« En attente », « En pause », « Terminé », « Annulé », « Échec ») and its buttons.
  « Pause » holds the copy in the middle of its file, between two chunks of 1 MB: Evidence
  reads and writes the bytes itself, through the folder gvfs shows a server in, so a pause
  needs no help from gvfs; « Reprendre » goes on where it was. « Annuler » takes a waiting one
  out of the list, or stops the one under way (nothing half-written left). A failed one says
  why under its title (« Le serveur ne répond plus. » for a server gone, « Ce fichier n'existe
  plus. »…) and « Réessayer » puts it back in the queue; « Retirer » and « Effacer les
  terminés » clear the list. Captures: `evidence-transfers-{dark-1366,light-720}`.
- What the queue keeps (lot E-44, `transfer_saved`, `transfer_job`). Tried again, a transfer
  goes on after what it did: the items handled are counted one by one, and a move passes over
  an item no longer in its place whose name is in the destination, so a move called off
  partway no longer fails on the items it moved with « Ce fichier n'existe plus. ». A move on
  one disk is a rename, instant: its sizes are not counted, its row says « Même disque : déplacé
  d'un coup, sans pause possible. » and « En cours », without « Pause » (« Annuler » stops it
  before its next item). The transfers not over (waiting, under way, left from last time) are
  kept in `$XDG_STATE_HOME/sherlockos/evidence-transfers`, rewritten atomically
  (`mime_apps::file`) at each change of the queue and, while one runs, at most once a second
  as its items are handled; the file goes when nothing is left. One block per transfer: `copy`
  or `move`, how taken names are handled, the destination's address, then the addresses of
  the items left, as `text/uri-list` writes them; for a copy cut in the middle of an item,
  `partial` and that item, which goes to the trash before the copy goes on (on a server, which
  has no trash, it is deleted: only the copy wrote it). At the next start they are in the list,
  open, « Interrompu à la fermeture », with « Reprendre » and « Abandonner »; nothing starts by
  itself. Only the window started without a folder keeps the file, as for its tabs. Capture:
  `evidence-transfers-resume-{dark-1366,light-720}`.
- Views (lot E-13a), as in the Finder: four buttons of icons in the toolbar, after back and
  forward (« Icônes », « Liste », « Colonnes », « Galerie », a thumb sliding to the one
  shown), the « Vue » submenu, and Ctrl+1 to Ctrl+4 choose how the folder shows. The grid of
  icons lays out tiles (the icon over its name, cut with « … ») as many on a line as the
  listing's width holds, at the size of the slider above it (« Taille des icônes », 32 to 128
  pixels), where the list has its column headers; only the lines in sight are built. In the
  grid the arrows go from tile to tile and a line up or down, the lasso selects the tiles it
  crosses, a right click or a drop hits the tile under the pointer. A new view fades in. The
  view is remembered for each folder, the most recent 512, and the icons' size once, in
  `$XDG_CONFIG_HOME/evidence/views` (`views`): read with a bound before the first frame,
  written atomically off the interface thread; a folder whose name holds a tab or a line break
  is not remembered. The trash always shows the list.
  The columns (lot E-13b) show, from the left, the folders above the one shown, as many as
  fit, each with the way down lit, then the folder shown, then what its item selected alone
  holds: a folder's content, or the file's preview (the preview's pane slides away, its
  content is in the last column). A click in a column above opens a folder there, or shows a
  file selected in its folder; Right opens the folder selected, Left goes up. Every column but
  the folder shown is read off the interface thread, its first 500 items. While browsing in
  the columns, a folder without a view of its own keeps them.
  The gallery (lot E-13c) shows the item selected large (an image fitted, a text's first
  lines, else its icon), its name and kind under it, over a strip of every item that scrolls
  sideways (the wheel, the arrows; no bar, as the Finder's), of which only the tiles in sight
  are built. It always shows an item: the first when none is selected. Left and Right go from
  item to item; a click on a tile shows it; the lasso does nothing there. The preview's pane
  slides away, as in the columns.
  In the list (lot E-13d), a folder has a triangle before its icon: pressed, the folder
  unfolds, its items show under it a step to the right, read off the interface thread (its
  first 2000, 16 levels at most), and pressed again it folds, its unfolded subfolders with it.
  Right unfolds the folder selected alone, Left folds it, or goes up to the folder an item is
  in. The items unfolded are items like the others: selected, opened, copied, dragged. They
  show in the list only, not while searching, and fold when another folder opens; a refresh
  reads them again. Captures:
  `the_grid_renders_headless`, `the_columns_render_headless`,
  `the_gallery_renders_headless` and `the_unfolded_list_renders_headless`, at 1366 × 768 and
  720 × 460.
- Search tokens (lot E-15a, `filter`, `app/search`), as the Finder's: while searching, a bar
  under the toolbar offers « Type » (« Images », « Documents », « Vidéos », « Audio », « Archives »,
  « Dossiers », by
  extension, several at once: its menu stays open while they are checked), « Date »
  (aujourd'hui from local midnight, 7 or 30 days, 12 months) and « Taille » (under 1 MB, 1 to
  100 MB, over 100 MB, files only), each a chip whose label says what it keeps and whose menu
  is the right-click menu's (a popup on Wayland), « Effacer », and where the search looks:
  « Ce dossier » or « Sous-dossiers aussi ». The name typed filters as it is typed, and the
  tokens with it. Through the subfolders, a walk runs off the interface thread: 50,000 items
  looked at, 12 levels, 2000 results and 5 s at most, links never followed, hidden items only
  when shown; a new letter stops the walk still running and starts another. Escape, or
  another folder, forgets the search and its tokens.
- The search in sentences (lot SH-11, `src/sentence.rs`): Enter in the search reads what was
  typed, word by word, French or English, as these tokens: « les photos de vacances partout »
  is « Type : Images », « Sous-dossiers aussi » and the name « vacances »; « grosses vidéos du
  mois » is « Vidéos », « 30 derniers jours », « Plus de 100 Mo ». The words that name no token, less
  the linking ones, are the name searched. Read on the machine without the model: at once, the
  same sentence giving the same tokens, nothing sent anywhere. The tokens light as if chosen
  in their menus; beside them, « Ta phrase, en filtres » and « Chercher tel quel », which puts
  the sentence and the tokens of before back. A search that names no token (a name alone)
  stays as typed, and Enter opens the selection as before. Tested by
  `a_sentence_in_the_search_becomes_its_tokens`, with captures.
- « Présentation » (lot E-15b): a toolbar button, after the views, opens a menu of « Trier
  par » (the columns, as the background's menu), « Grouper par » and « Vue ». Grouped by kind
  (the « Type » token's kinds, folders first, then « Autres »), by date (« Aujourd'hui »,
  « Hier », 7 and 30 days, « Plus ancien ») or by size (folders, then the three sizes), the
  list shows each group under a header row, sorted inside as chosen; a header takes a row's
  place, so the rows, the selection's blocks (split by a header), the highlight, the lasso and
  the hit tests count the headers above. The grid, the columns and the gallery show the folder
  without groups; folders do not unfold while grouped.
- Thumbnails (lot E-14, `thumbs`, `app/thumbnails`): the grid's tiles and the gallery's
  strip show a picture of what a file holds instead of its icon. Pictures (PNG, JPEG, WebP,
  GIF) are decoded with the bounds of the preview (lot E-06: size read from the header first,
  sides, pixels and allocation limited); a PDF's first page comes from `pdftoppm` (Poppler) and
  a video's frame from `ffmpegthumbnailer`, when they are installed, else the icon stays;
  each outside tool gets 5 s, writes into a folder of its own that is removed after, and its
  picture is decoded with the same bounds. Thumbnails are kept in the freedesktop cache shared
  with Nautilus, Dolphin and the others, `$XDG_CACHE_HOME/thumbnails/large/<MD5 of the
  URI>.png` (256 pixels), with `Thumb::URI` and `Thumb::MTime`: a kept one is used while the
  file's date is the same, a new one is written beside then renamed, readable by its owner
  only (0600, folders 0700). Files of the cache itself are never kept again. They are made off
  the interface thread, three at a time, for the items in sight first (the grid's lines and
  the strip's tiles in sight, nearest first); what scrolled away is not asked. The last 600
  stay in memory; a file whose date changes gets a new one.
  Since lot Q-304 a photo is shown the right way up, as GNOME's Files and the Finder do: its
  EXIF tag `Orientation` (a photo taken upright on an iPhone is stored on its side with the
  value 6) is applied to the thumbnail, the preview, Quick Look and the picture of a drag, by
  `sherlock_ui::photo` (`docs/sherlock-ui.md`). The thumbnails Evidence keeps now carry the
  `Software` key, `SherlockOS Evidence 2`: one without the key (written before Q-304, maybe on
  its side) or of an earlier making is made again once; another program's (GNOME's, KDE's) is
  used as it is. In the preview panel a picture higher than wide stays within a square, so that
  « Ouvrir » and « Copier le chemin » stay in sight below a portrait photo. Tests:
  `thumbs::a_photo_on_its_side_gets_its_thumbnail_turned_and_an_old_one_is_made_again`,
  `preview::a_photo_on_its_side_is_previewed_the_right_way_up`, and the scenario
  `a_photo_of_a_phone_is_shown_the_right_way_up` (grid, preview, the capture
  `evidence-photo-upright-dark`, a visual reference).
  Since lot Q-307 an iPhone's HEIC (`.heic`, `.heif`, `.hif`, or a HEIF under another name,
  known by its first bytes) has its thumbnail, its preview and Quick Look, and its picture in a
  drag: libheif's `heif-dec` decodes it in a process of its own, within the preview's 2 s, and
  turns it itself by its `irot` and `imir`; its EXIF tag is not applied again
  (`sherlock_ui::photo::heif`, `docs/sherlock-ui.md`). Without `heif-dec` (the package `libheif`
  missing) a HEIC keeps its icon. Tests: `thumbs::a_heic_gets_its_thumbnail_upright`,
  `preview::a_heic_is_previewed_the_right_way_up`.
- Network (lot E-07): a « Réseau » section of the sidebar lists the file servers of the local
  network, found without any tool installed (`network`): a multicast DNS question for
  `_smb._tcp.local` (Samba, macOS and NAS boxes, announced by Avahi or mDNSResponder) and a
  WS-Discovery probe (Windows computers, Samba with wsdd). Each listening lasts 2.5 s, on a
  thread of its own, again every 2 minutes; at most 256 answers of 9000 bytes are read and 64
  servers kept; a compression loop or a cut packet names nothing; names are shown safely. A
  click mounts the server as a guest through gvfs (`gio mount --anonymous smb://host/`, `smb`),
  without root, off the interface thread with a 30 s limit, then opens the folder gvfs shows it
  in (`gio info`, « local path »); an eject button beside it unmounts it. Without gvfs, the
  status bar says so. A server that wants a name and a password opens a sheet that asks for them
  (name, optional domain, hidden password, Enter sends, Escape closes); with « Retenir dans le
  trousseau » on, a connection that works keeps them in the Secret Service keyring (GNOME
  Keyring, KWallet, KeePassXC), under the schema gvfs and Nautilus use
  (`org.gnome.keyring.NetworkPassword`, protocol `smb`, the server), so that they share them;
  the next connection reads them first (lot E-07b, `keyring`). Without a keyring, or with a
  locked one, nothing is kept and the sheet asks again; every call to the keyring has a 5 s
  limit and runs off the interface thread. The password never reaches a log.
  « Se connecter en tant que… » (lot Q-56), in a server's right-click menu (with « Ouvrir » and,
  once connected, « Éjecter ») and as the button beside it, opens the sheet even when the guest
  gets in; a guest connection is closed first, since gvfs would keep it. The sheet also opens
  when a folder of a connected server cannot be read (a share the guest may not open), and the
  refusals `gio mount` reports are read in the words of more versions of gvfs and Samba: the
  question it could not ask on its closed input (« User [ »), an NT status
  (`NT_STATUS_ACCESS_DENIED`, `NT_STATUS_LOGON_FAILURE`), « Operation not permitted », a refused
  anonymous access.
- Servers by address (lot E-33, ADR 0069): « Se connecter à un serveur… » (Ctrl+K, as the
  Finder's Cmd+K, and in the « Aller » menu) opens a sheet that takes an address
  (`sftp://ada@nas:2222/srv`, `ftp://`, `ftps://`, `davs://`, `dav://`, `smb://nas/photos`; also
  scp's `ada@nas:/srv` and a bare host, both SFTP; `ssh://`, `webdav://`, `https://` are read as
  their gvfs scheme) or the same split in fields: protocol (SFTP, FTP, FTPS, WebDAV, SMB), server
  and port, user, domain (SMB only), password, folder. Each follows the other as it is typed. A
  host or a user that `ssh` would read as an option (`-oProxyCommand=…`), a port out of range
  or a host with spaces is refused with a sentence that says why (`remote::AddressError`). A
  password written in the address goes to the password field, never into the address kept.
  `%XX` is read back wherever it is, the last two characters included; a `%` not followed by
  two hexadecimal digits (`100%`, `%4`, `%+5`) stays as it was typed (lot E-45).
  « Se connecter » mounts the server through gvfs (`src/remote.rs`): `gio mount` runs on a
  pseudo-terminal, in the C locale, off the interface thread, for 30 s at most; its questions
  are answered as they come (the name, the domain, the password once; a second question means
  a refusal and the sheet says so). The password is written only once gio has turned the
  terminal's echo off (lot Q-302): gio prints `Password: ` before it does, with `TCSAFLUSH`,
  which throws away what was typed in between; written too soon, the password was lost and the
  connection ran out of time (« délai dépassé ») with the right password, now and then on a
  loaded machine, the CI's `servers_are_reached_browsed_and_left` failing so. Without a password, SFTP tries the user's SSH keys and
  agent. An SSH server seen for the first time, or a certificate that cannot be checked, is
  never accepted for the user: the sheet shows « Evidence ne connaît pas encore ce serveur »
  with the key's fingerprint, and « Se connecter quand même » answers gvfs's very question.
  Then Evidence opens the folder gvfs shows the server in (`gio info`, « local path »), and the
  server joins the sidebar's « Serveurs » section, where a click opens it and the eject button
  disconnects it (leaving its folder first). « Enregistrer le serveur et son mot de passe »
  (on by default) keeps the server, never the password, in the desktop's vault (since lot
  E-38, below; before it, `$XDG_CONFIG_HOME/evidence/servers`), and the password of a server
  that is not SFTP in the Secret Service keyring under
  gvfs's and Nautilus's schema (`org.gnome.keyring.NetworkPassword`: protocol, server, port
  when it is not the protocol's own, user, domain), so that they share it; the next connection
  reads it first. gvfs, gvfs-dnssd (WebDAV), gvfs-smb (SMB) and openssh (the ssh of gvfs's SFTP)
  are dependencies of the package.
- Saved servers (lot E-35): « Serveurs » in the sidebar lists the servers saved, each with its
  state (« Déconnecté » beside one that is not connected, an eject button beside one that is),
  then the servers connected that are not saved, whatever program mounted them (Nautilus, a
  file chooser, an earlier Evidence): gvfs's FUSE folder is looked at every 3 s on a thread of
  its own (`remote::mounts_stream`), as gvfs says nothing when another program mounts or
  unmounts. The SFTP servers saved are the desktop's SSH hosts, the very list Inquiry shows
  (`desktop/remote-hosts`, `src/hosts.rs`): listed by the name given in Inquiry;
  Evidence connects to `sftp://<alias>/`, which OpenSSH resolves (machine, port, user, key,
  jump host), with the password kept under the alias; a host mounted by its machine's address
  shows on its row. An SFTP server saved from the sheet becomes such a host (alias
  `ada-nas.local`, its password under it), and appears in Inquiry. The list is read again when
  its file changes (every 3 s, on its own thread). The other servers saved are in the same
  vault since lot E-38 (below). A click on a server opens its folder, connecting it
  first: with the password kept, else the sheet comes, filled, the password field focused.
  The sheet of a saved server that is not an SSH host offers « Oublier ce serveur » (out of
  the list, its password out of the keyring); SSH hosts are edited and removed in Inquiry. A
  server's address typed in the path field (Ctrl+L, Maj+Ctrl+G), `sftp://ada@nas/srv`,
  connects it as the sheet does.
- One vault (lot E-38): every server saved, whatever its protocol, is a host of the desktop's
  vault (`~/.config/sherlockos/remote-hosts.json`, `docs/remote-hosts.md`), with its
  `protocol` (`ssh`, `ftp`, `ftps`, `webdav`, `webdavs`, `smb`), machine, port, user and
  folder (`path`, an SMB server's share); `hosts::SavedHost::of` turns one into Evidence's
  address. Only an SSH host goes through its alias (`sftp://<alias>/`); the others are
  reached by their own address and never written for OpenSSH. An SMB login in a Windows
  domain is kept as `DOMAINE;ada`, as gvfs writes it; an FTP or WebDAV login may be an e-mail
  address. Saving a server from the sheet adds its host, under an alias after its address
  (`ada-nas.local` for SFTP, `ftp-lea-ftp.example.org` for the others), and Inquiry lists it
  in its vault (it opens a terminal only on SSH hosts). Passwords stay where they were: an
  SSH host's under its alias (`org.sherlockos.RemoteHost`), the others' under gvfs's
  `org.gnome.keyring.NetworkPassword`, because gvfs reads that schema itself when it mounts
  the server and Nautilus and the file choosers share it; moving them would mean reading and
  writing every secret at start, a prompt on a locked keyring. « Oublier ce serveur » takes a
  server that is not SSH out of the vault and its password out of the keyring; an SSH host is
  removed from the page or the sidebar since lot E-43 (below). The old file,
  `$XDG_CONFIG_HOME/evidence/servers`, is folded into the vault once at start, off the
  window's thread (`saved_servers::fold`): each address becomes a host unless the vault has
  that server and user already (`Address::same_server`), the SFTP ones written for OpenSSH;
  then the file is renamed `servers.migrated`, kept. Without the file nothing is done, so the
  step runs at every start and works once; a vault a newer SherlockOS wrote leaves the file
  as it is.
- The « Serveurs » page (lot E-38), as Inquiry's « Serveurs » and Transmit's favourites:
  « Tous les serveurs » at the top of the sidebar's « Serveurs » (always there, even with no
  server), « Aller › Serveurs » in the bar's menu and Ctrl+Maj+K show it in place of the
  files (`app.remote.page`, the preview hidden). Its header names it and says that Inquiry
  sees the same servers, with « Se connecter à un serveur… » (the sheet) and a search; then
  the servers as cards: the favourites first, each group of the vault by name
  (`Travail › Clients`), the others last (« Sans groupe » when there is another section). A
  card shows the protocol's square, the name, the machine (`ada@nas.local:2222`), the
  protocol's badge (SFTP, FTP, FTPS, WebDAV, SMB) and its state: « Déconnecté », or a dot,
  « Connecté », « Déconnecter » and « Ouvrir ». A click on a card connects the server if
  needed (the keyring's password, else the sheet) and shows its folder, which leaves the page.
  The search keeps the cards whose name, machine, protocol or group hold each word typed. The
  keyboard: down from the search chooses the first card, the arrows go from card to card
  (up and down a line, the cards of a section starting a line), up from the first line goes
  back to the search, Enter opens the card chosen (or the first found), Escape leaves the
  page; any place, Back, Forward or tab leaves it too. Empty, the page says what it is for
  and offers the sheet. Captures: `evidence-servers-page-{dark,light}-{1366,720}`,
  `evidence-servers-empty-{dark-1366,light-720}`.
- A saved server changed, starred and removed from Evidence (lot E-43, `app/host_edit.rs`,
  `view/host_edit.rs`), in the vault Inquiry reads, as Inquiry's own form saves it
  (`terminal/src/hosts.rs`): `hosts::edit` keeps the alias, `Store::upsert` checks the host,
  and an SSH host is written again for OpenSSH (`ssh_config::install`, the managed
  `~/.ssh/sherlockos-hosts`). A right click on a server of the sidebar or on its card opens
  its menu: « Ouvrir », « Modifier… » (F2 on the card chosen), « Ajouter aux favoris » or
  « Retirer des favoris », « Supprimer… » (Suppr on the card chosen). The sheet « Modifier… »
  has its name, its group, for an SSH host saved here its machine, port and user (one written
  by hand in `~/.ssh/config` says they change in that file), its bookmarks' names beside
  their paths, and « Dans les favoris »; Enter in any field saves, Escape gives up, a field
  OpenSSH could not read is named in words (« Ce champ ne peut pas être écrit ainsi :
  « Serveur » »). The star of a saved server's card, amber when it is a favourite, toggles it.
  « Supprimer… » asks first (« Il disparaît aussi d'Inquiry, avec son mot de passe
  enregistré »), then takes the host out of the vault, OpenSSH's file and the keyring. Each
  connection to a saved server goes in the vault's history as Inquiry's do, `by: "evidence"`,
  failed or not (`hosts::record`; a question about the server's identity is no outcome yet):
  Inquiry's « Historique » shows it. Since lot E-43b, a long name in the sidebar (a server's,
  a bookmark's) is cut with « … » to its room (`ellipsis::fit`, its state and eject button
  counted), whole in a tooltip on hover. A bookmark of the sidebar has its menu,
  « Renommer » and « Retirer des signets »: renamed in place, its row a field, Enter keeps the
  name (`hosts::rename_bookmark`), Escape gives up. Captures:
  `evidence-host-edit-{dark-1366,light-720}`, `evidence-host-remove-dark-1366`.
- The two panes (lot E-39), as Transmit's: a server opened from the « Serveurs » page (a card,
  its « Ouvrir », Enter) comes with a local folder on its left (`app.side`, `app/side.rs`,
  `view/side.rs`): the folder shown before, else the last local one of the history, else
  home. Opened from the sidebar, a server comes alone, as before. The right pane is the
  listing itself, everything it does kept (views, search, menus, preview's room given to the
  panes); the left one is a compact list of its own, read off the window's thread: its path as
  segments up to home (the last three, and the parent's button), then its items, folders
  first, with their sizes or counts. Single listing kept on purpose: a second full listing
  would have doubled the application's state. The window's width is shared
  (`layout::Panes::dual`): half each beside the sidebar, the listing's columns and then the
  sidebar folding as before. Tab goes from one pane to the other (the pane with the keyboard
  has the accent's line under its path; a click on a pane gives it the keyboard). In the left
  pane: the arrows, Home and End choose, Enter or → opens a folder (a file opens in its
  application), Backspace, ← or Alt+↑ go up with the folder left chosen, F5 reads it again,
  Escape chooses nothing. F6, « Présentation › Copier dans l'autre volet », copies what the
  active pane chose into the other's folder, through `bring` (the names taken asked about,
  the progress, Ctrl+Z). A drag from one pane to the other copies, as in Transmit, whatever
  the disks (Shift still moves); the left pane is a drop place (`drag::Place::Folder`, id
  `side-pane`) and lights up under files. A copy done reads the left pane again.
  « Deux volets » (the toolbar's button on a server's folder or while shown, « Présentation »,
  Ctrl+Maj+D) puts the left pane away or brings it back. Captures:
  `evidence-two-panes-{dark,light}-{1366,720}`.
- A server's folder (lot E-41, `app/here.rs`). « Ajouter aux signets » (the folder's menu,
  the folder selected alone or the one shown; « Fichier »; Ctrl+Maj+B) keeps it among the
  bookmarks of its saved server, `Host.bookmarks` in the vault Inquiry reads
  (`hosts::bookmark`, its name the folder's, its path the server's own); the same entry, then
  « Retirer des signets », takes it away. A server not saved has none. The page's card shows
  the first two as chips (and how many more), the sidebar lists them under their server, a
  step to the right; a click connects if needed and goes there (`SavedHost::at`). Captures:
  `evidence-servers-bookmarks-{dark-1366,light-720}`. « Ouvrir un terminal ici » (the menu of
  an SSH server's folder, and « Fichier ») starts Inquiry on that host's tab in the folder
  (lot E-42, Inquiry's options of lot T-25): `sherlockos-terminal --host <alias> --cwd
  <folder>` when the vault has the host, which Inquiry connects as its « Serveurs » does (the
  key checked, the secret from the keyring, the host's colour on the tab, its files beside
  it); else `sherlockos-terminal ssh://[user@]machine[:port]/<folder>`, the folder
  percent-encoded, what ssh knows by that name, in a remote tab all the same. An IPv6 machine,
  which that address cannot name, still gets `-e ssh -t …` in a plain tab. A local folder
  opens the desktop's terminal there, as before. A saved SSH host
  is reached by its alias and its connection named after its machine: `connect_address`
  knows them for the same server and never mounts it twice. `evidence sftp://nas/srv` (and
  `ftp`, `ftps`, `dav`, `davs`, `smb`, `ssh`; never `http` nor `file`) connects at start
  (`app::server_argument`) and shows that folder, home meanwhile.
- Network machines with SFTP (lot E-35): « Réseau » also asks mDNS for `_sftp-ssh._tcp` and
  `_ssh._tcp`. A machine listed for SMB that announces SFTP too gets « Se connecter en
  SFTP… » in its menu; a machine that announces only SFTP is listed as well, and a click on it
  opens the sheet filled with its address and the port announced (no « Se connecter en tant
  que… »: the sheet asks the name).
- A server's folder (lot E-34) is browsed as a local one, through the folder gvfs shows it in:
  listing, opening (the application opens the file by that path and saves it back the same
  way: no copy of our own), copies and moves both ways with their progress and drag and drop,
  rename, new folder, « Propriétés » and its permissions. What would cost a trip over the
  network per item is not done there (`remote::is_remote`, every path under
  `$XDG_RUNTIME_DIR/gvfs`): the item count of each subfolder, thumbnails, the git state; the
  folder is not watched (gvfs's FUSE folder sends no inotify event), and is reread after each
  operation of Evidence, or with F5. The path bar starts at the server, by its name
  (`ada@nas:2222`), not at `/run/user/…/gvfs/sftp:host=…`, and so does the folder's name; the
  name gvfs gives its folder is read back into an address (`remote::address_of_mount`), so a
  server mounted by another program or an earlier Evidence is named too. A server has no
  trash: Delete and « Supprimer définitivement… » (the menu's entry there) ask « Supprimer
  définitivement ? » first, then delete for good (`ops::delete_for_good`, a link and never
  what it points to), with no undo. « Remplacer », when a name is taken there, deletes the
  item replaced for good, and the question says so. « Ouvrir un terminal ici » on an SFTP
  server opens Inquiry with `ssh -t [-p port] [-l user] -- host` (the host's alias since lot
  E-41) and a shell in the same folder on the server (`remote::ssh_command`, the folder quoted
  for the remote shell); on the other servers, a local shell in gvfs's folder.
- Servers' tests (lot E-36, `tests/servers.rs`): throwaway servers on the loopback, with a name
  and a password: `rclone serve sftp`, `rclone serve webdav` and `pyftpdlib`, a private D-Bus
  session on which gvfs starts, its FUSE folder in a temporary folder; nothing leaves the
  machine. Each protocol is refused without a password and with a wrong one, then connected;
  on SFTP a copy up with its progress, a name taken and replaced (deleted on the server), a
  copy down, a rename, a new folder, a move into it, deleting for good, the folder named back
  as its server, the terminal's ssh command, connecting again (« already mounted »),
  disconnecting; on FTP a write, the permissions (`chmod` reaching the server) and a folder
  copied down; on WebDAV the folder asked. Without gvfs, rclone, pyftpdlib or `/dev/fuse` the
  test says which and passes, unless `EVIDENCE_SERVER_TESTS=required`, which the CI sets.
- Network names and the list (lot E-32). Before it, every WS-Discovery answer was listed by
  its address, printers and computers that share nothing included: a large network filled the
  section with bare addresses. Now:
  - Who is listed: the machines that share files the way Evidence opens them, over SMB. An
    `_smb._tcp` mDNS service says so; a WS-Discovery answer must be of type `pub:Computer`
    (printers, scanners, televisions are not) and its port 445 must take a TCP connection
    (0.7 s limit, all at once). A machine announced both ways is listed once. WebDAV and NFS
    servers are not listed; SFTP ones are since lot E-35 (above).
  - Its name, best first: the mDNS service name; the name mDNS gives its address (a
    `_workstation._tcp` instance, an address record, a reverse question to 224.0.0.251, 0.8 s);
    the computer name of its WS-Discovery metadata (a WS-Transfer `Get` to the `XAddrs` address,
    only on the machine's own address, 1.5 s, 64 KiB at most: `<pub:Computer>PC-ADA/…`); its
    NetBIOS name (a node status question on UDP 137, as `nmblookup -A`, 0.8 s); its reverse DNS
    name (`getnameinfo`, 1.5 s, its first label). A way is only asked for the machines still
    without a name; a name that only spells the address (« 10-169-128-135 ») is refused. Names
    found are kept 30 minutes, a missing name 10 minutes, so the rounds every 2 minutes ask
    nothing again. Everything runs on the network thread; the address is the name only when
    nothing answers.
  - The address shows on hover beside a name. The icon says what it is when the network does:
    a computer (WS-Discovery, a `_device-info._tcp` model such as `MacBookPro`), a storage box
    (`RackMac`, `Xserve`, `TimeCapsule`, Synology, QNAP), else the network icon.
  - Order and size: named servers first, by name, then those known only by their address, in
    address order. The section shows the first 5 and those connected; « Tous les appareils »,
    with the count of the others, shows them all and folds them again. Six servers or fewer
    are all shown.
- Trash: deleting moves to the freedesktop trash (shared with Plasma, GNOME, `gio trash`).
  The trash view lists the original name, the deletion date read from the record, and the
  origin. Emptying asks first and deletes only what was listed when the question was asked.
  Long names are cut in the record's name, never refused; no empty record is left behind.
- Operations: copy, cut, paste, duplicate, rename in place, new folder (named right away).
  Pasting a copy over a taken name makes "name (copie).ext"; a move or rename onto a taken
  name is refused with a message. Copying a folder into itself is refused.
- Devices: internal data partitions (mounted or not, even when UDisks marks them
  `HintSystem`), USB keys, external disks, memory cards, optical discs, from UDisks2. Name:
  volume label, else UDisks' name hint, else model and size, else "Volume de 32 Go". Icon by
  kind. Free space when mounted. A click mounts (through `Filesystem.Mount`, so polkit asks
  when needed) then opens. Unmount and eject in the menu, eject button beside removable media.
  A medium plugged in or pulled out shows up or goes away at once (UDisks2 signals watched on a
  thread). Hidden: what UDisks marks `HintIgnore`; anything mounted at `/`, `/boot`, `/efi`,
  `/usr`, `/var` or `/home`; unmounted EFI, extended boot, BIOS boot, Microsoft reserved,
  Windows recovery and swap partitions (by partition type) and blocks without a mountable
  filesystem; blocks without a drive (loop devices, zram). LUKS volumes show locked. Eject is
  refused when no drive can be found for the volume.

## Drag and drop and the clipboard of files (lot E-03)

winit, under iced, neither starts a drag nor receives a drop on Wayland, and iced's clipboard
only knows text. Evidence speaks `wl_data_device` itself (`src/dnd.rs`), on the window's own
Wayland connection (`Backend::from_foreign_display`, from the window's raw handles), with an
event queue of its own in a thread: its own `wl_seat`, `wl_pointer` (the serial of the press
that starts a drag), `wl_keyboard` (the serial of the key that copies) and data device. The
interface sends it commands and gets events back (`app/drag.rs`). Under X11 (the author's Plasma
session), none of this starts: Evidence keeps its own clipboard.

Sandboxed applications and the sidebar (lot E-19). A Flatpak application (Vesktop, Zen…) cannot
open a path of the host it gets in `text/uri-list`: Evidence also offers
`application/vnd.portal.filetransfer`, in a drag and on the clipboard, as GNOME Files and Dolphin
do. When the other application asks for it, Evidence gives the files to the document portal as
descriptors (`org.freedesktop.portal.FileTransfer`: `StartTransfer`, read only and stopping once
read, then `AddFiles`, `src/portal.rs`) and writes the key; the other application gets the files
in its sandbox with `RetrieveFiles`. Received, the lists of paths come first; when a list names
no file of this machine (a sandbox's own paths) and the offer has the portal's key, the key is
read and the portal gives the files, and a document of the portal (`/run/user/<uid>/doc/…`) is
always copied, never moved. The session starts `xdg-document-portal` (`sherlockos-session`).
The sidebar's favourites and the trash take drops: their rows are found by id when a drag comes
in (an iced operation), a drop on a favourite moves (or copies, with Ctrl) into it, on the trash
puts in the trash, undone by Ctrl+Z. Each step goes to the log at the `info` level (`drag out`,
`drag started` with the types offered, `drag entered the window`, `drop` with the type chosen,
`files dropped on the window` with the action and the place, `drag ended`), so that
`session.log` tells where a drag stopped; « drag not started: no press seen » says the press did
not reach the thread (a drag right after the window opened). Lot E-21 adds what was missing on
the author's laptop, where a drag seemed to select instead: the thread says once what the
compositor offers (`drag and drop ready`, with the seat, the data device and the primary
selection), and warns when there is no data device, when the interface has no thread to send
the drag to (not on Wayland), or when the thread is gone. These lines go to its own log (see
"Log"), and to the journal when the session started it (`journalctl --user -t evidence`, lot
D-53).

The thread is the interface's from the start (lot Q-87): the application takes its link as it is
built, not once the window's `Opened` has come back with the window's handles. The compositor
shows the window at its first frame, and on a slow machine (software rendering) `Opened`, then
the handles, came back well after: a press in between was not a press that may drag, and the
drag never began, with nothing in the log (`a_file_is_dragged_onto_a_place_of_the_sidebar`
failing in CI). Before the window's surface reaches the thread, a drag starts from the surface
the button was pressed on, which the thread's own `wl_pointer` knows from its `enter`.

The thread never reads the socket (lot Q-297): the runtime is the connection's only reader.
The runtime looks at its queue, then waits on the socket (`blocking_dispatch` in `exwlshellev`
as it starts, its calloop source afterwards). The thread read the socket too, every 16 ms, and
when it took the runtime's events off it between that look and that wait, they lay in the
runtime's queue while the runtime waited on a socket with nothing more to say: no window, the
log stopping at `drag and drop: the pointer is followed` (main's user journey, 15/12, run
49600442235). Now the runtime's reads put the thread's events in its queue, whose waker wakes it
(`poll_dispatch_pending`); between two events it wakes every 16 ms for its commands. Under
winit, winit reads, and the same dispatch moves the events of the display's own state into the
queue. The interface waits for the text of the clipboard (`SessionText::read`) while it does
not read the socket: the text Evidence put on the clipboard or the primary selection itself is
answered by the thread from what it keeps (`clipped`, `selected`, forgotten when another
selection replaces it), without the compositor's request to write it. `tests/startup.rs` checks
that the runtime's answer waits in the socket while the thread lives, and reads the runtime's
way 30 000 times without a wait on a silent socket (it waited forever after some 17 000 when the
thread read too). The user's journey says where each thread of a program that showed no window
waits (`waiting`).

One connection on Wayland (lot Q-63). Under `iced_exwlshell` (lot E-02a), Evidence opens the
Wayland connection itself and gives it to the runtime (`ExWlSettings::with_connection`); the
thread of the drag and drop reads it on a queue of its own, as one state of the protocol. The
text clipboard of the fields and of « Copier le chemin » is served by the same thread
(`dnd::SessionText`, through `iced_exwlshell::set_text_clipboard`, a patch of
`third_party/iced_exwlshell`) instead of smithay-clipboard. Before, the thread
(`from_foreign_display`) and smithay-clipboard each read the runtime's socket with a state of
their own and a data device each: on the author's laptop, a `wl_data_offer` the compositor
created (another application's clipboard, a copy) reached a state that did not expect it
(`not a valid new object id`), the connection broke, and Evidence stopped; the drag and drop
did not work either. The primary selection (lot E-17) is served by the same thread, with
`zwp_primary_selection_v1` on the same connection: the text selected in a field (the path field,
the search, a sheet's fields) is copied as the primary selection, and the middle button pastes
another application's selection into the field under it, where it is pressed
(`sherlock_ui::primary` around each window's view, `Command::SelectText` and `ReadSelected`). It
is set with the serial of the last key or button. On winit (an old compositor), the thread still
uses `from_foreign_display`.

Tests: `tests/wayland.rs` runs the real program against the compositor without a screen and
another application: a selection the compositor offers, then Ctrl+C on a PDF and « Copier le
chemin » read back through the compositor; another application owning the clipboard with five
types, three times while Evidence takes the focus, then Ctrl+V; a PDF dragged onto the other
window and a file of the other dragged into Evidence's folder; Ctrl+L, whose selected folder
becomes the primary selection, and another application's selection pasted into the path field
with the middle button (lot E-17). The laptop's failure did not show
in the headless session, before the change either: the tests guard the paths, the single state
of the protocol removes its cause.

- **Dragging out.** A press on an item, anywhere on its row, its tile or its line in the
  columns (lot E-21), moved by more than `drag::THRESHOLD` (6 px), takes it: the whole
  selection if the item is part of it, the item alone if not. A plain press on an item of a
  multiple selection, or a Ctrl press on a selected item, keeps the selection until the
  release, so that a drag carries it whole, and acts as a click only if the pointer did not
  move, as in the Finder; Shift and a Ctrl press on another item act at once, and their
  selection is dragged. A press on an item never starts a lasso (see "Selection"). It offers
  `x-special/gnome-copied-files`, `text/uri-list` and the paths as text, to copy or move. The
  picture under the pointer (`src/drag_image.rs`) stacks the cards of the first three files,
  fanned and turned, the front one showing its icon or the thumbnail of a photo (PNG or JPEG of
  24 MB at most), with the count in a pill past one file; drawn at scale 2 by resvg, in the drag
  thread. The compositor draws it under the pointer and, if the drop is refused or cancelled
  (Escape), glides it back (lot D-29c): Evidence keeps the picture `drag::RETURN` for that.
  Discord and the other X11 applications receive it through the compositor's XDND bridge.
- **Dropping in.** Files dragged over the window light up the folder row under the pointer, or
  the whole listing for the folder shown (`drag::target`). A drop moves the files there, or
  copies them with Ctrl held (`Prefer`). A folder that keeps the pointer `drag::SPRING_DELAY`
  (0.8 s) blinks twice, then opens, as the Finder's spring-loaded folders. Refused: the trash, a
  folder dragged onto itself, files dropped back where they are without Ctrl.
  Since lot E-25 (`docs/design/evidence-audit.md`, D1, D2, D4, D5, D9, D13), a drop, on the
  listing, a folder or a favourite, and a paste of files copied in another application go
  through the same transfer as Ctrl+V (`App::bring`, `transfer_job`): the names already taken
  where they land are looked for off the interface thread and the user chooses « Remplacer »,
  « Garder les deux » or « Ignorer »; the status bar shows the progress and « Arrêter »; Ctrl+Z
  undoes the drop. A move between two file systems is a copy (`transfer_job::crosses_disks`,
  by `st_dev`), so that photos dragged off a USB key, a network share or another disk stay
  there; Shift held over Evidence's own drag, or files cut by the user, still move. A Ctrl+drop
  in the folder the files are in duplicates them (« nom (copie) »). The folder lit is kept by
  its path, not its row, and the folder shown is not read again while files hover over it: a
  download landing there no longer sends the drop into the item that took the row. Undoing a
  move that skipped taken names puts back each item moved, from the pairs the move recorded
  (`Report::moved`); the sources zipped with the paths made shifted every pair after a skipped
  one. « Coller » in the menu of the background is offered when the session's clipboard holds
  files of another application (`dnd::Event::Clipboard`), as Ctrl+V already pasted them.
  The keys (lot E-26, D3): over Evidence's own drag, Ctrl copies, Shift moves, Alt or
  Ctrl+Shift make links (`ops::link_into`, symbolic links to the absolute paths, « nom (copie) »
  when the name is taken, undone by Ctrl+Z); during another application's drag, which keeps the
  keyboard, the compositor reads the same keys and chooses the action (`docs/compositor.md`,
  "Drag and drop"): Evidence offers and takes `copy`, `move` and `ask`, `ask` being its links,
  and says what it takes again at each motion so that a key pressed on the way counts. Before,
  Ctrl+drag from Dolphin or Files into Evidence moved.
  More targets (lot E-27, D6, D7, D8): the tabs, the path bar's segments and the devices mounted
  in the sidebar take drops too, as the favourites and the trash did; each is found by its id
  (`crumb-<i>`, `tab-<i>`, `device-<i>`) at each motion, since a spring changes the path bar.
  The place under the files lights up with the list's drop style (`drag::target`), and so does
  the folder under them in the columns; held `drag::SPRING_DELAY` there, a folder of the sidebar
  or of the path bar opens and a tab shows itself, once. Files hovering in the row-high band at
  the top or bottom of the listing scroll it, as the lasso does (`lasso_speed`). Test:
  `tabs_the_path_bar_and_the_sidebar_take_drops_and_spring`, captures
  `evidence-drop-places-{dark,light}-{1366,720}` (a tab lit), references in
  `desktop/visual-check/references`.
- **The clipboard.** Ctrl + C and Ctrl + X also put the files on the session's clipboard
  (`copy` or `cut` in `x-special/gnome-copied-files`, `text/uri-list`, the paths as text).
  Ctrl + V reads the session's clipboard first: files copied in Dolphin, Nautilus or another
  Evidence are pasted, and cut ones moved. With no files there, Evidence's own clipboard.
- **Security.** What comes from another application is read off the interface thread, 4 MiB
  and 10,000 files at most, each piece awaited 5 s at most; only local `file://` addresses are
  kept, absolute and without `..` (`src/transfer.rs`).

## Archives (lot E-28)

Evidence extracts zip, 7z, rar, tar and its compressions (gz, bz2, xz, zst, lz4, lzma, lz), and
compresses a selection to a zip (`src/archive.rs`, `src/app/archives.rs`). The work is
libarchive's `bsdtar`, which pacman already needs and the `sherlockos-evidence` package names.

- **Where.** Right click on archives: « Extraire ici » and « Extraire dans un dossier »
  after « Ouvrir avec ». The preview panel's first button is « Extraire » on an archive.
  « Compresser », after « Dupliquer », makes `name.zip` (one item) or `Archive.zip` (several) beside
  the selection.
- **Opening an archive** (double click, Enter, « Ouvrir ») extracts it beside itself, unless
  the user chose another application for the type. `evidence.desktop` declares the archive
  types, so that an archive opened from another application (a browser's download) comes to
  Evidence: its folder opens and the archive is extracted. Before this lot no application of
  the system declared `application/zip`: opening a zip did nothing.
- **Result.** A single item at the archive's top level comes out under its own name (a zip
  holding one AppImage gives the AppImage); several come out in a folder named after the
  archive (`Etcher-linux-x64-2.1.12/`). A taken name gets « (copie) ». Ctrl+Z puts what came
  out in the trash.
- **Safety.** `bsdtar` writes into a hidden folder of its own beside the archive, then the
  result is renamed into place without replacing anything: stopped (« Arrêter » in the status
  bar) or failed, the hidden folder is removed and nothing half-written is left. It refuses
  absolute names, `..` and writes through links, as it does by default. It runs with no input
  and no terminal: asked a password it cannot read, it gives up instead of waiting.
- **Permissions** are kept: an executable stays executable.
- **Names.** A zip made on Windows names its files in CP437 without the UTF-8 flag: when the
  listing shows bytes that are not UTF-8, the names are read as CP437 (« cafés.txt » and not
  « caf\202s.txt »).
- **Password.** An encrypted zip (ZipCrypto or AES) opens a sheet that asks for the password; a
  wrong one asks again, with « Mot de passe incorrect. ». The password is passed to `bsdtar` on
  its command line and kept nowhere.
- **Progress.** The entries are counted first (`bsdtar -t`), then each one extracted advances the
  status bar's progress.

## Properties (lot E-29)

« Propriétés » (right click on one item, Ctrl+I) opens a sheet over the window
(`src/properties.rs`, `src/app/properties.rs`): kind, size (a folder's counted off the
interface thread, items and bytes, links not followed, other disks left out, stopped when the
sheet closes), place, where a link points, modified and created dates, owner. Then the
permissions as Files and the Finder say them, no octal: for the owner, the group and everyone
else, « Aucun », « Lire » or « Lire et écrire » (a folder's « Lire » includes going in),
and for a file « Exécutable comme programme ». A choice is applied at once (`chmod`), the
sheet showing what the disk then says; a refusal is written under the choices. An item that
is not the user's shows its permissions without letting them change. Escape, Enter or
« Fermer » close it. The facts and permissions scroll on a small window. Not undone by
Ctrl+Z.

The sheet's captures (`evidence-properties-*`) hold still (lot E-31): the items' modified
dates are a fixed day of 2025, and the creation date, the bench's folder (named after the
test's process) and the owner are set in the test, so that the references take no tolerance.

Every capture of Evidence holds still the same way since lot UX-31. The benches date what
they write of that fixed day (`testing::still`, 3 March 2025: a day of another year is written
whole, « 3 mars 2025 », where a date of the run reads « aujourd'hui, 14:07 »), and a scenario
that writes more dates it again before the folder is read (`Bench::still`). A capture refuses a
listing with an item dated of the run and names it, so that a new one cannot bring the clock
back. The scenario whose capture shows the folder's path (the archive's password, beside the
preview pane's « Emplacement ») works in a folder whose path is the same at every run
(`TempDir::at_fixed_path`, a lock makes two runs take turns): the process's number is no longer
in the picture. `references/tolerances.txt` is empty.

## File picker of the portal (lot D-75)

`evidence --choose` is the open and save dialog of every application that asks the portal
(`docs/portal.md`, « Open and save dialogs »): `sherlock-portal` starts it, writes the request
on its standard input and reads the answer on its standard output (`desktop/file-chooser`, a few
tab-separated lines, every byte of a path kept). The window is Evidence's: its sidebar and
places, its views, its search, its theme and its texts (`src/app/pick.rs`,
`src/view/pick.rs`), without menus in the bar, with its own app id (`evidence-picker`) and a
smaller first size. It opens above the application's window when the portal gives one
(`wayland:<handle>`, xdg-foreign), and belongs to that application (lot Q-316): the compositor
tells it to the dock as the application's window, under its icon, never as Evidence; without a
Wayland parent, the portal's claim names the application (`docs/portal.md`, « Whose window the
picker is »).

- **Title.** The application's, else « Ouvrir un fichier », « Ouvrir des fichiers », « Choisir un
  dossier », « Enregistrer le fichier » or « Choisir où enregistrer les fichiers »; then « pour
  Zen », the last part of the application's id.
- **Where it opens.** The folder asked (`current_folder`), else the folder of the file saved
  again (`current_file`, selected), else the home folder.
- **The bar under the listing.** Saving: « Nom : » and the name proposed, chosen up to its
  extension. Then « Type : » and the application's filters (globs whatever their case, MIME
  types with the types they derive from), its choices (a list, or a check box when it has no
  options), « Ouvrir en lecture seule » when opening files, « Annuler » and the button that
  accepts: the application's label without its mnemonic, else « Ouvrir », « Choisir » or
  « Enregistrer ».
- **What shows.** Folders always, to go through them; files when the filter shown takes them;
  no file when folders are chosen (`directory`, and `SaveFiles`).
- **Accepting.** Opening: Enter or a double click on a file, or the button on the selection
  (several files only when the application allows it; a folder alone opens). A folder: the one
  selected, else the one shown. Saving: the name in the folder shown (a name holding `/` is a
  path, `~/` the home folder; a folder's name opens it); a name taken asks « "notes.txt" existe
  déjà dans ce dossier. », replaced only on « Remplacer ». Several files: the folder selected or
  shown, each file under its name or, when taken, `name (2).ext`.
- **Cancelling.** « Annuler », Escape (once the search is emptied) or closing the window: nothing
  is answered.

Tests: `src/pick_scenarios.rs` (open through filters and choices, several files, a folder, a
save that asks before replacing, several files saved, cancelled, where it opens) and the
captures `evidence-picker-{open,save,replace}-{dark,light}`; `desktop/file-chooser` (the
request and the answer read back, the globs, the URIs, the free names); `tests/picker.rs` (the
real `evidence --choose` against the compositor: a file chosen with the keyboard, the window
closed by the compositor). The picker writes `shown` once its window is up and ends the
process as soon as it has answered.

![The picker, opening a picture](../desktop/evidence/screenshots/picker-open-dark.png)

![The picker, saving](../desktop/evidence/screenshots/picker-save-light.png)

## Keyboard

Everything works from the keyboard. Arrow keys and shortcuts act on the list unless a text
field has the focus.

| Keys | Action |
| --- | --- |
| Up, Down, Home, End | Move the selection |
| Shift+Up, Shift+Down, Shift+Home, Shift+End | Extend the selection from its anchor, or shrink it back |
| Enter | Open (folder: enter it; file: `xdg-open`) |
| Backspace, Alt+Up | Parent folder, with the folder you came from selected |
| Alt+Left, Alt+Right | Back, forward |
| Ctrl+C, Ctrl+X, Ctrl+V | Copy, cut, paste |
| Ctrl+D | Duplicate |
| Ctrl+I | Properties |
| Ctrl+Shift+C | Copy the path |
| F2 | Rename (Enter confirms; Escape leaves the field, a second Escape cancels) |
| Ctrl+Shift+N | New folder |
| Delete | Move to the trash |
| Ctrl+H | Show or hide hidden files |
| Ctrl+A | Select all |
| Ctrl+F | Search |
| Ctrl+T | New tab on the folder shown |
| Ctrl+W | Close the tab; the window with its last tab |
| Ctrl+Shift+W | Close the window |
| Ctrl+Tab, Ctrl+Shift+Tab, Ctrl+Page Down, Ctrl+Page Up | Next tab, previous tab |
| F5, Ctrl+R | Reload |
| Space | Show or hide the preview |
| Letters, digits | Go to the first item whose name starts with what was typed (lot E-30): case and French accents aside, a space inside a name is part of it, the same letter again goes to the next item with it, a pause of a second starts a new name |
| Menu key, Shift+F10 | Context menu; arrows, Right for the submenu, Enter, Escape |
| Tab, Shift+Tab | Move the focus through buttons and fields |
| Escape | Clear the search and the selection |

## Menus in the bar (lot D-36c)

Under SherlockOS, Evidence's menus go to the bar, after its name, like those of Qt
applications (`docs/bar.md`, "Global menu"). `menubar.rs` exports them with
`com.canonical.dbusmenu` on the session bus, at `/MenuBar`, then calls `RegisterWindow` of
`com.canonical.AppMenu.Registrar` when the session has one; the compositor gives the menu to
Evidence's window by its process. Without a registrar they are only exported, and Evidence
keeps its shortcuts and its right-click menu either way.

| Menu | Entries |
| --- | --- |
| « Fichier » | « Nouveau dossier », « Nouvel onglet », « Ouvrir », « Ouvrir dans un nouvel onglet », « Terminal, dans ce dossier », « Renommer », « Dupliquer », « Copier le chemin », « Mettre à la corbeille », « Restaurer », « Vider la corbeille », « Fermer l'onglet » |
| « Édition » | « Couper », « Copier », « Coller », « Tout sélectionner » |
| « Présentation » | « Fichiers cachés » and « Aperçu » (check marks), « Afficher la barre d'onglets » or « Masquer la barre d'onglets », « Actualiser » |
| « Aller » | « Précédent », « Suivant », « Dossier parent », the favourites of the sidebar, « Corbeille » |
| « Fenêtre » | « Réduire », « Agrandir », « Onglet précédent », « Onglet suivant », « Déplacer l'onglet vers une nouvelle fenêtre » (the three with two tabs or more), « Rouvrir les onglets au lancement » (check mark), « Fermer la fenêtre » |

Each entry runs what its shortcut or the right-click menu runs, and shows that shortcut.
Entries are enabled as the right-click menu's are: « Copier » needs a selection, « Coller » and
« Nouveau dossier » a folder rather than the trash, « Restaurer » and « Vider la corbeille »
the trash, « Précédent » and « Suivant » a history. When one of these changes, the bar is told
(`LayoutUpdated`) and reads them again; the ids of the entries never change. A click in the bar
comes back as an `Event` « clicked », which only runs an entry that is enabled.

## Selection

As in Finder and Dolphin (lot E-01). The logic is in `selection`, without iced.

| Mouse | Action |
| --- | --- |
| Click | Selects the item alone; it becomes the anchor |
| Ctrl+click | Adds or removes the item; it becomes the anchor |
| Shift+click | Selects the range from the anchor to the item, alone. Another Shift+click starts again from the same anchor |
| Ctrl+Shift+click | Adds that range to the selection |
| Drag on an item (its row, its tile) | Takes it, with the selection it is part of (see "Dragging out") |
| Drag on the background | Lasso: selects the rows the rectangle crosses. With Ctrl or Shift held, adds them to the selection |
| Double click | Opens the item (unchanged, `sherlock_ui::click`) |

The lasso starts once the pointer is 4 px away from the press, so a click that slips stays a
click. It starts on the background only, as in the Finder and the Explorer (lot E-21): the
space under the last row and the margins of the list, the gaps between the grid's tiles. It
used to start on a row past its name too, as in Dolphin's details view, but the end of the name
was estimated from its number of letters, and a press near the end of a real name started a
lasso: on the author's laptop, dragging files selected rows instead of taking them. Held in the row-high band along the top or bottom edge of the listing (or past
it), it scrolls the listing, faster the deeper the pointer, up to 1,000 px per second whatever
the frame rate, and goes on selecting. The left button going up anywhere ends it (a subscription
to the window's events, since the pointer may be outside the listing by then).

The pointer is read by the view (a `mouse_area` around the window, `on_move`), not from a
subscription: a subscription's message arrives after the messages of the widgets for the same
batch of events, so a press right after a move used the previous position. The right-click
menu opened where the pointer had been before.

With several items selected, the preview shows nothing, Delete moves them all to the trash,
Ctrl+C, Ctrl+X and Ctrl+D act on them all, and F2 renames the item under the cursor alone.

**Drawing.** Selected items that follow each other form one block, rounded only at the top of the
first and the bottom of the last, without a seam between rows: the selection is drawn as one
rounded rectangle per run, in a layer under the rows, not as a rounded background per row. An
item selected alone keeps its gliding highlight. Only the rows built (visible, plus four) are
drawn; a run cut there has its end among the rows built out of sight. Evidence has no grid or
column view yet: when they come, the grid should merge the selected items of a row the same
way.

| Dark | Light |
| --- | --- |
| ![Two runs selected](evidence/selection-dark.png) | ![Two runs selected, light](evidence/selection-light.png) |

## Animations

Built on `sherlock_ui::motion`. The application subscribes to window frames only while one of
its animations runs (or during `--measure`), never at rest.

| What | How |
| --- | --- |
| Hover of rows, menu entries, sidebar entries, icon and secondary buttons | 150 ms fade of the hover veil (`sherlock_ui::animated::Hoverable`, which requests its own frames) |
| Selection | The highlight of an item selected alone glides from row to row on `PREVIEW_SPRING`; several items are drawn at once |
| Opening a folder | The rows rise 8 px and fade in over 150 ms |
| Context menu | Unfolds from its corner and folds back when it closes (lot E-01): scale from `panels::OPEN_SCALE` to 1 on `panels::OPEN_SPRING`, and a 150 ms fade, like the bar's panels. Its last entries are drawn while it folds back, without answering |
| Preview | Fades in over 150 ms when its content arrives |
| Dialogs (lot UX-11) | « Vider la corbeille ? », « Supprimer définitivement ? », the archive's password, « Propriétés », a name already taken, « Ouvrir avec une autre application » and the picker's « existe déjà » grow from 0.96 into place while they fade in with their veil, in 250 ms (`motion::Appear::SHEET`, `view/sheets.rs`). Only the dialog that just opened moves; a message that leaves it open does not start it again. They close at once. Under « Réduire les animations » they are there at once and no frame is asked |

iced 0.14 has no group opacity. A fade is a veil of the background colour laid over the
content and fading out. The context menu cannot use that trick (it floats over the list):
since lot E-01 it fades with `sherlock_ui::animated::Reveal` and `color::with_opacity`, which
the bar's panels use.

It used to open from its corner on a spring (`Scaled`, a transformation). Review 3 showed it
broken in a real window: a black rounded block with a greenish halo hid every entry but the
first, and cut the submenu. The cause is iced 0.14's software renderer: a quad's blurred
shadow is drawn as a separate image, computed in screen pixels and painted without the
current transformation and without the clip mask of the area being redrawn. Under the scale
transformation, the menu's shadow (`0 22px 54px`) came out as a large opaque block drawn over
the menu. Checked in an isolated Xephyr: with the scale removed and the blurred shadow kept,
the menu draws correctly. Two changes, for safety beyond this case:

- the menu has no scale animation any more (and `Scaled` is gone from sherlock-ui); lot E-01
  brings one back through `Reveal`, now that no menu shadow is an iced shadow in software: a
  capture halfway through unfolding, in the software renderer, checks that it has no black
  block (`menu_captures`);
- menus and floating panels no longer use iced shadows at all: `sherlock_ui::surface::Shadowed`
  draws a crisp, light shadow as a few plain offset rounded rectangles (ordinary quads,
  clipped and transformed like everything else), close to the design board's.
  Since D-02 this crisp shadow is only the software one: on the GPU, `Shadowed` draws the
  design board's blurred shadow (ADR 0018).

Nothing blinks.

## Start

`evidence <folder>` opens on the folder; `evidence <file>` on its folder, the file selected (an
archive is extracted beside itself, lot E-28). `evidence --select <path>` shows any item, a
folder too, selected in its folder, and `evidence --properties <path>` opens its « Propriétés »
sheet as well: the desktop's « Afficher dans Evidence » and « Lire les informations » (lot
DK-02, `docs/desktop.md`).

Lot E-01, after Evidence took more than 10 s to show its window in the author's session.

- **Nothing on D-Bus before the window.** UDisks2 used to be reached while the application
  was built, before its window: a system bus slow to answer held the window back. `UDisks`
  now opens its connection on first use, off the interface thread, and every call runs on a
  thread of its own and gives up after `sherlock_ui::evidence::BUS_READ_TIMEOUT` (5 s, as the
  bar) for a read, `BUS_ACTION_TIMEOUT` (120 s, polkit may ask for a password) for a mount,
  unmount or eject. A bus that never answers leaves the devices out; the window and the folder
  come at once. The watcher thread waits for the bus as long as it takes, holding nothing
  else. Evidence reaches no other bus (the session bus is not used).
- **Each step logs when it ends**, in the log (see "Log"): `renderer chosen`,
  `theme read`, `configuration read`, `application built`, `first view`, `window opened`,
  `folder listed`, `applications read`, `devices read`, counted from the start of the
  process (`startup`). In a hidden window on the reference laptop, debug build: first view at
  202 ms, window at 396 ms, folder and applications at 500 ms.
- Test: a bus socket that takes connections and never says a word, given up after 5 s; the
  application and its first view are ready before the bus is given up, the devices still
  unknown, and the devices are left out after the delay
  (`a_silent_bus_never_delays_the_first_view`). It does not depend on the machine's speed
  (lot Q-75): a first view that waited for the bus could not come before its delay.

The start in the author's session also had Mesa's shader cache threads (`disk`) running: if
the log shows the time going between `first view` and `window opened`, the renderer (wgpu
on the AMD chip) is the next suspect, not D-Bus.

## Log

Lot E-21. Evidence writes its log to `$XDG_STATE_HOME/sherlockos/evidence.log`
(`~/.local/state/sherlockos/evidence.log`), beside the session's `session.log`, as well as to
its standard error: the dock and the launcher used to throw that away, and Evidence's lines
never reached the session's log. Since lot D-53 the standard error of an Evidence the session
started is in the user's journal (`journalctl --user -t evidence`, `docs/app-logs.md`). Without `RUST_LOG`, the filter is `warn,evidence=info`: the start's
steps, each step of a drag and drop, what failed. The file is kept from one start to the next,
created readable by its owner only (it names files); past 2 MiB (`log_file::MAX`) it moves to
`evidence.log.old` and starts again, at a start as along the way. A panic is logged there before
its usual message. To follow a drag: `tail -f ~/.local/state/sherlockos/evidence.log`.


### What a failure says (lot UX-08)

The status bar never shows the line of a tool. Until this lot it did: « Impossible de se
connecter : gio: smb://nas/: Failed to mount Windows share: No route to host », « Cette
archive ne peut pas être lue : Unrecognized archive format », « Le système a refusé
l'opération : Input/output error (os error 5) ». Now the three sentences are made from what
the line means (`sherlock_ui::said`, in `texts::evidence::network_failed`,
`archive_unreadable` and `system_error`):

| The line says | What Evidence says |
| --- | --- |
| No route to host, host down, network unreachable | « Ce serveur est injoignable. Vérifie qu'il est allumé et sur le même réseau. » |
| Connection refused | « Ce serveur refuse la connexion : ce type de partage n'y est peut-être pas activé. » |
| A name that does not resolve | « Aucun serveur ne porte ce nom. Vérifie l'adresse. » |
| Timed out | « Le serveur ne répond pas. Vérifie ta connexion, puis réessaie. » |
| Permission denied on a share | « Ce serveur refuse l'accès à ce dossier. » |
| No such share | « Ce dossier partagé n'existe pas sur le serveur. » |
| No backend for the address | « Ce type de serveur n'est pas pris en charge sur cet ordinateur. » |
| An unknown, damaged or unsupported archive | Its sentence each; a full disk and a closed folder as for a copy |
| An error number of the system: 5, 16 and 26, 36, 39, 27, 95, a server or disk gone | The disk answered with an error; used by another program; the name too long; the folder not empty; the file too big for the disk; the disk does not allow it; the disk or the server no longer answers |
| Anything else | « La connexion au serveur a échoué. », « Cette archive ne peut pas être lue. », « L'opération a échoué. » |

The line is written to the journal where the sentence is made (`said::keep`: « the line of
a failure said in our words », with `line=`): the status
bar has one line and no room for « Détails », which the Lab and the installer have.
`smb.rs` now runs `gio` with `LC_ALL=C.UTF-8`, as `remote.rs` does: in a French session
gvfs answered in French, and neither the words that mean « the server wants a password »
nor the rules above knew its lines.

## Performance

`evidence --measure <folder> [--maximized]` opens the folder, scrolls the list continuously
for 3 s, then moves the selection one row every 9 frames for 3 s, and logs each phase
(`RUST_LOG=evidence=info`). Frames are counted from iced's frame events: an interval longer
than 16.7 ms is a frame that misses 60 per second. Reference laptop, Plasma X11, 144 Hz
screen, release build, a folder of 5,000 files.

| Step | Open | Scroll | Selection animation |
| --- | --- | --- | --- |
| Before (first version) | 258 ms | 6.3 fps, p95 170 ms | 24 fps, p95 47 ms |
| Background reading, virtual list, cached labels | 46 ms | 12 fps, p95 96 ms | 108 fps, p95 49 ms |
| No clipped container per row | 49 ms | 12 fps | 110 fps |
| Window body drawn as the renderer's clear colour | 49 ms | 95 fps, p95 11 ms | 267 fps, p95 10 ms |
| Evidence, 1300 × 676 | 61 ms | 101 fps, p95 10.5 ms, 5 late frames | 285 fps, p95 9.9 ms, none late |
| Evidence, maximised (1920 × 1080 screen) | 49 ms | 50 fps, p95 21.8 ms, 148 late of 152 | 159 fps, p95 23 ms, 32 late |

What the profile showed (stack samples with gdb during the scroll): almost all the time is in
tiny-skia. iced's software renderer redraws, for every damaged rectangle of a frame and every
layer, every quad of that layer, through a clip mask as large as the window. A quad as large
as the window (the window body) was therefore filled again many times per frame; it is now
the clear colour of the renderer (`sherlock_ui::theme::window_theme`). Each clipped
container or extra stack layer also costs a full-window mask: rows do not clip (long names
are cut with "…" from an estimate of the width), and the code block does not clip (lines are
cut to the panel width).

Limit of the engine: in a maximised window, scrolling stays around 50 frames per second
(about 20 ms per frame), below the 60 required, with the software renderer imposed by
ADR 0014. The remaining cost is tiny-skia's: the sidebar and preview backgrounds and the title
bar are still quads, redrawn for every damaged rectangle. This lot does not change the engine.
The question of a GPU renderer (wgpu on the AMD chip) is for the author, as a revision of
ADR 0014: ADR 0018 (lot D-02) renders Evidence with wgpu on the AMD chip, and keeps tiny-skia
when there is none. Its measurements are in the ADR.

`cargo test --release -p evidence frame_cost -- --ignored` writes the headless cost of a frame
(view, layout, render) to `target/tmp/frame_cost.txt`.

## Comparing with the design board

1. Render the design board once, from a copy of `docs/design/planches/Fichiers.dc.html` saved as
   `board.html`: replace `/_blob/5a8a…` with `docs/design/images/sherlock-tete.png`, drop the
   `support.js` line, then
   `chromium --headless --disable-gpu --hide-scrollbars --window-size=1440,900 --screenshot=board.png board.html`.
   Crop the window: `(70, 64)` to `(1370, 740)`, 1300 × 676.
2. `cargo test -p evidence window_renders_headless` (see `scenarios.rs`) writes
   `target/tmp/evidence-tiny-skia.png`, at scale 2: the same folder as the design board (a git repo
   with a modified `src`, a new `Dockerfile`, an ignored `target`), Dockerfile selected, menu
   and submenu open where the design board has them. Scale it down to 1300 × 676.
3. Put the two side by side. The pair of this lot is in `docs/evidence/`.

The context menu was also checked in a real window, in an isolated Xephyr (`Xephyr :7 -screen
1300x676`), Evidence started with `DISPLAY=:7`, temporary `HOME`/XDG directories and neutral
fake applications, the pointer driven by XTest on `:7` only: `docs/evidence/menu-xephyr.png`
(menu open), `open-with-xephyr.png` (submenu open) and `open-with-xephyr-2s.png` (the same
two seconds later, pointer still).

On the author's laptop: `cargo run --release -p evidence -- <a git project>`, then compare
with the design board at 1440 × 900 (the window is 1300 × 676, as on the design board).

On the GPU (ADR 0018), the same capture rendered by wgpu on the AMD chip
(`ICED_TEST_BACKEND=wgpu` with the variables of ADR 0018): the menu and its submenu are drawn
whole, over the design board's blurred shadow.

![Context menu and submenu rendered on the GPU](evidence/menu-gpu.png)

## Gaps with the design board

- No grid or column views: list only.
- No drag and drop of files, inside Evidence or to other applications. No renaming of several
  items at once.
- No "Ask Sherlock" button, Sherlock bubble, "Build the image" or "Run in a sandbox"
  buttons, no Dev section (Docker volumes, sandboxes): out of this lot's scope.
- « Ouvrir avec » is wider than the design board's submenu (280 instead of 216): application names
  and the "always" switch. The design board's « Éditeur » entry is the list of installed
  applications; its « Bac à sable » entry is out of scope.
- The open submenu entry uses the selection token at 0.26 (the design board has 0.30; see
  `docs/sherlock-ui.md`).
- A selected row's git badge sits on the darkest background: the design board's veil would fall
  under 4.5:1 contrast on the selection.
- The search field has no clear button. Column header letter spacing is not supported by iced.
- The sort arrow next to the sorted column is an addition, and so are Copier and Couper in
  the context menu.
- The design board has no Devices section: its entries use the sidebar's style, with an eject
  button in the style of sherlock-ui's icon buttons.
- No board draws the menu on the background with « Trier par » and « Vue », nor greyed
  entries: they take the style of the other entries and of a disabled control.

## Limits

The audit of December 2026 (`docs/design/evidence-audit.md`, lot E-24) lists what is still wrong
or missing, ranked, and the lots that follow it.

- No folder watching: the list reloads after each operation, with F5 or Ctrl+R.
- The clipboard is internal: copy and cut between Evidence and another application are not
  shared (the path is copied to the system clipboard with Ctrl+Shift+C).
- Copy progress is a message in the status bar, without a percentage; a copy cannot be
  cancelled.
- The trash handles the home trash only: a file on another disk is refused with a message.
  `directorysizes` is not maintained yet (the specification makes it optional).
- Encrypted volumes show locked; unlocking them is not done yet.
- File types come from names (`globs2`); content sniffing (`magic`) is not done.
- Application icons are looked up in hicolor and pixmaps only, not in the current icon theme.
  Applications with `Terminal=true` are started directly, not in a terminal.
- Long names are cut from an estimated character width, not measured text.
- Accessibility: iced 0.14 exposes nothing to screen readers (ADR 0014).
- Left for later, from the second review: `type_of` (a walk over the `globs2` patterns, about
  0.3 ms in a debug build) still runs in `update` when the « Ouvrir avec » submenu opens; moving a
  folder across disks drops the sockets and devices it contains (with the "left aside"
  message); a dark trace of the menu shadow was seen under the menu in Xephyr.

## Tests

`just verify` runs them without a screen, on temporary folders. The trash, the XDG
directories and `mimeapps.list` used by the tests are in the temporary folder, never the
user's; no test calls the real UDisks.

- `scenarios::tabs_are_found_in_the_menus_and_their_own` (lot E-37): the bar's menus open,
  close and go through the tabs, and grey what one tab cannot do; « Afficher la barre
  d'onglets » shows the bar with one tab; « Ouvrir dans un nouvel onglet » on a folder and on a
  favourite; a tab's menu duplicates, moves to a new window (a stand-in program), closes the
  others; Ctrl+click and the middle button on a place, Ctrl+double-click on a folder,
  Ctrl+Page Down and Up. `scenarios::the_tabs_come_back_at_launch`: the tabs saved as they
  change, reopened with the one shown, a folder removed meanwhile left out, the two settings
  remembered. `session::tests`, `prefs::tests`, `menubar::tests::the_tabs_have_their_entries`
  and `devices_mount_open_unmount_and_eject_through_their_source` (a disk in a new tab).

- `scenarios::the_files_show_the_icon_of_their_type` (lot E-16b): a MIME database and a
  hicolor theme of the bench; a PDF, a text, a C source (through `text/plain` to
  `text-x-generic`) and a `.desktop` file find their icon, an MP3 without one shows the music
  glyph; SherlockOS's theme wins where it has the icon (the text, the music folder), the others
  answer where it has none (the PDF), and a folder it lacks stays drawn, even when another
  theme has one; captures `target/tmp/types-{grid,list}-{1366,720}-tiny-skia.png`.
- `tags::tests` (the names kept and checked, the tags on the attribute or in the file) and
  `scenarios::a_colour_tag_is_given_shown_and_taken_away` (lot E-18): two tags given from the
  menu's dots, read back from the file and with the folder, drawn in the grid and the list,
  dark and light, at 1366 × 768 and 720 × 460 (`target/tmp/tags-*`), then taken away.
- `scenarios::the_tags_are_searched_filtered_and_renamed` (lot E-18b): the sidebar's red
  finds a red file two folders down, the token keeps a folder's red item, a colour renamed
  keeps its file's tag; captures of the sidebar, dark and light, at 1366 × 768 and 720 × 460
  (`target/tmp/tags-sidebar-*`).
- `scenarios::the_folders_are_filled_with_their_face` (lot E-16): the faces of the folders of
  xdg-user-dirs, the folders filled in the grid and the list; captures
  `target/tmp/folders-{grid,list}-{1366,720}-tiny-skia.png`.
- `ops`: copy (with links), named pipes recreated and never read, names that are not UTF-8,
  modification times kept, a failed copy that leaves nothing, no-replace rename, duplicate and
  name conflicts, folder into itself, move and refused move, rename and invalid names, new
  folder.
- `trash`: put and restore (folder recreated), two items with the same name, refused restore,
  emptying only the listed items, long names, orphan items, the deletion date from the record,
  path encoding.
- `git`: porcelain v2 parsing (renames, spaces, root prefix, whole ignored folder), a real
  repository, and a trapped repository that must run nothing.
- `listing`, `preview` (named pipe never opened, image decoded, broken image), `places`,
  `clock`, `icons`, `devices` (filtering, internal data partitions, naming, kinds, free space
  and errors from UDisks2 objects recorded with `busctl --json`, made anonymous, plus a USB key,
  an SD card and a LUKS disk in the same format).
- `scenarios`: keyboard navigation, copy/cut/paste and conflicts, rename and new folder, trash
  with restore and confirmed emptying, context menu from the keyboard, devices through a fake
  source, « Ouvrir avec » with fake applications and a default written to a temporary
  `mimeapps.list`, a headless capture of the window, double clicks on a selected or
  unselected item, slow clicks and clicks on two items, and captures of the title bar in
  `target/tmp/evidence-header-dark.png` and `-light.png` with the icon in its badge.
- The menu (lot E-01): its entries on an item, on several items and on the background, Coller
  greyed then not, the keyboard passing over greyed entries, « Trier par » and « Vue », a right
  click with the menu open, unfolding and folding back, the submenu on the left near the right
  edge, and captures in `target/tmp/evidence-menu-selection-dark-tiny-skia.png`, `-light-`,
  `evidence-menu-background-dark-` and `-light-` (« Trier par » open), and
  `evidence-menu-opening-` (halfway through unfolding).
- `selection` and its scenarios (lot E-01): clicks with Ctrl, Shift and both, ranges from the
  anchor, Shift and the arrows, select all, the lasso (threshold, rows crossed, Ctrl, the
  scroll at the edges, release, none from a row), Delete and F2 on several items,
  and captures of two selected runs in `target/tmp/evidence-selection-dark-tiny-skia.png` and
  `-light-` with pixels checked: no seam inside a run, rounded corners at its ends only.
- `a_press_on_an_item_takes_it_and_the_background_lassoes` and
  `without_drag_and_drop_a_press_on_an_item_never_lassoes` (lot E-21): in the list, a press on
  a row, on its name or in its date's column, then a move, sends a drag of that item to a thread
  of the test, never a lasso; the selection whole from one of its items, an item outside it
  alone, a slip under the threshold nothing, a plain or Ctrl press without a move acting on the
  release, Ctrl and Shift presses adding to what is dragged; the background under the rows
  lassoes; a tile of the grid and a line of the columns are taken, the grid's background
  lassoes; without a thread, a press on a row selects it alone. Both failed before the lot.
- `log_file` (lot E-21): the log's place in the state folder, kept from one start to the next,
  readable by its owner only, moved aside past its size, at a start as along the way.
- `sherlock_ui::animated`: the hover fade, and a reused row that starts from rest;
  `sherlock_ui::component`: no hover on a disabled control.
- `mime-apps`: see `docs/mime-apps.md`.

- **Menus in the bar** (`tests/menubar.rs`, `menubar.rs`): on a private bus with a fake
  registrar, the menus registered at `/MenuBar`, read as the bar reads them (the five menus,
  the favourites under « Aller »), « Nouveau dossier » clicked coming back as its command, a
  disabled « Copier » doing nothing until a selection enables it, which sends `LayoutUpdated`;
  without a registrar, the menus are only exported. The entries follow the state, and a layout
  carries labels, check marks and shortcuts.

## Theme

Evidence reads the theme of the appearance file before its first frame, then follows it live
and fades from one theme to the other (D-05b, see
"Following the theme" in `docs/sherlock-ui.md`): its iced theme is `window_theme()`, read again
at every redraw, and its view reads `color::palette()`. The capture test also writes
`target/tmp/evidence-light-tiny-skia.png`, to compare with the light Files board,
`docs/design/planches-clair/FichiersClair.dc.html`.

![Evidence in the light theme](evidence/evidence-light.png)

## Installing

`just install-evidence` builds Evidence in release and installs it for the user, without root:
`~/.local/bin/evidence`, and `desktop/evidence/evidence.desktop` in
`~/.local/share/applications` (or `$XDG_DATA_HOME/applications`) with that absolute path in
`Exec`, quoted as the desktop entry specification asks (a home folder with a space works), so
that it starts even when `~/.local/bin` is not in the `PATH` of the session. It takes the build
from `$CARGO_TARGET_DIR` when that variable is set. The dock
then pins it in place of the file manager of another desktop (`docs/dock.md`), and the launcher
lists it. The packages of the OS will install both in `/usr`.

## Manual procedure

On the author's laptop, Plasma X11:

1. `cargo run --release -p evidence -- <a git project>`. Check the list, the git badges, the
   branch, the preview of a text file and of an image.
2. Hover rows and buttons (150 ms fade), move with the arrows (the highlight glides), open a
   folder (rows rise and fade in), right-click (the menu scales in), hover « Ouvrir avec ».
3. In a scratch folder: copy, cut, paste, Ctrl+D, F2, Ctrl+Shift+N, Delete, then the trash:
   restore, then empty (the question appears; Escape cancels).
4. Right-click a text file, hover « Ouvrir avec »: the editors installed on the laptop are
   listed with their icon. Turn on "Toujours ouvrir ce type ainsi", pick one: it opens, and
   `~/.config/mimeapps.list` gains it under `[Default Applications]` (back the file up first;
   the other lines stay as they were). Enter on another file of the same type opens it with
   that application. « Autre application… » lists every application, with a search.
5. Plug in a USB key: it appears under Appareils. Click it: Plasma's polkit agent may ask for
   the password, then the key opens. Right-click: « Démonter », « Éjecter ». Click the eject button:
   the key disappears from the list and the status bar says it can be removed. With a file of
   the key open in another program, « Démonter » shows the "busy" message.
6. `RUST_LOG=evidence=info cargo run --release -p evidence -- --measure <folder of 5,000
   files> --maximized` and read the three `measure:` lines.
