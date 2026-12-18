# Control Room

Control Room is the settings application of the desktop (lot D-26a). Each setting is written to
the file that its program already reads and follows live: nothing has to be restarted, and every
setting survives a restart. It opens from « Réglages » in the bar's Sherlock menu, or with
Super + comma (lot Q-31). The look follows the « Réglages » board
(`docs/design/planches/Reglages.dc.html`): a sidebar of 240 with the search on top, the page on
the right in cards. Its sizes, motions and French texts are in `sherlock_ui::control_room`.

```sh
cargo run --release -p control-room
just install-control-room   # binary in ~/.local/bin, desktop entry, icon
```

To try it without touching your own settings, give it a configuration folder of its own:
`XDG_CONFIG_HOME=$(mktemp -d) cargo run --release -p control-room`.


## Languages

Control Room speaks French and English (ADR 0047, lot I-06): the session's language, French
otherwise, its numbers and hours in the region's formats (« 59,95 Hz » or "59.95 Hz", the
hours of the themes on the region's clock). Its texts are in
`desktop/sherlock-ui/locales/{fr,en}/control-room.ftl`; the search finds a setting by its
name and words in the language shown. The keyboard layouts keep their xkb names and get a
translated name each. See `docs/i18n.md`; the captures are `control-room-i18n-{fr,en}-*`.

## Runtime (lot CR-01)

