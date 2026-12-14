# ADR 0062: The game mode, a session of its own; Steam behind our interface

- Status: accepted (2026-12-02)
- Date: 2026-12-02
- Lots: J-20 to J-25 (milestones J7 and J8)

## Context

The plan's J7 wants three Proton games started on the NVIDIA card, J8 a path from the start of
the machine to a game with a controller only. ADR 0007 keeps the full screen in our compositor,
ADR 0008 keeps Steam's client running in the background without a window, ADR 0044 reads the
launchers' files for Sherlock. The login screen already draws « Bureau » and « Mode jeu », the
second grayed (`docs/greeter.md`).

What the author asked for, and validated on 2026-12-02:

- the desktop and the games are two environments: on the desktop, Steam, Heroic, Lutris and the
  games are not seen (dock, Applications view, launcher), one « Mode jeu » entry leads to them;
- the game mode is a session of its own, our full-screen Games interface only, driven by a
  controller, without desktop applications, with a way back to the desktop;
- Steam never shows a window: our interface shows the library, installs, removes, moves,
  verifies and starts the games;
- every game runs on the dedicated card, with the performance power profile, the notifications
  muted and the containers paused;
- Proton is chosen per game, a broken prefix is repaired, and the Windows « Documents » folder of
  every prefix is the user's own `~/Documents` (the saves and mods of Les Sims 4 in
  `~/Documents/Electronic Arts/Les Sims 4`).

Steam has no public interface for installing a game: `steam://install/<appid>` and
`steam://uninstall/<appid>` open the client's own dialogs (ADR 0044), and no URL pauses or
resumes a download. The client's web interface exposes everything (`SteamClient.Downloads`,
`SteamClient.Installs`) to a page that reaches it through Chromium's remote debugging port, as
Decky Loader does, but that port lets any program of the user drive the Steam account.

## Decision

**Two environments, one way between them.**

- The desktop hides the launchers and their games: an entry whose categories hold `Game` or a
  `*Game` category, the launchers by id (`steam`, `com.valvesoftware.Steam`, `lutris`,
  `net.lutris.Lutris`, `heroic`, `com.heroicgameslauncher.hgl`), and an entry that starts a
  launcher's URL (`steam://rungameid/`, `lutris:rungame/`, `heroic://launch`). The dock, the
  Applications view and the launcher's search leave them out; the pinned list keeps them, unseen,
  so that nothing is lost. One « Mode jeu » entry sits in the bar's Sherlock menu and in the
  launcher's results (« jeu », « steam », « game »).
- The game mode is the session `sherlockos-game` (`/usr/share/wayland-sessions`, « Mode jeu »):
  `sherlockos-session --game` starts our compositor with `sherlockos-games --session` only,
  started again when it stops. No bar, dock, launcher, Applications view, companion, Sherlock
  watchers nor notification daemon: a notification sent during the game mode is not shown. The
  Games interface has « Revenir au bureau ».
- Switching does not log out. `sherlockos-session` runs the compositor in a loop: `sherlockos-mode
  game` or `sherlockos-mode desktop` writes the mode asked for in
  `$XDG_RUNTIME_DIR/sherlockos-next-mode` and ends the compositor; the script starts it again in
  that mode, in the same logind session, without a password. The windows of the mode left are
  closed: the « Mode jeu » entry says so first when windows are open. The login screen's
  « Mode jeu » starts `sherlockos-game` directly.

**Steam stays the engine, never seen.**

- The Games interface starts the client as `steam -silent -cef-disable-gpu` (or its Flatpak).
  The compositor never maps a window of Steam (`steam` and `steamwebhelper`, by X11 class or
  Wayland app id), in either mode, unless `$XDG_RUNTIME_DIR/sherlockos-steam-signin` exists: the
  Games interface creates it while no account is signed in (no `AutoLoginUser` with a
  `MostRecent` entry in `loginusers.vdf`), and Steam's sign-in window (password, Steam Guard, QR
  code) then shows once, centered inside our frame. The file goes once an account is signed in.
