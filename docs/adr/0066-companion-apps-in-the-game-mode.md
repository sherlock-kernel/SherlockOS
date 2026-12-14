# ADR 0066: Companion apps in the game mode

- Status: proposed
- Date: 2026-12-09
- Lot: G-12

## Context

The game mode (ADR 0062) has no bar, no dock and no tray: the Games interface covers the
screen, a game covers it in turn. Some applications live beside the games there, and the author
cannot do without them: Discord (its window is the mode's panel since lot Q-220), a game's
launcher while its game runs (the RSI Launcher for Star Citizen, lot G-08; Heroic later), and
Steam's own windows. The author's complaint (2026-12-09): they are painful. Press the cross on
Discord and it never comes back; a launcher that hides itself in its tray is lost, since nothing
in the mode shows a tray.

What closes them today:

- **The compositor's cross** (its decorations), the foreign toplevel's close, and
  Sherlock's `close` send the application a close request. Discord and the Electron launchers
  answer by hiding their window in their tray; others quit.
- **The application's own cross or minimize** (Discord draws its title bar itself): Electron
  hides its window (an X11 unmap, `WithdrawnState` since lot Q-277 and #1013; a destroyed
  Wayland toplevel), or asks to be minimized, and the mode has no dock to restore it.
- **The tray** where Discord and Wine (the RSI Launcher) put their icon is a
  `StatusNotifierItem` registered with `org.kde.StatusNotifierWatcher`, which only the desktop's
  bar serves (`docs/bar.md`). In the game mode nobody serves it, so these icons go nowhere.

How others do it:

- **Steam Deck's game mode** (gamescope): every window is full screen, one in front. The Steam
  button's menu lists what runs and switches to it; the Quick Access menu (…) holds the system's
  settings, and Decky Loader's plugins put Discord's voice there. A window closed is gone; a
  program hidden in its tray stays out of reach until it is started again from the library,
  which, for Electron, hands its single instance the order to show its window.
- **Xbox and PlayStation**: the guide or PS button opens one overlay that holds the party and the
  voice chat (Discord's voice included, through the console's own integration), what runs, and
  where to go back. Closing that overlay never ends the call; the apps the console keeps
  « suspended » come back from the same list.
- **Nintendo Switch**: HOME suspends the one software; nothing runs beside it.

What we keep from them: one place, reached by the guide button, lists what runs beside the game
with its state, and choosing one brings it back. Closing a companion never ends it unless the
player asks for that in words.

## Decision

**Companions.** In the game mode, a companion is an application that runs beside the games and
must never be lost:

| Companion | Known by (compositor) | Known by (Games interface) | Shown as |
| --- | --- | --- | --- |
| Discord | Wayland app id `com.discordapp.Discord`, X11 class or instance `discord` | its program and its process `Discord` | the mode's panel (lot Q-220) |
| A game's launcher: the RSI Launcher now, Heroic later | the RSI Launcher's X11 class `rsi launcher.exe` | its process `RSI Launcher.exe` (`games::source::rsi`) | an ordinary window over the interface |
| Steam's own windows | their own rules (`steam.rs`, ADR 0062) | Steam a source | « Ouvrir Steam » in « Menu » (lot J-38) |

The compositor's list and the Games interface's are the same names, in `game_panel.rs` and
`quick.rs`; a new companion is a line in each. Steam keeps its rules: its windows already show
and hide by what the interface asks, and it is listed here so that a later lot gives it a row
of companions too.

**Closing never loses them.**

- In the game mode, a close request the compositor would send to a companion's window (its
  cross, the foreign toplevel's close, Sherlock's `close`) hides its windows instead:
  out of the space, the application running on, a call with it. A minimize asked of a
  companion's window (by the application, the decorations or a gesture) hides it the same way:
  the mode has no dock to restore a minimized window.
- Quitting is said in words, from the companion's row: « Quitter Discord » ends Discord (its
  Flatpak with `flatpak kill`). Nothing else ends a companion; the desktop is unchanged.