On Wayland, Control Room runs on `iced_exwlshell`, as Evidence since lot E-02a (ADR 0029,
`src/shell.rs`): at launch, a probe looks for a compositor with an `xdg_wm_base` of version 2 at
least; its window is then an `xdg_toplevel` made with `NewBaseWindow` (app id `control-room`,
client-side decorations). Under X11, or on an older compositor (WSLg's Weston), iced's own
runtime on winit runs it as before. The title bar's buttons act on the window of either runtime;
closing it, from its button or from the compositor, ends the program once the settings still
waiting are written. The runtime offers no smallest size: the pages fold their columns, as
before.

One Wayland connection for the whole program, as Evidence's since lot Q-63: Control Room opens
it and gives it to the runtime (`ExWlSettings::with_connection`), and its text clipboard (the
search field, the text fields of the pages) is served on it by a thread with a data device of its
own (`sherlock_ui::text_clipboard`, moved to the toolkit for the bar in lot Q-288, through
`iced_exwlshell::set_text_clipboard`), instead of
smithay-clipboard, which would read the same socket with a second state of the protocol. The
same thread serves the primary selection (lot E-17, `zwp_primary_selection_v1`): the text
selected in a field is copied, the middle button pastes another application's selection where it
is pressed (`sherlock_ui::primary` around each window's view); it sets it with the serial of the
last key or button. Test: `the_primary_selection_goes_both_ways` in `tests/wayland.rs`. The
screens page keeps
its own connection for `wlr-output-management`, a client of its own (ADR 0025).

The dropdowns' lists are popups of their own on Wayland (lot CR-01b, `src/lists.rs`, sherlock-ui's
`list_button`): a press on the closed field (the chosen value and a chevron, as the `pick_list`
it replaces) gives the list and where the field is; the list opens under it in an `xdg_popup`,
its menu over its shadow, flipped above it or slid at the screen's edges by the compositor,
twelve rows at most before they scroll. The popup takes the keyboard (a grab); a choice sets the
value and closes it, as Escape and a click elsewhere do. The surfaces start transparent and the
window paints its body, as Evidence's (lot Q-57). Under winit the dropdowns stay iced's
`pick_list`. Test: `a_dropdown_opens_its_list_in_a_popup` (the field pressed, the list opened,
a choice, the compositor's dismissal; captures of the list at two widths).

Glass blurred behind (lot CR-01c, as Evidence's in lot UI-12a): Control Room takes sherlock-ui's
`layer-shell` feature, so that its lists' popups ask the compositor for the blur behind their menu
(`ext_background_effect_v1`), and the wide window's sidebar is glass of the palette
(`theme::sidebar_glass`) over the desktop blurred behind the window, as the Finder's: the window's
body is painted beside it, not under it, in one piece under the line and the page
(`sherlock_ui::glass::sidebar_window`, lot Q-289: the line lay on the transparent surface, and
the desktop showed through it between the sidebar and the page). Its list scrolls over the
whole glass, down to the window's foot (`sherlock_ui::glass::sidebar_list`, lot Q-290): its foot
fades into the glass while more lies below (lot Q-193) only where the glass is opaque; on
translucent glass the fade, drawn inside the padding in the opaque sidebar's color, was a dark
band with square ends inside the window's rounded corner. Folded over the page in a
narrow window, the sidebar stays opaque (the page is under it, not the desktop). Control Room
has no sheet. With « Réduire la transparence », without alpha or on a chip too slow, the glass
is opaque or veiled, as everywhere.
Test: `the_sidebar_and_the_lists_ask_for_the_blur` (the regions declared, captures of the window
wide and narrow); `no_desktop_shows_between_the_sidebar_and_the_page` draws the window over
black then over white at 100, 125, 150 and 200 %, in both themes: right of the glass, no pixel
changes.

Test: `tests/wayland.rs` runs the real program against the compositor without a screen and
another application: the search field's text goes to the clipboard (Ctrl+A, Ctrl+C) and comes
back read by the compositor; another application's text comes into the field (Ctrl+V).

## Pages

D-26a1 brought the appearance and touchpad pages; D-26a2 sound, lock and default applications;
D-26b the screens; D-26c the keyboard page and the gestures of the touchpad page.

Every page has a button « Demander à Sherlock » at the right of its title (lot A-32): it opens
Sherlock's panel with « Aide-moi avec : <page> » written in it (`sherlock_ui::ask`,
`docs/sherlock-everywhere.md`), to send or not.

### Sections of the sidebar (lot D-26t)

The sidebar groups its pages in sections, as the settings of macOS and Windows do, each under
its title in small grey capitals (sherlock-ui's `nav_section`, the one of Evidence's
« Favoris »). The Reglages board has no sections (its twelve pages are flat): the grouping
follows the rules of the board.

| Section | Pages |
| --- | --- |
| « Connexions » ("Connections") | « Réseau », « Bluetooth », « Téléphone » (lot PL-08), « Appareils Apple » (only while the sharing agent says the card can) |
| « Écrans et son » ("Displays and sound") | « Écrans », « Son » |
| « Personnalisation » ("Personalization") | « Apparence », « Bureau », « Dock », « Barre » |
| « Saisie » ("Input") | « Clavier », « Éclairage du clavier » (only with a lit device, below), « Pavé tactile et souris », « Langue et région », « Accessibilité » |
| « Sécurité et comptes » ("Security and accounts") | « Utilisateurs », « Verrouillage », « Sécurité », « Presse-papiers » |
| « Système » ("System") | « Recommandations », « Énergie », « Mises à jour », « Modules », « Applications par défaut », « Jeu et carte graphique », « Conteneurs », « Sherlock » |
| no title, at the bottom | « À propos » |

Each page says its section (`search::Page::section`, a `match` the compiler wants whole), and
`Page::ALL` holds the pages in the sidebar's order, section by section: a new page is a variant,
its place in `Page::ALL` and its arm in `section`. `Page::sections()` gives the sidebar, a section
without a page left out. The titles are `cr-section-*` in `control-room.ftl`. The search is
unchanged: while a query is typed, the sidebar shows its results, without sections. The titles
take no focus: Tab goes down the entries in the order shown. The sidebar scrolls when the window
is shorter than it, which the default window is.

![Sections, in French](control-room/sections-fr.png)
![Sections, in English](control-room/sections-en.png)

Each page has its line icon in the sidebar (`search::Page::icon`); « Dock » and « À propos » take
the author's pictures, `Icon::Dock` and `Icon::Information` (lot E-20c, see `docs/sherlock-ui.md`).
« Conteneurs » and « Jeu et carte graphique » take the Reglages board's cube and gamepad
(`Icon::Cube`, `Icon::Gamepad`, the gamepad of the Panels board). « Barre » and « Mises à jour »
take the author's sixth lot (lot E-20d): `Icon::Bar`, a screen with its bar, and `Icon::Update`,
a circular arrow, also at the head of « Mises à jour »; « Modules » (S-30e) its parcel,
`Icon::Package`. « Ventilateurs » has a fan of three blades, `Icon::Fan`, drawn on the line icons'
grid and stroke (lot Q-275: it had borrowed the restart arrow, as round as that of « Mises à
jour »). No two pages share an icon, and none takes an action's
(`search::tests::every_page_has_an_icon_of_its_own`). The rows that list what an update brings
have the lot's pictures before their name (`view::row_icon`): the shield for « Sécurité », the
parcel for « SherlockOS », « Arch Linux » and « Applications », the chip for « Pilotes »,
« Firmwares » and « Pilote NVIDIA » (« Jeu et carte graphique »); « Historique » has the clock.

| Page | Setting | File | Read by |
| --- | --- | --- | --- |
| « Écrans » | Arrangement (dragged), resolution, refresh, scale (100 to 200 %), rotation, « Ajuster les bords » (0 to 10 %, lot Q-324), main screen, on or off | `$XDG_CONFIG_HOME/sherlockos/displays.conf`, per screen (EDID), written by the compositor; `screen-edges.conf`, written by the page | « Compositor », « through `wlr-output-management` (ADR 0025) » |
| « Apparence » | Theme: Sombre, Clair, Auto, and the hours of Auto (half-hour steps) | `$XDG_CONFIG_HOME/appearance/appearance.conf` | « Every program (`appearance-config`) » |
| « Apparence » | « Couleur d'accentuation »: eight colours or the wallpaper's (lot PZ-01, `docs/appearance.md`); « Personnaliser aussi » leads to « Bureau », « Dock », « Barre », « Accessibilité » and « Utilisateurs » | `$XDG_CONFIG_HOME/appearance/appearance.conf` (`Accent`, `AccentColor`) | « Every program (`appearance-config`) », « live » |
| « Apparence » | The user's pictures (« Ajouter une image… », « Retirer de la liste »), « Remplissage » (lot PZ-03) | `$XDG_CONFIG_HOME/sherlockos/wallpaper.conf` (`path`, `own`, `mode`) | « Compositor » |
| « Apparence » | The user's videos (« Ajouter une vidéo… », « Ajouter depuis un lien… » (PZ-16), « Retirer de la liste »), « Vidéo sur batterie », « Fluidité de la vidéo » (lot PZ-15) | `$XDG_CONFIG_HOME/sherlockos/wallpaper.conf` (`video`, `path`, `videos`, `video-on-battery`, `video-fps`) | « Compositor » |
| « Apparence » | « Fenêtres »: « Coins des fenêtres », « Verre », « Flou derrière le verre », « Le focus suit le pointeur »; « Vitesse des animations » on « Accessibilité » (lot PZ-05, `docs/appearance.md`) | `$XDG_CONFIG_HOME/appearance/appearance.conf` (`WindowCorners`, `Glass`, `Blur`, `FocusFollowsPointer`, `AnimationSpeed`) | « Every program (`appearance-config`) », « the compositor », « live » |
| « Apparence » | « Faire défiler » (no, the collection, a folder chosen through the file chooser), « Changer d'image » (5 minutes to a day, or at each session), « Ordre aléatoire »; « Pour le thème clair »: a picture of the user's for the day (lot PZ-04). A picture chosen in the picker stops the slideshow | `$XDG_CONFIG_HOME/sherlockos/wallpaper.conf` (`slideshow`, `interval`, `shuffle`, `path-light`) | « Compositor », « live » |
| « Apparence » | « Écran de verrouillage »: SherlockOS's picture or one of the user's (lot PZ-03) | `$XDG_CONFIG_HOME/sherlockos/lock.conf` (`background`) | « The lock screen », « the compositor's curtain, live » |
| « Apparence » | Wallpaper among the installed ones, « Suivre le thème » | `$XDG_CONFIG_HOME/sherlockos/wallpaper.conf` | « Compositor » |
| « Bureau » | Icons on the desktop or not, their size (Ctrl + the wheel on the desktop too) and their text's, previews, « Ranger les icônes par », « Aligner sur la grille », hidden files, the home folder, the trash, the disks and the servers on the desktop (lot DK-04, `docs/desktop.md`) | `$XDG_CONFIG_HOME/sherlockos/desktop.conf` (`icons`, `icon-size`, `label-size`, `previews`, `arrange`, `snap`, `hidden`, `home`, `trash`, `disks`, `servers`) | « Desktop », « live » |
| « Dock » | Size, magnification and its strength, hiding, edge (on « Apparence » until D-26l); Sherlock in the dock; the downloads stack in the dock, how it opens (fan, grid, list, automatic), shows (its files stacked or the folder) and sorts; the recent applications, the dots, minimizing into the icon (PZ-08) | `$XDG_CONFIG_HOME/dock/dock.conf` (`IconSize`… `ShowSherlock`, `Stack`, `StackView`, `StackDisplay`, `StackSort`, `ShowRecents`, `ShowIndicators`; `MinimizeEffect` of `appearance.conf`) | « Dock », « live » |
| « Barre » | The date before the time, the seconds, the battery's percentage (D-26s), the earbuds' battery (EB-10); 24 or 12 hours, the icons shown, the bar's glass (PZ-07) | `$XDG_CONFIG_HOME/bar/bar.conf` (`[Bar]`: `ShowDate`, `ShowSeconds`, `BatteryPercent`, `EarbudsBattery`; `Clock`, `ShowNetwork`, `ShowBluetooth`, `ShowSound`, `ShowBattery`, `ShowTray`, `Glass` of PZ-07; Sherlock's head in `sherlock.conf`) | « Bar », « live (500 ms) » |
| « Jeu et carte graphique » | The card that draws the desktop (on « Écrans » until D-26s) | `$XDG_CONFIG_HOME/sherlockos/graphics.conf` (`main-card`) | « Compositor », « at the next session (D-40) » |
| « Clavier » | Layout (a menu of common xkb layouts, or « Celle du système »), delay before repetition (150 to 1000 ms) and repeats per second (2 to 50), a field to try them, « Touches en arrière-plan » and « Verr. Num au démarrage » (below), the desktop's shortcuts listed | `$XDG_CONFIG_HOME/sherlockos/keyboard.conf` | « Compositor » |
| « Pavé tactile et souris » | Right click: « Appuyer à deux doigts » (default) or « Coin en bas à droite »; tap to click; natural scrolling; speed; off while typing | `$XDG_CONFIG_HOME/sherlockos/touchpad.conf` | « Compositor » |
| « Pavé tactile et souris » | Gestures: three fingers down (« Rien » or « Réduire la fenêtre »), tap and drag, drag lock; the gestures that do not change are listed | `$XDG_CONFIG_HOME/sherlockos/touchpad.conf` | « Compositor » |
| « Apparence » › « Allures » | Five looks that set the accent, the wallpaper, the windows' corners, glass, blur and animation speed, the dock's size and magnification and the bar's glass at once, undone with « Annuler » (PZ-10) | `appearance.conf`, `wallpaper.conf`, `dock.conf`, `bar.conf`: no file of their own | `docs/appearance.md` |
| « Apparence » › « Icônes des applications » | SherlockOS's icons or an installed icon theme, a few of its icons each, for the applications' icons of the session and GTK (PZ-11) | `IconTheme` of `appearance.conf` | `docs/icon-theme.md` |
| « Apparence » › « Texte » | The text size (90, 100, 110, 125, 150 %), the interface font and the monospace font among the installed ones (the house ones first), for every shell program, GTK and Qt (PZ-06) | `TextSize`, `InterfaceFont`, `MonospaceFont` of `appearance.conf` | `docs/appearance.md` |
| « Son » › « Sons du bureau » | The desktop's sounds on or off, their theme, « Écouter », each event (PZ-12) | `$XDG_CONFIG_HOME/sherlockos/sounds.conf` | `docs/sound.md` |
| « Pavé tactile et souris » | « Montrer les clics »; the pointer's size and theme (PZ-09) | `$XDG_CONFIG_HOME/sherlockos/pointer.conf` (`show-clicks`, `cursor-size`, `cursor-theme`) | « Compositor », `docs/cursor.md` |
| « Langue et région » | Language of the interface, region of the formats (an example under it), the keyboards in their order (added, moved, removed, `MAX_KEYBOARDS` at most), the time zone, found by a city or a country | `$XDG_CONFIG_HOME/locale.conf`, `$XDG_CONFIG_HOME/sherlockos/keyboard.conf`; the zone through `timedated` | « The session (at the next login) », « the compositor », « the system » |
| « Son » | Output and microphone to use, the volume of each, the applications kept off the microphone's level | PipeWire, through `pactl`; a drop-in of `pipewire-pulse` | « Every application » |
| « Son » | « Micro pour les appels » (ADR 0073, lot EB-06): « Micro de l'ordinateur » or « Micro des écouteurs »; not offered without a microphone of the computer | `$XDG_CONFIG_HOME/sherlockos/earbuds.conf` (`call-microphone`) | « `sherlockos-earbuds` », « within 5 s » |
| « Bluetooth » | « Mettre en pause quand tu retires un écouteur » (ADR 0073, lot EB-05b), on by default | `$XDG_CONFIG_HOME/sherlockos/earbuds.conf` (`pause-on-removal`) | « `sherlockos-earbuds` », « at the next earbud taken out » |
| « Verrouillage » | Delay before the lock: 1 to 60 minutes, or never; « Prévenir avant de verrouiller »: 5, 10, 15 or 30 s of darkened screens with a countdown, or « Non » (D-25o) | `$XDG_CONFIG_HOME/sherlockos/lock.conf` (`idle-minutes`, `warn-seconds`) | « Compositor (D-25a », « D-25o) » |
| « Verrouillage » | « Verrouiller quand mon téléphone s'éloigne », the phone among the paired phones, « Sensibilité »: « Basse », « Moyenne » or « Haute » (lot DL-04, ADR 0074) | `$XDG_CONFIG_HOME/sherlockos/dynamic-lock.conf` (`enabled`, `phone`, `sensitivity`) | « `sherlockos-dynamic-lock` within a second » |
| « Énergie » | When the screens go off without input: 1 to 60 minutes, or never (D-32); the brightness, the energy profile and the battery are not files (below) | `$XDG_CONFIG_HOME/sherlockos/power.conf` (`screen-off-minutes`) | « Compositor (D-38) » |
| « Presse-papiers » | Clipboard history on or off, kept on disk or in memory (lot D-42) | `$XDG_CONFIG_HOME/sherlockos/clipboard.conf` (`history`, `keep-on-disk`) | « Compositor (D-42) » |
| « Sherlock », « Présences » | Where Sherlock shows itself (lot A-24c): in its panel, the companion on the screen, its head in the bar, each on or off; « Tenues de saison », his outfit by the date (lot M-02) | `$XDG_CONFIG_HOME/sherlockos/sherlock.conf` (`panel`, `companion`, `bar`, `seasons`) | « the launcher as its panel opens », « the companion », « the bar within 250 ms », « the outfit when the model is read next » |
| « Sherlock » | Its alerts (lot A-22): disk almost full and its threshold (5 to 25 % free), failed service, worn battery and its threshold (50 to 80 % of its capacity), updates waiting, each on or off | `$XDG_CONFIG_HOME/sherlockos/alerts.conf` (`disk`, `disk-percent`, `units`, `battery`, `battery-percent`, `updates`) | « `sherlockd --watch` », « at its next round (A-22) » |
| « Sherlock », « Toujours autorisées » | The actions Sherlock runs without asking (lot A-59, ADR 0031): each tool kept with « Toujours autoriser » in the consent window, by its name, with « Retirer », which makes Sherlock ask for it again; read each time the page opens, written off the interface thread on the file as it is | `$XDG_CONFIG_HOME/sherlockos/sherlock-allowed.conf` (`desktop_config::consent`) | « Sherlock's consent window » in `docs/compositor.md` |
| « Sherlock », « Mémoire » | Sherlock's memory (lot A-23b): each fact read, changed in place (`sherlock_memory::sentence`'s rules: one line, 180 bytes, nothing hidden, no Markdown mark at its start, the reason shown otherwise) or forgotten, and « Tout oublier », pressed twice; read again each time the page opens, read and written off the interface thread; each change made on the file as it is when written, by the fact's text, so that a fact Sherlock kept meanwhile stays (lot A-23c) | `$XDG_STATE_HOME/sherlock/memoire.md` (`sherlock-memory`) | « sherlockd's memory server (A-23) » |
| « Sherlock », « Serveurs MCP » | The user's MCP servers (lot A-44, ADR 0070): each with its command line or why it is left out (a wrong name, one of Sherlock's own, neither command nor address, an address neither https nor on this computer), switched on or off; « Vérifier » runs `sherlockd --mcp-check` on a thread of its own and says how many tools, in how long, or why it does not start, then shows each tool on its switch and the end of the server's log (`$XDG_STATE_HOME/sherlock/mcp/<name>.log`); « Retirer », pressed twice; « Ajouter un serveur »: a name, a command line split as a shell would without expanding anything and `NAME=value` variables, or an address (lot A-57, ADR 0075) and its token, kept in the keyring (`sherlock_mcp::token`) and forgotten when the server is removed, never in the file; checked at once once added; « Importer de Claude Desktop » when its file is there, taking only the names not here yet; « Ouvrir le fichier ». Read again each time the page opens, read and written off the interface thread, each change made on the file as it is when written | `$XDG_CONFIG_HOME/sherlock/mcp.json` (`sherlock-mcp`), `$XDG_CONFIG_HOME/Claude/claude_desktop_config.json` read only | « sherlockd's MCP clients (A-43) » |
| « Mises à jour » | The mode of the automatic updates (« Installer », « Me prévenir », « Jamais »), their time (half-hour steps) and the least battery they install on (lot D-26k3) | `/etc/sherlockos/update.conf` (`mode`, `time`, `min_battery`), through `pkexec sherlockos-update-settings` | « `sherlockos-update` (S-19) » |
| « Applications par défaut » | Browser, mail, text editor, terminal, files, images, video, music; « Afficher les jeux et lanceurs sur le Bureau » (issue #944) | `$XDG_CONFIG_HOME/mimeapps.list`; the terminal in `xdg-terminals.list`; the games in `sherlockos/games.conf` | « Every program that opens a file or a link » |

A file is only written once a setting changes: until then, the programs keep their own
defaults. Writing never starts from what Control Room read when it opened: the file is read
again as it is on the disk, the change is made there, and only the line of the key that changed
is replaced (or added at the end of its group). Comments, blank lines, other groups, unknown keys,
lines the file gets wrong and the order all stay; an application pinned in the dock while
Control Room is open stays pinned. Every file goes through `mime_apps::write_atomically`: whole
or not at all, with the permissions it had (a 0600 file stays 0600), through its symbolic link
even when the link is still dangling, the folder flushed after the rename.

In a file that is read, a line that cannot be understood is left aside, goes to the log, and
the other lines count. A file that cannot be read (permissions) or that is not text (not UTF-8,
a NUL byte) is never written: its settings are shown disabled, with the sentence
« Ce fichier de réglages ne peut pas être modifié. ». A file that cannot be written becomes so
too.

A switch, a segmented control or a menu writes at once; a slider writes `SAVE_DELAY` (150 ms)
after its last step, and closing the window writes what waits, then closes. Reading, writing
and flushing the files to the disk never happen on the interface thread: a batch of changes
goes to a task (`Writes::run`), one batch at a time, in the order of the changes; the changes
made meanwhile wait for the next batch and stay shown. The wallpapers installed are found by
the same task that reduces their thumbnails, once: drawing the page never looks at the disk.

**Screens.** The page does not write a file: it is a client of `wlr-output-management`
(ADR 0025), on a Wayland connection of its own, in a thread that runs only while the page is
open or a change waits (`displays::run`). The compositor sends every screen with its modes and
state; what it sends is bounded (16 screens, 256 modes, names of 64 characters). Each change is
sent as a whole configuration and shown once the compositor has taken it. A change of
resolution, refresh, scale, rotation or of a screen on or off asks « Garder ces réglages
d'affichage ? » with « Revenir » and « Garder »; without an answer the previous configuration
comes back after `CONFIRM_DELAY` (15 seconds), as on macOS and Windows. Moving a screen needs no
confirmation. In the arrangement, the screens are drawn to scale; a screen dropped goes to the
nearest place along the edge of another, where it covers none (`arrangement::snap`), and the
main screen (the one at the origin, with the bar drawn on top) stays at the origin: dragging it
moves the others. « En faire l'écran principal » moves the origin to the chosen screen: the bar,
the dock and the notifications go there, the pointer starts there, the game mode opens there,
and the login screen shows its form there (lot G-04, "Saved per screen" in
`docs/compositor.md`; on a laptop, its own screen stays the main one). The last
screen on cannot be switched off. The compositor keeps the setting of each screen under its
EDID names and gives it back when the screen comes back; it writes it only once a change has
held for 20 seconds, so that a change never confirmed is not kept. Under `--nested`, a screen
is a slice of the host window: its resolution cannot change and it cannot turn.

**« Ajuster les bords »** (lot Q-324). On every screen but a laptop's own (`eDP`, `LVDS`,
`DSI`), the last resort for a television or a projector that crops the picture, as Windows and
AMD Software offer it: a slider from 0 to 10 % on each side, by halves, its value beside it,
« Automatique » while none was chosen and a button « Automatique » back to it once one was. The
page writes `$XDG_CONFIG_HOME/sherlockos/screen-edges.conf` (`desktop_config::screen_edges`)
under the screen's EDID names (make, model and serial number, from `wlr-output-management`), off
the interface thread, the last change first; the compositor follows it within half a second, the
card's underscan where the connector has it, its own inset elsewhere ("The edges of televisions
and projectors" in `docs/compositor.md`). Nothing goes black, so nothing waits for « Garder ».
Without a choice, the compositor adjusts a television or a projector by itself. Test:
`scenarios::the_edges_of_a_screen_are_chosen_by_hand`, capture
`control-room-displays-edges-wide-dark`.