- **The library** is read from Steam's files: `libraryfolders.vdf`, an `appmanifest_<appid>.acf`
  per installed game (state, size, bytes downloaded), the games owned but not installed from
  `localconfig.vdf` (the apps of the account) with their names and types from
  `appcache/appinfo.vdf` (Valve's binary KeyValues, versions 28 and 29, read within bounds),
  the covers from `appcache/librarycache`. Each library's free space comes from `statvfs`.
- **Installing without Steam's dialog** (replaced on 2026-12-05, issue #862: see the amendment
  below): the interface writes a minimal
  `appmanifest_<appid>.acf` (`StateFlags` 1026, update required, its `installdir` and the chosen
  library) in the library the user chose, then starts the client again (`steam -shutdown`, then
  the silent start): the client takes the manifest as a game to update and downloads it there.
  The interface shows the size against the library's free space before, then the progress, the
  speed and the time left from the manifest's `BytesDownloaded` and `BytesToDownload`. This is
  the method the community uses for games the client must find again; it is not a contract of
  Valve's, and it has not been tried on the reference laptop yet (unreachable while the lot was
  written): if the client ignores the manifest, the interface falls back on
  `steam://install/<appid>`, whose dialog the compositor then shows inside our frame, like the
  sign-in.
- **The queue is ours** (for installs, replaced by Steam's own queue on 2026-12-05, issue #862):
  one download at a time in Steam, the next manifest written when the
  previous game is installed. « Pause » stops the client (`steam -shutdown`), which keeps the
  download's state in its manifest; « Reprendre » starts it again. Pausing therefore pauses the
  whole client, never one game while another downloads.
- **Removing, moving**: with the client stopped, the game's folder (`common/<installdir>`),
  its manifest and its partial download go, or move to another library (a rename on the same
  file system, a copy shown with its progress then the removal otherwise). Its Proton prefix
  (`compatdata/<appid>`) and its shader cache stay. **Verifying**: `steam://validate/<appid>`,
  which needs no confirmation; its window is hidden like the others and the manifest's state
  says when it ends. **Starting**: `steam://rungameid/<appid>` (ADR 0044).
- The client's remote debugging port (Decky Loader's way) is not used: it would hand the Steam
  account to any program of the user.

