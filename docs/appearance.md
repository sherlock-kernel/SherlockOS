# appearance-config

`desktop/appearance-config` reads the appearance settings file and follows it live. Every
program of the desktop uses it to pick its theme; the settings application (Control Room, D-26)
will write the file. Decision: ADR 0019.

## The file

`$XDG_CONFIG_HOME/appearance/appearance.conf` (`~/.config/appearance/appearance.conf` by
default), a key file like the desktop entries:

```text
[Appearance]
Theme=auto
AutoLightFrom=07:00
AutoDarkFrom=19:00
```

| Key | Values | Default |
| --- | --- | --- |
| `Theme` | `dark`, `light`, `auto` | `dark` |
| `AutoLightFrom` | Local time `HH:MM`, from which `auto` is light | `07:00` |
| `AutoDarkFrom` | Local time `HH:MM`, from which `auto` is dark | `19:00` |
| `ReduceMotion` | `true`, `false`: what only decorates a change jumps to its end (lot D-26p) | `false` |
| `ReduceTransparency` | `true`, `false`: every glass opaque | `false` |
| `IncreaseContrast` | `true`, `false`: opaque glass, firmer borders, darker secondary texts, an edge around every control (lot UX-10) | `false` |
| `Effects` | `full`, `reduced` (the light mode), `none` | `full` |
| `Accent` | `green`, `blue`, `purple`, `pink`, `red`, `orange`, `yellow`, `graphite`, `wallpaper` (lot PZ-01) | `green` |
| `AccentColor` | `#RRGGBB`: the colour Control Room drew from the wallpaper, used while `Accent=wallpaper` | none |
| `WindowCorners` | `square` (0), `small` (8), `round` (16), `rounder` (24): the radius of the windows (lot PZ-05) | `round` |
| `Glass` | `clear`, `frosted` (each glass half way to opaque), `solid` (as `ReduceTransparency`) (lot PZ-05) | `clear` |
| `Blur` | `light`, `normal`, `strong`: the blur behind glass (lot PZ-05) | `normal` |
| `AnimationSpeed` | `slow` (× 0.67), `normal`, `fast` (× 1.5) (lot PZ-05) | `normal` |
| `FocusFollowsPointer` | `true`, `false`: the window under the pointer takes the keyboard (lot PZ-05) | `false` |
| `IconTheme` | `sherlockos`, or the folder name of an installed icon theme, looked in first for the applications' icons (lot PZ-11, `docs/icon-theme.md`) | `sherlockos` |
| `MinimizeEffect` | `genie` (into the application's icon), `scale` (shrunk toward the bottom of the screen): « Réduire dans l'icône de l'application » on « Dock » (lot PZ-08) | `genie` |
| `TextSize` | The size of the text, in percent of the sizes as designed, 75 to 200; « Apparence » offers 90, 100, 110, 125 and 150 (lot PZ-06) | `100` |
| `InterfaceFont` | `sherlockos` (Inter, titles in Space Grotesk), or the family name of an installed font, which titles take too (lot PZ-06) | `sherlockos` |
| `MonospaceFont` | `sherlockos` (JetBrains Mono), or the family name of an installed font, for code and the terminal (lot PZ-06) | `sherlockos` |

`ReduceMotion` to `Effects` are Control Room's Accessibility page. `follow` applies them to the process
(`Accessibility::apply`: sherlock-ui's `motion` and `color` read them) each time the file
changes them, sends `Event::Accessibility`, then the theme again, so that the program redraws;
`follow_themes` does the same for the programs that only want the themes.

Every key is optional; an absent file gives the defaults. A value that cannot be read gives
its default and a `Problem` for the caller to log. Two equal hours are refused: both go back to
their defaults. `AutoLightFrom` may come after `AutoDarkFrom`: the light span then holds
midnight (light from 22:00 to 06:00, for instance).

## Accent colour (lot PZ-01)

« Couleur d'accentuation », on Control Room's « Apparence », colours what the green coloured:
the fills of the buttons, the switches and sliders, the soft badges, the selected rows, the
focus ring. Eight colours, as on macOS (green, blue, purple, pink, red, orange, yellow,
graphite), and « Celle du fond d'écran ». The green is the default and leaves the palettes as
they were, byte for byte: nothing moves for whoever keeps it.

- **Where it is read.** `follow` applies `Accent` to the process as it does the Accessibility
  keys (`AppearanceConfig::apply_accent`, then `Event::Accent`, then the theme again), and
  `theme_now` applies it before the first frame: the bar, the dock, the launcher, the
  notifications, the lock screen, Evidence, Control Room, the games, the lab, the store,
  Inquiry, Sherlock's application, the desktop's icons and the compositor follow it within
  the 50 ms of a write, without a restart.
- **The palettes.** `sherlock_ui::color::set_accent` takes the fill (the dark theme's); each
  palette gives its accent roles again (`Palette::accented`): in the dark theme the fill as it
  is, in the light theme what colours a text, a thin line or the focus ring is the fill
  darkened toward the night blue until it reads at 4.5 to 1 on every light surface (window,
  card, sidebar, title bar, its own badge). The thirty-three steps of the theme fade, plain,
  opaque and contrasted, are built once per colour and kept (64 colours at most in a process),
  so that `palette()` stays a load and an index. The logo's ring keeps the scarf's green: it
  is the mark, not a setting.
- **The wallpaper's colour.** Control Room draws it from the thumbnail of each wallpaper
  (`color::accent_from_pixels`): the hue holding the most colour, each pixel weighted by its
  chroma squared and its brightness, then made as light and as vivid as the presets, so that a
  night blue text reads on it at 4.5 to 1; a picture with almost no colour gives graphite. It
  writes it as `AccentColor`, and again when the wallpaper changes in Control Room. Every
  program reads that colour and never decodes the wallpaper. An image of the user's keeps the
  colour drawn before (its thumbnail comes with lot PZ-03).

- **The applications of others (lot PZ-02).** `toolkit-theme follow` writes the GTK 3 and 4
  themes, the libadwaita colours, the qt5ct and qt6ct palettes and the KDE schemes again with
  the accent, has GTK and Qt read them again, and sets GNOME's `accent-color` to the nearest of
  its own (reset for the green): see « The accent colour » in `docs/third-party-theming.md`.

Tests: `color::accent` (every accent legible in both themes, the green untouched, the palettes
kept, the hue of a sky, a sunset, a red astride 0°, a grey picture), `appearance-config`
(read, written with the other keys kept, followed live), and Control Room's
`the_accent_colour_is_chosen_and_follows_the_wallpaper` and `captures_of_an_accent_colour`.

## Personalisation (lots PZ)

The owner found the desktop too little customisable (17 December 2026). Before lot PZ-01,
« Apparence » held the theme and the wallpaper; the rest was spread out or missing.

**What could be customised already.**

| Where | What |
| --- | --- |
| « Apparence » (`appearance.conf`, `wallpaper.conf`) | Theme dark, light or automatic and its hours; a wallpaper of the collection, following the theme. `wallpaper.conf` also takes an image of the user's (`path`) and a fit (`mode`: cover, contain, center), with no control yet |
| « Accessibilité » (`appearance.conf`) | Reduce motion, reduce transparency, increase contrast, visual effects (full, reduced, none) |
| « Bureau » (`desktop.conf`, lots DK-04 to DK-06) | Icons on the desktop, icon and label sizes, previews, sort, grid, hidden files, places, what lands there, the hot corner |
| « Dock » (`dock.conf`) | Size, magnification and its strength, hiding (never, always, smart), edge (bottom, top, left, right), Sherlock, the downloads stack |
| « Barre » (`bar.conf`) | Date, seconds, battery percentage, earbuds' battery |
| « Verrouillage » (`lock.conf`) | Delay and warning; `background` takes a picture of the lock screen, with no control yet |
| « Utilisateurs » | The account's picture and name |
| « Pavé tactile et souris » (`pointer.conf`) | Show the clicks; the pointer's size and theme (lot PZ-09) |
| Fixed | Fonts and text sizes (`sherlock_ui::typography`), window corners, glass and blur, animation speed, icon theme (GTK's or Plasma's is read, none chosen), focus follows click only |

**What the best desktops offer (December 2026).**

| | macOS Sequoia | Windows 11 24H2 | KDE Plasma 6.2 | GNOME 47 |
| --- | --- | --- | --- | --- |
| Accent | 8 colours + multicolour, highlight colour apart | Automatic from the wallpaper or any colour; on the title bars and Start | From the colour scheme, the wallpaper, or any colour | 9 colours (new in 47) |
| Wallpaper | Collection, own photos and folders, dynamic (by time and theme), shuffle with interval, per screen and per Space | Picture, slideshow with interval and shuffle, Spotlight, fit (6 modes), per screen | Picture, slideshow, plugins (day/night, map, colour), per screen and per activity | Picture, own, day/night pairs |
| Lock screen | Same as desktop, or its own | Own picture, slideshow, Spotlight, widgets | Own wallpaper | Same as desktop |
| Text | Text size per app, no system font | Text size (100 to 225 %), no font | Every font and size, hinting | Text scaling factor, interface and monospace fonts (Tweaks) |
| Pointer | Size, outline and fill colour, shake to find | Size, colour, theme | Theme, size | Size (Accessibility), theme (Tweaks) |
| Dock / taskbar | Size, magnification, position, hiding, recent apps, indicators, minimise effect | Alignment, icons shown, hide, badges | Panels: everything, widgets | Dash only (extensions) |
| Bar / clock | Seconds, date, 24 h, which menu extras show | Seconds, which tray icons, date | Every widget | Seconds, date, weekday |
| Windows | Fixed corners, reduce transparency, reduce motion | Transparency effects, animations, dark title bars | Decorations themes, corner radius, blur strength, animation speed, focus policy | Animations on/off, focus on hover (Tweaks) |
| Icons | Fixed | Fixed | Icon themes | Icon themes (Tweaks) |
| Sounds | Alert sound, its volume, UI sounds | Sound schemes, each event | Sound theme, each event | Alert sound, on or off |
| Looks | Light, dark, auto; icon and widget style | Themes (wallpaper, colour, sounds, pointer together) | Global themes (everything at once) | — |

**Windows (lot PZ-05).** « Fenêtres » on « Apparence »: « Coins des fenêtres » (square to
very round), « Verre » (transparent, frosted, opaque), « Flou derrière le verre » (light, normal,
strong) and « Le focus suit le pointeur »; « Vitesse des animations » (slow, normal, fast) on
« Accessibilité », beside « Réduire les animations », which still stops them all. `follow`
applies them to every process as it does the accent (`Look::apply`, then `Event::Look`, then
the theme again), `theme_now` before the first frame:

- the radius is `sherlock_ui::metrics::window_radius()`, which the compositor reads at each
  frame (`render::corner_radius`, Mission Control, the screenshot tool);
- the glass is a step of the palettes (`color::set_glass`): « Givré » builds the frosted
  palettes once, accented ones included (`Palette::frosted`), « Opaque » takes the opaque ones;
- the blur is the offset of the dual Kawase passes (`sherlock_ui::blur::offset()`); a blurred
  area made with another strength is blurred again at its next frame;
- the speed paces the time of every `Animation` and `Fade` of sherlock-ui (`motion::set_speed`),
  which the shell programs and the compositor build their motion on;
- the focus: on a motion over another window, the compositor focuses it and brings it forward,
  as a click would, unless a button is held, a drag runs, the window is an X11 menu or a panel
  keeps the keyboard (`appearance_config::focus_follows_pointer`).
**The bar (lot PZ-07).** « Barre » takes « Format de l'heure » (the region's, 24 or 12 hours),
the icons shown (network, Bluetooth, sound, battery, Sherlock, the notification area) and
« Verre de la barre » (transparent, tinted with the accent, opaque), in `[Bar]` of `bar.conf`,
which the bar reads again within 500 ms (`docs/bar.md`).

**The dock (lot PZ-08).** « Dock » › « Dans le Dock » takes « Afficher les applications
récentes » (off by default, the dock as it was), « Afficher les indicateurs des applications
ouvertes » (on) and « Réduire dans l'icône de l'application » (on). The first two are in
`dock.conf`, which the dock follows; the last is `MinimizeEffect` of `appearance.conf`, applied
to every process with the look of the windows (`appearance_config::minimize_into_icon`): the
compositor turns the genie into the scale effect when it is off. See `docs/dock.md`.

**Allures (lot PZ-10).** « Apparence » › « Allures » shows five looks, each as a miniature of
the desktop (its wallpaper, the bar in its glass, a window with its corners and a button in its
accent, the dock): « SherlockOS » (the desktop as designed, every setting at its default),
« Aurore » (blue, aurora, rounder corners, strong blur), « Lanterne » (orange, the rainy street,
frosted glass, tinted bar, text at 110 %), « Crépuscule » (purple, the last train, rounder corners, frosted
glass, slower animations, tinted bar) and « Graphite » (graphite, the ring, small corners,
solid glass, light blur, faster animations, text at 90 %, a smaller dock without magnification, opaque bar).
A click applies one: its settings are written where they already are (`Accent`,
`WindowCorners`, `Glass`, `Blur`, `AnimationSpeed`, `TextSize` of `appearance.conf`, the wallpaper of
`wallpaper.conf`, `IconSize` and `Magnification` of `dock.conf`, `Glass` of `bar.conf`), so
every process follows them live and an update has nothing to migrate. « Annuler » then brings
back each of them as it was, until another setting is changed. The allure whose settings are
the current ones is ringed. `control-room/src/allures.rs`.

**Text (lot PZ-06).** The size of the text and the fonts, for every shell program, as the
accent: `follow` applies `TextSize`, `InterfaceFont` and `MonospaceFont` to the process
(`Text::apply`, then `Event::Text`, then the theme again), `theme_now` before the first frame.
sherlock-ui's `typography` keeps the sizes and families as designed in its constants
(`UI_SIZE`, `UI_FAMILY`…) and gives those of the moment by functions of the same names in lower
case (`ui_size()`, `title_size()`, `ui()`, `code()`…), which every call site reads: at 100 % and
the house fonts they are the constants bit for bit, so nothing moves for whoever keeps the
defaults. `typography::scaled(x)` scales a measure that holds text (a line, a row, a column) with
it; `typography::generation()` counts the changes, for what keeps text measured (a grid's cell).
A family chosen for the interface is the titles' too, so that the interface reads as one font,
as on GNOME and Plasma; with the house one, titles keep Space Grotesk. A family is found among
the installed fonts, as iced's text engine loads them; one that is missing falls back, as any
text, to the fonts that have its characters.

« Apparence » › « Texte » offers « Taille du texte » (90, 100, 110, 125 and 150 %, as macOS,
GNOME and Windows offer them), « Police de l'interface » and « Police à chasse fixe »: the house
font first, then the families of the installed fonts, monospaced or not, read from iced's font
database (`typography::installed_families`, the house fonts and the fonts of icons and emoji left
out). A family named in the file but no longer installed stays shown as chosen. Found by search
(« taille du texte », « agrandir », « police », « chasse fixe »). The allures set the size
(« Lanterne » 110 %, « Graphite » 90 %, the others 100 %), and « Annuler » brings it back; they
leave the fonts. GTK and Qt follow (« The text » in `docs/third-party-theming.md`).

At 150 %, the captures `control-room-large-text-*` and `evidence-large-text*` keep the layouts
checked, with a test each that nothing overflows its window. An entry of a side navigation stays
on one line, and the context menus and their submenus (`metrics::context_menu_width()`…) widen
with the text, so their entries keep their whole labels.

The lots: PZ-06a, the live source in sherlock-ui and `appearance.conf`'s keys; PZ-06b to PZ-06e,
the call sites, program by program, each keeping today's look at the defaults; PZ-06f, « Texte »
on « Apparence », the search, the allures' text size, GTK and Qt (`text-scaling-factor`,
`font-name`, `monospace-font-name`, the `[Fonts]` of qt5ct and qt6ct) and captures at 150 %.

**Application icons (lot PZ-11).** « Apparence » › « Icônes des applications » shows
SherlockOS's icons and each installed icon theme that draws applications, five of its icons
each; the chosen one is ringed. A click writes `IconTheme` of `appearance.conf`. The dock, the
bar's notification area, the launcher, the Applications view, Evidence, the notifications and
GTK applications (`icon-theme`, set by `toolkit-theme follow`) follow it live; the file types,
folders and places stay SherlockOS's. Found by search (« icônes », « papirus »). See
`docs/icon-theme.md`.

**Sounds (lot PZ-12).** « Son » › « Sons du bureau »: off by default; SherlockOS's sound theme
or an installed one, and the notification, the volume keys, the screenshot and the trash each
on or off, in `sounds.conf`, read again at each sound. See `docs/sound.md`.

**The pointer (lot PZ-09).** « Pavé tactile et souris » › « Pointeur » takes « Taille du
pointeur » (24 to 64) and « Thème du pointeur » (SherlockOS's, which follows the light and dark
themes, or an installed Xcursor theme), `cursor-size` and `cursor-theme` of `pointer.conf`. The
compositor, GTK and new X11 applications follow them live; see `docs/cursor.md`.

**A wallpaper that changes (lot PZ-04).** « Fond d'écran » on « Apparence » offers « Faire
défiler »: no (the default), the collection, or a folder of the user's chosen through the file
chooser; « Changer d'image », every 5, 15 or 30 minutes, every hour, every 3 hours, every day,
or at each session; « Ordre aléatoire ». The compositor crossfades to the next picture when the
interval is over. « Pour le thème clair » gives a picture of the user's a pendant for the day,
which follows the theme like the collection's pairs. See « Slideshow » in `docs/compositor.md`.

**Video wallpapers (lots PZ-13 to PZ-17).** The owner asked for animated wallpapers, videos and
links included (18 December 2026). What the best do:

| | Wallpaper Engine | Lively Wallpaper | macOS Sonoma, Sequoia | KDE Plasma 6 (plugins) | mpvpaper |
| --- | --- | --- | --- | --- | --- |
| Sources | Its workshop, videos, scenes, Web pages | Videos, GIF, Web pages, YouTube links (streamed through yt-dlp) | Apple's aerials, downloaded on demand | A local video | Any file or URL mpv reads |
| Decoder | Its own, GPU | mpv or libVLC, GPU | AVFoundation, GPU | QtMultimedia (GStreamer or FFmpeg) | libmpv, GPU |
| Still frame | Its preview | The video's first frame | The aerial's frame, then the motion at login and unlock | None | None |
| Pause | Fullscreen, maximised or focused application; battery; another user | Fullscreen, maximised, focused; battery; remote desktop | Always plays at the lock and the login, slows down later | Window maximised or fullscreen (some plugins) | When hidden (`-p`), no battery rule |
| Frame rate | Capped (25 to 60, user's choice) | Capped | The aerial's own | Native | Native |
| Sound | Off by default, choice | Off by default, choice | None | Choice | Choice |

**The choices.** mpv decodes, out of the compositor's process, in a sandbox (ADR 0080): VA-API on
AMD and Intel, NVDEC on NVIDIA, its frames a dmabuf the compositor draws without a copy; a still
(the first frame) shows at once, then the video fades in over it. Never any sound. A link is
downloaded once, never streamed, into a cache of its own. The lots:

- **PZ-13**, the compositor plays `video` of `wallpaper.conf` over its still, with the fit modes,
  paused while locked or dark; mpv in bubblewrap (`docs/compositor.md`, « Video wallpapers »);
- **PZ-14**, power: paused under a fullscreen window or a game, when every screen is covered,
  in the game mode, on battery (always, below a threshold, or never); a lower frame rate; the
  cost measured;
- **PZ-15**, « Apparence »: « Ajouter une vidéo… » through the file chooser, the still and a
  short preview made by mpv in its sandbox, the video tiles animated on hover, « Retirer de la
  liste », « Vidéo sur batterie », « Fluidité de la vidéo », found by search;
- **PZ-16**, « Ajouter depuis un lien… »: yt-dlp downloads the video alone (no sound), at the
  largest screen's height at most, without the user's cookies, into
  `~/.cache/sherlockos/wallpaper-videos/downloads`, in bubblewrap's sandbox with the home folder
  hidden, with its progress and its errors in French; the downloads' size shown with
  « Supprimer » (`docs/control-room.md`);
- **PZ-17**, a collection of free animated wallpapers: **none**. The sources looked at (18
  December 2026): Pexels and Pixabay videos are free to use, but their licences forbid
  redistributing them as they are, and Pexels' names wallpaper collections; the Blender
  Foundation's open films (CC BY) are cuts of films, not seamless loops; the CC0 loops of
  Wikimedia Commons are few and rarely at 1080p. A loop at 1080p or 4K takes 20 to 80 MB: five
  of them would add 100 to 400 MB to every image of the system, for a look most users change.
  The user's own videos and links (PZ-15, PZ-16) give any video; a collection can come later as
  a module of its own, downloaded on demand like macOS's aerials, once loops made for SherlockOS
  exist under a clean licence.

**The lots, in the order of their value to the owner.** Each setting goes live at once,
is found by Control Room's search, is kept in the settings file its program already reads
(an update never touches `~/.config`), is on by default where it is a feature, and keeps
today's look by default. What exists already is reached from « Apparence » (« Personnaliser
aussi »: « Bureau », « Dock », « Barre », « Animations et transparence », « Photo et nom »)
instead of being made twice. The rows are in `ROADMAP.md`, « Personalisation ».

## Light values that replace the table

The light palette follows `docs/design/THEME-CLAIR.md`, except for five text colors. With the
values of the table, they stayed below 4.5 to 1 on some backgrounds of the light theme; on the
author's decision (D-05a), these values replace those of the table. Each is the table color
darkened toward the night blue `#14233B` just enough to reach 4.5 on its worst background.

| Role | Table | Kept | Worst background, before then after |
| --- | --- | --- | --- |
| Tertiary text | `#5C6B82` | `#4F5E75` | Lightest desktop disc `#C8D8E9`: 3.73, then 4.53 |
| Line numbers, ghost text | `#7A889D` | `#657388` | Code area `#F6F8FB`: 3.38, then 4.53 |
| Green as text or icon | `#2E7D4F` | `#2C764D` | Success badge on the title bar: 4.15, then 4.54 |
| Amber as text | `#9A6412` | `#936114` | Warning badge on the title bar: 4.26, then 4.52 |
| Salmon as text | `#B23A2A` | `#92352D` | Destructive button hovered, on the lightest disc: 3.60, then 4.59 |

The ring of the color logo in the top bar takes the icon green of the table, `#2E7D4F`, in the
light theme (4.65 to 1 on the bar, against 1.41 for the fill green). The sherlock-ui test checks
the table value of each row and these replacements (`OVERRIDES` in `color.rs`).

The wallpaper follows the theme (author's decision): in the light theme, the default becomes
the light version of « Premier indice ». D-04 holds the pictures and pairs each dark wallpaper
with its light one; the compositor changes to the pendant when the theme changes, with a
crossfade (lot D-05c, "Theme" in `docs/compositor.md`).

## API

| Item | Role |
| --- | --- |
| `AppearanceConfig::parse`, `load` | The settings and the problems of a text, of a file |
| `AppearanceConfig::accent_fill`, `apply_accent` | The accent's fill (`None` for the green), and the accent made the process's (lot PZ-01) |
| `Text::apply`, `TextSize` | The text's size and fonts made the process's (lot PZ-06) |
| `AppearanceConfig::theme_at(now)` | The theme at the time of day `now`, and the time of day of the next switch (`None` for `dark` and `light`) |
| `TimeOfDay::at(epoch)` | Local time of day of an instant, from `localtime_r` |
| `TimeOfDay::next_after(epoch)` | The next instant with that local time, from `mktime`: right across a change of daylight saving time |
| `epoch_now` | Seconds since 1970, from the real-time clock |
| `follow(path, on_event)` | Calls `on_event` with the theme, then at every change; `Event::Problem` and `Event::Error` report what went wrong |
| `follow_themes(path, on_theme)` | `follow` for a program that only wants the themes: problems and errors go to the log (`tracing`) |
| `theme_now(path)` | The theme of the file now, read once: what a program makes active before its first frame |
| `local(epoch)` | Broken-down local time (`struct tm`) of an instant, the time zone read again first; the top bar's clock uses it |
| `path` | Path of the file |

`follow` runs one thread, which waits with `poll` on two descriptors:

- **inotify**, on the directory of the file, so that a file replaced by a rename is seen. A
  read is taken in full: a deleted directory sends the deletion of its file and its own end
  together. When the directory is deleted or moved (`IN_DELETE_SELF`, `IN_MOVE_SELF`,
  `IN_IGNORED`), or events were lost (`IN_Q_OVERFLOW`), the watch starts again. While the
  directory is missing, the closest existing ancestor is watched, as many levels up as needed,
  and the file reads as absent: the default theme.
- **a timerfd on `CLOCK_REALTIME`**, armed on the absolute instant of the next switch
  (`TFD_TIMER_ABSTIME`). It counts real time: a switch that passed during a suspend fires on
  wake-up. With `TFD_TIMER_CANCEL_ON_SET`, a change of the clock (`timedatectl`, NTP at start)
  wakes the thread with `ECANCELED`. Either way, the thread reads the time again and arms the
  next switch. The time zone is read again each time (glibc's `mktime` runs `tzset`).

No polling. The thread stops the next time it reports something after `on_event` returned
`false`.

A program wires it like the top bar, Evidence, the dock and the compositor (`theme.rs`, through
a calloop channel) do: `color::set_active(theme_now(..))`
before its first frame, so that a light session never starts on a dark frame, then a
subscription whose stream receives the themes of `follow_themes`, given to a `color::ThemeFade` in `update`, which fades
the palette shown over `motion::THEME_FADE` (see "Following the theme" in
`docs/sherlock-ui.md`). The sherlock-ui gallery switches at once with `color::set_active`.

## Limits

- Fixed hours only: sunrise and sunset would need a position (ADR 0019).
- A change of time zone alone does not cancel the timer: it is seen at the next wake-up (edit,
  switch or change of the clock).
- Control Room writes the file with `write_into`, the unknown keys kept. A shared `config-watch` crate will take the inotify part of this crate
  and of the dock, in a lot of its own.
- Moving an ancestor of the folder is not seen, for instance `mv ~/.config ~/.config.old` then
  a new `~/.config/appearance/`: the folder itself is neither deleted nor moved, so the kernel
  sends no `IN_MOVE_SELF`, and the watch follows the old inode. The program sees the new file at
  its next start. The shared `config-watch` crate may treat it.
- A switch time inside the hour that the clocks skip or repeat comes late, on those two nights
  only: in Paris, 02:30 does not exist on the last Sunday of March and `mktime` places it at
  03:30 (up to 59 minutes late for 02:59); it exists twice on the last Sunday of October and
  `mktime` takes the second one (an hour late). Times outside 02:00 to 02:59 are not touched.
- When the watch cannot be set up (`EMFILE` past `max_user_instances`, `ENOSPC`, `EACCES`), it is
  tried again only at the next wake-up of the thread. In the `dark` and `light` modes the timer
  is disarmed, so the file is not followed again until the clock changes: the program logs the
  error, and its next start reads the file.

## Tests

`cargo test -p appearance-config`, without sleeping:

- reading, defaults and problems; `+7:00` and other signs refused;
- the automatic mode at its bounds (06:59:59, 07:00, 18:59:59, 19:00), across midnight, and a
  light night at its bounds (21:59:59, 22:00, 05:59:59, 06:00);
- the next switch as an instant of the local clock, and across daylight saving time in a child
  process with `TZ=Europe/Paris`: on 28 March 2026 at 20:00, 07:00 comes 10 hours later; on
  24 October 2026, 12 hours later. Run straight by `--include-ignored` without that zone, the
  child test says it is skipped and passes;
- the timer: an instant already passed (after a suspend) fires at once, a disarmed timer does
  not. `ECANCELED` needs a change of the system clock, so it is not tested;
- inotify: every event of a read counts (a deleted directory, a moved one, lost events); a file
  created two missing levels down, replaced by a rename, its folder deleted then made again,
  moved away then made again: the theme follows each time.