| Captures | |
| --- | --- |
| Wide, dark | ![Screens](control-room/displays-wide-dark.png) |
| Narrow, dark | ![Screens, narrow](control-room/displays-narrow-dark.png) |
| Waiting for « Garder », light | ![Confirmation](control-room/displays-confirm-light.png) |
| In the nested compositor, two screens of its window | ![Nested](control-room/displays-nested.png) |

**Network (lot D-26n).** The « Réseau » page switches the Wi-Fi on or off, lists the networks
around (read again every 5 seconds while the page is open, « Rechercher » asks for a new scan),
and joins one: an open network at once; a protected one through its saved connection, else
with the password asked under it (an Enhanced Open network, OWE, is an open one, lot Q-282: see
the bar's documentation); a network flagged WEP or 802.1X (WPA2 or WPA3 Enterprise, as
eduroam) with a form: WEP and its key, or « Entreprise » with PEAP or TTLS (MSCHAPv2 inside),
the identity, the password and the domain the server's certificate must name. « Autre
réseau… » joins a hidden network by its name. « Oublier » deletes the saved connection of the
network in use, with its secrets. Every call goes to NetworkManager on the system bus, off the
interface thread (`system_services::network`, shared with the bar), and polkit asks where its
policy wants it; the secrets are bounded (256 bytes, 32 for a name) and never logged.

**The addresses, to copy (lot UX-33b).** Under the switch, while a network is in use: its
« Adresse IP » (the first IPv4 address, without its prefix), its « Routeur » and the « Adresse
MAC » the device shows on it (NetworkManager's `HwAddress`, a random one when it hides the
real one), read with the Wi-Fi (`network::details`, the game mode's « Paramètres » read
them already). Each has the kit's copy button, which says it copied (`confirm`), as the
TCP/IP and Hardware lines of macOS's network details can be copied. Test:
`the_network_in_use_shows_its_addresses_to_copy`.

**The networks around arrive and leave (lot UX-12c).** Read again every 5 seconds, a network
that comes in reach opens its place in the list while it fades in, one that goes out of reach
folds where it was, inert and without a label of its own; the networks read as the page opens
are there whole, and under « Réduire les animations » a network is there or not at once
(`sherlock_ui::rows`; test `a_network_out_of_reach_folds_and_one_in_reach_arrives`).

**The saved networks (lot UX-30).** The networks around come in the parts the bar shows them
in (`network::arranged`): the one in use, « Réseaux connus » (the saved ones around), then
« Autres réseaux » by signal. Under them, « Réseaux enregistrés » lists every Wi-Fi connection
NetworkManager keeps (`system_services::saved_wifi`), around or not: « Connecté », « À portée »
or « Hors de portée ». A saved network out of reach is there and nowhere else. They are in
the order NetworkManager tries them when several are around: the highest
`connection.autoconnect-priority` first, then the one used last (`connection.timestamp`),
then by name. A network opens on its settings, which arrive as a row of a list does
(`motion::Appear::ROW`; at once with « Réduire les animations »):

| Setting | What it changes |
| --- | --- |
| « Rejoindre automatiquement » | `connection.autoconnect` |
| « Connexion limitée » | `connection.metered`: yes, or back to NetworkManager's own guess |
| « Mot de passe », « Afficher » | Reads the password NetworkManager keeps (`GetSecrets`), once polkit let it; only for a personal network or a WEP key |
| « Oublier ce réseau » | Deletes the connection, after « Oublier … ? » was confirmed |

A setting is changed as NetworkManager's own tools change one: the connection's settings are
read, one key changes, and the whole goes back to `Update`, which keeps the secrets it has
when it is given none. Only Wi-Fi connections are changed or deleted from here.

Before a password is shown, Control Room asks polkit for the action
`org.sherlockos.wifi.show-password` (`system_services::authority`, the policy
`org.sherlockos.wifi.policy`): an administrator's password, every time, typed in the
session's sheet under « Afficher le mot de passe d'un réseau Wi-Fi » (`docs/auth-agent.md`).
Nothing runs as root for it, and the check does not replace NetworkManager's own policy,
which still decides who may read the secret: it is the question a password manager asks
before it shows a password. Refused or given up, nothing is read. Shown, the password is
hidden again after a minute, when another network is opened, when « Masquer » is pressed or
when the page is left, and the memory that held it is wiped; it is never logged.

Tests: `system-services/tests/saved_wifi.rs` runs the module against a stand-in for
NetworkManager's settings and for polkit on a private bus (the list and its order with a
cable among the connections, a change sent back whole with its key alone changed and no
secret, a network forgotten, a cable neither changed nor deleted, a password read, polkit
asked for this program with a question allowed, its no and an unknown action); `scenarios/
network.rs` drives the page on the same kind of data (the parts, a network opened, the
question before forgetting, a password shown only once read and not staying, a failure said
under its network) and writes `network-saved-*`.

![The saved networks, one opened](../desktop/visual-check/references/control-room-network-saved-wide-dark.png)

**One window (lot D-26n).** `control-room --page <id>` opens a page: `displays`, `network`,
`bluetooth`, `phone`, `energy`, `sound`, `appearance`, `desktop`, `dock`, `bar`, `keyboard`, `touchpad`, `lock`, `clipboard`, `accessibility`, `apps`, `containers`, `fans`, `graphics`, `modules`, `about`, `updates`, `users`. The first Control Room listens on
`$XDG_RUNTIME_DIR/sherlockos-control-room.sock`; a second one hands it its page (one line of at
most 64 bytes) and leaves, and the window shows that page and takes the focus. The bar's
« Ouvrir les Réglages », under a network it cannot join, runs `control-room --page network`.

**Sound.** The page reads the outputs and the microphones with `pactl list sinks` and
`list sources` (the monitors of the outputs left out), their defaults and volumes, off the
interface thread (`system_services::audio`). Choosing a device runs `set-default-sink` or
`set-default-source`; PipeWire moves the sound to it. A volume is set once its slider rests.
The changes reach `pactl` one at a time, in the order they were made, through a queue that
keeps only the last volume of each device, as the media keys do.
Under the microphone's volume, « Empêcher les applications de changer le volume du micro »
(on by default, lot Q-296) writes or turns off the drop-in of `pipewire-pulse` that keeps
Discord and the Chromium browsers off the microphone's level (`docs/sound.md`); it takes effect
at the next login.
Without `pactl`, the page says that the sound does not answer. `wpctl` alone is not enough to list
the devices: the media keys still fall back on it, this page does not.

**Keyboard.** The menu offers the layouts of `control_room::KEYBOARD_LAYOUTS`, each checked
against xkb by a test of the compositor. A layout written in the file by hand that the menu does
not offer shows as « Autre disposition » and is kept until another is chosen; « Celle du
système » empties the `layout` key. The two sliders write once they rest, as the others. The
field to try the keys keeps 200 characters at most and writes nothing. The shortcuts are a table
of `control_room::texts::SHORTCUT_LIST`, the ones `input.rs` and `capture.rs` take: it must
follow them. In nested mode Alt stands for Super, which the page says.

**Gestures.** « Toucher puis glisser » waits for « Toucher pour cliquer », and « Glissement
prolongé » for both: their switches are disabled otherwise. Three fingers up, left and right,
and two fingers pinched are listed under them, without a setting.

**Clipboard.** `clipboard.conf` is read by the compositor within a second of a change (see
"Clipboard history" in `docs/compositor.md`). « Historique du presse-papiers » off forgets
everything at once; « Garder après la déconnexion » is disabled while the history is off.

**Lock.** `lock.conf` is the file of D-25a, read by the compositor live; Control Room writes it
with `desktop_config::lock`.

**Dynamic lock.** `dynamic-lock.conf` is written with `desktop_config::dynamic_lock` (lot DL-04,
`src/dynamic_lock.rs`, `docs/dynamic-lock.md`). While « Verrouillage » is open, the page reads
the paired phones from BlueZ (no scan) at each of its signals, and the service's `State` on the
session bus every 2 s. Without a paired phone, the card says to pair one and leads to
« Bluetooth ». When the switch is turned on with no phone chosen, it takes the first paired phone.
Turned off, it keeps the phone for next time. Under the menus: the service's state with the
phone's name, the phone's battery when BlueZ gives one (`Battery1`), or « Le service du
verrouillage dynamique ne répond pas » when nobody answers on the bus. The file is not one of
`sherlockd`'s settings: Sherlock does not turn the dynamic lock on or off.

**Default applications.** Each kind covers several types: the browser `x-scheme-handler/https`,
`http` and `text/html`; images PNG, JPEG, GIF and WebP; and so on (`apps::Kind::types`). The
menu offers the applications that declare the first type, and writes every type with
`mime_apps::set_default`, as Evidence's « Toujours ouvrir avec » does. Two choices made in a row
are written one after the other, each from the file as it is then. The terminal has no MIME
type: the page offers the entries of category `TerminalEmulator` and writes
`xdg-terminals.list`, the file of the proposed freedesktop specification that
`xdg-terminal-exec` reads (`mime_apps::terminals`). The desktop's own programs still pick their
terminal from `$TERMINAL` (`mime_apps::pick_terminal`). Below the kinds, the « Jeux » card holds
« Afficher les jeux et lanceurs sur le Bureau » (issue #944, ADR 0062), off by default: it writes
`desktop = on` in `games.conf` (`desktop_config::games`), which the launcher, the Applications
view and the dock read (`docs/games.md`).

The wallpaper picker shows the wallpapers of the collection (`sherlock_ui::wallpapers`) found in
the wallpaper folders (`desktop_config::wallpaper::dirs`), from the smallest variant of each,
reduced off the interface thread. The user's pictures come first (lot PZ-03): « Ajouter une
image… » asks the file chooser of the portal (`users::choose_image`, as the account's
picture), the picture is shown (`path`) and kept first in `own` (twelve at most, a path
holding `;` shown but not kept); its thumbnail is read off the interface thread, bounded as
the lock screen's picture (64 MiB, 16 384 pixels a side, 256 MiB decoded), and gives
its colour to « Celle du fond d'écran ». « Retirer de la liste » takes the one shown out, the
collection's coming back. « Remplissage » writes `mode` (« Remplir », « Ajuster »,
« Centrer »). « Écran de verrouillage » writes `background` in `lock.conf`, or empties it with
« Celle de SherlockOS ».