**Every game on the dedicated card.** A game inherits the environment of the client that starts
it, so in the game mode the client itself starts with the offload variables of the dedicated
card, and `-cef-disable-gpu` keeps its invisible web views off the card. The card is read from
`/sys/class/drm` as ADR 0018 does: a card bound to `nvidia` that does not drive the screen gives
`__NV_PRIME_RENDER_OFFLOAD=1 __VK_LAYER_NV_optimus=NVIDIA_only
__GLX_VENDOR_LIBRARY_NAME=nvidia`; another card that does not drive the screen gives
`DRI_PRIME=1`; a machine with one card gets nothing. A game's own launch options are never
changed. While a game runs (`RunningAppID` in Steam's `registry.vdf`), the interface sets the
power profile to performance (power-profiles-daemon), pauses the running containers (Docker's
API) and Sherlock's sandboxes, and puts each back as it found it when the game ends.

**Proton per game.** The tools offered are Valve's (`steamapps/common/Proton*`) and those of
`compatibilitytools.d` (GE-Proton when present). The choice is written, with the client stopped,
in `config.vdf`'s `CompatToolMapping` as the client writes it. « Réparer » renames
`compatdata/<appid>` to `compatdata/<appid>.sherlockos-<date>` (never removed by us) and Proton
makes a new prefix at the next start; Steam Cloud brings the cloud saves back.

**The Documents of every prefix are the user's.** Before a game starts and after it is
installed, `compatdata/<appid>/pfx/drive_c/users/steamuser/Documents` becomes a link to the
user's documents folder (`XDG_DOCUMENTS_DIR`). What the prefix already held moves into it first,
entry by entry: a folder merges into the folder of the same name, a file that would replace a
different one is kept beside it as `<name> (<appid>)`. Nothing is removed; the empty folder is
replaced by the link only once everything moved. Steam Cloud follows paths inside the prefix,
which resolve through the link.

**On the desktop, the dedicated card on demand.** `sherlockos-gpu-run <program> [arguments]`
starts a program with the same offload variables (like `prime-run`), and the Applications view
and the dock offer « Lancer avec la carte graphique dédiée » when the machine has such a card. An
entry with `PrefersNonDefaultGPU=true` starts that way by itself.

**Amended on 2026-12-04 (lot J-26): every launcher is a source.** Steam is the first source of
games, not the only one to come (Epic and GOG through Heroic, Battle.net and Star Citizen
through Lutris, Minecraft through Prism Launcher, a game added by hand). The `games` crate
therefore puts each launcher behind one `Source` trait (`games::source`): its games (installed,
and those of the account when it knows them), their art, a download's progress, the game
running, how to launch one, its log, and the changes it supports (install, remove, move,
verify, pause, compatibility tool, prefix repaired), each declared in its `Capabilities`. A
game's id starts with its source's key, as ADR 0044 named them (`steam:<appid>`,
`lutris:<slug>`, `heroic:<runner>:<appName>`), and each source checks the rest. The Games
interface and Sherlock's games server talk to the trait only; the sources are discovered at
run time, one module each. Steam implements all of it; Lutris and Heroic list and launch.

**Amended on 2026-12-04 (the author's decision, lot J-32): integrate, never restrict.** The game
mode is a better way to reach the games, never a gate in front of them.

1. **The launchers stay usable as they are**, in the game mode too: a « Lanceurs » shelf on the
   home (Modrinth App, Prism Launcher, Heroic, Lutris, RSI Launcher, and Steam's own interface).
   Opening one shows the real launcher full screen inside our frame, the Quick Access menu still
   reachable, the left stick driving a virtual pointer.
2. **Our library is a shortcut, not a gate.** We read what the launchers create (a Modrinth App
   profile becomes an entry of the library, with its cover); every game has « Jouer » (direct,
   the launcher hidden) and « Ouvrir dans <lanceur> »; each source has a setting « Lancer via le
   lanceur ».
3. **We never change a launcher's data**: its profiles, mods and accounts stay its own. (Steam's
   files that this record already changes for installs, moves and Proton are the exception it
   describes; nothing more.)
4. **On the desktop**, a setting « Afficher les jeux et lanceurs sur le Bureau », off by default:
   the two environments stay separate unless the user asks.
5. **Hiding a launcher's windows applies only to a direct « Jouer »**, never when the user opens
   the launcher himself.

Visually: one artwork for every source (SteamGridDB when the source has none), a small badge of
the source on each cover, our own launch screen (the blurred art, the logo, the state read from
the launcher's logs), and what a launcher needs from the user (a sign-in, a choice) shown as a
card in our frame, with our header and the controller's hints.

Calendar: (1), (2), (4) and (5) for Steam in beta 3 where they cost little; the other sources,
SteamGridDB and the launch screen in beta 4.

**Amended on 2026-12-05 (lot Q-214, issue #865): Steam's questions show.** Hiding every window of
Steam hid its questions too (licence, launch choice, cloud conflict, product key, going offline,
its update): a launch or an install then waited for a click nobody could give. In the game mode,
a window of Steam that asks something shows in front of the Games interface, with the keyboard,
which goes back to the interface when it closes; Steam's library, friends list, special offers
and notification toasts stay hidden. The compositor tells them apart by what it sees: the type
and the parent of a dialog, otherwise the title (`docs/compositor.md`). On the desktop, a Steam
the user started shows as it is; only the client the Games interface started, whose process
carries `SHERLOCKOS_STEAM_BACKGROUND=1`, follows the game mode's rule.
**Amended on 2026-12-05 (lot Q-212, issue #862): a game is installed by Steam's own dialog.** The
written manifest failed on the reference laptop: with it present, every start of the client died
4 to 7 s in (a segfault in `steamclient.so`, after « missing required app » for the
compatibility tools of the Windows game), and nothing downloaded. The fallback this record named
becomes the only way:

- « Installer » hands the running client `steam://install/<appid>`, as `steam://rungameid/`
  starts a game; a client not running is started silent with it. No sheet of ours chooses the
  library first: Steam's dialog does (library, size, free space, « Installer »).
- That dialog is a window of Steam titled `Install`: it is one of Steam's questions, which show
  in front of the Games interface since the amendment of lot Q-214 above, while Steam's main
  window, opened with it on the reference laptop, stays hidden. No mark is created for it.
- Steam writes the game's manifest itself, installs what the game needs first (Proton, the
  runtime) and queues the downloads: « Téléchargements » reads the progress from that manifest as
  before. The interface keeps an install asked while another change runs, or while the downloads
  are paused, until it is free; it no longer waits for a download to end.
- No manifest is written by us any more (`ops::queue_install` and `steam::install_manifest` are
  gone); removing, moving, pausing and Proton keep their way until issue #864.

**Amended on 2026-12-06 (lot Q-225, issue #897): Steam's install dialog is answered unseen.** The
player confirms in a sheet of ours (the size, the free space, the library); the Games interface
then writes a request (`$XDG_RUNTIME_DIR/sherlockos-steam-install`, the game's appid) and hands
Steam `steam://install/<appid>`. The compositor keeps the dialog titled `Install` that comes
within 20 s out of the space and presses its default button with Return (XTEST, on its own
connection to XWayland). One request accepts one dialog; a dialog opened from Steam's own
interface shows as before. Steam's dialog still shows, with a sentence of ours, when it does not
close within 6 s and when the choice is Steam's to make (several libraries, not enough space).

**Amended on 2026-12-06 (lot Q-228, issue #913): a click, found in what Steam draws.** On Steam's
real client, Return confirms nothing (no button of the dialog has the focus), and while Steam's
library window exists the dialog is drawn inside it, hidden, with no window of its own. The
compositor now reads the image of Steam's mapped windows, finds the dialog's primary button by
its colours and shape (whatever its language or place), and clicks it with the X server's pointer
(XTEST), then checks it is gone; the same answers « Resume » on a paused game's page
(`resume <appid>`). Not done within 40 s, the window that holds it shows in front, the library as
if the player had opened Steam; B in the Games interface hides it again. `sherlockos-steam-shown`
is now followed while Steam runs, so « Ouvrir dans Steam » shows a library already open.

**Amended on 2026-12-09 (lot G-08): Star Citizen through the LUG's way, not Lutris.** The Star
Citizen Linux Users Group supports its own install only (its Wine runner, Easy Anti-Cheat
refusing plain Wine past 10.1) and calls Lutris a third party. Star Citizen is therefore a source
of its own, `rsi:star-citizen`, whose helper `sherlockos-star-citizen` makes the LUG Helper's
prefix with every download checked, and whose « Jouer » opens the RSI Launcher, where the player
signs in and starts the game. Listed only once installed or installing; the RSI Launcher is on
« Lanceurs » and installs itself the first time (`docs/games.md`).

**Amended on 2026-12-14 (lot D-74): a launcher opened on the desktop has its icon while it is
open.** The author opened Heroic on the desktop and saw its window in the dock under a wrong,
generic name and icon, which he could not pin. Hiding the windows of a launcher the user opened
himself left him no way back to it from the dock, which the amendment of lot J-32 (« integrate,
never restrict ») already ruled out for the game mode. On the desktop, a window of Steam, Lutris,
Heroic or Prism Launcher (`mime_apps::games::is_launcher`) now has its icon while it is open,
whatever « Afficher les jeux et lanceurs sur le Bureau » says, under its own entry, found by the
dock's identification of windows (`docs/dock.md`, "The application of a window"). The setting
still decides what the Applications view, the launcher's search and the pinned list show: a
pinned launcher stays hidden while it is off (issue #944), so « Garder dans le Dock » is offered
for a launcher only while it is on. The games' own windows (their entries, Proton's
`steam_app_<id>`, the Windows launchers on Proton) keep the rule of this record. Steam's client
started by the Games interface is hidden by the compositor as before, and `steamwebhelper` never
has an icon.

## Consequences

- J-20 is this record. J-21: the `games` crate's reading of Steam (KeyValues, binary
  `appinfo.vdf`, libraries, manifests, covers, Proton tools). J-22: the desktop's side (hidden
  launchers, « Mode jeu », `sherlockos-gpu-run` and the dedicated card action). J-23: the
  `sherlockos-game` session, `sherlockos-mode`, the login screen's « Mode jeu », the compositor
  hiding Steam. J-24: the Games interface (library, install, queue, Proton, Documents). J-25:
  the game's surroundings (power profile, containers, sandboxes).
- The Games interface needs Steam's client installed (the Game module, ADR 0060); without it,
  it says how to add the module.
- Pausing a download pauses all of them; a Steam restart (about ten seconds) comes with each
  install started, each pause and each Proton choice.
- Since lot J-26, `sherlockd`'s games server reads the games through the crate's sources: the
  same files are read once, by the same code.
- A game launched from Heroic or Lutris is shown and started (ADR 0044's URLs) but neither
  installed nor removed from our interface.

- Since the amendment of lot J-32, Steam's windows are hidden only while a game is started from
  our « Jouer »; the « Lanceurs » shelf shows Steam's own interface when the user opens it.

## What would make us reconsider

- ~~The client ignores a written manifest on the reference laptop~~: it happened worse (the
  client crashed), and installs go through Steam's dialog since 2026-12-05 (issue #862).
- Valve gives the client an interface for downloads (a D-Bus service, a documented URL).
- gamescope stable on NVIDIA (ADR 0007): the game mode could run in it.
- The loss of open windows when switching is felt too often: the compositor would then hide the
  desktop's windows instead of closing them.