- When the application hides itself (its own cross, its tray), the compositor cannot show it
  again: the window is the application's to map. The Games interface keeps the way back:
  the companion's row says it runs, and « Ouvrir » asks the application to show itself (below).

**One place to reach them.** The guide button's « Accès rapide » lists the companions that run
beside the game, in its « Outils » group: Discord's tile (lot J-49) and one row per launcher
that runs, with its state (« Ouvert », « Masqué », and for Discord later « En appel », « Micro
coupé », read from its Rich Presence socket when Discord exposes them). The same rows sit in
« Menu ». Choosing a companion, A, does the first that applies:

1. its windows hidden by the compositor, or minimized: shown again (`show <companion>` in
   `$XDG_RUNTIME_DIR/sherlockos-companion-request`), Discord as its panel, a launcher where it
   was, raised and with the keyboard;
2. its window shown: raised, with the keyboard (the same request);
3. it runs without a window (hidden in its tray): its tray item's `Activate`, when a
   `StatusNotifierWatcher` answers on the session bus;
4. no tray item: its own start command again, which Electron's single instance (Discord, the RSI
   Launcher) turns into « show your window » for the instance running;
5. it does not run: started, as « Lanceurs » and Discord's tile already start them.

The compositor writes where each companion stands in `$XDG_RUNTIME_DIR/sherlockos-companions`,
one line per companion with windows (`discord shown`, `rsi-launcher hidden`), for the interface.
X on Discord's row says « Quitter Discord ».

**Discord started again.** Discord ran and its process went away while the player had not asked
« Quitter Discord »: the Games interface of the game-mode session starts it again, three times in
ten minutes at most, then stops trying (it is then « Installé », and A starts it).

**Tray icons in the game mode.** The Games interface serves `org.kde.StatusNotifierWatcher`
in the game mode, where the bar does not run, and is its host: it reads the items as the bar
does (`bar::tray`, moved into a shared crate), shows the icons of the companions and of Wine and
Proton programs in « Accès rapide », and sends `Activate` (A) and `ContextMenu` (X, its menu
drawn by us with `com.canonical.dbusmenu`, as the bar draws it). Since #1013 an X11 window Wine
withdrew comes back when the program maps it again, so Wine's « show » from its tray works.

**Gamepad first.** Every part of this is reached and used with the controller: the guide button
opens the list, the D-pad moves, A opens, X quits or opens a tray item's menu, B closes. A
companion's own window takes the keyboard and the pointer (the left stick, ADR 0062's virtual
pointer) while it shows; B or the guide button hides it again.

## Consequences

- First lot (G-12): the close and the minimize of a companion hidden by the compositor; the
  request file with `show` and `hide` per companion, and the state file; the RSI Launcher's row
  in « Accès rapide » while it runs, « Ouvrir » with the steps above (the tray item's `Activate`
  only when a watcher already answers); « Quitter Discord »; Discord started again.
- Second lot (G-12b, done): the watcher and its host in the Games interface, the tray icons in
  « Accès rapide », `ContextMenu` and the menus. The watcher and what an item is moved to the
  crate `status-notifier`, shared with the bar; the bar's icon lookup and its menus stay its
  own, the Games interface reads one menu level at a time.
- Later: Discord's call state on its row, Heroic as a companion once it is a source that
  launches, Steam's windows in the same list.
- `sherlockos-discord-request` and `sherlockos-discord-panel` give way to the two companion
  files: the compositor and the interface are of the same version in a session.
- A companion the player wants gone for good is one step longer (« Quitter » in words): that is
  the price of never losing it by accident.

## What would make us reconsider

- Discord, Heroic or the RSI Launcher quitting on a close request in their default settings:
  the hide would then be the only way to keep them, and the rule stays; but if a companion
  needs its close request to save something, hiding loses that.
- Players asking to close a companion with its cross: a setting « Fermer pour de bon » on its
  row would then send the request through.
- A Wayland app id for the RSI Launcher (Wine's Wayland driver): its line grows a name.
- gamescope stable on NVIDIA (ADR 0007): its own focus and window lists would replace part of
  this.