The user's videos come before their pictures (lot PZ-15). « Ajouter une vidéo… » asks the
file chooser for a video or an animated picture (mp4, webm, mkv, mov, avi, gif, webp, apng:
`desktop_config::wallpaper_video::MIME_TYPES`). Before it shows, its stills are made off the
interface thread (`wallpaper_video::make`): mpv, in bubblewrap's sandbox (no network, the
system read only, only the stills' folder writable, 30 seconds at most), writes its first frame
and a preview of 12 frames at 6 a second, 320 pixels wide, into
`$XDG_CACHE_HOME/sherlockos/wallpaper-videos/stills/<key>/`, the key drawn from the video's
path, size and date. The video is then shown (`video`) over its still (`path`, which the lock
screen, the accent and the compositor's first frames use) and kept first in `videos` (twelve at
most). A file mpv cannot read says « Cette vidéo ne peut pas être lue : choisis-en une autre. »,
and a missing mpv says so; nothing changes. Its tile, marked « Vidéo », plays the preview while
the pointer stays over it (the frames of the window, only then). « Retirer de la liste » takes
the one shown out, the collection's coming back; a picture of the collection, an image of the
user's or a slideshow chosen stops the video. « Vidéo sur batterie » writes `video-on-battery`
(« Toujours en pause », the default, « En pause sous 50 % », « En pause sous 20 % »,
« Jamais en pause ») and « Fluidité de la vidéo » `video-fps` (« D'origine », « 30 i/s »,
« 15 i/s »); both wait for a video. The search finds them (« vidéo », « fond animé », « gif »,
« batterie vidéo », « images par seconde »).

« Ajouter depuis un lien… » (lot PZ-16) opens a field under the buttons: the link, « Télécharger »
and « Annuler ». Only an `http` or `https` link with a host, without spaces, 2 048 bytes at most,
is taken (`desktop_config::wallpaper_link::check`); another says « Ce n'est pas un lien web
(http ou https). ». The video is downloaded once, never streamed, by yt-dlp on a thread of its
own, while the subscription lives (`link_download`; « Annuler » ends it and the next step kills
yt-dlp): « Téléchargement… 42 % ». yt-dlp runs with `--ignore-config --no-cookies
--no-cookies-from-browser --no-playlist --no-exec --no-cache-dir`, the link last after `--`,
the video alone (`bv`, AV1 last, as it decodes on fewer GPUs), at most as tall as the largest
screen plugged in (its preferred mode in `/sys/class/drm`, else 1080 lines) and 2 GiB, in
bubblewrap's sandbox: the network, but the home folder replaced by an empty one and only its
own work folder writable, `HOME` and the XDG folders pointing there. What it wrote is kept only
if it is a regular file of that folder (a link refused) with a video's extension and a plain
name, moved into `$XDG_CACHE_HOME/sherlockos/wallpaper-videos/downloads/<id>.<ext>`; then its
stills are made as for a file chosen, and a file mpv cannot read is removed. Its failures are
said in French: no yt-dlp, no video at the link, no network, larger than 2 Go, not a video.
« Vidéos téléchargées » shows what the downloads take (« 120 Mo dans le cache de cet
ordinateur. ») with « Supprimer », which removes them, their stills, and takes them out of the
list; it shows while there are some.

### Bluetooth (D-26o)

« Bluetooth » goes through BlueZ on the system bus with the code of the bar's quick settings
(`system_services::bluetooth`, `src/bluetooth.rs`): a connection for reads (5 s at most per
call) and one for actions (60 s, for polkit to ask), each call in a task, never on the
interface thread. The page has:

- the switch of the adapter; a refusal or a failure says so in its help line;
- « Mes appareils », the paired devices, each with the glyph of its kind (headphones, mouse,
  keyboard, phone, computer, gamepad), its name with « … » when too long, « Connecté · 80 % »
  when BlueZ gives the battery, and « Connecter » or « Déconnecter », « Renommer » (a field,
  64 characters at most, BlueZ's `Alias`) and « Oublier » (asked again under the device);
  under them its « Adresse Bluetooth », read from its BlueZ path, with the kit's copy button
  (lot UX-33b);
- « Appareils à proximité », found by a scan that runs while the page is open and stops when
  it is left (« Recherche… » beside its title), each with « Appairer »;
- while a device pairs, the agent's question in a card: the code, « Confirmer » and
  « Annuler ». Leaving the page cancels the pairing.

Under the switch, « Mettre en pause quand tu retires un écouteur » (lot EB-05b): wear detection
of the earbuds' service, `pause-on-removal` in `earbuds.conf`, which the service reads at each
change of wear (see `docs/earbuds.md`). Under a connected pair the earbuds' service talks to,
their batteries and listening mode (lot EB-04b).

One device at a time: its line says « Connexion… » or « Appairage… » and the other buttons wait.
The page follows what BlueZ announces (`bluetooth::changes`): another program connecting a
device, a battery level, a device found. `control-room --page bluetooth` opens it, as the
bar's « Réglages Bluetooth… » does.

**The devices arrive and leave (lot UX-12).** A device the scan finds opens its place in
« À proximité » while it fades in, the devices below moving down with it; a device that is
gone stays drawn, without its buttons taking a click, while it fades out and its place closes;
a device that pairs leaves « À proximité » and arrives in « Mes appareils ». The list read
when the page opens is there whole, and under « Réduire les animations » a device is there or
not at once (`sherlock_ui::rows`, `docs/sherlock-ui.md`; tests in `scenarios/devices.rs`).

**Why an action failed, and beacons (lot Q-284).** A failure says why, from BlueZ's error
(`bluetooth::trouble`), with the device's name: no answer (`Page Timeout`,
`ConnectionAttemptFailed`, `br-connection-page-timeout`, `le-connection-abort-by-local`, or a
call left unanswered while BlueZ still answers a ping): « Pas de réponse de … », with how to
put it in pairing mode, AirPods' way (case open, the button at the back held until the light
flashes white) only for a device of Apple's (`ManufacturerData` 0x004C or `Modalias`
`bluetooth:v004C`); refused or a wrong code; cancelled; already under way; no usable profile
(`br-connection-profile-unavailable`: for audio, PipeWire's BlueZ plugin is not running); the
device lost its keys (forget, then pair again); the adapter not ready; the device gone. Only
BlueZ absent from the bus, or a call that timed out while BlueZ itself no longer answers,
says « Le service Bluetooth ne répond pas ». `Pair` has twice the limit of the actions
(120 s, more than D-Bus's 25 s); `AlreadyExists` goes on to trust and connect, and
`AlreadyConnected` is done.

A scan hears beacons that are not devices to pair: Apple's Continuity and « Find My »
advertisements (kinds 0x02 to 0x12, from a random address, or « Find My » from any),
LE devices whose flags say they are not discoverable, and, without flags, LE devices from a
random address that offer no service and no appearance. A device paired, trusted or
connected, or heard by a classic inquiry (it has a `Class`), never is one. They are counted
under « Appareils à proximité » (« 1 balise masquée… »), with, when one is Apple's, how to put
AirPods in pairing mode: they then show as a classic device, named, with an audio class.
BlueZ does not say whether an advertisement is connectable, so that is not a criterion.

### Phone (PL-08, ADR 0078)

« Téléphone » sets up Phone Link and holds its settings, `phone.conf`
(`settings_files::File::Phone`): a guided set-up in numbered steps while no iPhone is chosen or
the link is not up, then the iPhone, « Ouvrir Téléphone » and each part with its state in words
and its switch; the iPhone's applications each with « Muet »; « Tout effacer », asked first,
through `org.sherlockos.Phone1`; iOS' limits. Its own icon, `Icon::Phone`. The page, what it
reads, its tests and captures, and the owner's test with his iPhone: `docs/phone.md`.

### Dock (D-26l)

« Dock » gathers what `dock.conf` holds besides the pinned applications: the four settings that
were on « Apparence » (size, magnification and its strength, hiding, edge), « Afficher Sherlock
dans le Dock » (`ShowSherlock`), « Afficher les téléchargements dans le Dock » (`Stack`), and the
three choices of the stack's own menu (D-21k2), under the names that menu gives them:
« Présenter le contenu comme », « Afficher comme », « Trier par ». While the stack is out of
the dock, its three choices are disabled. Lot PZ-08 adds, in « Dans le Dock », « Afficher les
applications récentes » (`ShowRecents`), « Afficher les indicateurs des applications ouvertes »
(`ShowIndicators`) and « Réduire dans l'icône de l'application » (`MinimizeEffect` of
`appearance.conf`: `genie`, or `scale` when it is off). The dock reads the file again within a moment of a
change, as for the other settings. The bar's own settings are on « Barre » (D-26s).

| Captures | |
| --- | --- |
| Wide, dark | ![Dock](control-room/dock-wide-dark.png) |
| Narrow, light | ![Dock, narrow](control-room/dock-narrow-light.png) |
| The stack out of the dock | ![Stack out](control-room/dock-stack-out-wide-dark.png) |

### Energy (D-32)

« Énergie » shows the machine's battery, its screen and its energy profile; a desktop without a
battery or a backlight shows neither. Everything is read in a task, off the interface thread,
as the page opens and every `energy::READ_EVERY` (5 s) while it stays open (`src/energy.rs`):

- « Batterie »: the charge and what the battery does (charging, on battery, charged, plugged in
  without charging), and its « Capacité maximale », the share of its design capacity it still
  holds, with its charge cycles when the kernel counts them. Read from
  `/sys/class/power_supply` (`system_services::battery`): the first battery of the machine, not
  a mouse's (scope `Device`); `energy_full` over `energy_full_design`, or the same in charge, as
  `sherlockd --watch` reads it for its alert of a worn battery (A-22).
- « Limite de charge » (lot H-10), in the same card, only where the firmware has one
  (`charge_control_end_threshold` of a battery, 20 to 100): « 60 % » (a battery kept at rest),
  « 80 % » (every day) and « 100 % », the one set marked. Where `asusd` answers (`asusctl battery
  info`), `asusctl battery limit N` sets it and asusd keeps it, as it keeps the rest of the
  ASUS machine's state; elsewhere `pkexec /usr/lib/sherlockos/sherlockos-charge-limit N` writes
  the file as root (polkit action `org.sherlockos.charge-limit`, which the active session may
  do without a password, as the brightness) and keeps the value in
  `/var/lib/sherlockos/charge-limit`, which `sherlockos-charge-limit.service` writes again at
  each start, many firmwares forgetting it. A limit another tool set (75 %) is said under the
  control, no step marked. Tests: `distro/packages/sherlockos/hardware/tests/test-charge-limit.sh`
  (`just test-update`) on a fake `/sys`, and the Energy scenario with fake `asusctl` and
  `pkexec`.
- « Écran »: the brightness, read from `/sys/class/backlight` and set through logind's
  `SetBrightness`, as the bar and the brightness keys do (`system_services::backlight`): one
  call at a time, the last value asked meanwhile next, so that a slider dragged never queues
  calls; a read never moves the slider while a value is on its way. « Éteindre l'écran
  après »: `power.conf`, which the compositor follows live (D-38). The lock's own delay stays on
  « Verrouillage ».
- « Consommation »: « Économie », « Équilibré », « Performance », through power-profiles-daemon
  on the system bus (`system_services::power`, moved out of the bar, which shares it); a
  profile the machine lacks cannot be chosen, a refusal says so under the control, and without
  the daemon the page says it does not answer.

Control Room itself never writes into sysfs: logind, the daemon and the helper of the charge limit
ask polkit where their policies want it (all three let the active session do it).

| Captures | |
| --- | --- |
| Wide, dark | ![Energy](control-room/energy-wide-dark.png) |
| Wide, light | ![Energy, light](control-room/energy-wide-light.png) |
| Narrow, dark | ![Energy, narrow](control-room/energy-narrow-dark.png) |
| In English | ![Energy, English](control-room/energy-en-wide-light.png) |
| A desktop: no battery, no backlight, no daemon | ![Energy, desktop](control-room/energy-desktop-wide-dark.png) |

### Keyboard lighting (H-10)

« Éclairage du clavier » is in the sidebar, under « Clavier », only when a lit device was found
at the start of the program (`App::sections`, `src/keylight.rs`); on a machine without one, the
page, its settings in the search and its entry do not exist (opened by its name,
`control-room --page keyboard-light`, it says « Aucun clavier lumineux n'a été trouvé »). A
device is found through the tool that drives it, nothing is installed by the page (the
packages are proposed, with the user's consent, by `sherlockos-hardware-offer`, ADR 0063):

- **`asusctl`** on an ASUS laptop: its `leds get` must answer, which it does only when `asusd`
  runs (the daemon's own udev rule starts it on ASUS machines). Effects: « Fixe » (`static`),
  « Respiration » (`breathe`, the colour and black), « Arc-en-ciel » (`rainbow-cycle`), « Vague
  arc-en-ciel » (`rainbow-wave`), « Impulsion » (`pulse`), at medium speed; strength « Éteint »,
  « Faible », « Moyen », « Fort » (`leds set`). asusd refuses an effect the keyboard lacks: the
  page says so under the colour.
- **OpenRGB** where `openrgb` is installed and `openrgb --list-devices` lists a keyboard, a
  keypad, a mouse, a mouse mat, a headset (or its stand) or a gamepad; its modes are the
  effects (`--mode`), the strength `--brightness`. Motherboards, memory and strips are not
  shown. The laptop's own « ASUS Aura » keyboard, which OpenRGB lists too, is left to `asusctl`
  (two cards for one keyboard would fight over it).

The colour is one for every device: eight dots (`sherlock_ui::control_room::KEYLIGHT_SWATCHES`)
and a hue slider that goes round the colour wheel (`hue_colour`), given to the tools as `RRGGBB`.
Choosing a colour plays the effect again; a program that fails or takes more than 20 s (it is
killed) is said under the colour, and nothing is kept by the page: asusd and OpenRGB keep the
last mode themselves. Tests: `scenarios/keylight.rs` with stand-ins for both programs; captures
`keylight-<size>-<theme>`, `keylight-en-wide-light`.

| Captures | |
| --- | --- |
| Wide, dark | ![Keyboard lighting](control-room/keylight-wide-dark.png) |
| Narrow, light | ![Keyboard lighting, narrow](control-room/keylight-narrow-light.png) |
| In English | ![Keyboard lighting, English](control-room/keylight-en-wide-light.png) |

### Fans (Q-242, ADR 0063)

« Ventilateurs » is in the sidebar, under « Énergie », only when the kernel exposes a fan, read at
the start of the program (`App::sections`, `src/fans.rs`); otherwise the page, its settings in
the search and its entry do not exist (opened by its name, `control-room --page fans`, it says
« Aucun ventilateur n'a été trouvé »). It is read-only, and reads three things in sysfs:

- **The speed of each fan**: the `fanN_input` of every chip of `/sys/class/hwmon`, named by its
  `fanN_label` (`cpu_fan`, `gpu_fan` of an ASUS laptop's `asus` chip: « Ventilateur du
  processeur », « … de la carte graphique »), read again every 5 s while the page is open.
- **The power profile**: the kernel's `/sys/firmware/acpi/platform_profile`, which
  power-profiles-daemon drives (the profile of « Énergie » and of the bar's quick settings). The
  page shows it and a button « Ouvrir Énergie »: there is one control for it, not a second one
  here. `asusctl` is not used (not in the image).
- **The fan curve**, where a chip has one: the `pwmN_auto_pointM_temp` and `_pwm` files (the
  `asus_custom_fan_curve` chip of an ASUS laptop: eight points), shown as temperature and percent
  of the maximum; `pwmN_enable` 1 says it is the user's curve, else it is the firmware's.

Writing a curve is not offered. It would need a root helper and its polkit action, as the charge
limit has (`sherlockos-charge-limit`, rule 9): the files are `0644` root, so the page cannot write
them. The way to write (all the points of a fan, then `pwmN_enable` 1; 2 gives the curve back to
the firmware) is the asus-wmi driver's as read from its files, and how the curve follows the
profile changes is not checked: both are to be tried on the laptop before any writing is built.

Tests: `scenarios/fans.rs` with folders standing for hwmon and `platform_profile` (an ASUS
G713IM's layout); captures `fans-<size>-<theme>`, `fans-en-wide-light`.

| Captures | |
| --- | --- |
| Wide, dark | ![Fans](control-room/fans-wide-dark.png) |
| Narrow, light | ![Fans, narrow](control-room/fans-narrow-light.png) |
| In English | ![Fans, English](control-room/fans-en-wide-light.png) |

### About (D-26e, D-26h)

« À propos » changes nothing: it says what the system and the machine are, read in a task as the
page opens (`src/about.rs`), each part left out when it cannot be read.

- The system, from `/etc/os-release` (written by `sherlockos-release`, ADR 0046): the version
  and, in its help line, the name of its major (« 2027.0.0 (Lisbon) » becomes « 2027.0.0 » and
  « Nom de code : Lisbon. »), the build (`BUILD_ID`, the version of the packages), the kernel
  (`/proc/sys/kernel/osrelease`). « Notes de version » opens `HOME_URL` followed by `/releases`
  with the default browser (`x-scheme-handler/https` of `mimeapps.list`, as « Applications par
  défaut » sets it), waited for on a thread of its own; without a browser or a home, the button
  is disabled.
- « Cet ordinateur »: the model from DMI (`/sys/class/dmi/id`: the maker as people say it, « Lenovo »
  for « LENOVO »; Lenovo's model is in `product_version`; what a firmware writes when nobody told
  it, « To Be Filled By O.E.M. », is left out), the processor and its logical cores
  (`/proc/cpuinfo`), the memory (`MemTotal`, in GiB rounded up), the « Mémoire d'échange » (lot
  S-40, `docs/disk.md`: `/proc/swaps`, their sum, and in the help line zram « compressés en
  mémoire », then the swap file « dans un fichier sur le disque », or a partition, each to a tenth
  of GiB; « Aucune » without one; read only), each graphics card
  (`/sys/class/drm/card*`, named by its PCI ids in hwdata's `pci.ids`, a dependency of the
  package: « NVIDIA GeForce RTX 3060 Mobile / Max-Q »; its ids without the file), and the system
  disk, its size and free room (`statvfs` of `/`).
- Each card ends with « Copier » (lot UX-33b), as the « À propos » of Windows copies its
  specifications: its title, then a line a value (« Version : 2027.0.0 »), for a report or a
  forum; the button says « Copié » itself (`confirm::copy_button`).

| Captures | |
| --- | --- |
| Wide, dark | ![About](control-room/about-wide-dark.png) |
| Wide, light | ![About, light](control-room/about-wide-light.png) |
| Narrow, dark | ![About, narrow](control-room/about-narrow-dark.png) |
| In English | ![About, English](control-room/about-en-wide-light.png) |
### Updates (D-26k)

« Mises à jour » shows and drives what `sherlockos-update` does (`docs/updates.md`), read as the
page opens and every 5 s while it stays open (`src/updates.rs`, `src/pages/updates.rs`):

- **The head** says the state in a sentence: « Ton système est à jour », « 3 mises à jour
  disponibles » (when they install by themselves, or what they wait for: the mains, the end of a
  game, of a video or a presentation), « Mise à jour en attente du pilote » (a kernel held
  without its NVIDIA module), « Redémarrage nécessaire », « Installée, avec un problème »,
  « Mise à jour annulée », « La dernière mise à jour a échoué »; then « Dernière vérification ».
  Its buttons: « Rechercher des mises à jour » (`systemctl start --no-block
  sherlockos-update-check.service`), « Installer maintenant » when there is something to install
  (`sherlockos-update-now.service`), « Redémarrer » when a restart is asked (`systemctl
  reboot`). polkit's rule of the package lets the active user start the two units **without a
  password**, as the notification's « Installer » does: the author's choice, since only the
  project's signed updates are installed that way; the settings keep pkexec and the
  administrator's password; « Rechercher » and « Installer » then say « Recherche de mises à jour… » or
  « Installation en cours… » until the state says how it ended. A restart asked from another
  boot (`boot` of the state) is done, and no longer shown. A run under way, asked here or
  started by the timer, shows its step and a bar instead of the buttons: « Étape 4 sur 7 :
  installation des paquets » (check, download, snapshot, packages, migrations, checks,
  applications), read from `/var/lib/sherlockos-update/progress` while the process that wrote
  it runs (`/proc/<pid>`).
- **« Ce qui arrive »** (lot D-26k4), while an update waits: « Sécurité » first, marked
  « Important », the advisories of Arch's security tracker it fixes (package, severity, `AVG-…`);
  « SherlockOS », the packages of `[sherlockos]`; « Arch Linux », the others; each with its
  first five lines (`name old → new`) and how many more. « Firmwares » lists what fwupd offers,
  never installed by the service. Read from `plan`, `ours`, `security` and `firmware` beside
  the state (`docs/updates.md`). Lot D-26k6 adds: « Pilotes », what
  `sherlockos-hardware-packages --missing` names (lot S-23b), installed with « Installer » through
  `pkexec /usr/lib/sherlockos/sherlockos-hardware-install` (the administrator's password; status 3,
  a kernel would come with them, says to install the system's updates first); the firmware's
  « Installer… », which only arms: it says what happens (the machine's own at the next start,
  plugged in) and becomes « Confirmer l'installation », and only that second press runs
  `fwupdmgr update --assume-yes --no-reboot-check` (fwupd asks polkit), or, when the disk has a TPM2 token, `pkexec sherlockos-secure-boot firmware-update` (the same with a one-start bridge that keeps the TPM unlocking, `docs/secure-boot.md`); the text says the firmware installs at the next restart, not now; « Applications », those of
  Flatpak with a new version (`flatpak remote-ls --updates --app`), updated with the system. The
  drivers and the applications are read as the page opens and after an installation, not every
  5 s.
- **« Paquets AUR »** (lot AU-02, ADR 0067, `docs/aur.md`; `src/aur.rs`, `src/pages/aur.rs`), when
  an AUR package is installed or the check could not answer: what the user's own check found
  (`~/.local/state/sherlockos/aur/state`, read every 5 s), the foreign packages the AUR does not
  know, yay or paru installed. Each update: `name old → new`, its maintainer, in amber when it
  changed (« Nouveau mainteneur », with a badge), when there is none, when the package is flagged
  out of date, when its sources come from a new host, when the installed version is not in the
  recipe's history. « Voir les changements » opens the recipe's diff since the installed version
  (`~/.cache/sherlockos/aur/<base>/diff`), coloured as `git diff` does, its first 600 lines and
  where the rest is. « Mettre à jour… » asks `sherlockos-update aur plan <base>` and says what will
  happen (built here with the user's rights in a sandbox, installed with the administrator's
  password, a snapshot first), the dependencies from the repositories and their size, or why it
  cannot (another AUR update first, a partial upgrade, base-devel missing…). A new maintainer:
  « Construire et installer » waits for the box « J'ai lu les changements du nouveau mainteneur ».
  Then root's `sherlockos-aur@deps-…` when there are dependencies, the user's
  `sherlockos-aur-build@<base>` (`systemctl --user`), root's `sherlockos-aur@install-…`, each
  started when the previous one's record (`/var/lib/sherlockos-update/aur/run`, the build's
  `status`) says it is done; a failure says its step and its cause, the build's its log. « Rechercher
  des mises à jour » asks the AUR too (`sherlockos-update aur check --now`). Lot AU-04 adds the
  toggle « Mettre à jour automatiquement les paquets AUR déjà approuvés » (`aur_auto` of
  `update.conf`, through pkexec as the other settings, what it gives up said under it) and, under
  a package root's automatic run left to the user, why (« Pas mis à jour automatiquement : son
  mainteneur a changé. »), read from `/var/lib/sherlockos-update/aur/automatic`.
- **« Réglages »** (lot D-26k3): the mode, the time and the battery, written through `pkexec`
  (polkit asks the administrator's password, kept a few minutes); one change at a time, a
  refusal said under its row. « Installer sans interrompre » says when the service never installs: during a
  game, a video or a presentation, on battery under the least charge.
- **« Revenir en arrière »**: the snapshot taken before the last update, and how to start it
  from the boot menu (« Instantanés »). Going back for good stays `snapper rollback`, by hand
  (`docs/updates.md`, « Going back »): the page does not do it.
- **« Historique »** (lot D-26k5): the last five transactions of pacman, the latest first, read
  from the last 256 KiB of `/var/log/pacman.log` (readable by everyone): when, how many packages
  updated, added or removed, and the first five. A transaction never completed, or that changed
  nothing, is left out.

| Captures | |
| --- | --- |
| Wide, dark | ![Updates](control-room/updates-wide-dark.png) |
| Wide, light | ![Updates, light](control-room/updates-wide-light.png) |
| Narrow, light | ![Updates, narrow](control-room/updates-narrow-light.png) |
| In English | ![Updates, English](control-room/updates-en-wide-light.png) |
| A restart asked | ![Updates, restart](control-room/updates-restart-wide-dark.png) |
| A run under way | ![Updates, progress](control-room/updates-progress-wide-dark.png) |
| Drivers, firmware armed, applications | ![Updates, firmware](control-room/updates-firmware-wide-dark.png) |
| AUR: a diff open, a new maintainer, dark | ![Updates, AUR](control-room/updates-aur-wide-dark.png) |
| AUR, light | ![Updates, AUR, light](control-room/updates-aur-wide-light.png) |
| AUR, narrow | ![Updates, AUR, narrow](control-room/updates-aur-narrow-light.png) |
| AUR, in English | ![Updates, AUR, English](control-room/updates-aur-en-wide-light.png) |
| AUR: the plan, confirmed | ![Updates, AUR, confirm](control-room/updates-aur-confirm-wide-light.png) |
| AUR: the automatic option, an update it left | ![Updates, AUR, automatic](control-room/updates-aur-auto-wide-light.png) |

### Users (D-26r)

« Utilisateurs » lists the accounts of the machine through AccountsService on the system bus
(`src/users.rs`), read in a task as the page opens and after each change: `ListCachedUsers`,
then each account's properties, its system accounts left out, 64 at most. Each shows its
picture (`IconFile`, read square off the interface thread, the person's glyph without one), its
full name, its username and whether it is an administrator (in `wheel`, `AccountType` 1).

- « Ton compte »: the full name (`SetRealName`; no `:` or `,`, which `/etc/passwd` keeps for
  itself), the picture (« Choisir… » asks the desktop's file chooser, the portal's `OpenFile`,
  for a PNG or a JPEG; the image is cropped square around its middle and brought to 256 pixels,
  written as PNG in `$XDG_RUNTIME_DIR` and given to `SetIconFile`, which copies it into
  `/var/lib/AccountsService/icons`, then removed; « Retirer » gives an empty path), and the
  password: the current one, the new one twice, through `passwd`, which asks the current one as
  pam_unix does (each answer written once its question shows, in the C locale): a wrong current
  password and a new one refused (too short) are said apart. « Type de compte » (lot D-26u):
  « Administrateur » or « Standard » (`SetAccountType`, 1 or 0: AccountsService adds the account
  to `wheel` or takes it out). Becoming standard is asked first, under the row (« Ne plus être
  administrateur ? »): only another administrator can give the rights back.
- « Autres comptes »: « Mot de passe… » gives another account a password (`SetPassword`, hashed
  first by `openssl passwd -6`, the password on its standard input only, as the installer does);
  « Rendre administrateur » or « Rendre standard » changes its type at once (`SetAccountType`,
  polkit asking); « Retirer… » asks whether to keep the home folder (`DeleteUser` with
  `removeFiles` false) or delete it. The user's own account and the last administrator cannot be
  removed, and the last administrator, the user or another, cannot be made standard: the button
  (or the segment) is disabled and the reason said; `Users::update` checks it again on what was
  read last. An account made opens its place in the list, one removed folds where it was
  (lot UX-12b, `sherlock_ui::rows`; checked in `the_users_page_lists_the_accounts_and_changes_them`).
- « Ajouter un compte »: full name, username (suggested from the first word of the name, without
  case nor accents, until typed; lowercase letters, digits, `-` and `_`, a letter first, 32 at
  most; one taken is said at once), the password twice, « Administrateur »: `CreateUser`, then
  `SetPassword` on the new account.

Every change of AccountsService is sent with the flag that lets polkit ask
(`ALLOW_INTERACTIVE_AUTHORIZATION`): the user's own name and picture need nothing (polkit's
`change-own-user-data`), anything else an administrator's password (`user-administration`,
asked by the session's polkit agent). A refusal is said under what it refused; nothing runs as
root. AccountsService is a dependency of `sherlockos-desktop`, started by D-Bus when first asked;
an account the installer made is read from `/etc/passwd` like any other.

| Captures | |
| --- | --- |
| Wide, dark | ![Users](control-room/users-wide-dark.png) |
| Wide, light | ![Users, light](control-room/users-wide-light.png) |
| Narrow, dark | ![Users, narrow](control-room/users-narrow-dark.png) |
| In English | ![Users, English](control-room/users-en-wide-light.png) |
| Another account's password | ![Password](control-room/users-password-wide-dark.png) |
| Adding an account | ![New account](control-room/users-add-wide-dark.png) |
| Removing an account | ![Removal](control-room/users-remove-wide-dark.png) |
| Becoming standard | ![Becoming standard](control-room/users-demote-wide-dark.png) |

### Bar (D-26s)

« Barre » sets what the top bar shows beside its icons, in `[Bar]` of `bar.conf`
(`dock_config::bar`), which the bar follows live (`docs/bar.md`): « Afficher la date » (the short
date before the time), « Afficher les secondes » (the clock ticks each second; the 12 or 24 hour
format follows the region), « Afficher le pourcentage de la batterie », « Afficher la batterie des écouteurs » (lot EB-10:
the connected earbuds' level before the indicators, on by default). Lot PZ-07 adds « Format de
l'heure » (« Selon la région », « 24 heures », « 12 heures »), the card « Icônes de la barre »
(« Afficher le réseau », « Afficher Bluetooth », « Afficher le son », « Afficher la batterie »,
« Afficher Sherlock », « Afficher la zone de notification ») and « Verre de la barre »
(« Transparent », « Teinté », « Opaque »). « Afficher Sherlock » is `bar` of `sherlock.conf`,
the same switch as « Dans la barre » on « Sherlock ». Only the key that changes is written; the
icons kept in the bar (`[Tray]`) stay as they are. A note says that an icon of the notification
area is kept by dragging it into the bar, and that the control centre keeps its button when
every status icon is hidden.

| Captures | |
| --- | --- |
| Wide, dark | ![Bar](control-room/bar-wide-dark.png) |
| Narrow, dark | ![Bar, narrow](control-room/bar-narrow-dark.png) |
| In English | ![Bar, English](control-room/bar-en-wide-light.png) |

### Containers (D-26s)

« Conteneurs » reads Docker through the Engine API on the system's socket, `/run/docker.sock`
(group `docker`, #682), with a small HTTP/1.1 client of the workspace (`desktop/docker-engine`,
shared with the Lab since L-10: one request per connection, 5 s for a read, 40 s for a start or a stop, 60 s for the room taken, 8 MiB at
most, chunked answers read; the same bounds as sherlockd's containers server), in a task as the
page opens and every 5 s while it stays open. No `docker` command, no shell.

- « Service Docker »: its version and « En marche ». Docker missing is a state of its own (ADR
  0060), told apart: no `/usr/bin/dockerd`, « Docker n'est pas installé », with the module that
  brings it (Development); the socket absent or refusing, « Arrêté », and « Démarrer »
  (`systemctl start --no-block docker.service`, polkit asks an administrator's password); the
  socket closed to the user, « Sans accès »: the account is not in `docker`, or was added since
  the login.
- « Tes conteneurs »: every container (`GET /containers/json?all=1`, 256 at most), running ones
  first, each with its image, its Compose project (`com.docker.compose.project`) and its state;
  « Arrêter » (`POST /containers/<id>/stop?t=10`) or « Démarrer » (`…/start`). Only an id of 64
  hexadecimal digits Docker gave goes into a request. One container at a time; a refusal is said
  in salmon on its line.
- « Espace disque » (`GET /system/df`, read as the page opens): the images' layers, the
  containers' own layers, the volumes Docker could measure, the build cache not shared with an
  image, and their total. Nothing is deleted from here.
- « Documentation de Docker » opens `docs.docker.com/get-started` in the default browser.

The test answers as Docker on a socket of its own (`scenarios/containers.rs`).

| Captures | |
| --- | --- |
| Wide, dark | ![Containers](control-room/containers-wide-dark.png) |
| Narrow, light | ![Containers, narrow](control-room/containers-narrow-light.png) |
| In English | ![Containers, English](control-room/containers-en-wide-light.png) |
| Without the Development module | ![Containers, absent](control-room/containers-absent-wide-dark.png) |

### Games and graphics card (D-26s)

« Jeu et carte graphique » shows the graphics cards (`src/graphics.rs`), read from
`/sys/class/drm/card*` (never a render node, nothing that wakes a card), the one the firmware
booted on first: each named by hwdata's `pci.ids` as « À propos » names it, with its kernel driver
(`amdgpu`, `i915`, `xe`, `nvidia`, `nouveau`, or none), whether a dedicated card sleeps
(`power/runtime_status`: « En veille » or « Active »), and the screens plugged into it (its
connectors whose `status` is `connected`; `eDP`, `LVDS` and `DSI` are « Écran intégré »). The
cards are read again every 5 s while the page is open. With an NVIDIA card beside another chip,
« Carte graphique du bureau » (`graphics.conf`, D-40) moved here from « Écrans »: the compositor
does not say which card it renders on, so the page shows the setting and which card each screen
is plugged into.

« Pilote NVIDIA », with an NVIDIA card: the version of `nvidia-utils` when NVIDIA's modules are
installed (`pacman -Q`); else what `sherlockos-hardware-packages` names for the machine
(`docs/hardware.md`): NVIDIA's open modules for a card from Turing on, with « Installer », or
nouveau for an older card, with its firmware to install when missing. « Installer » runs the
helper the session's offer and « Mises à jour » run, `pkexec sherlockos-hardware-install`
(`updates::install_drivers`), which reads the list again itself; a refusal of polkit, a kernel
that would come with them (status 3) and the restart needed are said. Nothing of Steam or of the
game mode here yet: they come with J7.

| Captures | |
| --- | --- |
| Wide, dark: NVIDIA's modules offered | ![Graphics](control-room/graphics-wide-dark.png) |
| Narrow, dark | ![Graphics, narrow](control-room/graphics-narrow-dark.png) |
| In English | ![Graphics, English](control-room/graphics-en-wide-light.png) |
| NVIDIA's modules installed | ![Graphics, installed](control-room/graphics-installed-wide-dark.png) |

### Modules (S-30e)

« Modules », in « Système » after « Mises à jour », adds and removes the modules of ADR 0060
(`docs/modules.md`), through the one path
Sherlock takes too, `sherlockos-update module` (`src/modules.rs`). Nothing runs as root in
Control Room, and nothing is read off the interface thread.

- **The list**, as the page opens: `sherlockos-update module list` (the meta-packages installed are
  the only truth), the modules this Control Room knows in their order, WPS Office under Office.
  Each with its name and what it brings (sherlock-ui's `modules.ftl`, shared with the installer)
  and its size: what its own packages download when it is absent (`module plan add`, the packages
  already installed left out: they are the system's update), what removing it would free when it
  is there (`module plan remove`, installed sizes). Without a check of the updates yet, the plan
  cannot be made and the page says the size comes after one. WPS Office, from Flathub, has none.
- **« Ajouter… » or « Retirer… » first shows the plan**, under the module: the packages added and
  how much they download, the system's update made in the same transaction, what comes from
  Flathub, the services started or stopped, the packages removed and what they free, what stays
  (Docker's data, the Steam library), and that the administrator's password is asked. A removal
  pacman refuses, because another package requires one of the module (`sherlockos-desktop` of
  the transition on a system not migrated yet), says which and by what, in salmon, and offers no
  confirmation.
- **The confirmation** starts `sherlockos-module@<verb>-<id>.service` with
  `systemctl start --no-block`, as « Mises à jour » starts its units: its polkit rule asks the
  administrator's password (`auth_admin_keep`). A refusal is said on the module's line. The run
  is the system's: closing the window never stops pacman.
- **The run**, read every 5 s while the page is open from `/var/lib/sherlockos-update/module`:
  its step and a bar (« Ajout en cours. Étape 2 sur 3 : téléchargement. »), whoever started it
  (Sherlock too): nothing else is offered meanwhile. Its end, on its line: « Module ajouté. »,
  « Reconnecte-toi pour utiliser Docker » after Development, « Redémarre pour finir » with
  « Redémarrer » when the system's update made with it asks it, « Module retiré. Tes données
  restent. ». A failure in a sentence of its own: an update held back, no release followed yet,
  the download, no snapshot, pacman (with the snapshot to go back to), Flathub; else the unit's
  journal. A run said running whose unit is no longer active, or a unit that failed before it
  wrote anything, is said failed.

The search finds each module by its name and by what it brings (« steam », « docker », « gimp »).
The test answers as `sherlockos-update`, pacman and systemctl (`scenarios/modules.rs`).

| Captures | |
| --- | --- |
| Wide, dark | ![Modules](control-room/modules-wide-dark.png) |
| Narrow, light | ![Modules, narrow](control-room/modules-narrow-light.png) |
| In English | ![Modules, English](control-room/modules-en-wide-light.png) |
| The plan of an addition | ![Plan](control-room/modules-plan-wide-dark.png) |
| An addition under way | ![Progress](control-room/modules-progress-wide-dark.png) |
| A removal refused | ![Refused](control-room/modules-required-wide-dark.png) |
### Security (ADR 0059)

« Sécurité », in the section « Sécurité et comptes », shows how the machine starts and how its disk
opens, from `sherlockos-secure-boot
status` (`security.rs`, read as the page opens, after each action; `docs/secure-boot.md`). Its
icon is the author's shield, `Icon::Shield`; « Verrouillage » keeps the lock.

| Row | What it says | What it offers |
| --- | --- | --- |
| Secure Boot | « Activé » with this machine's keys; « Activé, autres clés »; « Désactivé »; « Indisponible » without UEFI | Off in Setup Mode: « Activer », then « Confirmer » with what it changes (Microsoft's keys kept, BitLocker's recovery key asked once): `pkexec sherlockos-secure-boot setup`. Off or on with other keys outside Setup Mode, or our keys enrolled but Secure Boot still off: « Redémarrer dans le firmware » (`systemctl reboot --firmware-setup`), with what to do there |
| TPM unlocking (an encrypted disk only) | « Activé » or « Désactivé » | Secure Boot on with this machine's keys and a TPM 2.0: the disk's password and « Activer » (`pkexec sherlockos-secure-boot tpm-enroll`, the password on its standard input, never kept by the page); sealed: « Retirer » (`tpm-remove`). Otherwise why not |

A line under each card says that an action runs, then how it ended: done, refused by polkit
(the administrator's password not given), or failed (a wrong disk password says so). The TPM
card ends with a reminder of the recovery key (ADR 0050). Sherlock reaching the same actions,
the enrollment of keys with the reinforced consent (ADR 0059), comes with its MCP server.

### Recommendations (D-60)

« Recommandations », the first page of « Système », is the health of the system in a few checks
(`recommendations.rs`). Each is read off the interface thread by the program that knows it, and
answers on its own: its row spins until it does. They are read at the start (so that the sidebar
counts them whatever page is open), as the page opens, after an action, and by « Vérifier à
nouveau ». A check that cannot run on the machine (a tool missing, no battery, no UEFI) is left
out. The sidebar shows after the page's name how many checks ask for something, nothing when all
is well. Every row has a status (« OK », « À faire », « Attention »), one sentence and, when there is
something to do, one button.

| Check | Read from | « À faire » / « Attention » | Button |
| --- | --- | --- | --- |
| « Mises à jour à installer » | the state of `sherlockos-update` (updates, firmware, restart) | something waits, never checked; Attention: the last run failed | « Voir les mises à jour » opens « Mises à jour » |
| « Démarrage sécurisé » | `sherlockos-secure-boot status` | Secure Boot off; an encrypted disk a TPM could open (our keys) | « Ouvrir Sécurité » |
| « Point de retour récent » | `snapper --jsonout --utc -c root list` | none, or older than 14 days | « Créer un point de retour » (`pkexec snapper create`) |
| « Espace libre » | `statvfs` of `/` | under 15 %; Attention under 5 % or 1 GiB | « Voir le disque » opens « À propos » |
| « État de la batterie » | sysfs: capacity against design, `charge_control_end_threshold` | under 80 %; Attention under 60 % | « Voir l'énergie » |
| « Pilotes proposés » | `sherlockos-hardware-packages --missing` | the packages it names | « Voir les pilotes » opens « Mises à jour » |
| « Services en échec » | `systemctl --failed`, system and `--user` | Attention: any | « Relancer » (`systemctl restart`, through `pkexec` for the system's) |
| « Flathub » | `flatpak remotes` | no `flathub` remote | « Ajouter Flathub » (`flatpak remote-add --user`, no password) |

With every check green the page shows one sentence and no list: « Tout va bien : il n'y a rien à
faire pour le moment. » The charge limit is said in the battery's sentence when the machine has
one; Control Room does not set it yet. Snapper answers an ordinary user only when its
configuration allows them (`ALLOW_USERS`): when it does not, the check says nothing.

No button opens Sherlock with the row as context: no page of the desktop does yet (the
application takes `--new`, `--open` and `--attach` only), so the button is left for when that
exists. The page uses `Icon::Check` in the sidebar, the author's icons having none for health. Each
check is a setting of the search (`Setting::Check*`, with its words), so « flathub », « batterie »
or « snapper » find their row. The tests run the page on fake programs and a fake `/sys`
(`scenarios/recommendations.rs`); the free room of the disk is fixed by the test.

![Recommendations, dark](control-room/recommendations-wide-dark.png)
![Recommendations, narrow, light](control-room/recommendations-narrow-light.png)
![Everything green](control-room/recommendations-good-wide-dark.png)

### Language and region (I-07)

The page keeps the language apart from the formats (ADR 0047): the language goes to `LANG` and
`LANGUAGE`, the region to `LC_TIME`, `LC_NUMERIC` and the other formats, in `locale.conf`, which
the session reads at the next login (`docs/i18n.md`). The keyboards are xkb's lists in
`keyboard.conf` (`fr,us` with the variants `,`): the first is the one « Clavier » shows, the
others are added from the same menu of layouts, moved up and down, removed. No keyboard shortcut
switches them: with several, the bar's menu does, with a click (I-02); the login screen's choice
belongs to the greeter (I-05). The time zone is the system's: chosen in a menu of
`zone1970.tab`, set through `timedated` (polkit asks; a refusal says so in its help line). Each
zone shows its city and its main country in the interface's language, and its offset of now,
« Paris · France (UTC+1) »: the names come from the `places` messages of `sherlock-ui`
(`country-<code>`, and `city-<zone>` where the city's name differs from the zone's), the offset
from the zone's file (`system_services::time::offset`, its transitions then the rule of its
footer). The field above the menu keeps the zones whose city, countries or name hold every word
typed, accents and case left out: « danemark » finds Berlin, which tzdata gives Denmark. There is
no switch for an automatic zone: no service follows the computer's location yet, and a switch
that does nothing would mislead (`desktop_config::time` keeps the setting for that service).

![Language and region, dark](control-room/language-wide-dark.png)
![Language and region, light](control-room/language-wide-light.png)
![Language and region, narrow, dark](control-room/language-narrow-dark.png)
![Language and region, in English](control-room/language-en-wide-light.png)

## Changes made elsewhere

While Control Room is open, its files are looked at every `follow::FILES_EVERY` (2 seconds:
their modification time and length only, on a thread of their own), and `mimeapps.list` with
them. When one changes (by hand, or by its program: a pin in the dock), the settings are read
again off the interface thread and shown, unless a change of ours waits or is being written:
that one is read back once written. While the sound page is open, `pactl subscribe`
(`system_services::watch::sound`) tells when an output or the default changes: the devices
are read again, unless a change of ours is on its way to `pactl`. The appearance file is also
followed for the theme, as before.

## Search

The field on top of the sidebar finds a setting by its name, its page or the words people use
for it (`texts::*_WORDS`), without case nor accents. Every word typed must be found. Names that
start with the query come first. The part of the name that matched is drawn in green. Enter or a
click opens the page of the setting, and the setting is lit with the selection's blue, which
fades out over `SPOTLIGHT` (a `Fade::always`: it is the answer and moves nothing, so it shows
under « Réduire les animations » too, when the page is there at once and the results do not
come one after the other; lot UX-03, test
`when_nothing_may_move_a_page_is_there_at_once_and_the_found_setting_is_still_lit`). Escape empties the field. Ctrl+F puts the keyboard in it.

## Motion and sizes

- A new page comes up from 12 px below while it fades in, on the spring of an opening; the page
  left fades out under it over the same fade, rising a little, and takes no click.
- The results of the search come in one after the other, 30 ms apart, each fading in and coming
  up 6 px. A name too long for the sidebar is cut with « … » (its highlight is then left out).
- A setting opened from the search is scrolled to on the spring of an opening, a section's gap
  below the top of the page, unless it shows already (`scroll::find`: an operation finds the
  row by its id and the page's scrollable in the window laid out). Then it is lit.
- A choice of a list of radio buttons (a long sound output) is cut with « … ».
- A default application that could not be written says « Ce fichier de réglages ne peut pas
  être modifié. » under its menu, until it is written.
- The dropdown menus are iced's `pick_list`: they open and close without motion (not done).
- Switches, segmented controls, sliders and menus are those of sherlock-ui, with their own
  motion. The window's entrance and exit are the compositor's.
- Below 720 px of width, the sidebar folds away. The button on the left of the title bar slides
  it back over the page, which darkens. Choosing a page, a click on the page or Escape fold it.
- Below 560 px of page, a wide control (segmented control, slider, radio buttons) goes under its
  label, full width. The page is never wider than 760 px. The wallpapers fill each line of
  their card, from 128 to 176 px wide.

## Code

| Module | Role | iced |
| --- | --- | --- |
| `settings` | Where the files are, reading them all, writing one: the `settings-files` crate (lot A-17), shared with Sherlock's settings server, which sets a key the same way (`Settings::set_key`) | no |
| `search` | The pages and their sections, the settings of each, the search | no |
| `thumbnails` | The installed wallpapers and their thumbnails | no |
| `sound` | Outputs, microphones and volumes through `pactl` | no |
| `apps` | The kinds of default applications, their choices, writing them | no |
| `displays` | The compositor's screens through `wlr-output-management`, in a thread | no |
| `arrangement` | The screens drawn to scale, where a dropped screen lands | no |
| `containers` | « Conteneurs » (lot D-26s): Docker's Engine API on its socket, the containers, the room taken, a start or a stop, the service started through `systemctl` | yes (`Containers::update`) |
| `modules` | « Modules » (lot S-30e): `sherlockos-update module list` and `plan`, the module's packages told from the system's update, a removal pacman refuses, the unit started through `systemctl`, the state of the run | yes (`Modules::update`) |
| `graphics` | « Jeu et carte graphique » (lot D-26s): the cards of `/sys/class/drm`, their driver, sleep and screens; NVIDIA's modules from `sherlockos-hardware-packages` and pacman, installed through `pkexec` | yes (`Graphics::update`) |
| `about` | What « À propos » will show (lot D-26e): `os-release` (version, name of the major, build, home), the model (DMI, the maker's name as people say it, firmware placeholders left out), the processor and its logical cores, the memory in GiB rounded up, the graphics cards named by hwdata's `pci.ids` (a dependency of the package), the kernel, the system disk (`statvfs`, through rustix); the default browser launched on the release notes and waited for | no |
| `updates` | What « Mises à jour » shows and changes (lots D-26g, D-26k1 to D-26k6): `update.conf` read with the rules of `sherlockos-update` (a value out of bounds is its default), its state (`result`, `available`, `restart`, `snapshot`, `checked` as UTC), one setting changed with `pkexec sherlockos-update-settings key=value` (126 and 127, polkit's refusal, told apart from a failure), « Rechercher » and « Installer maintenant » as `systemctl start --no-block` of `sherlockos-update-check.service` and `sherlockos-update-now.service`, « Redémarrer » as `systemctl reboot`; a restart asked from another boot left out; what a waiting update waits for; the step of a run under way, while its process runs; the plan, ours told from Arch's, the advisories it fixes and the firmware offered; the history, from pacman's log; the drivers, the firmware's installation and Flatpak's applications | yes (`View::update`) |
| `users` | What « Utilisateurs » shows and changes (lot D-26r): the accounts of AccountsService and their pictures, the forms, the calls with polkit's flag, the portal's file chooser, the picture prepared, `openssl passwd -6` and `passwd` driven question by question | yes (`Users::update`) |
| `mcp` | « Serveurs MCP » (lot A-44): `mcp.json` read and changed through `sherlock-mcp` off the interface thread, each change on the file as it is; a command line split into words, `NAME=value` variables; `sherlockd --mcp-check` on a thread and its line read; a log's end | yes (`Mcp::update`) |
| `app` | State, messages, saving, animations | yes |
| `view` | Window, title bar, sidebar, page and its transition, cards and rows | yes |
| `pages` | One module per page | yes |
| `scenarios` | Tests: files, search, navigation, captures | tests |

Added to sherlock-ui: the `control_room` module, a dropdown menu (`component::dropdown`, on
iced's `pick_list`, with its styles in `theme` and in the contrast test), a picture to choose
(`component::picture_choice`, `theme::picture_ring`), and the icons `Bluetooth`, `Touchpad`,
`Grid` and `Sidebar`. `appearance-config` gains `to_text` and `TimeOfDay::minutes`,
`desktop-config` a writer for `pointer.conf`.

## Tests

`cargo test -p control-room` runs everything in temporary folders, never in the user's
configuration:

- every setting changed, written, then read back by the libraries of the programs, and found in
  the words each program reads;
- « Serveurs MCP » (lot A-44, `mcp::tests`): a command line split as a shell would, quotes and
  backslashes, nothing expanded, an open quote refused; each change on the file as it is, a
  server added by hand meanwhile kept, Claude Desktop's import taken once; the form's problems
  (a reserved name, an open quote, a variable without `=`) and « Retirer » asked twice; a check's
  line and its tools opened; `sherlockd --mcp-check`'s line read from a stand-in; an address
  in clear to another computer and a token with a space refused, the keyring never asked in a
  test (`Mcp::at`), a token the keyring did not keep said (lot A-57);
- an unknown key, a wrong line and the comments stay; a file that cannot be read, or is not
  text, is never written and its settings are disabled; a 0600 file stays 0600 and a dangling
  link stays a link; an application pinned in the dock while Control Room is open stays pinned;
- the dock file keeps what Control Room does not show; a slider writes only once it rests; the
  two hours of the automatic theme never meet;
- the search, without case nor accents, its order and its marks; a setting opened from the
  search opens its page and lights it;
- the sidebar's sections and their order; in both languages, every title shown, one entry per
  page, focused down the sidebar in the order shown, each opening its page; the sidebar scrolls
  in the default window (`the_sidebar_shows_its_sections_and_tab_follows_them`, lot D-26t);
- a click in the sidebar opens a page; in a narrow window the sidebar is folded, its button
  unfolds it, choosing a page folds it;
- sound through a fake `pactl` that logs what it is asked: devices read without the monitors,
  default and volume set, one change at a time and in order; without `pactl`, the page says so;
- default applications written to a temporary `mimeapps.list` and `xdg-terminals.list`, then
  read back by `mime-apps`;
- the lock delay written and read back;
- the dock page: Sherlock and the stack's choices written in `dock.conf` with the keys of the
  stack's menu and read back by `dock-config`; its choices disabled while it is out of the dock;

- the energy page on a folder laid out as sysfs: the battery, its health and cycles, the
  backlight; the brightness sent one step at a time; only the profiles the machine has offered;
  the screens' delay written in `power.conf` and read back by `desktop-config`;

- « À propos » on a machine laid out as `/etc`, `/proc` and `/sys`: the version and its name,
  the model, the processor, the memory, the cards named by `pci.ids`, the kernel; the release
  notes opened with the default browser;
- the updates page with fake `systemctl` and `pkexec` that log what they are asked: the state
  read, the head's sentence and buttons for each result, « Installer maintenant » started once
  and shown until the state ends, « Redémarrer », a refusal of polkit said; a restart asked from
  another boot left out; a run under way shown at its step, without buttons; what is coming,
  by kind, the security fixes first; the history read from a pacman log; fake
  `sherlockos-hardware-packages`, `fwupdmgr` and `flatpak`: the drivers listed and installed
  through `pkexec`, the firmware installed only at the second press; a setting through
  `pkexec`, one at a time, a refusal under its row;
- « Utilisateurs » against a fake AccountsService and a fake file chooser portal on a private
  bus (`scenarios/users.rs`, its own `dbus-daemon`), with fake `openssl` and `passwd`: the
  accounts listed without the system ones, the full name, another's password (hashed, given on
  `openssl`'s input only), a new account (its username suggested, a taken one said), a removal
  with the folder, never the user's own nor the last administrator; a picture chosen, square
  and 256 pixels, its scratch file removed; the own password through `passwd` (a wrong current
  password, a short new one, then done); polkit's refusal said; every call with the flag that
  lets polkit ask; AccountsService absent; an account's type (lot D-26u): another made an
  administrator at once, the user made standard once asked (cancelled, then confirmed), never
  the last administrator, the user or another, a refusal of polkit said;
- the keyboard page: layout, delay and rate written, read back after the application is opened
  again (a restart), a hand-written layout kept, « Celle du système » emptying the key, the
  field to try bounded; the right click offers « Appuyer à deux doigts » first and the corner;
- « Touches en arrière-plan » (lot J-16b): « Toutes » clicked writes `x11-keys = all` beside
  the user's lines and says that a password is heard too, « Aucune » writes `never`, the search
  finds it by « discord » and « appuyer pour parler », a file that cannot be written disables it;
- « Verr. Num au démarrage » (lot D-80c): « Désactivé » clicked writes `numlock = off` beside the
  user's lines and says what it does, « Activé » writes `on`, the search finds it by « verr num »,
  « pavé numérique » and « num lock », a file that cannot be written disables it;
- captures of every page, dark and light, at 1920 by 1032 (a window maximized on a 1080p
  screen, under the bar) and 520 by 760, in `target/tmp/control-room-*.png`.

**Keys in the background (lot J-16b).** « Touches en arrière-plan », on the keyboard page in a
card of its own, sets `x11-keys` of `keyboard.conf` (ADR 0064, « Keys for X11 applications » in
`docs/compositor.md`): the keys Discord and the other X11 applications hear while another window
is in front, for their push to talk. Three choices: « Aucune » (`never`), « Raccourcis »
(`safe`, the default: keys that type nothing, keys held with Ctrl, Alt or Super, the mouse's
side buttons) and « Toutes » (`all`). The help under the name says what the chosen one lets
through; with « Toutes », that what is typed goes too, a password included, as ADR 0064 asks.
The compositor reads the file again within 2 seconds, nothing else to reload. Search words:
« discord », « appuyer pour parler », « push to talk », « micro », « raccourcis globaux », « jeu »,
« arrière-plan », « x11 ».

**Num Lock at the start (lot D-80c).** « Verr. Num au démarrage », under « Touches en
arrière-plan », sets `numlock` of `keyboard.conf`: « Automatique » (`auto`, the default: as it
was left last time; the first time, on with a keypad on a computer that is not a laptop),
« Activé » (`on`) or « Désactivé » (`off`). The compositor reads it at its start and hands it to
the login screen (« Num Lock at the start » in `docs/media-keys.md`), so that the password can be
typed on the keypad there too. The help under the name says what the chosen one does.

**Accessibility (lot D-26p).** « Réduire les animations », « Réduire la transparence » and
« Augmenter le contraste » (switches), and « Effets visuels » (« Complets », « Réduits », « Aucun »), in the
appearance file (`ReduceMotion`, `ReduceTransparency`, `IncreaseContrast`, `Effects`: see
`docs/appearance.md`). Every program that follows that file applies them to itself, live (on
a slow machine, the compositor sets « Réduits » by itself at the first session, unless one was
chosen: lot D-26q, "Light mode" in `docs/compositor.md`):

- reduce motion: `sherlock_ui::motion::set_reduced`, read through `motion::still()`: every
  spring and fade of the kit is at its target at once (lot UX-03, "Motion" in
  `docs/sherlock-ui.md`), and in the compositor nothing slides, scales nor bounces
  (`docs/compositor.md`);
- reduce transparency: every glass of the palette opaque, laid over the desktop color (the
  compositor has no blur to replace: the veil is the glass itself);
- increase contrast: the opaque glass, borders and dividers two and a half times as present,
  the secondary texts as the primary ones, and the edge of every control at 5.9 to 1 at
  least, in the dark theme too, where a field and a toggle that is off have none otherwise
  (`Palette::contrasted`; the edges since lot UX-10, see `docs/sherlock-ui.md`);
- reduced effects, the light mode of the J3 plan: a shrink and fade instead of the genie,
  Sherlock as his still picture on the lock screen, Mission Control's thumbnails without their
  live windows; no effects: none of these animations at all.

## Captures

The accessibility page, wide in both themes and narrow:

![Accessibility, dark](control-room/accessibility-wide-dark.png)
![Accessibility, light](control-room/accessibility-wide-light.png)
![Accessibility, narrow, light](control-room/accessibility-narrow-light.png)

The appearance page, dark and light, in a wide window:

![Appearance, dark](control-room/appearance-wide-dark.png)
![Appearance, light](control-room/appearance-wide-light.png)

The touchpad page, dark and light:

![Touchpad, dark](control-room/touchpad-wide-dark.png)
![Touchpad, light](control-room/touchpad-wide-light.png)
![Keyboard, dark](control-room/keyboard-wide-dark.png)

Narrow window: one column, the sidebar folded, then unfolded over the page during a search:

![Appearance, narrow](control-room/appearance-narrow-dark.png)
![Touchpad, narrow, light](control-room/touchpad-narrow-light.png)
![Keyboard, narrow, light](control-room/keyboard-narrow-light.png)
![Sidebar unfolded](control-room/sidebar-narrow.png)

Sound, lock and default applications:

![Sound](control-room/sound-wide-dark.png)
![Lock, light](control-room/lock-wide-light.png)
![Default applications](control-room/default-apps-wide-dark.png)
![Default applications, narrow, light](control-room/default-apps-narrow-light.png)

Bluetooth (D-26o), a headset connected, a mouse paired, a speaker found; the question of a
pairing; and the narrow window, light:

![Bluetooth](control-room/bluetooth-wide-dark.png)
![Bluetooth, pairing](control-room/bluetooth-pairing-wide-dark.png)

The report of lot Q-284: nothing paired, only AirPods' « Find My » heard, and a pairing that
got no answer:

![Bluetooth, beacons](control-room/bluetooth-beacons-wide-dark.png)
![Bluetooth, narrow, light](control-room/bluetooth-narrow-light.png)

« Serveurs MCP » (lot A-44), on a window 2600 high since it is the page's last card: `control-room-sherlock-mcp-tall-<theme>` and the form with its problem, `control-room-sherlock-mcp-form-tall`, in CI's screenshots-diff artifact (`scenarios::captures_of_the_mcp_servers`).

Search: the part of each name that matched, in green:

![Search](control-room/search.png)

## Gaps with the board

- The board's navigation entries are 34 high; `nav_item` keeps the 32 of Evidence.
- iced 0.14 has no elastic scrolling: a page stops dead at its ends.
- The dropdown menu is iced's `pick_list`: its list opens inside the window, not as a popup
  that can leave it (E-02).
- The board has no page of these settings: their layout follows its rules.
