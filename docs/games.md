# Games: Steam behind our interface

The game mode (ADR 0062) shows Steam's library in our own interface, with Steam's client running
without a window behind it. The `games` crate (`desktop/games`) is the part that reads and
changes Steam's files; the interface itself is lot J-24.

## What is read

| File | What it gives |
| --- | --- |
| `~/.local/share/Steam`, `~/.steam/steam`, the Flatpak's `~/.var/app/com.valvesoftware.Steam/.local/share/Steam` | The client, native first |
| `steamapps/libraryfolders.vdf` | The libraries (16 at most), their labels; each library's free space from `statvfs` |
| `steamapps/appmanifest_<appid>.acf` | An installed game: its folder, `StateFlags`, size, the bytes of its download |
| `logs/content_log.txt`, `steamapps/downloading/<appid>` | A download as it runs now (issue #913): the client's lines per app, followed from where they were last read, and the bytes really written in the download's folder |
| `config/loginusers.vdf` | The account signed in last, and whether it signs in by itself |
| `userdata/<account>/config/localconfig.vdf`, `userdata/<account>/7/remote/sharedconfig.vdf`, `appcache/librarycache` | The apps the account has a trace of: its games not installed (see below: not its licences) |
| `appcache/appinfo.vdf` | Binary KeyValues, versions 27 to 29: the name, type, install folder, size and systems (`common/oslist`) of those apps, decoded only for them |
| `logs/bootstrap_log.txt` | The end of the updater's log (16 KiB), while the sign-in window is awaited: whether the client updates itself, and how far |
| `appcache/librarycache` | The covers (`library_600x900`, or `library_capsule` (300 × 450) where the client of 2026 keeps only that one), heroes, headers and logos, in the flat layout (`<appid>_library_600x900.jpg`) and the newer folders (`<appid>/…`, `<appid>/<checksum>/…`) |
| `~/.steam/registry.vdf` | `RunningAppID`: the game running now, when the client wrote it. The game's `reaper` process (`SteamLaunch AppId=<appid>`) decides: a client started by the Games interface did not write it during a whole game (issue #866) |
| `steamapps/common/Proton*`, `compatibilitytools.d/*/compatibilitytool.vdf` | The Proton versions: Valve's (`proton_experimental`, `proton_9`…) and the others (GE-Proton) |
| `config/config.vdf` | `CompatToolMapping`: the version chosen per game, `0` for the default |
| `logs/gameprocess_log.txt`, `logs/gameprocess_log.previous.txt` | A game's last start (`Source::last_launch`, lot J-41): the end of each (512 KiB), never through a link. A start goes from the first process the client tracks for the game (`AppID 620 adding PID 4242 as a tracked process`) to the last one it lets go (`AppID 620 no longer tracking PID 4242, exit code 0`): when it started on the machine's clock, how long it ran, the first exit code that was not 0. A line `Client version` (a new client) leaves a start under way without an end |

Every text file is read within 32 MiB, KeyValues within 32 levels and 200 000 entries; an app of
`appinfo.vdf` beyond 64 MiB stops the reading. A manifest whose `installdir` is a path is left out.

A game's state comes from its `StateFlags`: installed, downloading, paused, waiting (an update
required, not started), verifying, uninstalling, damaged (files missing or corrupt).
The progress is `BytesDownloaded` and `BytesStaged` against `BytesToDownload` and `BytesToStage`.
The client rewrites a manifest only now and then: a download running for minutes can still say
`StateFlags 1026` (waiting) and `BytesDownloaded 0`, and the interface's stall test (no byte for
3 minutes) then said « Bloqué » (issue #913). So `steam::live` corrects it with what the client
writes as it goes:
- `logs/content_log.txt`, followed incrementally (the last 8 MiB at first, 8 MiB at most per look,
  read again when the file is new or shorter). Per app, the last `state changed`, `update
  canceled` or `scheduler finished` line says whether the update runs, and the last `update
  started` line gives its totals. The log counts only if it was written in the last 5 minutes.
- The bytes really written under `steamapps/downloading/<appid>` (`st_blocks`: the client writes
  into sparse files of their final size). The walk is bounded (100 000 entries, depth 32, no
  links); a folder of more than 2 000 entries is measured again only every 10 s.
A manifest waiting or paused while a fresh log says the update runs reads as downloading. With no
totals in the manifest, they come from `update started`. The bytes done are the larger of the
manifest's and the folder's share of the bytes to stage. Test: `steam::live::tests::
the_laptops_download_replayed_runs_and_moves_every_minute` replays the reference laptop's real
download, a rate line a minute, from its start to « Fully Installed ».

The size of a game not installed is the sum of its public depots in `appinfo.vdf`: those for
Linux when it has some, for Windows otherwise, in English or for every language, without the
depots of a DLC. It is shown as « environ ».

**The library is a guess, not the licences.** The client keeps what the account owns on Valve's
servers; on disk there are only traces: the apps of `localconfig.vdf` and `sharedconfig.vdf`
(started, configured) and the covers of `appcache/librarycache`, kept when `appinfo.vdf` says
they are games. An owned game this client never showed nor started can be missing from the
list until it does, and a game it showed without the account owning it can be listed (not
seen on a machine). Reading the licences would mean talking to Valve's servers or decoding the client's private caches: not done.

**Proton or native** (issue #876) comes from the game's systems in `appinfo.vdf`
(`common/oslist`, `windows`, `windows,linux`…): a game with `linux` runs natively unless a Proton
version is chosen for it in `config.vdf` (its own entry: the default, `0`, is only for games
without Linux), any other runs with Proton, before its first start too. A game `appinfo.vdf` does
not describe is told by its prefix, `compatdata/<appid>/pfx`, which Proton makes at the first
start.

## How a game is installed (issue #862)

Through Steam itself, never a file of ours: « Installer » hands the running client
`steam://install/<appid>` (`steam steam://install/<appid>`, the way `steam://rungameid/` starts a
game; a client not running is started silent with it). Steam opens its own install dialog: the
library, the size, the free space, « Installer ». That dialog, titled `Install`, is one of
Steam's questions: the compositor shows it in front of the interface with the keyboard, while
Steam's main window, opened with it, stays hidden (`docs/compositor.md`, issue #865). Once the
user confirms, Steam writes
the game's manifest, installs what the game needs first (Proton, the Steam Linux Runtime, for a
Windows game) and downloads; « Téléchargements » follows the download from that manifest. An
install asked while another change is under way waits in the
interface's queue (« En attente », « Annuler ») and is handed to Steam once it is free; Steam
queues the downloads themselves.

**Our sheet first, Steam's dialog unseen (issue #897, `app/install.rs`).** « Installer » opens a
sheet of ours: « Installer <jeu> ? », the size to download, each library with its free space (and
« Espace insuffisant… » when the game does not fit), and what comes next. Three cases
(`install_choice`):

- One library with room (or the size not known): « Installer ». Just before Steam is asked, the
  interface writes `ask <appid>` in `$XDG_RUNTIME_DIR/sherlockos-steam-install`; the compositor
  then presses Steam's « Install » without showing it, found in what Steam draws
  (`docs/compositor.md`), and writes `accepted <appid>`, `shown <appid>` (Steam's window shown to
  the player as a last resort) or `missed <appid>` (no window of Steam came). The interface reads
  that line every second. A button pressed is trusted once Steam's manifests show the download
  (within 20 s): « Installation lancée. Elle apparaît dans Téléchargements. », else « Steam n'a
  pas lancé le téléchargement. Ouvre le jeu dans Steam pour voir pourquoi. ». Shown: « Steam
  demande une confirmation. Termine l'installation dans sa fenêtre. ». Missed, or no answer after
  65 s: « Steam n'a pas répondu. Réessaie dans un instant. ». The file is removed once said.
- Several libraries (or none read): « Continuer dans Steam », and Steam's dialog shows to choose
  the library (`steam://install` cannot name one).
- One library without room: the same, Steam's dialog shows so that another place can be chosen.

**« Reprendre » (issue #913).** A download Steam paused (its manifest's `UpdatePaused`, e.g. after
« Corrupt update files »; or suspended, the player's « Pause » in Steam among others: the manifest
still says 1026, waiting, and only the content log says `update canceled : … (Suspended)`, until a
line says the update runs again or leaves the schedule, `steam::live::held`) or left in `steamapps/downloading` without its manifest (a folder
`<appid>` or `state_<appid>_<depot>.patch`: Steam lost the manifest, the game would read as not
installed) is a paused download: the downloads page says « En pause » and the game's page offers
« Reprendre » (`Target::ResumeIn`) and « Annuler », not « Installer ». « Reprendre » writes
`resume <appid>` in the same file, then hands Steam `steam://nav/games/details/<appid>`, without
the file of Steam shown: the compositor presses « Resume » on the hidden page (and the install
dialog it may open). What is said follows the same answers; the download is trusted once Steam's
manifest is no longer paused (« Téléchargement repris. Il avance dans Téléchargements. »), and
shown, « Steam est ouvert sur la page du jeu : reprends le téléchargement dans sa fenêtre. B pour
revenir. ». Downloads paused by the interface itself (Steam stopped) keep their « Reprendre »,
which starts Steam again.

**Back from Steam.** While `$XDG_RUNTIME_DIR/sherlockos-steam-shown` is there (« Ouvrir dans
Steam », « Lanceurs », or Steam's library shown by the compositor as a last resort) and the
interface is not in front, B on the controller removes it: the compositor hides Steam's windows
again and the interface is back.

Tests: `app::tests::installer_opens_our_sheet_before_steam` (the sheet, the queue, B) and
`an_install_confirmed_in_our_sheet_is_asked_for_unseen` (the request written only with one
library and room, each answer said, the late one); `captures::captures_of_the_install_sheet`
(`games-install-sheet-<one|two>-<theme>-<1080p|720p>`, no text cut).

A manifest written by hand (`StateFlags` 1026, what the interface did before) made the client
crash at every start, 4 to 7 s in, without downloading anything: the game was a Windows game and
the client found the compatibility tools missing while reconfiguring it.

## What is changed

Always with the client stopped (`steam -shutdown`, then waiting for `~/.steam/steam.pid` to
name no process; a client still there after 40 s, or hung, is ended, see below), and the client
started again after (`steam -silent -cef-disable-gpu`, never with a graphics card's variables:
those go to each game in its launch options, « The graphics card of a game » below):

- **remove** is no longer one of them (issue #864, lot J-42): the client is handed
  `steam://uninstall/<appid>`, asks in its own window (shown in our frame as Steam's questions
  are) and removes the game itself, running on; a running game and the other downloads go on.
  `ops::uninstall` (the game's folder, its partial download and its manifest) stays for tests;
- **move**: a rename on the same file system, a copy then the removal otherwise, the manifest
  last;
- **Proton**: `CompatToolMapping/<appid>` written as the client writes it (`name`, `config`,
  `priority` 250), or removed for Steam's default;
- **repair**: `compatdata/<appid>` renamed `<appid>.sherlockos-<date>`, never removed here.

Every file is written to a temporary file then renamed over the old one.

## The prefix's Documents

Before a game starts, `compatdata/<appid>/pfx/drive_c/users/steamuser/Documents` becomes a link
to the user's documents folder (`XDG_DOCUMENTS_DIR`). What the prefix held moves first: a folder
merges into the one of the same name, a file identical to the user's goes, a different one is kept
beside it as `<name> (<appid>).<ext>`. The folder is replaced by the link only once empty. Les
Sims 4 then keeps its saves and mods in `~/Documents/Electronic Arts/Les Sims 4`.

## NTSYNC: Windows' synchronization in the kernel (lot K-02)

Windows programs wait on events, mutexes and semaphores all the time; a game does it thousands of
times a second. Wine long did it through its server process, then through `esync` (eventfd) and
`fsync` (futexes), which only approach Windows' rules. Linux 6.14 made the kernel's NTSYNC driver
usable (`/dev/ntsync`, `CONFIG_NTSYNC`): the same objects, with Windows' rules, in the kernel.

| Who | Uses `/dev/ntsync` | Source |
| --- | --- | --- |
| Wine 11.0 and later | Whenever the device is there, no variable: « The NTSync Linux kernel module is used when available » | Wine 11.0's announcement; `server/inproc_sync.c` |
| Valve's Proton 11 (Steam) | By default, before fsync; `PROTON_NO_NTSYNC=1` turns it off | `ValveSoftware/wine`, branch `proton_11.0`, `server/inproc_sync.c` (its changelog does not say it) |
| GE-Proton 10-10 and later (umu, Heroic, our Windows launchers, Star Citizen) | By default « if kernel supports it »; its `proton` script sets `WINENTSYNC=1` unless `PROTON_NO_NTSYNC` is set | GE-Proton10-10's release notes |
| Valve's Proton 10 and earlier, GE-Proton before 10-10 | No (10-9: only with `PROTON_USE_NTSYNC=1`) | The same |

What SherlockOS had to do: **load the module**. Arch builds it as a module (`CONFIG_NTSYNC=m`, in
`linux` 7.3 and `linux-lts` 6.18 alike), and nothing loads it by itself: the driver takes a dynamic
minor and has no `devname:` alias, so neither udev nor systemd's static device nodes know it, and
systemd ships no rule for it. Without it, `/dev/ntsync` was never there and every Proton fell back
to fsync. Once loaded, the driver makes the device `0666` itself: no udev rule, no group.

- `sherlockos-base` brings `/usr/lib/modules-load.d/sherlockos-ntsync.conf` (`ntsync`), read by
  `systemd-modules-load` at each start. In the base, not the module Gaming: a Wine program outside
  it (Bottles, a Flatpak's Wine) takes it too. A system updated has it from its next start.
  `/etc/modules-load.d/sherlockos-ntsync.conf`, empty, turns it off.
- Steam's Proton runs in the Steam Linux Runtime's container (pressure-vessel), which shares the
  host's `/dev`; umu runs GE-Proton in the same container. A Flatpak sees the device only with
  `--device=all`: Heroic's Flatpak (lot G-11) was not checked.
- « Rendre compatible »'s `options:no-sync` (« Désactiver la synchronisation optimisée », after a
  crash, lot J-30) writes `PROTON_NO_NTSYNC=1` before `PROTON_NO_ESYNC=1 PROTON_NO_FSYNC=1`: with
  NTSYNC first, the two others alone no longer changed anything.
- To see it: `ls -l /dev/ntsync` (`crw-rw-rw-`), `lsmod | grep ntsync`; Proton 11 writes
  `ntsync: up and running.` in a game's `PROTON_LOG`.
- The boot marker (`docs/image.md`) checks that `/dev/ntsync` is a character device in mode
  `666` and that a user other than root (`nobody`) opens it, with each kernel. The gain in a game
  is not measured by the CI; it is for J-17, on the author's machine.

## The sources of games (lot J-26)

The Games interface and Sherlock's games server never read a launcher's files themselves: they
talk to the `Source` trait of `games::source`, one implementation per launcher, each in its own
module. `source::discover` returns the sources installed for the session when it is called, so
a launcher installed later shows at the next reading.

| Source | Module | Ids | What it can do |
| --- | --- | --- | --- |
| Steam | `source/steam.rs` | `steam:<appid>` | Everything below: the account's games, install, remove, move, verify, Proton per game, repair a prefix, launch, Proton's log |
| Lutris | `source/lutris.rs` | `lutris:<slug>` | Its installed games (`lutris --list-games --installed --json`), launch |
| Heroic | `source/heroic.rs` | `heroic:legendary:<appName>`, `heroic:gog:<appName>`, `heroic:nile:<appName>` | Its installed games (Epic through Legendary, GOG, Amazon through Nile), play time, covers from its cache, launch through Heroic, the game running; Heroic installed by `sherlockos-heroic` (lot G-11, below) |
| Prism Launcher | `source/prism.rs` | `prism:<instance>` | Its Minecraft instances, last launch and play time, launch, the game running, its end |
| RSI Launcher | `source/rsi.rs` | `rsi:star-citizen` | Star Citizen: its install by `sherlockos-star-citizen` and its progress, the launcher, the game running (lot G-08, below) |
| EA app | `source/wine.rs`, `source/wine/ea.rs` | `ea:<game>` | The EA app installed by `sherlockos-ea-app` on GE-Proton and its progress, its installed games, launch, the game running, its end (lot G-16, below) |
| Ubisoft Connect | `source/wine.rs`, `source/wine/ubisoft.rs` | `ubisoft:<game>-<id>` | Ubisoft Connect installed by `sherlockos-ubisoft-connect`, its installed games from the prefix's registry, launch by `uplay://launch/<id>/0`, the game running, its end (lot G-17, below) |
| Battle.net | `source/wine.rs`, `source/wine/battlenet.rs` | `battlenet:<uid>` | Battle.net installed by `sherlockos-battlenet`, its installed games from its agent's `product.db`, launch by `--exec="launch <code>"`, the game running, its end (lot G-18, below) |
| Rockstar Games Launcher | `source/wine.rs`, `source/wine/rockstar.rs` | `rockstar:<title>` | The launcher installed by `sherlockos-rockstar`, its installed games from the prefix's registry, launch by `-launchTitleInFolder`, the game running, its end (lot G-19, below) |
| Added by hand | `source/manual.rs` | `manual:<slug>` | The programs the user added: launch through umu and GE-Proton for Windows, as they are for Linux, the game running, play time, its log (lot G-10, below) |
| Installed as applications | `source/applications.rs` | `app:<desktop id>` | The desktop entries of the session whose categories say it is a game (`Game`, `ActionGame`…), from Arch's packages or Flathub, which the Applications view leaves to the game mode: not the launchers nor their games' shortcuts, not hidden ones nor SherlockOS's own. Launch as the entry says, play time counted by the interface, « Ouvrir dans Supplies » opens the store at its sheet, where it is removed (lot ST-09). A source only when one is installed; the folders are `XDG_DATA_DIRS`' (`Places::data_dirs`) |

A game's `Id` starts with its source's key, as ADR 0044 named them; `Id::parse` asks the source
whether the rest is one of its names (`steam`: 1 to 10 digits; `lutris`: `[a-z0-9-]`, not
starting with `-`; `heroic`: `legendary` or `gog`, then `[A-Za-z0-9_-]`, or `nile`, then the same and `.`
(Amazon's `amzn1.adg.product.<uuid>`), starting with a letter or a digit, never `..`; `prism`: 1
to 100 bytes of letters, digits, spaces and `_-.()+`, not starting with `-`, `.` or a space;
`rsi`: `star-citizen` only; `manual`: `[a-z0-9-]`, 1 to 64, `-` neither first nor last; `app`:
`[A-Za-z0-9._-]`, 1 to 255, starting with neither `-` nor `.`; `ea`,
`ubisoft`, `battlenet`, `rockstar` and the other Windows launchers on Proton: `[a-z0-9._-]`, 1 to 64, starting with a letter or a
digit, never `..`), so that
no id reaches a launcher as an option, a path or another kind of URL.

`Capabilities` says what a source does; the interface offers only those actions for a game, and
every other method answers `Error::Unsupported`. `Source::launch` returns the program and its
arguments (`steam://rungameid/…`, `lutris:rungame/…`, `heroic://launch?…`, `--launch <instance>`,
through `flatpak run` for a Flatpak): the caller spawns it with the environment it chooses (the games
server empties it and adds the compositor's activation token).

### Adding a source of games

1. A module `desktop/games/src/source/<name>.rs` with its key (`pub const KEY`), a `valid`
   function for the names after the key (short, no `/`, no leading `-`, no `&` or `?`), and a
   type that implements `Source`: `games`, `launch` and `capabilities` at least.
2. Its `find(places)`, which returns it only when its files or its program are there (native,
   then Flatpak through `Places::flatpak`), and a line in `discover` and in `Id::parse`.
3. Its files read within bounds (a size, a count), never through a link where the user's
   folders are concerned; what it prints or writes is data, never a command.
4. Tests on a temporary home: its listing, its ids, the hostile names it leaves out.

Planned next, each as a module: installs and removals of Heroic's games from our interface. The
EA app, Ubisoft Connect, Battle.net and the Rockstar Games Launcher are Windows launchers on
Proton since lots G-16 to G-19. A game added by hand has its source since lot G-10, Star Citizen its own
since lot G-08: the Star Citizen Linux Users Group's way is not Lutris' (below).

### Prism Launcher (lot G-09)

Each Minecraft instance of Prism Launcher is a game, named `prism:<instance>` after its folder.

- **Where**: natively when `prismlauncher` is in the search path, its data in
  `~/.local/share/PrismLauncher` (found without it too: Prism makes it at its first start, and
  « Lanceurs » opens it); else the Flatpak `org.prismlauncher.PrismLauncher` once it ran, its
  data in `~/.var/app/org.prismlauncher.PrismLauncher/data/PrismLauncher`. When both are there,
  the native one is chosen if its data folder exists.
- **The instances**: `InstanceDir` of `prismlauncher.cfg` (relative to the data folder or
  absolute, `instances` by default). Each folder with an `instance.cfg` of type `OneSix` is
  listed (1000 at most, its `.cfg` read up to 64 KiB, never through a link): its `name` (its
  folder's when empty), `lastLaunchTime` (milliseconds since 1970) as the last launch,
  `totalTimePlayed` (seconds) as the time played. A folder without `instance.cfg` (Prism's
  `_LAUNCHER_TEMP`) or whose name is not a valid id (starting with `.` or `-`, holding `/`, `&`
  or `:`) is left out. A new instance changes `Source::stamp`, so it shows at once.
- **Minecraft and its loader**: `mmc-pack.json` (up to 1 MiB) gives `net.minecraft`'s version and
  the loader: Forge, NeoForge, Fabric, Quilt or LiteLoader. Sherlock's `lister_jeux` adds them as
  `minecraft` and `chargeur`; the Games interface does not show them yet.
- **Launch**: `prismlauncher --launch <instance>` (`flatpak run org.prismlauncher.PrismLauncher
  --launch <instance>`), the id as one argument, never through a shell. Prism signs the account
  in and downloads what is missing, then starts Minecraft Java natively: no Proton, and
  `Details::runtime` is `Native`.
- **The game running**: a Java process (`comm` starting with `java`) of the user whose working
  folder is inside an instance's folder: Prism starts Minecraft in the instance's game folder.
  While Prism (`prismlauncher`) runs without it, the launch screen says that the launcher starts
  (`Starting::Launcher`). Quitting the game sends SIGTERM to that Java.
- **Not done here**: covers (Prism's icons are small squares; SteamGridDB will give them), the
  instance's size, its logs, and creating, changing or removing instances, mods or accounts,
  which stay in Prism. Prism's own window is a launcher's for the dock; Minecraft's window
  class was not checked, so it is not.

## Star Citizen and the RSI Launcher (lot G-08)

Star Citizen is played through Cloud Imperium's RSI Launcher, a Windows program. Every game of
SherlockOS runs on Proton, and so does this one: GE-Proton through umu (umu-launcher, Arch's
[multilib]), with the settings the Star Citizen Linux Users Group (LUG,
https://wiki.starcitizen-lug.org) gives for it, `GAMEID=umu-starcitizen` (umu's fixes for the
game) and `PROTONPATH=GE-Proton` (the latest GE-Proton; 11-11 and later pass Easy Anti-Cheat,
whose « Violation 8 » came with 11-7). The LUG's own way, its LUG Helper with its Wine runner
`lug-wine`, is the one it supports; umu with GE-Proton is « third party » there. What the LUG
Helper puts in the prefix is kept: winetricks' `arial tahoma powershell win11` (not DXVK:
Proton has its own), then RSI's installer silently (`/S`); a launch script `sc-launch.sh` starts
the launcher with NVIDIA's and Mesa's shader caches kept in the prefix. Steam is advised
against (EAC errors).

- **`sherlockos-star-citizen`** (`distro/packages/sherlockos/gaming`, in `/usr/bin` with the
  module Gaming) installs without questions: `install`, `launch`, `open` (install when missing,
  then launch), `status`, `uninstall` (below), each with `--prefix`. The prefix is the one the LUG Helper wrote
  (`~/.config/starcitizen-lug/winedir.conf`), else `~/Games/star-citizen`, marked
  `.sherlockos-proton` from its start. A prefix of before, made with a Wine runner (the LUG
  Helper's or the first version of this helper), is moved aside to `<prefix>.wine-<date>` (never
  while its launcher runs) and made again with Proton; the game's files it holds are moved into
  the new one (a rename, same file system), so 100 GB are not downloaded again. umu downloads
  GE-Proton and Steam's runtime itself, about 1 GB the first time, GE-Proton's against the
  checksum of its release; RSI's installer, 360 MB, is checked against the SHA-512 of RSI's own
  `latest.yml`. It refuses with less than 100 GiB free where the prefix goes; the game itself,
  about 100 GB, is downloaded by the RSI Launcher once the player signed in. No root: the system
  settings come with the package. Started from the menu, the launcher's output goes to
  `sc-launch.log`: Electron under Wine cannot write to the journal's socket (« open EISDIR »).
  When the launcher runs already, the launch script starts the second one with Proton's verb
  `run` (`PROTON_VERB`), which does not wait for the first to end: it hands it the focus.
- **The system**: `vm.max_map_count = 16777216` (`/usr/lib/sysctl.d/60-sherlockos-games.conf`,
  applied at once by systemd's pacman hook). The LUG asks for 1048576 today, Arch's default;
  the higher value is what it asked before, and SteamOS goes beyond. The hard open files limit
  the LUG asks for, 524288, is systemd's default.
- **The source `rsi`** (`source/rsi.rs`) is found when the helper is installed or a prefix holds
  the RSI Launcher, and stays out when Lutris installed Star Citizen (a `star-citizen*.yml` of
  Lutris): it is Lutris' game then. « Star Citizen » is listed once the launcher is installed
  (its size: `LIVE/Data.p4k`), and while the helper installs it, with the progress it writes
  (`~/.local/share/sherlockos/games/star-citizen-install`: `running <pid> <done> <total>`, its
  process alive), and once an install failed (below). Before that, nothing is listed: the module
  never advertises a game.
- **« Lanceurs »** shows « RSI Launcher »: it runs `sherlockos-star-citizen open`, which installs
  the launcher the first time (the library shows the download) and opens it. **« Jouer »** on Star
  Citizen opens the launcher too (`launch`; brought in front when it runs already, never killed):
  the player signs in there and presses « Launch Game », as Easy Anti-Cheat and RSI's sign-in
  want. While the launcher runs without the game, the launch screen says « RSI Launcher attend
  une réponse » (`Starting::Question`), so it does not time out; the game runs while a process
  of the user is `StarCitizen.exe` (`/proc/<pid>/comm`, or the command line of Wine's loader).
  « Revenir au jeu » asks the compositor for `star-citizen` (`docs/compositor.md`).
- **In the game mode** the launcher's windows are ordinary X11 windows over the Games
  interface; Star Citizen's (`starcitizen.exe`, as Wine names it after its program) is a game for
  the compositor: it stays on the screen when it minimizes itself, as a Proton game does
  (`game_front.rs`). The dock never shows either window (`mime_apps::games`).

### A failed install, and the uninstall (lot G-08b)

- **A failed install** leaves `failed <reason>` in the same state file, in place of `running …`:
  the reason is one word, `space`, `download` (RSI's site, its `latest.yml`, the installer's
  download), `checksum`, `prepare` (`umu-run winetricks`: GE-Proton, Steam's runtime, the
  prefix), `installer` (RSI's installer ended without the launcher), `missing` (a program),
  `busy` (the launcher open while a Wine prefix had to be made again), and `other` for any other
  stop (`set -e`, the `EXIT` trap). A `running` state whose process is gone reads as
  `interrupted` (the machine turned off, the helper killed). The format grows by a line kind, not
  by fields: the interface of G-08 reads a `failed` line as no install, and an unknown
  reason reads as `other`. The next install writes over it, a success removes it.
  `status` prints the line.
- **The interface** lists Star Citizen with `Status::Failed(Fault)` (`games::source::Fault`):
  the cover says « L'installation a échoué » in amber; « Téléchargements » keeps its row under
  « En cours » with the reason in plain words, where the log is
  (`~/.local/share/sherlockos/games/star-citizen-install.log`), and « Réessayer »; its page says
  the same with « Réessayer » and « Options »; the tile « RSI Launcher » in « Lanceurs » says
  « L'installation a échoué » and installs again when chosen. « Réessayer » runs the launcher's
  helper again (`open`): the installer already downloaded and checked is kept, the prefix marked
  `.sherlockos-proton` goes on. No « Annuler » on a failed row: it would have to remove the
  prefix, which « Désinstaller » does with its question.
- **`sherlockos-star-citizen uninstall --keep-game|--all`** asks nothing: the interface asks
  first. It refuses while the RSI Launcher or Star Citizen runs, or an install is under way (its
  lock), and removes only a Wine prefix (`.sherlockos-proton`, `system.reg` or `drive_c` in it),
  never a link nor the home. `--keep-game` moves the game's folder
  (`drive_c/Program Files/Roberts Space Industries/StarCitizen`, when it holds more than the
  empty `LIVE` an install makes) to `<prefix>.keep-<date>` first, same path inside, then removes
  the prefix; the next install takes the latest kept folder back (a rename), so 100 GB are not
  downloaded again. `--all` removes the prefix with the game, then the folders of older installs
  beside it (`<prefix>.wine-*` left by the move to Proton, `<prefix>.keep-*`) and the installer
  in the cache. Both remove the state file, a failed install's too. Their lines go to the
  install's log.
- **In the interface**, « Options » › « Désinstaller » of Star Citizen (installed, or its install
  failed) opens the uninstall sheet. With game files or older folders it has two choices, both
  held: « Désinstaller » keeps the game's files and says their size, « Tout supprimer » removes
  them too, with the older installs; « Annuler » is focused. Without anything to keep, it is the
  sheet of any game. Keeping is the first choice because the game's files are what costs: hours
  of download, while the prefix and launcher come back in minutes; the usual reason to
  uninstall the launcher is a broken prefix, which keeping the game's files fixes without that
  cost. Deleting them is the explicit second choice, held like the first, never a checkbox: the
  older folders go only with it, so nothing the user did not choose is removed. The trait gives
  this to any source (`Source::leftovers`, `Source::uninstall_all`), the RSI Launcher being the
  only one to use it.

Memory: the LUG recommends zram and a swap file for 32 GB of RAM or less. Every system has
both since lot S-40 (`docs/disk.md`, ADR 0071): zram of half the memory, 8 GiB at most, then a
swap file of the memory's size, 4 to 8 GiB, on a disk with 64 GiB free. `sherlockos-star-citizen`
writes no swap settings of its own: a player who wants the LUG's `zram-size = ram` writes it in
`/etc/systemd/zram-generator.conf`, which replaces SherlockOS's `/usr/lib/systemd/zram-generator.conf`
whole (copy its `compression-algorithm = zstd` along), then restarts.

Left for later: Star Citizen's art (SteamGridDB, with the other sources), the PTU, the RSI
Launcher's tray icon, and the screen the game goes full screen on (Wine's primary screen, as for
every game through XWayland).

## Heroic: Epic, GOG and Amazon (lot G-11)

Heroic Games Launcher (open source, GPL-3.0) installs and starts the games of the Epic Games
Store (through Legendary), GOG (gogdl) and Amazon Games (Nile). Every game of SherlockOS runs on
Proton: Heroic's run on GE-Proton through umu, which Heroic supports itself.

- **How Heroic is installed**: Flathub's Flatpak `com.heroicgameslauncher.hgl`, made by Heroic's
  team, for the user, as Discord is (« Discord » above). Arch has no Heroic package; the AUR has
  three (`heroic-games-launcher`, `-bin`, `-git`), which SherlockOS does not build or ship: an
  Electron application rebuilt by us at each release costs more than Flathub's, which follows
  Heroic's releases. The Flatpak brings what Heroic needs (Legendary, gogdl, Nile, its own umu)
  and sees `~/Games/Heroic`, `~/.steam`, `/run/media`, `/mnt`. A native Heroic (the AUR's,
  `heroic` in the search path, its files in `~/.config/heroic`) is read and used the same way.
- **`sherlockos-heroic`** (`distro/packages/sherlockos/gaming`, in `/usr/bin` with the module
  Gaming): `install`, `open` (install when missing, set HoYoverse's games (below), then open
  Heroic), `status`, `fix-games`. `install` adds Flathub to the user's installation and installs
  the Flatpak (`flatpak install --user --noninteractive`), then, only while Heroic never started
  (no `config.json`): downloads the latest GE-Proton from GloriousEggroll's releases (its
  `.tar.gz`, checked against the release's `.sha512sum` of the same name), unpacks it in
  Heroic's own `tools/proton`, and writes Heroic's `config.json` with
  `defaultSettings.wineVersion` on it (`type: proton`), `disableUMU: false`
  and Heroic's own prefix folders (`~/Games/Heroic/Prefixes`, its shared prefix). Heroic reads
  that file over its defaults: every game installed afterwards runs on GE-Proton through umu.
  Without it, Heroic 2.22 downloads Proton-CachyOS at its first start and makes it the default.
  A `config.json` that exists is the user's and never changed, nor rewritten when the user
  chooses another Proton or Wine later. While it installs, it writes
  `~/.local/share/sherlockos/games/heroic-install` (`running <pid> <done> <total>`, GE-Proton's
  bytes; `0 0` while flatpak runs) and its log beside it (`heroic-install.log`).
- **GE-Proton's names**: until GE-Proton11-16 the release held `GE-Proton<N>-<M>.tar.gz` and
  `.sha512sum`; since GE-Proton11-17 it holds `GE-Proton<N>-<M>-x86_64.tar.gz` and
  `-x86_64.sha512sum`, beside their `-aarch64` siblings (lot G-15: the helper refused the new
  names, « GE-Proton's latest release is not understood », and the install stopped on a new
  machine). Both are read; the aarch64 ones are left out. The archive's folder is its name
  (`GE-Proton11-17-x86_64/proton`, read from the first block of the real archive), so Heroic's
  tools get `tools/proton/GE-Proton11-17-x86_64`, which Heroic lists as it is and which the
  helper's own `GE-Proton*` finds, ordered by version (`sort -V`) with the older names.
- **umu and GAMEID**: Heroic runs a game through umu when its Wine is a Proton and `disableUMU`
  is off (`isUmuSupported`), with `PROTONPATH` the Proton's folder; it asks umu's database for the
  game's id (`umu.openwinecomponents.org`, by store: `egs`, `gog`, `amazon`) and sets `GAMEID`
  itself, so umu's protonfixes apply. In the Flatpak, Heroic downloads its own umu.
- **HoYoverse's games** (lot G-15): Genshin Impact, Honkai: Star Rail, Zenless Zone Zero, Petit
  Planet and Honkai Impact 3rd, from Epic, start through `launcher_epic.exe` and HoYoverse's
  anti-cheat (HoYoKProtect, `mhypbase.dll`). On plain GE-Proton through umu it wants its kernel
  driver and the game exits: seen on the owner's machine on 09/12 with Petit Planet (Epic, Unity),
  `initDriver Failed: Error [4,643,0]` and, in `driverError.log`, `ZwLoadDriver ... HoYoProtect:
  c0000355`. The anti-cheat has a path for Linux, used when the game runs in Steam's
  environment: with `UMU_USE_STEAM=1` umu starts the game through Proton's `steam.exe`, as Steam
  would, and the game starts. With it, `WINE_DISABLE_VULKAN_OPWR=1` and `PROTON_USE_XALIA=0`
  (the three entries the game worked with, in its Heroic settings). `sherlockos-heroic
  fix-games`, and `open` before Heroic starts, write them in each such game's own settings
  (`GamesConfig/<appName>.json`, `enviromentOptions`, `{"key", "value"}` as Heroic writes them):
  - **Which games**: Legendary's `installed.json` (not a DLC), by its title (letters and digits
    only, in lower case: `honkai star rail`…), else, for a title not known yet, by the game's
    folder holding `launcher_epic.exe` with `HYP.exe` or `mhypbase.dll`, two levels down at most.
    The title works with the folder on a disk not mounted; the files catch a new game of
    HoYoverse's or a title that changed (`PETIT PLANET™ (Early Access)`).
  - **Only what is missing**: a variable already there, under its name or written
    `NAME=value` in Heroic's field, is kept with its value, even `UMU_USE_STEAM=0`: the user's
    choice. Nothing else of the file changes. A game without `enviromentOptions` takes Heroic's
    defaults (`config.json`): they are written first, so the game keeps them. A game Heroic has
    no settings file for gets one (`version: v0`, `explicit: true`, as Heroic writes them) with
    the environment only: Heroic takes the rest from its defaults.
  - **Only while Heroic is not running** (`pgrep -x heroic` for the user, `flatpak ps`): Heroic
    keeps the games' settings in memory and writes them back over a change made meanwhile.
    While it runs, `fix-games` says so and writes nothing; the next `open` does it. A Heroic
    started in the same instant can still win; the next `open` writes again what is missing.
  - The Games interface calls `fix-games` before it starts a Heroic game (`Source::before_launch`,
    lot G-14): best effort, 10 s at most, a failure logged and the game started all the same;
    it writes nothing while Heroic runs. **Not done here**: calling it at the session's start.
    Not verified on a machine: the other four games
    (same launcher and anti-cheat as Petit Planet).
- **« Lanceurs »** shows « Heroic (Epic, GOG, Amazon) » as long as the helper is installed: « Installer,
  puis ouvrir » while Heroic is missing, « Installation… 40 % » while the helper installs (its
  state file, its process alive), « Ouvrir tel quel » once installed (`Source::launcher_state`).
  The tile runs `sherlockos-heroic open`. The accounts (Epic, GOG, Amazon) are signed in inside
  Heroic, never in our interface.
- **The library** (`source/heroic.rs`, files as Heroic 2.22.4 writes them, checked against its
  sources): `legendaryConfig/legendary/installed.json` (Legendary's: an object by app name, its
  `title`, `install_size` in bytes, `platform`, `is_dlc`), `gog_store/installed.json`
  (`{"installed": [...]}`: `appName`, `install_size` written as `12.3 GiB`, `platform`, `is_dlc`)
  and `nile_config/nile/installed.json` (Nile's: an array of `id`, `path`, `size`), under
  `~/.config/heroic` or the Flatpak's `~/.var/app/com.heroicgameslauncher.hgl/config/heroic`. DLCs
  are left out. GOG's and Amazon's titles come from Heroic's library caches
  (`store_cache/{legendary,gog,nile}_library.json`), else the game's folder. The last start and
  the minutes played: `store/timestamp.json`. A game's own settings (`GamesConfig/<appName>.json`)
  give the Proton it runs with (`Source::chosen_tool`, read only); a Windows build is
  `Runtime::Compat`, a Linux one of GOG `Native`. A change of the three lists changes
  `Source::stamp`: a game installed in Heroic shows at once.
- **Covers**: Heroic keeps every picture it showed in `images-cache/`, named by the SHA-256 of
  its address (`images_cache.ts`). The portrait is `art_square` (Epic's with
  `?h=400&resize=1&w=300`, as Heroic's cards ask it), the wide one `art_cover`, the background
  `art_background`, else `art_cover`, the logo `art_logo`. A picture Heroic never showed is not
  there: the interface draws the name instead. The library cache is read again only when its
  files change.
- **Launch**: `heroic --no-gui heroic://launch?appName=<appName>&runner=<runner>` (`flatpak run
  com.heroicgameslauncher.hgl …` for the Flatpak), the id checked first. Heroic, running or not,
  starts the game as its own « Jouer » does: the account's tokens, the cloud saves, Epic's
  overlay, the game's Proton.
- **Running**: Heroic gives every game's command `HEROIC_APP_RUNNER` and `HEROIC_APP_NAME`
  (`setupWrapperEnvVars`). A process of the user carrying them whose command line is a Windows
  program (`….exe`, not one of `C:\windows\`) is the game running; one without (Legendary,
  gogdl or Nile, umu, Proton's runtime) means Heroic prepares it: the launch screen says that the
  launcher starts (`Starting::Launcher`).
- **Tests**: `cargo test -p games` (`source/heroic/tests.rs`, on fixture files of Heroic 2.22 in
  `source/heroic/fixtures`), the tile in `cargo test -p games-app`, and
  `distro/packages/sherlockos/gaming/tests/test-heroic.sh` (`just test-update`): the helper with
  flatpak and curl stood in for, its first `open`, the next one, a user's `config.json` kept, a
  GE-Proton whose checksum does not match refused, GE-Proton's names before and since 11-17,
  HoYoverse's games set (by title, by files, the user's variables kept, nothing written while
  Heroic runs or twice, another game and a DLC left alone).
- **Not done here**: installing, updating or removing a game from our interface (Heroic does it),
  the games of the account not installed, Heroic's « sideloaded » applications and its other
  stores (itch.io, Zoom). « Revenir au jeu », the game's window kept in front and « Quitter le
  jeu » came with lot G-14 (below). **Not verified on
  a machine**: the Flatpak installed by the helper, its first start on GE-Proton, a game's
  environment read under the Flatpak's sandbox, a real image cache.

### EA app, Ubisoft Connect, Battle.net

Since lot G-16 the EA app is a launcher of its own on GE-Proton (below), as Ubisoft Connect,
Battle.net and the Rockstar Games Launcher are to be. What Heroic and Lutris do for them stays
true (Heroic 2.22.4, Lutris 0.5.23):

- **Through Heroic**: an Epic game published by EA or Ubisoft starts through the EA app or
  Ubisoft Connect, which Legendary installs in the game's prefix (`--origin`, `--ubisoft` of
  `legendary launch`): it runs on the same GE-Proton. Heroic has no EA, Ubisoft or Battle.net
  store.
- **Through Lutris**: Lutris has services for Battle.net, the EA app and Ubisoft Connect; a game
  Lutris installed is Lutris' (`lutris:<slug>`).
- **Steam**: a game of EA or Ubisoft bought on Steam starts its launcher inside Steam's Proton
  prefix; nothing to add.

## The Windows launchers on Proton (lots G-16 to G-19)

Every game of SherlockOS runs on Proton. The launchers that only exist for Windows run on
GE-Proton through umu, each in a prefix of its own, as the RSI Launcher does (lot G-08): one
helper per launcher, one source of games for all of them (`source/wine.rs`), each launcher a
`Launcher` that names its programs and reads its games (`source/wine/<launcher>.rs`).

- **The helper** `sherlockos-<launcher>` (`distro/packages/sherlockos/gaming`, in `/usr/bin` with
  the module Gaming; what they share in `/usr/lib/sherlockos/gaming/wine-launcher.sh`):
  `install`, `open` (install when missing, then the launcher), `launch [-- ARG…]` (the launcher
  with its own arguments: an address it opens, its command line), `run -- EXE [ARG…]` (a
  program of the prefix, a game: an absolute path inside the prefix's `drive_c`, a link out of
  it refused), `status`, each with `--prefix`. The prefix is `~/Games/<launcher>`, marked
  `.sherlockos-proton`. umu downloads GE-Proton and Steam's runtime the first time, about 1 GB,
  GE-Proton's against the checksum of its release.
- **The installer** is the publisher's, from its own address, downloaded into
  `~/.cache/sherlockos/<key>`. The publishers give no checksum of it: its **Authenticode
  signature** is checked instead, as Windows checks it before running it, by
  `sherlockos-authenticode` (Python's standard library and the `openssl` command): the program's
  digest is the one the signature holds, the signer's signature over its attributes verifies,
  its certificate is for code signing and chains to a root of the system's bundle (or to a root
  pinned by its SHA-256, which the signature carries), and its organization is the publisher's.
  A certificate expired since is checked at the time of the signature's timestamp, read but its
  own signature not checked. A program not signed by the publisher is removed, not run, and the
  install fails with `checksum`. Checked against the real installers on 2026-12-14: the EA app's
  is signed by « Electronic Arts, Inc. » (DigiCert's chain, in the system's bundle); Ubisoft
  Connect's by « UBISOFT ENTERTAINMENT INC. » through Microsoft's code signing service, whose
  root, « Microsoft Identity Verification Root Certificate Authority 2020 », is not in Mozilla's
  bundle: pinned by its SHA-256 (`5367f20c…2e1270`, the certificate Microsoft's PKI repository
  serves). Its certificate lives three days: it is checked at its timestamp's time
  (2025-09-08 for the installer of that day). Battle.net's by « Blizzard Entertainment, Inc. »
  and the Rockstar Games Launcher's by « Rockstar Games, Inc. » (both in the system's bundle).
- **umu**: `GAMEID` and `STORE` are set (the EA app: `umu-ea`, `ea`; Ubisoft Connect:
  `umu-ubisoftconnect`, `ubisoft`; Battle.net: `umu-battlenet`, `battlenet`; Rockstar: `umu-rockstar`, `none`, protonfixes
  having no store of Rockstar's). umu's database
  (`Open-Wine-Components/umu-database`, `umu-database.csv`, read on 2026-12-14) has no entry for
  the launchers themselves: no `umu-ea`, `umu-ubisoftconnect`, `umu-battlenet` nor `umu-rockstar`;
  its only Rockstar rows are GTA V's and Red Dead Redemption 2's own (`umu-271590`,
  `umu-1174180`, « Standalone Rockstar installer »), for the game started alone. protonfixes
  then runs no fix but its store's defaults (`gamefixes-ea`, empty; `gamefixes-ubisoft` holds
  fixes of some games by their own umu id, which a launcher's GAMEID never is). The fixes of a game are
  umu's for the program umu starts: a game the launcher starts gets the launcher's, so
  per-game fixes do not apply here, as under Lutris. What GE-Proton itself does for the launchers
  (its Wine knows several of them by their programs) applies.
- **The state** for « Lanceurs », as Heroic's: `~/.local/share/sherlockos/games/<key>-install`
  (`running <pid> <done> <total>`, the installer's bytes; the installer's own run counts as
  done), its log beside it (`<key>-install.log`); `failed <reason>` when it failed (`space`,
  `download`, `checksum`, `prepare`, `installer`, `missing`, `other`). The tile says « Installer,
  puis ouvrir », « Installation… 40 % », then « Ouvrir tel quel »; a failed install shows as not
  installed, the next one writes over it.
- **The installer's run**: with Proton's verb `run`, in the background; the helper waits until
  the launcher's program is in the prefix, then lets the installer go on at most `SETTLE`
  seconds: some installers start the launcher at their end and never return.
- **The mark**: `launch` and `run` give the program `SHERLOCKOS_LAUNCHER=<key>`, which Wine hands
  down to every program the launcher starts. A process of the user with it whose Windows
  program (its command line, `C:\…` or `Z:\<prefix>\drive_c\…`) is in a game's folder is that
  game: « Revenir au jeu » (its processes, lot G-14), the card it renders on, « Quitter le jeu »
  (`SIGTERM` to its programs, the launcher kept), the play time SherlockOS counts
  (`played.rs`). Processes with the mark and no game yet: « le lanceur démarre »
  (`Starting::Launcher`). For the compositor, a window whose process has the mark is a game's
  (kept on the screen in the game mode, out of « Fenêtres »), unless it is one of the launcher's
  own programs: those are a **companion** (ADR 0066): closing hides it in the game mode, and its
  row in « Accès rapide » (« EA app », « Ouvert », « Masqué » or « En arrière-plan ») brings it
  back. The dock of the desktop never shows the launcher's windows (`mime_apps::games`). The
  launcher's output goes to `<prefix>/sherlockos-launch.log`.

### EA app (lot G-16)

- **`sherlockos-ea-app`**, prefix `~/Games/ea-app`. The installer:
  `https://origin-a.akamaihd.net/EA-Desktop-Client-Download/installer-releases/EAappInstaller.exe`
  (the address of the EA app's site, and Lutris'), signed by « Electronic Arts, Inc. », run with
  `EAX_LAUNCH_CLIENT=0` (Lutris' way: no client at its end). The EA app is then
  `drive_c/Program Files/Electronic Arts/EA Desktop/EA Desktop/EALauncher.exe`; when it lands
  in a folder named after its version (`EA Desktop/<version>/EA Desktop`) it is moved there,
  as Lutris does. No winetricks: Proton has the fonts and the runtime the EA app needs.
- **Its games** (`source/wine/ea.rs`): each folder of `drive_c/Program Files/EA Games` (the EA
  app's default) with a manifest `__Installer/installerdata.xml` (EA's « DiP » manifest, which
  Origin wrote and the EA app still does): its title (`<gameTitle locale="fr_FR">`, else
  `en_US`, else the first; `<localeInfo><title>` in Origin's older manifests), its program
  (`<runtime><launcher><filePath>`, `[<registry key>]` then a path in the game's folder, a trial
  left out; a path out of the folder is refused). The id is the folder's name made a slug
  (`ea:the-sims-4`).
- **« Jouer »** runs the game's program in the prefix (`run`): EA's games hand over to the EA app
  themselves for the account and their DRM. `origin2://game/launch?offerIds=<offer>` would ask
  the EA app, but the offer's id is only in the EA app's own list, which it keeps encrypted
  (`ProgramData/EA Desktop/…/IS`), and on EA's servers. A game whose program is not found opens
  the EA app. « Options » › « Ouvrir dans EA app » opens it too: installing, updating and
  removing games stay there.
- **The companion**: `ea`, by the classes of the EA app's programs (`eadesktop.exe`,
  `ealauncher.exe`, `eabackgroundservice.exe`, `ealocalhostsvc.exe`, `eaconnect_microsoft.exe`,
  `qtwebengineprocess.exe`, `link2ea.exe`, `igoproxy64.exe`); its tray item is looked for by
  « ea app ».
- **Tests**: `cargo test -p games` (`source/wine.rs`: ids, paths, the mark, the processes, the
  launch of each kind; `source/wine/ea.rs`: a manifest of DiP 4 and one of DiP 2, hostile
  paths, the library), `cargo test -p games-app` (a launcher's row in « Accès rapide »),
  `cargo test -p compositor` (the companion, the mark),
  `distro/packages/sherlockos/gaming/tests/test-wine-launchers.sh` (`just test-update`: the
  helper with umu-run, curl and df stood in for: the first `open`, the next one, a game run,
  programs out of the prefix refused, an installer not signed, too little room; then
  `sherlockos-authenticode` against a program signed in the test by a CA of its own:
  accepted, then refused changed, by another signer, under a root not trusted).
- **Not verified on a machine** (nothing of the EA app was installed for this lot): the EA
  app's install and start under GE-Proton through umu, the classes of its windows, the
  manifests of today's games (written from the format as it is known, not read from a real
  install), a game started by its program
  handing over to the EA app, the mark handed down by Wine to the games the EA app starts, its
  tray item's name. **Not done**: games installed elsewhere than `Program Files/EA Games`,
  covers, sizes, installing or removing games from our interface, uninstalling the EA app.

### Ubisoft Connect (lot G-17)

- **`sherlockos-ubisoft-connect`**, prefix `~/Games/ubisoft-connect`. The installer:
  `https://ubistatic3-a.akamaihd.net/orbit/launcher_installer/UbisoftConnectInstaller.exe` (the
  address of Ubisoft Connect's site, and Lutris'), signed by « UBISOFT ENTERTAINMENT INC. »
  under Microsoft's pinned root (above), run silently (`/S`). Before it, Ubisoft Connect's
  settings (`drive_c/users/steamuser/AppData/Local/Ubisoft Game Launcher/settings.yaml`) turn its
  overlay off, as Lutris writes them, unless the file is there: its overlay hooks the games'
  rendering. Ubisoft Connect is then `drive_c/Program Files (x86)/Ubisoft/Ubisoft Game
  Launcher/UbisoftConnect.exe`.
- **Its games** (`source/wine/ubisoft.rs`, `source/wine/registry.rs`): the keys
  `HKEY_LOCAL_MACHINE\SOFTWARE\WOW6432Node\Ubisoft\Launcher\Installs\<id>` of the prefix's
  `system.reg` (Wine's text format, its escapes read, string values only), `<id>` Ubisoft's
  number of the game, `InstallDir` its folder (`C:/…`, or `Z:\…` inside the prefix; another
  drive is left out). A folder that is not there is left out. The name is the folder's
  (Ubisoft's titles are in its configuration cache, a format of its own, not read), the id the
  name made a slug and the number (`ubisoft:trackmania-5595`).
- **« Jouer »** hands Ubisoft Connect `uplay://launch/<id>/0` (`launch -- uplay://…`), as its own
  shortcuts do: the one running gets it, else it starts with it; it signs the account in,
  updates the game and starts it. « Ouvrir dans Ubisoft Connect » opens it.
- **The companion**: `ubisoft`, by the classes of its programs (`ubisoftconnect.exe`, `upc.exe`,
  `uplaywebcore.exe`, `ubisoftgamelauncher.exe`, `ubisoftgamelauncher64.exe`,
  `uplayservice.exe`, `uplaycrashreporter.exe`); its tray item is looked for by « ubisoft ».
- **Tests**: `source/wine/registry.rs` (keys, escapes, Windows paths), `source/wine/ubisoft.rs`
  (the library from a `system.reg`, hostile keys and other drives left out, the address), and
  `test-wine-launchers.sh` (the silent installer, the signer and the pinned root asked, the
  overlay's settings, the user's kept, the address handed over).
- **Not verified on a machine**: Ubisoft Connect's install and start under GE-Proton, the
  classes of its windows, a real `system.reg` of it (the key and `InstallDir` are the ones
  Playnite's Ubisoft integration reads), `uplay://` handed to it on its command line
  while it runs and while it does not, its tray item's name. **Not done**: games' real titles,
  covers, sizes, installing or removing games from our interface.

### Battle.net (lot G-18)

- **`sherlockos-battlenet`**, prefix `~/Games/battlenet`. The installer:
  `https://downloader.battle.net/download/getInstallerForGame?os=win&gameProgram=BATTLENET_APP&version=Live`
  (Battle.net's site's address; it sends to the latest `Battle.net-Setup.exe`), signed by
  « Blizzard Entertainment, Inc. ». It has no silent mode: its window shows and the player
  follows it; once Battle.net is there it turns into the sign-in, which the helper does not wait
  for (`SETTLE`, 2 minutes at most). Before it, Battle.net's settings
  (`drive_c/users/steamuser/AppData/Roaming/Battle.net/Battle.net.config`) turn its hardware
  acceleration, sounds and streaming off, as Lutris writes them, unless the file is there: its
  web views draw black on a card under Wine otherwise. Windows' location API is off
  (`locationapi=d`, Lutris' override; `DLL_OVERRIDES` of the helpers). Battle.net is then
  `drive_c/Program Files (x86)/Battle.net/Battle.net Launcher.exe`.
- **Its games** (`source/wine/battlenet.rs`): the agent's database,
  `drive_c/ProgramData/Battle.net/Agent/product.db`, protobuf, read by a reader of the format
  bounded to 16 MiB (a field cut or malformed: nothing): its `ProductInstall`s (field 1), each
  its `uid` (1), its `product_code` (2) and its settings (3) whose `install_path` (1) is the
  folder, as the community describes the format (it is not documented by Blizzard). The agent's and the app's entries (`agent`,
  `bna`, `battle.net`), a folder outside the prefix or not there are left out. The id is the uid
  (`battlenet:hs_beta`), the name Blizzard's for a known product (Hearthstone, Overwatch 2,
  World of Warcraft, Diablo, StarCraft, Heroes of the Storm, Warcraft III, Call of Duty…), else
  the folder's.
- **« Jouer »** runs `Battle.net.exe --exec="launch <code>"` in the prefix (`run`), Battle.net's
  own command line for a game (`WTCG` for Hearthstone, `Pro` for Overwatch 2, `WoW`, `Fen`,
  `OSI`, `S2`, `Hero`, `W3`, `AUKS`…, the codes Battle.net's shortcuts are known to use):
  the Battle.net running gets it, else it starts and launches the game. A product whose code is
  not known opens Battle.net.
- **The companion**: `battlenet`, by the classes of its programs with windows
  (`battle.net launcher.exe`, `battle.net.exe`, `battle.net helper.exe`, `blizzarderror.exe`,
  `blizzardbrowser.exe`); `agent.exe`, the agent, is Battle.net's too for the processes. Its tray
  item is looked for by « battle.net ».
- **Tests**: `source/wine/battlenet.rs` (the database's messages with other fields around, cut,
  garbage; the library, the entries left out, the launch of a known and an unknown product),
  `test-wine-launchers.sh` (Blizzard's signer, the override, the settings, a game by `--exec`).
- **Not verified on a machine**: Battle.net's install and start under GE-Proton, a real
  `product.db` (its fields as the community describes them), the launch codes of today's games
  (Call of Duty's change with the yearly titles), `--exec` handed to a Battle.net running, the
  mark inherited by its games, its windows' classes, its tray item's name. **Not done**:
  covers, sizes, installing or removing games from our interface.

### Rockstar Games Launcher (lot G-19)

- **`sherlockos-rockstar`**, prefix `~/Games/rockstar`. The installer:
  `https://gamedownloads.rockstargames.com/public/installer/Rockstar-Games-Launcher.exe` (the
  launcher's site's address, and Lutris'), signed by « Rockstar Games, Inc. ». No silent mode is
  known: its window shows and the player follows it; it then starts the launcher, which the
  helper does not wait for (`SETTLE`, 2 minutes at most). The launcher is then
  `drive_c/Program Files/Rockstar Games/Launcher/Launcher.exe`.
- **Its games** (`source/wine/rockstar.rs`): the keys right under
  `HKEY_LOCAL_MACHINE\SOFTWARE\WOW6432Node\Rockstar Games\` of the prefix's `system.reg`,
  each a title with its `InstallFolder`; the launcher's own key and Social Club's, deeper keys,
  a folder outside the prefix or not there are left out. The name is the key's
  (`Grand Theft Auto V`), the id its slug (`rockstar:grand-theft-auto-v`). The launcher's
  `titles.dat` (in the user's documents) is not read: the registry is enough to find the games.
- **« Jouer »** runs `Launcher.exe -launchTitleInFolder <InstallFolder>` in the prefix (`run`),
  the launcher's command line for a title: it signs the account in and starts the game.
- **The companion**: `rockstar`, by the classes of its programs (`launcher.exe`,
  `launcherpatcher.exe`, `rockstarservice.exe`, `socialclubhelper.exe`,
  `rockstarerrorhandler.exe`). `launcher.exe` is many launchers' name, so for the compositor a
  window of these is Rockstar's only when its process has `SHERLOCKOS_LAUNCHER=rockstar`, and
  the Games interface counts only such processes. The desktop's dock hides `launcher.exe`
  windows (a game's launcher, whatever it is). Its tray item is looked for by « rockstar ».
- **Tests**: `source/wine/rockstar.rs` (the library from a `system.reg`, the keys left out, the
  launch), `cargo test -p compositor` (`launcher.exe` a companion with Rockstar's mark only),
  `test-wine-launchers.sh` (Rockstar's installer and signer, a game by its folder).
- **Not verified on a machine**: the launcher's install and start under GE-Proton, its registry
  keys (the ones Playnite's Rockstar integration reads), `-launchTitleInFolder` under Wine, the
  classes of its windows, its tray item's name. **Not done**: covers, sizes, installing or
  removing games from our interface.

## The other stores: what is covered, what cannot be (lot G-20)

- **Amazon Games**: covered by Heroic since lot G-11, through Nile (`heroic:nile:<id>`, above):
  its installed games, their covers, the launch through Heroic on GE-Proton. Amazon's own
  Windows app is not wanted next to it: Nile is what Heroic uses to sign in, install and start
  Amazon's games.
- **itch.io**: not done. Its app runs natively on Linux (Flathub's `io.itch.itch`, or itch's
  own `itch-setup`) and installs Linux builds when a game has them, Windows ones else, which
  it then starts with Wine, not Proton. A source would read its installed games, the
  `.itch/receipt.json.gz` of each folder of its `apps` folder (gzip of a JSON with the game's
  id and title), or its database (`db/butler.db`, SQLite); neither is read yet, the format of
  the database is butler's own and changes with it, and the app has no command line known to
  start a game: « Jouer » could only open the app. Until then, a game of itch.io is added by
  hand (lot G-10): its program, or the Windows one on GE-Proton.
- **Xbox app and Microsoft Store**: impossible on Linux. Their games are UWP or MSIX packages,
  encrypted, installed and licensed by Windows' own services (the Gaming Services, the
  Microsoft Store's licensing, the Xbox identity provider), which neither Wine nor Proton
  provide; Game Pass for PC is the same. The Xbox app itself is not known to run under Wine.
  What runs on Linux of Microsoft's: its games also sold on Steam (on Proton, through our Steam
  source) and Xbox Cloud Gaming in a browser, not a game of this library.
- **Riot Games (League of Legends, Valorant)**: impossible. Riot's anti-cheat, Vanguard, is a
  Windows kernel driver started at the boot; Valorant and, since 2024, League of Legends refuse
  to run without it, and a kernel driver of Windows cannot run under Wine or Proton. Riot
  refuses Linux players, and an account caught getting around it can be banned. Riot Client is
  not installed here, and no « Lanceurs » tile offers it.

## Games added by hand (lot G-10)

Every game of SherlockOS runs on Proton. A program the user chose that no launcher knows is a
game of the source `manual` (`source/manual.rs`):

- **The list** is ours: `$XDG_DATA_HOME/sherlockos/games/manual.json`, `{"version": 1, "games":
  […]}`, each game its `slug`, `name`, `kind` (`windows` or `native`), `program` (an absolute
  path), `args`, and when set `cover`, `gameid`, `proton`, `played` (seconds), `last` (its last
  start) and `ended` (how long it ran and its exit code). It is read within bounds (1 MiB, 500
  games, 128 characters a name, 64 arguments) and every entry checked again: one with a relative
  path, a slug that is not one, a `gameid` or a `proton` of another shape is left out. It is
  written whole, a temporary file renamed over it, one writer at a time; a list of a newer
  version is read and never written over. The source is found once the list exists.
- **Adding** (`manual::add`): a `.exe` that starts with `MZ` is a Windows game; an executable
  ELF or script (an AppImage too) a Linux one; a `.desktop` file of an application gives its
  name and its command, split as the specification says (quotes, escapes), its field codes
  (`%f`, `%U`…) left out, a bare command looked up in the search path. Nothing that would be read
  as a variable by `env` (a `=` in the program's path) is taken. The name proposed for a Windows
  game is its folder's, past `x64`, `Binaries`, `Win64` and the like. A cover, PNG or JPEG
  (32 MiB at most, by its first bytes), is copied to `sherlockos/games/covers/<slug>.<png|jpg>`
  beside the list. The same program added twice is the same game. `manual::remove` takes a game
  out of the list with its copied cover; its program, its prefix and its saves stay.
- **A Windows game** starts through umu (`umu-run`, the module Gaming's `umu-launcher`) in the
  program's folder, with `WINEPREFIX=~/Games/<slug>` (made at the first start, as
  `~/Games/star-citizen` for Star Citizen), `GAMEID=umu-<slug>` unless the list gives a known
  umu id (umu's fixes for that game) and `PROTONPATH=GE-Proton` (the latest GE-Proton, which umu
  downloads the first time) unless the list gives another (`GE-Proton10-25`, a Proton folder).
  **A Linux game** starts as it is, in its folder.
- **Started by the interface** (`Source::start_game`), with the dedicated card's variables,
  its output goes to `sherlockos/games/logs/<slug>.log`, new at each start and written in
  append mode (cut past 20 MB to its last 4 MB while the game runs, as Steam's games' journals):
  Wine cannot write to the journal's socket. umu waits for the game, so the time from « Jouer »
  to the end of `umu-run` is added to the play time, with the exit code. Sherlock's games server
  starts it through `env -C <folder> <variables> <program> <arguments>`, without a shell (its
  output then goes nowhere, and its time is not counted).
- **The game running**: each process gets `SHERLOCKOS_GAME=manual:<slug>`, which umu, Proton
  and Wine hand down. A process of the user with it whose name is the Windows program's
  (`/proc/<pid>/comm`, or the first word of its command line) is the game; umu or Proton with it
  and not the game yet is « Démarrage de Proton… » on the launch screen (`Starting::Launcher`:
  the first start's download holds the wait). For a Linux game, any process with it is the game.
  « Quitter le jeu » sends `SIGTERM` to every process with the mark.

**In the interface** (`app/add.rs`, `view/menu.rs`, `chooser.rs`): « Menu » (≡) holds « Ajouter un
jeu » at the end of « Mode jeu », a page of the panel:

| Row | A does |
| --- | --- |
| « Programme » · the file's name or « Aucun » | The desktop's file chooser (xdg-desktop-portal's `FileChooser`, its GTK backend, as Control Room asks it for a picture), filtered to `.exe`, AppImages, `.desktop` files and executables by their type. The program is checked at once (`manual::program_of`); its proposed name fills « Nom » unless one was typed |
| « Nom » · the name | The on-screen keyboard beside the panel; a physical keyboard types into it, Enter or ≡ keeps it, B leaves the name as it was |
| « Image » · the file's name or « Aucune » | The file chooser, PNG and JPEG |
| « Ajouter le jeu » | Greyed until a program and a name are there. `manual::add` off the interface's thread; the panel closes, « Bibliothèque » shows, « Comète Rouge est dans ta bibliothèque. » is said, the source is found if it is the first game added by hand |

A file that is not a program says « Impossible d'ajouter ce fichier… », a chooser that does not
open « Impossible d'ouvrir le choix de fichier… » (on the toast line). A game added by hand has
« Retirer de la bibliothèque » in its « Options » (in salmon, at once): only our list changes,
« Retiré de la bibliothèque. Ses fichiers restent sur le disque. »; its page, if it showed, leads
back to its section.

**Tests**: `a_game_is_added_by_hand_from_the_menu` (`app/tests.rs`: the row only with the
session's folders, the proposed name, the keyboard cancelled then kept, a second program keeping
the name typed, the source found, « Retirer » in place of « Désinstaller »),
`local_uris_only_their_escapes_decoded` (`chooser.rs`). **Captures** (`captures_of_adding_a_game`):
`games-add-<|name->-<theme>-<1080p|720p>`, their words found and none cut. References:
`games-add-dark-1080p`, `games-add-name-light-720p`.

**Not verified on a machine**: the GTK file chooser over the Games interface under the game
mode's compositor (it is an ordinary window of another program), umu's first download and a
real Windows game started this way, the play time of a game whose `.exe` is a launcher that
starts another program and ends (only the launcher's time is counted, and the game is not seen
running), a game started while the interface was closed (its time is not counted).

Not done: the Proton version of a game in « Options » (its row speaks of Steam's default; the
list's `proton` is the way until per-game options, lot J-43), the prefix's « Documents » linked
to the user's, art from SteamGridDB.

## Every source as well as Steam (lot G-14)

Steam is the reference: what the Games interface does for its games, it should do for every
source's. The table is read from the code (`desktop/games/src/source/*.rs`, the interface in
`desktop/games-app`, the compositor's `game_front.rs` and `game_windows.rs`, Sherlock's
`games_server.rs`, `desktop/mime-apps/src/games.rs`). « before » is `main` before the lot,
« after » what it leaves; « — » where the row means nothing for that source.

| | Steam | Heroic (Epic, GOG, Amazon) | RSI Launcher (Star Citizen) | Prism Launcher (Minecraft) | Added by hand | Lutris |
| --- | --- | --- | --- | --- | --- | --- |
| Library entry | yes, the account's games not installed too | installed games | yes | each instance | yes | installed games |
| Covers | Steam's cache | Heroic's image cache (the pictures Heroic showed once) | none may be shipped (Cloud Imperium's art); **after (G-14e): a cover drawn for it**, a night-blue ground and its name | none may be shipped (Mojang's art); **after: a cover drawn**, grass over earth | the user's picture | **after: a cover drawn**, a ground of its own |
| Play time, last played | Steam's | Heroic's `timestamp.json` | before: none; **after: counted by the interface** (`played.rs`) | Prism's `instance.cfg` | counted by its own start | Lutris' |
| Download, install progress | yes, « Téléchargements », its toasts | in Heroic; **after (G-14e): followed in « Téléchargements »** from Heroic's logs | the helper's progress, its failures (G-08b) | — (Prism downloads at the launch) | — | in Lutris |
| Uninstall | yes | before: none; **after: « Ouvrir dans Heroic » in « Options »**, where Heroic removes it | yes, through the helper (G-08b), the game's files kept or not | in Prism | removed from the list (G-10) | in Lutris |
| Launch screen | Steam's steps, shaders, questions | « le lanceur démarre » while Legendary, gogdl or Nile prepares it | the launcher's question | Prism's start | the start | no step read |
| Running detection | the reaper, `RunningAppID` | Windows games; before: never a native (Linux) game; **after: a native game by its folder** | `StarCitizen.exe` | Java in the instance's folder | the `SHERLOCKOS_GAME` mark | before: not read; **after (G-14e): `LUTRIS_GAME_UUID` and `GAME_NAME`** |
| « Revenir au jeu » | `steam_app_<id>` | before: no; **after: by its processes** | `star-citizen` | before: no; **after: by its processes** | before: no; **after: by its processes** | before: not seen running; **after: by its processes** |
| Window kept in front in game mode, out of « Fenêtres » | yes | before: no; **after: `HEROIC_APP_NAME`** | yes (Wine's class) | before: no; **after: `INST_ID` and `INST_MC_DIR`** | before: no; **after: `SHERLOCKOS_GAME`** | no |
| « Quitter le jeu » from the menu | yes | before: no; **after: its processes ended** | before: no; **after: `StarCitizen.exe` ended, the launcher kept** | yes (its Java) | yes | before: no; **after: its processes ended** |
| Graphics card chosen per game (J-43) | yes, in its launch options | before: no, Heroic starts the game with its own environment; **after (G-21): yes**, written into its settings by `sherlockos-heroic` before Heroic starts | no: the RSI Launcher starts it | no: Prism starts it | before: given to the program the interface starts, but not offered in « Options »; **after: offered there** | no |
| Card the game renders on, read back | yes | **after: yes** (its processes) | **after: yes** | **after: yes** | **after: yes** | no |
| Proton shown | chosen per game | read only (Heroic's setting) | before: nothing; **after: « GE-Proton », read only** | — (Java) | its GE-Proton for a Windows program | no |
| MangoHud counter | yes | no | no | no | before: no; **after (G-14e): yes**, started by the interface with MangoHud's variables | no |
| Controller, search, filters | the interface's, the same for every source | same | same | same | same | same |
| Hidden from the desktop (ADR 0062) | launcher and `steam_app_` windows | launcher | windows by Wine's class | launcher | — | launcher |
| Sherlock's games server | list, launch, diagnosis, logs | list, launch, diagnosis | list, launch, diagnosis | list, launch, diagnosis | list, launch, diagnosis, logs | list, launch, diagnosis |
| Notifications | download finished, failures | failures | install finished, failures | failures | failures | failures |

Prism Launcher's Minecraft and the games added by hand hand their processes to « Revenir au
jeu » and to the card read back (`Source::processes`); a game added by hand offers its card in
« Options », as the interface starts it with the card's variables (no launcher restarts).

How the gaps were closed:
- **« Revenir au jeu » and the window in front.** The interface writes the game's processes
  (`Source::processes`) and the Windows programs among them (`source::windows_programs`, read
  from their command lines) to `sherlockos-game-front`; the compositor finds the window whose
  process is one of them or one of their children, else one Wine named after one of the
  programs (`docs/compositor.md`). The launchers' marks in a process's environment make every
  game's window a game for the compositor: it comes back by itself while minimized in the game
  mode, and stays out of « Fenêtres ».
- **« Quitter le jeu ».** Heroic's and Star Citizen's processes get `SIGTERM`
  (`source::terminate`), as the launchers' own « Stop » does; Wine ends a Windows program on it.
  The RSI Launcher stays, as Steam's client does.
- **Play time.** A source that keeps none says so (`Source::keeps_play_time`, false for the RSI
  Launcher): the interface writes the game's start and how long it ran in
  `$XDG_DATA_HOME/sherlockos/games/played.json` (versioned, a week at most for one run, written
  whole), and the source fills what its listing lacks from it, never over a launcher's own
  count. A game is counted only while the interface runs (the game mode).
- **Uninstall.** Heroic removes its games itself (its runners keep their own state):
  « Ouvrir dans Heroic » in a game's « Options » opens it there.

Lot G-14e closed four more:
- **Heroic's downloads.** Heroic writes what Legendary, gogdl and Nile print as it comes in each
  game's log, `$XDG_STATE_HOME/Heroic/logs/games/<appName>_<runner>/install.log` (or
  `update.log`; the Flatpak's under `~/.var/app/com.heroicgameslauncher.hgl/.local/state`).
  The source reads the end of a log written to within 30 s: the last `Progress: 12.34`, the last
  `Downloaded: … MiB` and Legendary's `Download size: … MiB` (the words Heroic itself reads,
  `onInstallOrUpdateOutput`); gogdl says no size, so the size is what the share and the bytes
  give. At 100 %, or 30 s without a line (paused, cancelled, Heroic closed: it writes nothing
  then), the download is no longer followed. A game downloaded for the first time is listed, not
  installed, while it downloads, named by Heroic's library (`heroic::downloads_in`,
  `parse_download`).
- **Covers that may not be shipped.** No art of Star Citizen (Cloud Imperium's) or of Minecraft
  (Mojang's) is under a licence that lets us ship it, and Lutris gives none: a game without a
  picture gets a cover drawn for it (`view::generated_cover`, `look::generated_cover`): a deep
  ground of its own, always the same for the game (Star Citizen's night blue, Minecraft's grass
  over earth, one of six others by its id), its name large at the bottom on the left, cream, at
  least 4.5:1 on every ground (`generated_covers_keep_their_ground_and_their_name_reads`; the
  capture `games-library-generated-<theme>-1080p`).
- **The MangoHud counter outside Steam.** A game added by hand, started by the interface, gets
  MangoHud's variables (`MANGOHUD=1`, the frame limit's file), with the card chosen for it over
  them (before, a card chosen dropped them); its « Compteur de performances » is offered in
  « Options » and in « Accès rapide ». MangoHud's Vulkan layer draws over Proton's and native
  Vulkan games; a native OpenGL game shows nothing (MangoHud would have to be preloaded).
- **Lutris' running game.** Lutris writes no state while a game runs (only `now-playing.txt`, left
  behind if it crashes), but gives every process it starts for a game `LUTRIS_GAME_UUID` and
  `GAME_NAME` (`configure_game`): those processes are the game's, matched by name with the last
  listing, for « Revenir au jeu », « Quitter le jeu » and the card read back.

Still not as Steam, and why: the card for games another launcher starts (the launcher, already
running, gives its own environment), the MangoHud counter for those games for the same reason.

**Not verified on a machine**: Heroic's logs of a real download (Legendary's, gogdl's and Nile's words, the Flatpak's state folder), Lutris' marks on a real game's processes, MangoHud's overlay over a game added by hand; the processes and the marks under Heroic's Flatpak and Prism's,
a native GOG game, `SIGTERM` ending a game under umu; the compositor's matching by processes is
tested with a real Xwayland window (`tests/game_front.rs`).

## « Rendre compatible » (lot J-30)

When a game fails, `games::compat` says why and what to try; the Games interface and Sherlock's
games server call the same functions: `diagnose(source, id, places)` returns a `Diagnosis`
(`causes`, `steps`, `verdict`), and `apply(source, id, &fix, places)` makes one of its steps,
only after the user's consent. `facts` gathers what is read and `judge` decides from it alone,
so that a `Facts` written by hand tests every case.

What is read: the end of Proton's log (`Source::log`, 4000 lines), the tools installed and the
one chosen (`Source::tools`, `Source::chosen_tool`), and for a Steam game: whether
`compatdata/<appid>/pfx` exists and its Documents is a link, the manifests of Steam's runtimes of
Easy Anti-Cheat (appid 1826330) and BattlEye (1161040), the anti-cheat files in the game's folder
(20 000 entries, 4 levels, links not followed), the size of `steamapps/shadercache/<appid>`, the
launch options of the account's `localconfig.vdf`; two cards with one NVIDIA's in `/sys/class/drm`;
`protontricks`, native or Flatpak.

| Cause (`Kind::key`) | Seen as | Fixes offered |
| --- | --- | --- |
| `no-log` | no `~/steam-<appid>.log` | `options:log` (`PROTON_LOG=1`) |
| `vc-runtime`, `dotnet`, `d3dcompiler` | `MSVCP140`, `VCRUNTIME140`, `mscoree`, `d3dcompiler_47` beside an error (not a `+loaddll` line) | `redist:vcrun2022`, `redist:dotnet48`, `redist:d3dcompiler_47` by protontricks, only when it is installed (issue #873); otherwise none, verdict `no-fix` |
| `dxvk`, `vkd3d` | `DXVK: No adapters`, `vkd3d … failed`, `VK_ERROR_` | `options:wined3d`, another Proton (`tool:<name>`), `options:dx11` |
| `vulkan-loader` | `libvulkan.so.1` not loaded | none: outside the game (verdict `outside` when it is the only cause found) |
| `wrong-gpu` | an AMD, Intel or llvmpipe device and no NVIDIA, with two cards | `options:offload` (the PRIME variables) |
| `anticheat-runtime` | `EasyAntiCheat*` or BattlEye files, the runtime not installed | `runtime:eac`, `runtime:battleye` (`steam://install/<appid>`) |
| `anticheat-blocked` | a kernel anti-cheat (`vgk.sys`, `mhyprot*`, XIGNCODE, nProtect GameGuard), or EAC/BattlEye saying « not supported » with its runtime installed | none, verdict `blocked` |
| `broken-prefix` | `could not load kernel32.dll`, `wineserver: failed` | `prefix` (destructive), another Proton |
| `documents-link` | the prefix's Documents is not a link | `documents` |
| `shader-cache` | a cache over 8 GiB (a heuristic), or a cache read as corrupt | `shader-cache` |
| `crash` | `Unhandled exception`, `err:seh` | another Proton, `options:no-sync` |

The rules:

- **An anti-cheat is never bypassed.** A kernel anti-cheat, or Easy Anti-Cheat and BattlEye that
  refuse Linux with their runtime installed, make the verdict `blocked` and the diagnosis offers no
  step at all. Steam's runtimes are offered because a developer enables them for their game.
  Nothing here disables, patches or spoofs an anti-cheat.
- **Every change can be undone or is said not to be** (`Fix::reversible`). Launch options are
  written in `localconfig.vdf` with the client stopped, the game's own kept: the first preset
  saves them to `~/.local/share/sherlockos/games/launch-options/<appid>`, and `options:restore`
  puts them back. A shader cache and a prefix are renamed `<name>.sherlockos-<seconds>`, never
  removed. Protontricks' components and the Documents' link are not undone.
- **Levels**: `prefix` is destructive (the game loses its saves until it is put back); every
  other fix is an action. A fix whose tool is missing is never offered (issue #873).
- **Verdicts**: `fixable` (a step to try), `outside` (only causes outside the game), `no-fix`
  (causes in the game, no step this machine can make), `blocked`, `no-journal` (no log, and no
  launch options to have one written), `unknown` (a log, nothing found in it).
- **`make` and `Undo`** (lot J-51a): Sherlock's sheet makes a fix with `make`, which reads
  first what undoes it (`Undo::Tool`, the Proton chosen before; `Undo::Options`, the launch
  options word for word), then applies it, waiting for protontricks to end so that its exit
  status is said. `undo` puts it back. `Fix::after` says what the sheet shows: `Undoable` (a
  Proton, a preset), `KeptAside` (the prefix, the shader cache), `Final` (the rest).
- **Public reports** (ProtonDB-style) are not fetched: no network in this module. The hook is
  `Facts::reports`: a reader of reports adds its causes there before `judge`; they get the same
  fixes and can neither add nor lift a block.

The texts of each cause, fix and verdict are in `sherlock_ui::games_compat`
(`locales/<lang>/games-compat.ftl`), by the keys above.

## Integrate, never restrict (ADR 0062, amended by lot J-32)

The game mode leads to the games; it never stands in front of them.

- **The launchers as they are**: a « Lanceurs » shelf on the home opens a launcher (Modrinth App,
  Prism Launcher, Heroic, Lutris, RSI Launcher; Steam's own interface is « Ouvrir Steam » in
  « Menu », lot J-38) full screen inside our frame; the Quick Access menu stays reachable and the left stick drives a virtual pointer.
- **A shortcut, not a gate**: the library reads what the launchers create (a Modrinth App profile
  is an entry with its cover). Each game has « Jouer », direct with the launcher hidden, and
  « Ouvrir dans <lanceur> »; each source a setting « Lancer via le lanceur ».
- **Never their data**: profiles, mods and accounts are the launcher's. The only files of Steam
  we change are those of « What is changed » above.
- **The desktop** shows the games and the launchers only with « Afficher les jeux et lanceurs
  sur le Bureau », off by default.
- **Hidden windows** only for a direct « Jouer »; a launcher opened by the user always shows.
- **Look**: one artwork for every source (SteamGridDB when the source has none), a badge of the
  source on each cover, our launch screen (blurred art, logo, the state read from the launcher's
  logs), and what a launcher asks of the user as a card in our frame with our hints.

| Part | When |
| --- | --- |
| « Lanceurs » shelf, « Ouvrir dans Steam », hidden windows only for « Jouer », the desktop setting, for Steam | Beta 3, where it costs little |
| The other sources' entries (Modrinth App, Prism, Heroic, Lutris, RSI), SteamGridDB, the launch screen, the virtual pointer | Beta 4 |

## Tests

`cargo test -p games`: the ids of every source and the hostile ones refused, Lutris' listing
after its log, Heroic's Epic, GOG and Amazon games from fixture files of Heroic 2.22 (DLCs and
hostile names left out, GOG's titles and sizes, the folder's name without the library cache, its
covers by the SHA-256 of their address, its launch native and Flatpak, the helper alone and its
install's progress, the game and its preparation by their environment in a fake `/proc`), Prism's
instances (native and Flatpak, a relative and an absolute `InstanceDir`, a link not followed, each
loader, its Java and itself in a fake `/proc`), the RSI Launcher's (nothing listed before an install,
an install's progress, a failed install's reason and log, a dead helper's install read as
interrupted, what an uninstall leaves and the helper's `uninstall` called with its choice, the LUG
Helper's prefix and launch script, Star
Citizen of Lutris left to it, the game and the launcher by their processes), the games added by
hand (the list's rules, a newer list never written over, the programs one can add and the
`.desktop` commands, umu's variables and the `env` command, the play time, the game running by
its processes' mark), Steam as a source (its games, a download's progress,
Proton's log, its launch); KeyValues read and written back, `appinfo.vdf` of versions 27, 28 and 29,
a whole Steam folder made in a temporary home (two libraries, a game installed, one downloading,
an owned game, tools, covers in both layouts, an account), an install handed to the client as
`steam://install/<appid>` with no manifest written (`installs_through_the_client_never_a_manifest_of_ours`),
the moves, removals and repairs, the Documents' merge with every conflict; « Rendre compatible »
on fake logs (each cause, the kernel anti-cheats that block every fix, Easy Anti-Cheat refused
with its runtime, the launch options joined, saved and restored, a shader cache put aside). Nothing here was run
against the reference laptop's Steam yet (unreachable while the lot was written).

## The interface (lots J-24 and J-54)

`sherlockos-games` (crate `desktop/games-app`) is the Games interface. The game mode's session
starts it with `--session` (lot J-23); started from a terminal it is an ordinary window. It
follows the game mode's boards (`docs/design/planches/Jeu<Écran>.dc.html`, light in
`docs/design/planches-clair/`), described in `docs/design/game-mode-ux.md`; they replaced the single board
`Jeu.dc.html` (lot J-54). Sizes, colors and texts are in `sherlock_ui::games` and
`locales/*/games.ftl`.

**Every screen, its board, its references** (lot J-54, issue #880). Each state of a board that
the interface builds has a capture test in `src/captures.rs` (fictional games drawn as discs on
a color); its capture dark at 1920 by 1080 and light at 1280 by 720 is a visual reference
(`desktop/visual-check/references/games-<name>.png`), checked by `just check-screenshots` in
the CI. The references at the board's size of lot J-27 (`games-home-<theme>`,
`games-grid-<theme>`, `games-page-<theme>`) are gone: the boards' states replace them.

| Screen | Board | Section below | References (`games-…`) |
| --- | --- | --- | --- |
| « Accueil » | JeuAccueil | « Accueil », this section | `home-dark-1080p`, `home-light-720p`, `home-playing-dark-1080p`, `home-first-game-light-720p` |
| « Bibliothèque » | JeuBibliotheque | « « Bibliothèque » and the search » | `library-dark-1080p`, `library-light-720p` |
| The search | JeuRecherche | « « Bibliothèque » and the search » | `search-dark-1080p`, `search-light-720p` |
| A game's page, installed | JeuFiche | « A game's page » | `page-installed-dark-1080p`, `page-installed-light-720p`, `page-failed-dark-1080p` |
| A game's page, downloading | JeuFicheTelechargement | « A game's page », « How a game is installed » | `page-download-dark-1080p`, `page-download-light-720p`, `paused-download-dark-1080p`, `paused-download-light-720p` |
| The install sheet | none (lot Q-225b, after the design's sheets) | « How a game is installed » | `install-sheet-one-dark-1080p`, `install-sheet-two-light-720p` |
| « Options » | JeuOptions | « The « Options » panel of a game » | `options-dark-1080p`, `options-light-720p` |
| « Ajouter un jeu » | none (lot G-10, on the panel of « Menu ») | « Games added by hand » | `add-dark-1080p`, `add-name-light-720p` |
| « Téléchargements » | JeuTelechargements | — | none yet: its three groups come with lot J-45 |
| The launch | JeuLancement | « The launch screen » | `launch-question-…`, `launch-shaders-…`, `launch-checks-…`, `launch-not-started-…` (`dark-1080p`, `light-720p`) |
| The launch failed | JeuLancementEchec | « The launch screen » | `launch-failed-dark-1080p`, `launch-failed-light-720p` |
| « Accès rapide » | JeuAccesRapide | « The Quick Access menu » | `quick-access-dark-1080p`, `quick-access-light-720p` |
| « Menu » | JeuMenu | « The « Menu » panel » | `menu-dark-1080p`, `menu-light-720p` |
| « Manettes » | JeuManettes | « Controller », this section | `controllers-dark-1080p`, `controllers-light-720p`; pairing over Bluetooth comes with lot J-52 |
| The first start | JeuPremierDemarrage, JeuPremierDemarrageManette | « The first start: the onboarding » | its three steps of lot J-50: `onboarding-buttons-dark-1080p`, `onboarding-buttons-light-720p`, `onboarding-buttons-keys-dark-720p`, `onboarding-buttons-keys-light-1080p`, `onboarding-accounts-dark-1080p`, `onboarding-accounts-light-1080p`, `onboarding-controller-dark-720p` |
| The message screen | JeuSteamArrete | « The toast, the capture's toast, the message screen » | `steam-crashed-dark-1080p`, `steam-crashed-light-720p` |
| Sherlock | JeuSherlock | « Sherlock and « Prêt à jouer » » | `sherlock-dark-1080p`, `sherlock-light-720p` (the sheet as it is, within the screen at 1280 by 720 since lot Q-262). The sheet's states of lot J-51b, `sherlock-<state>-…`, will replace them |
| The banner, the toast, the hints | design section 5 | « Banners and one sentence per failure », « The toast… », « Input » | `banner-error-dark-1080p`, `banner-error-light-720p`, `toast-dark-1080p`, `toast-light-720p`, `hints-controller-…`, `hints-keyboard-…` (`dark-1080p`, `light-720p`) |

**Its window on the desktop** (lot Q-210): it opens at `games::WINDOW` (1280 by 800, fitted to
the work area by the compositor), then asks to be maximized, once the runtime knows the window
(a maximize asked in the same batch as the window was dropped, and the window kept the runtime's
300 by 300). `games::MIN_WINDOW` (1152 by 680) is the smallest size the interface lays out
without cutting a text: the sign-in screen and every step of the onboarding are checked there
(`the_desktop_window_shows_the_onboarding_whole`). The runtime cannot send it to the compositor
as the window's minimum (`xdg_toplevel.set_min_size`), as for Control Room and Evidence: a
window made smaller by hand cuts. In the game mode's session the compositor shows it full screen,
on the main screen, at that screen's saved mode and refresh, wherever the pointer was left; the
games open there too (lot G-04). The game mode runs no gamescope (ADR 0007): the games are
windows of our compositor, and Wine takes the first screen XWayland lists, the main one, for its
primary monitor.

- **Header**: the three sections and the status, below (« The shell », lot J-37).
- **« Accueil »** (lot J-38): the hero across the page, 43 % of its height between 260 and 388
  (`games::hero_height`), so that one shelf shows whole under it at 1280 by 720 and the second
  one peeks at 1920 by 1080. It shows only a game that starts: the game running (« En cours »,
  « Quitter le jeu » held 1.2 s, the interface brought in front of a game that has no window),
  else the last game played that is installed (« Reprendre »), else one installed never played
  (« Prêt à jouer »), with the line read from Steam (« Dernière partie hier · 35 h de jeu »),
  « Jouer » and « Options » (X). No chips: what is checked is on the game's page. Nothing
  installed, the hero says « Installe ton premier jeu » with « Ouvrir la bibliothèque »; no game
  at all, « Aucun jeu dans ta bibliothèque Steam » with « Ouvrir Steam ». The side panel
  « Pendant que tu joues » is gone (issue #870): the card is a row of « Menu », the containers
  paused go to « Accès rapide » over a game (lot J-46), the notifications line was not a setting.
  The home's banners (no network, the dedicated card without its driver) come with the banner
  component of lot J-40. Then
  the shelves, each one line of wide tiles (the game's header picture, 248 by 116, its name, when
  it was played) that slides to keep the focused tile whole: « Récents » (twelve games played at
  most, the hero's left out), « Favoris » (when there is one) and « Lanceurs » (only with a
  launcher other than Steam, whose own interface is « Ouvrir Steam » in « Menu »). « Favoris » is ours
  (`$XDG_CONFIG_HOME/sherlockos/games-favorites`, one id per line): a game of any source can be
  one, from « Ajouter aux favoris » on its page.
- **« Bibliothèque »**: every game in a grid of covers as wide as the screen allows, its filter
  and sort bar above, the search's results (« « Bibliothèque » and the search », lot J-39).
- **A game's page**: see « A game's page » (lot J-41) below.
- **Install**: « Installer » opens our sheet « Installer <jeu> ? » and answers Steam's dialog
  (« How a game is installed » above).
- **Pause and « Reprendre »**: only Steam's own (lot J-45, #864). The global « Mettre en pause »
  stopped Steam's client, and a game running with it: it is gone. A download Steam paused offers
  « Reprendre » (« How a game is installed » above, issue #913, and « Téléchargements » below);
  Steam has no address that pauses one download, so « Mettre en pause » is not offered.
- **Starting a game**: the prefix's Documents are linked first (`documents`), then
  `steam://rungameid/<appid>` is handed to Steam's client through `Client::open` (lot J-44): a
  client not running yet is started by the interface, with `PROTON_LOG=1`; the game's card, and
  MangoHud's variables when it is wanted, are in its own launch options (lots J-43 and Q-321,
  below). A client running off the dedicated card (started from a terminal) is stopped first,
  unless a game runs, and started again on it (lot Q-321). While a game's
  `reaper` process is there (`RunningAppID` may be missing during the game, or left after it,
  issues #866 and #875), the power profile is performance (`powerprofilesctl`), the running
  containers are paused (`docker pause`) and the game scheduler runs (`docs/game-scheduler.md`);
  all go back as found when it ends (lot J-25, `surroundings.rs`). The session runs no
  notification daemon: nothing pops up.
- **Steam's client** starts with the interface in the session, silent, as the desktop starts
  it (lot Q-321): through `sherlockos-gpu-run` when its entry prefers the dedicated card
  (`PrefersNonDefaultGPU=true`, Valve's `steam.desktop` and Flathub's), on a machine with one,
  the rule of the dock and the launcher (`dock::launch::runner_for`, `offload::steam_runner`);
  « Ouvrir Steam » and a game's page in Steam too. Otherwise with the environment the interface
  was started with (`gpu::for_child`, ADR 0018), never the interface's renderer choice
  (`games/tests/gpu_children.rs`). Without an account signed in, a screen asks to sign in once:
  it creates `$XDG_RUNTIME_DIR/sherlockos-steam-signin`, which lets the compositor show Steam's
  sign-in window (lot J-23), and removes it once `loginusers.vdf` names an account that signs in
  by itself. Without Steam installed, a screen says to add the Game module.

**A client that crashes or hangs (issue #863).** `games::client` watches the client it starts:

- **Its end** is seen on the process spawned (`steam`, then `steam.sh`, which stays the parent
  of the client while it runs), reaped with `try_wait` at each look, not only on `steam.pid`. A
  client that ends less than 90 s after its start while `steam.pid` names no live client is a
  crash; one that lived longer resets the count. After **two crashes in a row** the interface no
  longer starts it by itself (it used to every 60 s, without end): a screen says « Steam s'est
  arrêté », that it closed twice right after starting, to restart it or to go back to the desktop
  to read its journal, with « Relancer Steam » (the count forgotten, started again), « Plus
  tard » (the library, the screen not shown again until Steam is back) and « Revenir au bureau »
  (lot J-40).
- **"Running" means answering.** The client's main thread (`/proc/<pid>/task/<pid>`) wakes about
  25 times a second when it answers (measured on the reference laptop, idle). Its context
  switches (`status`) and processor time (`stat`) are read at each look, every second; when
  none of them moved for 30 s the client is **hung** (Steam's own watchdog complains after 15 s,
  « BMainLoop appears to have stalled »). Chosen over Steam's pipe (`steam.pipe` takes commands,
  answers nothing), `steam -ifrunning` (it only checks the pid file, as we did), the web helper
  (alive while the client is hung) and Steam's logs (their wording is Valve's to change): it
  costs two small reads, needs nothing from Steam, and a hung main thread cannot fake it. The
  screen then says « Steam ne répond plus »; « Relancer Steam » ends it and starts it again. A zombie
  is not running.
- **Ending the client**: told `-shutdown` when it answers, ended at once when hung, ended when
  still there after 40 s. Ended means `SIGTERM`, then `SIGKILL` after 5 s, sent only to the
  process spawned and everything under it, and to the process of `steam.pid` and everything
  under it (read from the parents in `/proc`): never another process of the user. « Annuler »
  no longer fails with « Steam's client did not stop within 40s ».
- **A download stuck**: a download (or one in Steam's queue) that received no byte for 3 min,
  while nothing else downloads and Steam has not paused it, says on its card « Bloqué :
  Steam ne répond plus », « Bloqué : Steam est fermé », or « Bloqué : rien reçu depuis 4 min »
  instead of « En attente » forever.

Not tried on the reference laptop: a real crash or hang of Steam's client (the tests use a
fake `steam` program, the hang a script blocked in a read that ignores `SIGTERM`).

**Controller.** The event devices udev marks `ID_INPUT_JOYSTICK` are read directly
(`pad.rs`, found again every 2 s): the cross and the left stick move the focus (the stick with a
band so that it moves once per push); the other buttons follow the map of lot J-35 below. The
keyboard has the same map.
A keyboard arrow within 150 ms of the same move of a controller is Steam's copy of it (its
desktop configuration) and is left out. A direction held moves again after 400 ms, then every 120 ms
(`pad::Repeat`), the cross's buttons, its axes and the stick alike.

**The game reads the controllers too** (issue #867). While a game runs (Steam's
`RunningAppID`) or while another window has the keyboard (the main window's `Focused` and
`Unfocused`, from the compositor's `wl_keyboard` enter and leave), the interface acts on the guide
button only, which opens the Quick Access menu; the menu, once open, takes the controller as
before (`pad::heeded`). Steam Input's virtual controller (`28de:11ff`) and any controller made
through `uinput` (an input device under `/sys/devices/virtual/input`) are stand-ins: copies of
a real one's presses, read only while no real controller is there, and not listed beside it.
A controller paired over Bluetooth Low Energy sits under `/sys/devices/virtual/misc/uhid` and is
a real one. Not tried with a controller in hand: no controller was at the reference laptop. Every part reachable has a ring of the accent when
focused (`focus.rs`: rows of parts, up and down keep the column).

**Controllers by their maker** (lot J-28): each controller is told by its vendor (`id/vendor`
of its event device) and its name: Sony's are PlayStation, Nintendo's and 8BitDo's Nintendo,
Microsoft's, Logitech's, PowerA's, PDP's and Valve's Xbox, an unknown one Xbox. The hints at the
bottom draw the marks of the controller used last: A B X Y and LB RB on Xbox, ✕ ◯ □ △ (drawn,
not a font's) and L1 R1 on PlayStation, Nintendo's swapped letters (B at the bottom, A on the
right) and L R. The buttons are read by their place, as the Linux gamepad specification names
them: the bottom one always chooses.

- **« Manettes »** (lot J-52, board `JeuManettes`): a page one level under « Menu », one card
  per controller plugged in or paired: its name, the tag « Utilisée » on the one pressed last
  (`pad::Event::Used`, told once until another one is pressed), « Bluetooth » or « USB »
  (`id/bustype` of the input device, 5 or 3), « Batterie 80 % » when the driver gives it
  (`power_supply/*/capacity` of the HID device) or « Sur secteur » when it charges (its `status`
  is `Charging` or `Full`), and « Tester la vibration » when it can vibrate (`EV_FF` in its
  capabilities). Only what was read is said: a cable without a battery says « USB » alone.
  Beside them the card « Boutons », the map of section 4 of the design in the marks of the
  controller used last, whatever the input used now. No controller: « Aucune manette
  détectée. » and how to make one appear. Captures `games-controllers-<theme>-<1080p|720p>`
  and `games-controllers-none-<theme>-<1080p|720p>`; the dark 1080p and light 720p ones are
  visual references.
- **Pairing a controller** (lot J-52b): « Appairer une manette Bluetooth » under the cards opens
  a second page, « Mets la manette en mode appairage. ». While it is open BlueZ looks for
  devices around (`Adapter1.StartDiscovery` on the first adapter, switched on first when it is
  off) and the page lists the controllers found and not paired yet
  (`system_services::bluetooth::controllers_found`: BlueZ's icon `input-gaming`), read again at
  each change BlueZ announces. A on one pairs it with the agent the bar and Control Room use
  (`bluetooth::pair`: `Pair`, then `Trusted` and `Connect`); a « Just Works » pairing, the
  controllers' usual one, asks nothing. A code the agent asks to confirm shows with
  « Confirmer » (A); B refuses it. Paired: « Manette appairée. » and back on « Manettes »,
  where its card comes with its input device. Failed: « L'appairage a échoué. … » under the
  title. B, or a pairing done, stops the scan; leaving cancels a pairing under way. No adapter:
  « Bluetooth absent. ». Captures `games-controllers-pair-` and `games-controllers-code-<theme>-<size>`;
  `games-controllers-pair-dark-1080p` and `-light-720p` are references.
- **Vibration**: a rumble effect uploaded (`EVIOCSFF`) and played (an `EV_FF` event) on the
  event device, opened writable when the session may; a short one when a held action is done.
- **Held to confirm**: « Désinstaller » is confirmed by holding the bottom
  button 1.2 s (or Enter, or the pointer): the frame fills as it is held, letting go before
  does nothing.
- **On-screen keyboard** (`osk.rs`): AZERTY as the system's default, digits, French accents on
  their own keys, capitals, space, erase. The bottom button types, X erases, Y types a space,
  Start shows the results, B cancels (lot J-35). The search uses it with a controller (lot J-39),
  the Quick Access menu's Wi-Fi password too.

## Input: the button map, the keyboard, the hints (lot J-35)

The map of `docs/design/game-mode-ux.md` (section 4). Buttons are read by their place
(`pad.rs`, `Press`); `input::key` maps the keys onto them.

| Button | Key | Does |
| --- | --- | --- |
| Cross, left stick | Arrows | Move the focus |
| A | Enter, Space | The focused part. Space types a space while the on-screen keyboard is open |
| B | Escape, Backspace | Back one level. In the on-screen keyboard: « Annuler », the text cleared, the focus given back |
| X | F2, the Menu key | The « Options » panel of the focused game: a cover, a tile, a download, the page (lot J-42) |
| Y | Ctrl + F | « Rechercher »: the on-screen keyboard. In it, a space |
| ≡ (Start) | F10 | « Menu », the panel of J-36 (below), which ≡ closes again, the focus given back. In the on-screen keyboard: « Voir les résultats » |
| ⧉ (View, Select) | F3 | Nothing yet: « Trier et filtrer » comes with the library (J-39) |
| LB, RB | Shift + Tab, Tab | Previous, next section, at the top level only |
| LT, RT | Page Up, Page Down | One screen up or down in a grid, never past its first or last line |
| — | Home, End | The first and the last cover of the grid |
| ◉ (guide) | Super alone (pressed then released with nothing in between), Super + G | « Accès rapide » (the compositor's keys, lot J-55) |

The triggers are read as buttons (`BTN_TL2`, `BTN_TR2`: Nintendo's), as axes (`ABS_Z`,
`ABS_RZ`: Xbox's driver) or as both (PlayStation's), one press either way; an axis counts as a
trigger only when it rests at its low end, since some controllers give `ABS_Z` to their right
stick. A press past 60 % of the run, a release under 30 %.

**The input used last** (`input::Used`): a controller, the keyboard or the pointer (a click or
the wheel; a click within 150 ms of a controller's press is Steam's copy of it). At start, before
any input, a controller if one is plugged in, the keyboard otherwise; when the last controller
goes, the keyboard. The input does not change while a confirmation is held. With a controller
the hints draw its family's marks (A B X Y, ✕ ◯ □ △, Nintendo's letters; Xbox's Menu and View
buttons drawn as ≡ and ⧉, LT RT, L2 R2, ZL ZR); with the keyboard or the pointer, key caps
(« Entrée », « Échap », « F2 », « Ctrl F », « F10 », « Tab »…). Under the pointer the focus ring
is hidden until a key or a button is pressed. The marks cross-fade over `motion::GLYPH_FADE`.

**The hint bar** (`App::hints`) is computed from the focused part, the main hint first with a
cream mark, and a button that would do nothing there has no hint: « Jouer » on « Jouer »,
« Ouvrir » on a cover, « Options » only on a game, « Page » only inside a grid taller than the
screen, « B » naming the section a game's page goes back to, or « Revenir en haut » below the
top of a section. LB and RB are not hinted: their marks are at the ends of the header's
sections. In the on-screen keyboard: « Taper »,
« Effacer », « Espace », « Voir les résultats », « Annuler » with a controller; with a physical
keyboard, which types its own letters, Enter shows the results and the hints say so.

Captures: `games-hints-<controller|keyboard>-<theme>-<1080p|720p>` (`captures_of_the_hint_bar`).
Not tried with a controller in hand: the triggers of a real Xbox, PlayStation or Nintendo
controller were not pressed.

## The shell: three sections, B, the focus given back (lot J-37)

Three sections at the top level (`Tab`): « Accueil », « Bibliothèque », « Téléchargements ».
The tabs « Récents », « Favoris » and « Manettes » went: the first two are shelves of the home,
« Manettes » a page under « Menu » (`Screen::Controllers`).

**The header** shows the sections between the marks of LB and RB (« Maj Tab » and « Tab » with
the keyboard), the current one in cream, « Téléchargements » with the number under way; on the
right the search field with the mark of Y, the controller used last (the family whose marks are
drawn) with its charge when its driver gives it, the network, the time, and the round button of
« Menu » with the mark of ≡. The network is NetworkManager's `State`, read every second with the
library's downloads on one connection to the system bus kept for it: from `CONNECTED_SITE` (60)
up, its icon; below, « Hors ligne » in amber; nothing without NetworkManager. « Bureau » and
« Mode jeu actif » went (« Revenir au bureau » is in « Menu »). The header is not in the focus
path: LB RB, Y and ≡ reach its parts, and the pointer clicks them. A message screen (Steam not
installed, signed out, crashed or hung) has no header: its buttons say the way out
(« Revenir au bureau » on the first two).

**One level down** (a game's page, « Manettes »), a back button replaces the header and names
where B leads: « ‹ Accueil », « ‹ Bibliothèque », « ‹ Téléchargements », or « ‹ Retour » for
« Manettes » opened over a game's page. It is not in the focus path either: B is what it does.

**B**: a sheet closes and gives the focus back to the button that opened it; a level down goes
back to where it was opened; in a section, below its first row, B goes back to its first part
(« Jouer » on the home); at the top it does nothing. LB and RB act at the top level only.

**The focus given back**: each section keeps its focus and the part it was on; shown again, the
same part has the focus, found again where it moved when the library was read in another order.
The search (Y, Ctrl + F, the field) shows « Bibliothèque », where its results are; « Annuler »
goes back to the screen and the part it started from.

Captures: `games-home-<theme>`, `games-home-shelves-dark` (the second shelf focused, the hero
gone), `games-grid-<theme>` (« Bibliothèque »), `games-page-<theme>` (its back button); the
home's states of lot J-38, `games-home-<theme>-<size>`, `games-home-playing-<theme>-<size>` and
`games-home-first-game-<theme>-<size>` at 1080p and 720p.

## « Bibliothèque » and the search (lot J-39)

`docs/design/game-mode-ux.md` 6.3, boards `JeuBibliotheque` and `JeuRecherche`.

**The grid** has as many columns as covers 176 wide at least fit between the margins
(`App::columns`: 6 at 1280 × 720, 7 at 1440 × 900 and 1920 × 1080, 9 at 4K with a scale of 2),
each cover as tall as Steam's (2 by 3). Under a cover, its name cut with « … », and a second line
only when there is something to say: « En cours » in green after a dot, « Non installé » and
« En attente » on a cover dimmed to 45 %, the percentage of a download with its bar on the
cover (grey and « En pause » while paused), « Mise à jour » for an installed game waiting for
its launcher, « Vérification… », « Fichiers manquants » in amber. « Proton » and « Natif » are
no longer on the covers: the page says it.

**The bar** above it: the filter « Tous », « Installés », « Favoris »; « Trier par » with the
order, A going to the next one (« Dernière partie », « Nom », « Taille », « Temps de jeu »); on
the right « 14 jeux, 8 installés ». ⧉ or F3 puts the focus on the chosen filter, again goes back
to the grid; up from the first line reaches it too. The section opens on its first cover, and B
leads back there. A filter with nothing says so (« Aucun jeu installé. », « Aucun favori. … »).
The filter and the order last while the interface runs.

**The search**: Y, Ctrl + F, the header's field, or a letter or a digit typed at the top level.
The field holds the caret, ringed. With a controller the on-screen keyboard opens at the bottom
and the results show above it as one shelf of wide tiles (« 3 jeux pour « ne » »), never under
it; ≡ shows them as the grid, the focus on the first. A physical keyboard types without the
on-screen keyboard (a key of it, or a letter, drops it; a controller's button brings it back):
the grid filters as it types, Enter or Down shows the results. B clears the text and goes back
to where the search started; « Effacer la recherche » when nothing matches. Leaving the section
clears the text; a game's page opened from the results keeps it.

Captures (`captures_of_the_library`): `games-library-<theme>-<1080p|720p>` and
`games-search-<theme>-<1080p|720p>`, dark at 1920 × 1080 and light at 1280 × 720 among the visual
references.

## Banners and one sentence per failure (lot J-40, issue #872)

Nothing the interface says when something fails is an error's own words: each failure is a case
of `notice::Failure` with its French sentence and what to do next (`games-notice.ftl`), and the
raw error goes to the journal only (`notice::failed`, a warning). A change of a game is handed
its failure when it starts (`App::change`): « Impossible de désinstaller Nébuleuse. Ferme le jeu
s'il est en cours, puis réessaie. », « Steam n'a pas répondu. Réessaie dans un instant. » for an
install, a verification, a pause or a launch Steam did not take, « Impossible de changer la
version de Proton… », and so on. « Vérifier les fichiers » while the game downloads is refused
before Steam is asked: « Steam télécharge déjà ce jeu. » A sentence names a game, a launcher or
a network by its name and never agrees a word with it. The failures of a setting of « Accès
rapide » (« Service du son indisponible. », « Mot de passe refusé par le réseau Maison. »…) need
no answer: they are said in a toast, and tried again from the panel.

**The banner** (`view/notice.rs`) is under the header across the page (under the back button on
a game's page): an icon, amber for a warning and salmon for an error, the sentence, one action.
It says, in this order: what failed last, with « Fermer », until it is closed or another action
starts; Steam stopped once « Plus tard » was chosen on its message screen, with « Relancer
Steam », while it lasts; no network on « Accueil » and « Téléchargements », with « Wi-Fi »
(« Accès rapide »). Up from the content's top reaches its action; down or B goes back.

Captures: `games-banner-error-<theme>-<1080p|720p>` (`a_failed_change_says_its_sentence_in_a_banner`).

## The toast, the capture's toast, the message screen (lot J-40, issue #881)

- **The toast** (`view/toast.rs`, `app/toast.rs`), bottom centre above the hints: a result that
  needs no answer (« Terminé. », « Capture enregistrée dans Images. »). It shows 4 s
  (`games::TOAST`) and never takes the focus. Over a game or another window it is drawn in a
  strip of its own at the bottom of the screen (layer `sherlockos-games-toast`, overlay, no
  keyboard, the pointer going through). It replaces the small grey line at the bottom right and
  under a game's page.
- **The capture** of « Accès rapide »: the menu leaves the screen, the request file is written
  (`sherlockos-screenshot-request`), and the toast says it saved once the compositor took the
  request (it removes the file when it draws the screen); a request not taken in 3 s is taken
  back, so that no capture comes later, and the toast says « Impossible d'enregistrer la
  capture. » The compositor's own notification is absent in the game mode: this toast is the
  feedback (#881).
- **The message screen** replaces everything when the library cannot be used (design 6.12): an
  icon, a title of 36, two sentences at most, three buttons at most, the first focused.
  « Steam s'est arrêté »: « Steam s'est fermé deux fois juste après son démarrage. Relance Steam,
  ou reviens au bureau pour consulter son journal. » with « Relancer Steam », « Plus tard »,
  « Revenir au bureau ». « Steam ne répond plus »: « Relance Steam pour retrouver ta
  bibliothèque. Un jeu en cours sera fermé. » with « Relancer Steam », « Plus tard ». « Steam
  n'est pas installé » and « Connecte-toi à Steam » (« Se connecter à Steam »).

Captures: `games-toast-<theme>-<1080p|720p>` (`captures_of_the_toast_of_a_capture`), the
message screens `games-steam-crashed-…` and `games-steam-stalled-…` (`captures_of_steam_down`).

## Look and movement (lot J-27)

The interface talks to the sources of games only (`games::source`): Steam's client is configured
through `Source::configure` (the dedicated card's variables), a game's Proton or native state and
its Documents' link come from `Source::details`, read with the library.

- **Behind everything**, the focused game's hero picture, small (320 pixels wide) and blurred,
  under a scrim of the page's own color that darkens downwards; it crosses to the next game's in
  420 ms when the focus moves, and slides 6 pixels per column of the focus (parallax, 500 ms).
- **The focused cover** grows to 107 % in 150 ms over its neighbours, with a ring of the accent
  over its picture and a green glow under it. A new screen comes in from 18 pixels lower under a
  veil that fades in 260 ms. Every movement is an eased tween read at the frame's time; frames
  are asked for only while something moves.
- **Scrolling**: the grid is a scrollable without bars that the focus moves (a 220 ms slide,
  `iced::widget::operation::scroll_to`), so that its lines are laid out whole and clipped; the hero
  leaves room once the focus is below the grid's first line, or on it when that line would not
  fit whole under the hero (a small laptop).
- **The wheel and the touchpad** (lot J-58, as on a console or Steam's Big Picture): they
  scroll the grid freely, the library's and the home's page alike, and the focus stays on its
  tile, its ring and its grown copy going with the line. The focused tile grown at the edge of
  its line is moved in by its growth at most, less and less once the line goes past the edge
  (`view::moved_in`), so that a scrolled tile is cut as its neighbours are instead of staying
  pinned while the rest moves (the bug the owner saw). A turn of the wheel stops the slide under
  way; the next frames leave the grid where the wheel put it. Only a key or the stick moving the
  focus brings the view back to it, in a slide from where the wheel left the grid (its offset read
  through `on_scroll`), not a jump. The home's lines of tiles never take the wheel
  (`view/unwheeled.rs`): a sideways swipe no longer slides a line under its focused tile, and a
  slanted one scrolls the page. Tests: `wheel.rs`, the simulator scrolled by a notch and by
  pixels, at 1280 by 720 and 1920 by 1080.
- **Loading**: until the library is read once, placeholders of the hero, the panel and a line of
  covers breathe between two opacities.
- **The theme and the Accessibility settings** (lot UX-03): the interface follows the
  appearance file as the desktop's programs do (`shell::appearance`, `shell::apply_appearance`
  before the first frame). Until then it read neither: dark whatever the session, and moving
  whatever Control Room said. When nothing may move (« Réduire les animations », « Effets
  visuels : Aucun »), the cover is at its size, a screen and a panel are in place, the
  background is the next game's, the grid is where the focus is, the placeholders keep one
  opacity, and no frame is asked for (`motion.rs`, test
  `when_nothing_may_move_everything_is_at_its_end`).
- **A sheet and the toast arrive** (lot UX-11): a sheet over a game's page (install,
  uninstall, Sherlock's) grows into place from 96 % while its veil fades in, in
  250 ms, and the toast rises 16 px into place while it fades in, as every sheet and every
  toast of the desktop do (`motion::Appear::SHEET` and `TOAST` of the kit). `App::update` sees
  it: a sheet that was not there, a toast that says something else; a move inside the sheet
  and the same words again start nothing. Frames are asked until each is in place, and under
  « Réduire les animations » both are there at once. They still leave at once. The rest of the
  movements stays on the game mode's own `Tween` (`motion.rs`). Tests:
  `a_sheet_and_a_toast_arrive_as_the_kit_says`,
  `a_sheet_that_opens_and_a_toast_that_speaks_arrive`; pictures a third of the way in, for the
  eye: `captures_of_a_sheet_and_a_toast_on_their_way_in`.
- **A press is seen** (lot UX-32d, the owner: « quand on clic sur un bouton il faudrait un
  petit retour »): every button of the interface (the tabs, the search, « Jouer », « Options »,
  the covers, the launchers' tiles, the rows of the downloads and of the panels, the keys of
  the on-screen keyboard, the sheets' choices, the onboarding's buttons) sinks as the kit's
  controls do (`metrics::PRESS_SCALE`, 3 px a side at most) and takes its style's press
  color, which is now a step past its hover (`look::action`, `row`, `key`, `back`, `tab`,
  `choice`; « Jouer » already had one). A or Enter shows the same press on what has the focus,
  for `look::PRESS_HELD` (180 ms, the kit's whole press), so that the controller's click is
  seen as the mouse's is: `App::shows_press` (the target chosen, or the focus when A was
  pressed), `view::pressing`. Under « Réduire les animations » the color alone. What is held
  to confirm (« Quitter le jeu », « Annuler » a download) keeps its fill that grows.
- **Pictures** are cropped to the box they fill, with their corners rounded, by the interface
  itself (`picture.rs`): the renderers neither crop nor round a picture.
- **Size**: the board's sizes, scaled with the screen (at 1920 by 1080, 1.2: read from a sofa),
  never below 1 nor above 2. Texts of 14 to 16 pixels, titles of 20 to 44. The screen's size is
  read when the window opens (`window::Event::Opened`) and whenever it changes: in the game mode's
  session the window is full screen from its first frame and never resized, and without the
  first it was laid out at the board's 1440 by 900 on a larger screen (issue #854). Only the main
  window's size counts, not the Quick Access menu's.

**Captures** (`src/captures.rs`, fictional games drawn as discs on a color, no game's real art):
`games-home-dark`, `games-home-light`, `games-grid-dark`, `games-grid-light`, `games-page-dark`,
`games-page-light`, `games-home-shelves-dark`, `games-downloads-dark`, `games-page-to-install-dark`,
`games-uninstall-dark`, `games-home-1280x720`, `games-loading-1280x720`, and since J-28
`games-controllers-playstation`,
`games-controllers-nintendo`, `games-uninstall-held`, and since issue #854
`games-to-install-<theme>-<1080p|720p>` (`captures_of_a_library_to_install`: twelve games, none
installed, the window opened at the screen's size; two of them in `docs/games/`), since issue
#862 `games-install-asked-<theme>-<1080p|720p>` (`captures_of_an_install_asked`: « Installer »
handed to Steam, no sheet of ours; two of them in `docs/games/`), written to
`target/tmp/`. The visual references are listed by screen in « The interface » (lot J-54).

## The Quick Access menu (lots J-29 and J-46)

The guide button of a controller (Xbox, PS, Home), Super alone (lot J-55) or Super + G opens « Accès rapide », over a
game and in the interface alike: the compositor starts `sherlockos-games --quick-access`, which
hands the toggle to the running interface through its single-instance service
(`launcher::service`, socket `sherlockos-games` in `$XDG_RUNTIME_DIR`); the controllers are read
by the interface itself, the game holding the keyboard or not. The interface connects on the
compositor's shell socket (`shell_protocol::connect`), the only one that offers anchored
surfaces: on the ordinary socket the menu never opened (issue #973). It is a surface of the overlay
layer covering the screen, in front of a game in full screen (the compositor composes the frame
while it is open); it takes the keyboard while it is open only, and closing it gives the game its
focus back. Since lot J-46 it draws the panel of lot J-36 (`view/quick.rs` on `view/panel.rs`),
as its board in `docs/design/planches`: 440 wide on the right, sliding in, over what runs dimmed a little;
its title with the controller's charge (and the computer's battery when it has one) and the
time. B goes back from a second page, then closes it, as the guide button, Super, Super + G and a click
on the dimmed part do. Rows are 46 high below 800 of height, where the list scrolls with the
focus and « Revenir au bureau » stays pinned at the bottom.

| Part | What it does | Through |
| --- | --- | --- |
| The game running, only then | Its cover, its name, « En cours depuis 42 min » (since the interface saw it start; « En cours » when it ran before the library was read). « Revenir au jeu », focused, closes the panel and brings the game in front (#916); « Quitter le jeu » held 1.2 s: Steam's `reaper` of the game (`SteamLaunch AppId=<appid>`) is told to end, as Steam's « Arrêter » | `Source::stop` |
| « Son » | The default output's volume, by 5 % with left and right; A mutes. With two outputs or more (speakers, a television's HDMI, a headset), X opens « Sortie audio »: A on one sends the sound there, the streams playing with it (lot J-61; the panel has no room for a row of its own, the hint « X Sortie audio » shows on the volume) | `pactl` or `wpctl` (`system-services`); `Pactl::set_default_moving`, as « Paramètres » |
| « Luminosité » | The screen's brightness, by 5 %, never below 5 % | logind |
| « Wi-Fi », « Bluetooth » | Side by side, each with its switch. A on « Wi-Fi » turns it on; on, it opens its page: the switch first (A turns it off), then the networks around, a secured one asking its password on the on-screen keyboard | NetworkManager, BlueZ |
| « Performances » | « Limite d'images » (« Aucune », 30, 40, 60, 90, 120 par seconde, at once in the game running), only with MangoHud; « Énergie » (« Économie », « Équilibré », « Performance »). Left and right change them; A opens their page of choices, on the one chosen. « Compteur de performances », only while a Steam game or a game added by hand (lot G-14e) runs and with MangoHud: the switch of its « Options » (lot J-42), MangoHud's overlay shown or hidden at once | MangoHud, power-profiles-daemon |
| « Outils » | « Capture »: the panel closes, then a screenshot of the screen, as Print Screen. « Discord »: opens Discord over the game; shows or hides its window once open (lot Q-220); absent, installs its Flatpak from Flathub first. Its states are those of « Discord's states » below (lot J-49) | the compositor, `flatpak` |
| « Fenêtres », only when another window is open in the mode (lot J-47, #878) | One row per window, its title: a browser opened from Steam, a program a game started. A shows it in front with the keyboard (the panel closes, out of its minimized state); X (F2 on a keyboard) asks its application to close it, its row gone at once, back at the next read if the application kept it (a question about unsaved work). Not listed: the interface, the companions (Discord and the RSI Launcher, their rows in « Outils », ADR 0066), a game Steam started, a dialog with a parent | the compositor (`game_windows.rs`): `$XDG_RUNTIME_DIR/sherlockos-game-windows` read, `sherlockos-game-window-request` written |
| One line, only when true | « 3 conteneurs sont en pause pendant le jeu. »: the containers `surroundings` paused for the game (lot J-25) | `docker` |
| « Paramètres » (lot J-59) | The settings of the game mode (below), shown in this surface, over a game too; B gives the panel back. Under the networks of « Wi-Fi », « Plus de réglages » opens them on the Wi-Fi | `crate::settings` |
| « Revenir au bureau » | `sherlockos-mode desktop`, after « Revenir au bureau ? » when something would be lost (below) | the session |

Removed by lot J-46 (design 6.8): « Terminal » (a terminal over a game, driven by a controller,
has no user; the desktop has it), « Notifications coupées pendant le jeu » (a constant: the game
mode runs no notification daemon) and Sherlock's word (he cannot read the journal of a game that
still runs; he is offered when it stops). Tests: the rows as the machine has them, the values and
the second pages (`quick.rs`), the strip and the hold (`app/tests.rs`). Captures
(`captures_of_quick_access`): `games-quick-access-<state><theme>-<1080p|720p>` over a game, its
page « Limite d'images » (`fps-`), over the interface (`interface-`) and with two other windows
(`windows-`, lot J-47); the two of the board and the two of « Fenêtres » are visual references. **Not verified on a machine**: the panel over a real game in full screen, the
counter's switch shown at once by MangoHud under Proton.

- **Frame limit**: the gaming module brings MangoHud (`mangohud`, `lib32-mangohud`). A game
  whose « Compteur de performances » is on, or any game while a frame limit is chosen, starts
  with `MANGOHUD=1` and `MANGOHUD_CONFIGFILE=$XDG_STATE_HOME/sherlockos/mangohud.conf` (`~/.local/state` by default: Steam's container shares the home, not `$XDG_RUNTIME_DIR`)
  (`no_display`, `fps_limit=…`) in its own launch options (lot Q-321), MangoHud's overlay hidden
  unless its counter is on; MangoHud reads the file again when the menu changes it. Any other
  game starts without MangoHud: a limit chosen over it applies at its next launch. The file is
  written only when its values change: MangoHud 0.8.4 reloads it in every Vulkan instance at
  once, without a lock (its issue 2253). Without MangoHud, the row is not shown.
- **Discord**: never bundled. Its Flatpak (`com.discordapp.Discord`, user installation from
  Flathub) or the distribution's `discord`. Flathub is a remote of the system installation only
  (it comes with Arch's `flatpak` package), so the install (`quick::install_discord`, for the
  menu and the onboarding alike) first adds it to the user installation
  (`flatpak remote-add --user --if-not-exists flathub https://dl.flathub.org/repo/flathub.flatpakrepo`),
  then runs `flatpak install --user --noninteractive flathub com.discordapp.Discord`. When one of
  them fails, the banner says « Impossible d'installer Discord. Vérifie la connexion, puis
  réessaie. » and the journal keeps flatpak's own last error line (200 characters at most), or
  its exit code when it wrote nothing (lot J-40). Its window is the game mode's
  panel (lot Q-220, `docs/compositor.md`): the compositor puts it over everything, centred, and
  says in `$XDG_RUNTIME_DIR/sherlockos-companions` whether it is shown or hidden (`discord
  shown`); the interface reads that file each second (`quick::discord_panel`, shared with
  « Menu ») and asks `show discord` or `hide discord` in `sherlockos-companion-request`
  (`quick::ask_panel`). While it shows,
  the band under it says that Discord runs on once hidden and, while a controller is used,
  « Discord se pilote à la souris ou au clavier. » (lot J-49), with « Masquer Discord »; B hides
  it too, and the
  controller's other presses do nothing unseen behind it. Hidden, Discord runs on, a call with
  it. For the games' « Rich
  Presence », the Flatpak's sockets (`$XDG_RUNTIME_DIR/app/com.discordapp.Discord/discord-ipc-N`)
  are linked at the top of the runtime folder, where the games look for them; Steam's container
  for Linux games shares that folder. **Push to talk** (lot J-16): Discord hears its keybinds
  over the game, hidden or shown, when they are keys that type nothing (F13, a function key),
  keys held with Ctrl, Alt or Super, or a mouse side button; not a letter alone, which the
  compositor never gives the X server while another window has the keyboard (`x11-keys` of
  `keyboard.conf`, « Keys for X11 applications » in `docs/compositor.md`).
- **Back to the game** (issue #916): a game that lost the keyboard often minimizes itself, and
  the game mode has no dock. « Jouer » on the game running reads « Revenir au jeu » and starts
  nothing: it writes the game's Steam app id in `$XDG_RUNTIME_DIR/sherlockos-game-front`
  (`quick::ask_game_front`), and the compositor brings its window back in front within half a
  second (`docs/compositor.md`). Closing the Quick Access menu (guide button, Super + G, B) while
  a game runs asks the same. Under the menu, a game that minimizes itself stays on the screen
  (issue #976, `docs/compositor.md`): the menu shows over the game, and « Capture » captures it.
- **Screenshot**: the menu writes `$XDG_RUNTIME_DIR/sherlockos-screenshot-request` 350 ms after
  closing; the compositor of the game mode takes it within half a second and removes the file.

- **Discord's states** (lot J-49): the tile of « Accès rapide », the row of « Menu » and the
  card of the first start say the same, from `App::discord_state` (one function: the first
  start's card calls it too, with `discord_words` for its words). `quick::discord_now` reads it
  once a second off what is there: its program, its sockets, the compositor's file of its
  window, an install running, `flatpak`. Not installed: « Installer Discord » on the tile,
  « Non installé » in the menu. No `flatpak` and no `discord`: greyed, « Flatpak n'est pas
  installé sur l'ordinateur. », A does nothing. Installing: « Installation de Discord… 40 % »,
  the percentage flatpak writes as it goes (`quick::install_progress`, its output read on one
  pipe with its errors); before flatpak says one, the time it has been installing. Installed:
  « Discord », « Installé ». Open (its socket or its window): « Discord », a green dot,
  « Ouvert »; X on the tile or on its row of « Menu », « Quitter Discord » (lot G-12), ends its Flatpak (`flatpak kill
  com.discordapp.Discord`; the distribution's `discord` is not ended from here). Its install
  failed: the banner « Impossible d'installer Discord. Vérifie la connexion, puis réessaie. »
  with « Réessayer », which installs it again. « Connecté » is never written for Discord.
  Captures `games-quick-access-discord-<open|no-flatpak|installing>-<theme>-<size>` and
  `games-menu-*`. **Not verified on a machine**: the percentage of a real `flatpak install`
  written to a pipe (flatpak may write it only to a terminal: the time shows then), and X ending
  a call in progress.

- **Companions** (ADR 0066, lot G-12): Discord and the RSI Launcher are never lost in the game
  mode. The compositor's cross (and any close request it would send, a minimize too) hides a
  companion's windows instead of closing them (`docs/compositor.md`); « Quitter Discord » is the
  only way to end Discord from the mode. While the RSI Launcher runs (its process `RSI
  Launcher.exe`, or a window the compositor lists), a row « RSI Launcher » sits under « Outils »
  with where its window is: « Ouvert » (a green dot), « Masqué », « En arrière-plan » (running
  without a window, in its tray). A, « Ouvrir », brings it back: a hidden or minimized window
  through the compositor (`show rsi-launcher`); without a window, its tray item's `Activate`
  when a `StatusNotifierWatcher` answers (`tray.rs`; the interface serves one in the game mode
  since lot G-12b, below), else the launcher started again (`Source::launcher`), which brings the one running in
  front. Discord's tile does the same when Discord runs without a window: its tray item, else
  `flatpak run` (or `discord`) again, which Discord's single instance turns into its window.
  **Discord started again**: in the game mode's session, when Discord's process (`Discord`,
  the user's, read in `/proc` each second) went away while the player had not asked « Quitter
  Discord », the interface starts it again, three times in ten minutes at most
  (`quick::restart_due`); Discord's own « Quit » (Ctrl + Q) counts as gone. Tests:
  `discord_gone_is_started_again_a_few_times`, `a_companion_runs_when_its_process_is_there`,
  `the_rsi_launcher_has_a_row_while_it_runs` (`quick.rs`), `companions_are_quit_in_words_and_brought_back`
  (`app/tests.rs`), the tray's addresses (`tray.rs`). **Not verified on a machine**: Discord and
  the RSI Launcher hidden by the cross then shown again, Discord's single instance showing its
  window on a second `flatpak run`, the RSI Launcher's under Wine, a tray item's names.

- **The notification area** (ADR 0066, lot G-12b): the game mode's session has no bar, so the
  interface started with `--session` serves `org.kde.StatusNotifierWatcher` on the session bus
  itself (`tray::serve`, a thread of its own; the watcher of the crate `status-notifier`, moved
  out of the bar and shared with it), and is its host. Where another watcher answers already it
  is left alone and its items are read. Each read of « Accès rapide » reads the items registered
  (`tray::items`): every one that is not `Passive`, after the companions, under « Zone de
  notification », its name (its title, else its tooltip's, else its id) and its icon (its name
  in `IconThemePath`, then in the icon theme, else its pixels; its attention icon while it needs
  attention). A, « Ouvrir », sends `Activate`, what a click on its icon does, and closes the
  panel for the window the application shows (Discord's, the RSI Launcher's under Wine); X,
  « Menu », reads its `com.canonical.dbusmenu` menu (`AboutToShow`, then `GetLayout` one level)
  and opens it as a page of the panel titled with its name: its entries, a check mark or radio
  choice as a choice, a chevron on one that opens a menu of its own (a level more, titled with
  the entry; B goes back a level, then to the first page), one that is disabled shown and not
  chosen; A on an entry sends `Event` « clicked » and closes the panel. An item without a menu
  on the bus gets `ContextMenu`, for the application to show its own. An item that is only a
  menu (`ItemIsMenu`) opens it on A too. Every call has a 1.5 s limit and runs off the
  interface thread. Tests: `the_notification_area_s_icons_and_their_menus` (`quick.rs`),
  `an_item_is_read_activated_and_its_menu_used` (`tray.rs`, on a private bus with its own
  `dbus-daemon`: the watcher served, an item read with its pixels, a passive one left out,
  `Activate`, the menu read, an entry clicked). **Not verified on a machine**: Discord's and
  Wine's real items and menus in the game mode, an application that registers before the
  interface took the name (libappindicator and Electron register again when it appears).

**Not verified on a machine** (the reference laptop was not used): Steam's client also opens
its own overlay on the guide button when Steam Input handles the controller; MangoHud reading
its file again under Proton; the Rich Presence of a Proton game through the link; Discord's
window over a game in full screen and the focus coming back to the game when it closes.

**Discord's panel** (lot Q-220). Tests: the compositor's decision (`game_panel.rs`: only Discord
in the game mode, its place at 1080p and on a laptop, the state file) and, headless, a Discord
window hidden then shown again at its place, sized, with the keyboard (`tests/headless.rs`); the
tile's choice and the files (`quick.rs`); in the interface, B over Discord, the tile showing and
hiding it, A ending its sign-in frame (`app/tests.rs`). Captures (`captures_of_discord_over_the_screen`):
`games-discord-over-<theme>-<1080p|laptop>` under a stand-in for Discord's window, and
`games-quick-access-discord-shown`. **Not verified on a machine**: Discord's own window taking the
size asked (it may keep its saved size: it is then centred at it), Discord's sign-in under the
game mode, a call going on while hidden, and its X11 window (the Flatpak maps on Wayland on the
reference laptop).

## Sherlock and « Prêt à jouer » in the Games interface (lot J-31)

- **« Demander à Sherlock »** on a game's page opens Sherlock's sheet over the page (the top face
  button called him until lot J-35; it searches now). His steps come one after the other (« Je
  lis le journal Proton », « Je regarde la version de Proton », « Je cherche un anti-triche »,
  « Je vérifie le préfixe et les Documents ») while `games::compat::diagnose` runs off the
  interface thread (lot J-30), then what he found (each cause with its first line of log as
  data), his verdict, and the fixes to choose. Nothing changes before the user chooses one;
  remaking the prefix is held. An anti-cheat that refuses Linux leaves no fix at all.
- **The checks before the launch**: « Jouer » first checks the game's disk (less than 2 GB free:
  its saves could fail), the dedicated card's driver, and missing files. They are a state of the
  launch screen since lot J-44 (below), no longer a sheet.

Since lot J-51 the sheet is the one below.

## Sherlock's sheet (lot J-51, issue #873)

After the board `JeuSherlock`, in `view/sherlock.rs` and `app/sherlock.rs`. **Rule 9: this is how
a fix is agreed to.** The same sheet from its three ways in: « Demander à Sherlock » on the
launch screen after a failure, under « Sur cet ordinateur » after a failed start, and in
« Options ».

- **Short lines, one after the other.** His face and « Sherlock lit le journal de Nébuleuse… »
  with his steps; then « Sherlock a lu le journal de Nébuleuse », « Dernier lancement : hier à
  21:40, arrêté après 8 secondes. » when the last start failed, and his answer one line every
  `STEP_EVERY`: each cause with its line of journal (hidden below 800 of height), his verdict in
  the cream bubble (salmon for an anti-cheat), each fix with « Annulable », « L'ancien est
  conservé » or « Non annulable ».
- **Consent.** Nothing can be chosen before every line shows. A fix is made by A on its row (or a
  click); « Recréer le dossier Windows du jeu » only once held 1.2 s, never by a press or a click.
  The fix's row then turns into its line with a spinner, the other rows go, and B does nothing
  until it ends.
- **After.** Done: « Correctif terminé. Relance le jeu pour vérifier. », « Jouer », « Annuler le
  correctif » when it can be undone, « Fermer ». Failed: « Le correctif a échoué. Rien n'a été
  modifié. » (or « Une partie du dossier Windows du jeu a pu être modifiée. » for protontricks and
  the Documents), « Réessayer » (the destructive one goes back to its row, held again), « Fermer ».
  The library and the page's facts are read again.
- **No fix.** No journal: « Aucun journal pour ce jeu. Lance-le une fois, puis redemande. »,
  « Jouer », « Fermer ». Nothing found, or no fix possible here: « Voir le journal », « Fermer ».
  Outside the game or an anti-cheat: « Fermer ».
- **The journal.** X « Voir le journal » shows its last 200 lines (`JOURNAL_LINES`), read with the
  diagnosis from `Source::log` (which reads the end of `~/steam-<appid>.log`, never through a
  link, bounded by the source), in the code font, its end first. Up, down and the triggers scroll
  it; B or X go back to the answer.
- The sheet carries its own hints at its foot (B and X clickable); the bar under it is hidden.
- **Within the screen** (issue #964, lot Q-262): the sheet keeps the screen's margin; on a screen
  too short for its answer whole (1280 by 720), the answer scrolls to follow the focus, down to
  the last fix and the buttons.

Tests: `sherlock_s_fixes_are_agreed_to_one_by_one`, `sherlock_s_answers_without_a_fix`,
`compat::tests` (protontricks missing: no fix; a preset made then undone word for word;
protontricks' failure said). Captures (`captures_of_sherlock_s_sheet`):
`games-sherlock-<reading|fixes|running|done|failed|journal|blocked>-<theme>-<1080p|720p>`,
references `-dark-1080p` and `-light-720p`. `sherlocks_sheet_fits_a_small_screen`: at 1280 by 720
and 1280 by 800 the sheet stays within the screen, its last fix reached and whole; captures
`games-sherlock-<theme>-<size>`, the dark 1080p and light 720p ones references (lot J-54).

## The launchers as they are, for Steam (lot J-33)

The first part of « Integrate, never restrict » (ADR 0062, amended by lot J-32):

- **« Lanceurs »**, after the grid of « Bibliothèque »: one tile per source whose launcher opens
  its own interface (`Source::launcher`): Steam (`steam://open/games`), Heroic and Lutris (their
  program, native or Flatpak). Opening one shows the real launcher, its windows over our frame.
- **« Ouvrir dans Steam »** on a Steam game's page (`Source::open_in_launcher`,
  `steam://nav/games/details/<appid>`).
- **Steam's windows** are hidden only for a direct « Jouer » now: opening Steam from the
  interface creates `$XDG_RUNTIME_DIR/sherlockos-steam-shown`, which lets the compositor map
  Steam's windows (as the sign-in mark does); the next « Jouer » and the next start of the
  interface remove it.
- **Steam's questions** (lot Q-214, issue #865): without the mark too, a window of Steam that
  asks something (licence, launch choice, cloud conflict, product key, its update) shows in front
  of the interface with the keyboard, and the keyboard comes back when it closes; only Steam's
  library and views stay hidden (`docs/compositor.md`). The clients this interface starts carry
  `SHERLOCKOS_STEAM_BACKGROUND=1` (`games::client::BACKGROUND_VAR`), which tells the compositor
  that their library stays hidden on the desktop too, where a Steam the user started shows.
- **Steam's toasts for controllers** (issue #956): in the game mode the interface says itself
  that a controller connected (« Manettes »), and Steam's « Controller Connected /
  Disconnected » toast would show over the game, drawn by Steam's overlay. Before it starts a
  stopped client, never stopping a running one, the interface writes Steam's own setting
  « When I connect or disconnect a controller: Show Toast » off: `"system" {
  "ControllerConnectNotificationToast" "0" }` in the account's `localconfig.vdf` (the client
  writes that file when it stops), the rest of the file as the client wrote it and a file cut
  short never written. The user's value is kept beside it (`sherlockos-controller-toasts`); the
  interface on the desktop puts it back before it starts the client, so that the desktop's toasts
  are left as the user set them. The compositor keeps Steam's other toasts out of the game mode
  (`docs/compositor.md`).
- **« Afficher les jeux et lanceurs sur le Bureau »** (issue #944): a switch in Control Room,
  Default applications, « Jeux » card, off by default, written as `desktop = on` in
  `~/.config/sherlockos/games.conf` (`desktop_config::games`). On, the launcher's search, the
  Applications view and the dock list the games and the launchers too (pinned or open; Steam's
  web helper never gets an icon). The dock follows the file at once; the launcher and the
  Applications view read it at their next opening.
- **Steam's guide button** (issue #975): in the game mode the guide button opens the Quick
  Access menu, and Steam, at the same press, opened its Big Picture over the interface (which
  covered everything) and its overlay over a game. Steam's own setting « Guide button focuses
  Steam » is turned off the same way, at the same moment: `"Controller_CheckGuideButton" "0"` at
  the top of the account's `localconfig.vdf` (where the client puts it when it is turned off in
  its settings; read in its `steamui.so`), the user's value kept beside it
  (`sherlockos-guide-button`) and put back on the desktop. Steam's « Guide Button Chords » stay
  on. Both settings are `games::ops::QUIETED`. Limit: only a client the interface starts gets
  them; a client already running keeps its settings until it is started again.
- Left for beta 4: the other sources' entries, the virtual pointer on the stick, the launch
  screen.

## The first start: the onboarding (lots J-34 and J-50)

At the first start of the game mode's session (`--session`), the Games interface shows its
onboarding before the library, driven by the controller like the rest: three steps (lot J-50,
`docs/design/game-mode-ux.md` 6.1), each with « Plus tard », which skips it; B goes back one
step, and out from the first one. It shows by itself only once: leaving it, done or skipped,
writes `done=1` to `$XDG_STATE_HOME/sherlockos/games-onboarding` (`~/.local/state` by default),
with the card chosen in « Menu » (`card=`, below). « Premiers pas », in « Paramètres », « Système »
(lot J-59; « Menu » before), opens it again at its first step.

| Step | What it shows |
| --- | --- |
| « Tes comptes » | A card per service: its name (no maker's logo, our generic icons), its state, its action. Steam and Discord; the other services come with their sources, not before (a card without an action was a promise, issue #868) |
| « Ta manette » | The controller seen last, its charge, « Tester la vibration », and its buttons in its own marks, lit once tried: a button's first press there only lights it (B tried does not leave the step) |
| « Trois boutons à connaître » | A « Choisir », B « Revenir en arrière », the guide button « Accès rapide : son, Discord, quitter le jeu », in the marks of the controller used last, or « Entrée », « Échap », « Super » after the keyboard (« Au clavier, c'est la touche Super seule, ou Super + G. », lot J-55); « Terminer » |

Gone with lot J-50: the welcome (its sentence said nothing the first step does not), « Où
installer tes jeux » (Steam's own install dialog chooses, #884; a `library=` line of an older
state file is read past), « Prêt » (a list of claims). The accounts stay on one step, Steam and
Discord side by side, rather than the design's two steps: the author asked for one page of
every service.

**Signing in never goes through us.** No field of ours asks for an identifier or a password:
« Se connecter » opens the service's own window, and our interface draws only the frame around
it, over the desktop's discs: « Connexion à Steam — une seule fois », what to do (the QR code of
the service's phone app, or its own sign-in), the place the compositor centers the window on,
that SherlockOS does not see the password, and B to cancel.

| Service | State read | « Se connecter » |
| --- | --- | --- |
| Steam | `config/loginusers.vdf`: the last account (`MostRecent`, or, the client of 2026 no longer writing it, the latest `timestamp`) that signs in by itself (`AllowAutoLogin`, `AutoLogin` or `RememberPassword`) is « Connecté »; the folder or the program `steam` alone is « Non connecté »; neither is « Pas installé » | Creates `$XDG_RUNTIME_DIR/sherlockos-steam-signin` (the compositor then maps Steam's windows, lot J-23), and `Source::sign_in(true)`: Steam's client stopped if it runs without an account (its sign-in window was hidden when it mapped) and started again, silent, so that only its sign-in window shows. Never started before: `steam -silent`, its first start making its folder. The interface reads the services every second; once signed in, the mark goes, the frame fades out, the card glows and says « Connecté », and the library is read (the sources found again when Steam had no folder). The wait has an end (issue #876): while the updater's log, written in the last 2 minutes, ends in an update under way, the frame says « Steam se met à jour… » with its percentage once the log gives it, and the wait starts again each time it moves and once it ends; an update whose progress stays the same for 5 minutes (`UPDATE_STALLED`) is late too (lot J-50); otherwise, after 60 seconds without Steam's web helper (`steamwebhelper` in `/proc`, which draws its windows) or 5 minutes with it (the user may be signing in), the frame says « Steam met du temps à s'ouvrir » with « Réessayer » (the client stopped and started again, as at first) and « Plus tard » (as B, cancelled). Cancelled: `Source::sign_in(false)` stops the client without an account, its window with it. « Installer »: Control Room's Modules page (the Gaming module brings Steam) |
| Discord | Installed (`quick::discord`), « Ouvert » when one of its sockets (`discord-ipc-N`, native or the Flatpak's) is there. Whether an account is signed in is never read: Discord keeps it with a token | Opens Discord: its window shows over the screen (lot Q-220); the slot says « La fenêtre de Discord s'ouvre… », then to sign in in its window and choose « Terminé », or that it is hidden, or after 30 s that it did not open. « Terminé » (in the band under Discord's window), A or B end the frame and hide the window, Discord running on; hidden by us, « Afficher » shows it again. « Installer »: its Flatpak from Flathub (`--user`, Flathub added to the user installation first, as for the Quick Access menu), then opened; a failure shows flatpak's last error line |

The window chosen for Steam is its desktop sign-in dialog, not Big Picture's (`-gamepadui`):
both show the QR code of the Steam app, but Big Picture takes the whole screen and would hide our
frame. With the controller, the QR code needs no input; Steam Input's desktop configuration moves
the pointer for the other way.

Without any source of games but with the program `steam`, the interface shows the sign-in screen
(not « Steam n'est pas installé »), whose button opens the same frame.

**Captures** (`captures_of_the_onboarding`): `games-onboarding-<screen>-<theme>-<size>`, the
screens `accounts`, `accounts-installing`, `connect-steam`, `connect-steam-updating`,
`connect-steam-late`, `accounts-connected`, `connect-discord`, `connect-discord-shown` (under a
stand-in for Discord's window), `controller`, `buttons` (a PlayStation controller's marks),
`buttons-keys` (after a key), in `dark` and `light`, at `1080p` (laid out at 1600 by 900, the
interface's scale of 1.2) and `720p`. The references are those of « Tes comptes », « Ta
manette » and « Trois boutons à connaître ».

**Tests**: the steps' state machine (`onboarding.rs`: three steps, forward, back, « Plus
tard », the buttons tried), the state file (an older one's `library=` read past), Steam read from a fake home (no folder, the program
alone, an account that asks each time, one that signs in by itself), Discord from a fake home and
runtime folder (absent, Flatpak alone, installed, its socket), its install against a fake
`flatpak` whose user installation has no remote (`quick.rs`: installed once Flathub is added,
flatpak's last line when Flathub cannot be reached); in the interface, a whole
onboarding with Steam's frame cancelled, then signed in under it, and Discord's « Terminé »,
then opened again from « Menu »;
Steam's wait late without a window, longer with its web helper, its update with
its percentage, late once it no longer moves (`games::steam::update`: the updater's lines of a first start, a start without
update, a log left halfway, the web helper by its name in a fake `/proc`).

**Not verified on a machine** (the reference laptop was off): Steam's desktop sign-in window
under the game mode's compositor (its size, its place over our frame, the QR code in it), the
client stopped and started again for it, Steam Input's pointer in it, Discord's window over our
frame and its socket as the sign of it open.

## The « Menu » panel (lot J-36, issue #868)

≡, F10 or the header's round button open « Menu » (`app/accounts.rs`, `view/menu.rs`), on the
panel component of `view/panel.rs`: it slides in from the right (`PANEL_SLIDE` in
`PANEL_ENTER`) over the dimmed screen, `QUICK_WIDTH` wide and `QUICK_MARGIN` from the edges, its
rows 52 high (46 below 800 of height) with a label, a value, a chevron when the row opens a
second page of the panel, a check on the choice made; its hints at its bottom. Below 800 of
height « Menu » is also tighter (lot J-53, `PANEL_GAP_SHORT`, `PANEL_GROUP_GAP_SHORT`,
`PANEL_PADDING_SHORT`): 4 between its rows instead of 8, 2 above a group's title, 16 of padding
above and below instead of 24, its texts at their sizes, so that its rows and the sentence under
« Éteindre » show whole at 1280 by 720; at 1080p it is unchanged. A chooses, B goes
back one page then closes it, ≡ closes it, a click on the dimmed screen too; the focus goes back
where it was. « Options », « Accès rapide » and « Trier et filtrer » come to the same panel
(J-42, J-46, J-39). The services are read every second while it shows.

| Row | Value | A does |
| --- | --- | --- |
| The account: the initial and the persona name (`PersonaName`, else `AccountName`, of `config/loginusers.vdf`, control characters taken out, 64 characters at most), « Compte Steam · connecté » | | The page « Compte Steam »: « Changer de compte » (« Steam se ferme et demande un autre compte. ») and « Se déconnecter » (« La bibliothèque n'est plus affichée. Les jeux restent installés. »); both show Steam's own window, the line under them saying where |
| Signed out: « Compte Steam · non connecté » | | Steam's sign-in, the frame of the onboarding (its install when absent) |
| « Manettes » | « Aucune », « 1 connectée » | Their page, one level down; B goes back to where the menu was opened (the page of 6.10 is J-52) |
| « Carte graphique », with two cards only | « Automatique », « Carte graphique dédiée » or « Puce graphique intégrée » | Its page: the three choices, the one made checked; the choice is kept in the state file (`card=`) and is the card of every game without its own (lot J-43) |
| « Discord » | « Non installé », « Installé », « Ouvert » (green dot), « Installation de Discord… 40 % », greyed « Flatpak n'est pas installé sur l'ordinateur. » (lot J-49) | Installs it, opens it, shows or hides its window, as « Accès rapide » does; nothing while it installs or without flatpak |
| « Ouvrir Steam », with Steam a source | | Steam's own interface in our frame (ADR 0062) |
| « Paramètres » (lot J-59) | | The settings of the game mode (below), over the interface; B on its sections opens « Menu » again on this row |
| « Revenir au bureau » | | « Revenir au bureau ? » when something would be lost (below), then in the session `sherlockos-mode desktop`, otherwise the window closes |
| « Mettre en veille » (lot J-53) | | At once: logind's `Suspend`, the menu closing (below) |
| « Éteindre » (lot J-53) | | Held `HOLD` (1.2 s) like « Quitter le jeu », salmon filling the row; a press does nothing. With a game running, « Le jeu en cours sera fermé. » under it, and « Les téléchargements s'arrêtent. » with downloads under way |

**« Revenir au bureau ? »** (lot J-48, issue #877). Leaving the mode ends its programs. From
« Menu », « Accès rapide » or a message screen, « Revenir au bureau » asks first when one of
them would be lost, in a sheet over the interface, or over « Accès rapide » in its own surface
(the design's sheet of 6.8):

| What would be lost | Sentence | « Revenir au bureau » |
| --- | --- | --- |
| The game running | « Nébuleuse est en cours. Le jeu sera fermé. Ce qui n'est pas enregistré sera perdu. » | Held 1.2 s, « Maintiens pour revenir au bureau » |
| Downloads under way (Steam's `Downloading`, not the paused or waiting ones) | « 2 téléchargements s'arrêtent. Ils reprennent au prochain démarrage de Steam. » | Pressed |
| Discord, its window shown or hidden | « Discord sera fermé. Un appel en cours sera coupé. » | Pressed |

The sentences add up; « Rester » is focused, B, ≡, a click on the dimmed part and the guide
button stay. With nothing at stake the mode is left at once. Once asked, a second request in
the next 5 s does nothing (the compositor stops within a second). Tests:
`leaving_the_mode_asks_when_something_would_be_lost` (`app/tests.rs`); captures
`games-menu-leave-*` and `games-quick-access-leave-*`.

The card chosen is given to the games by lot J-43 (« The graphics card of a game » below).
« Revoir la présentation » went: signing in later is the account row.

**« Mettre en veille » and « Éteindre » (lot J-53, decision 4, rule 9).** `system-services::machine`
calls `org.freedesktop.login1.Manager.Suspend` or `PowerOff` with `interactive` false (what
polkit would ask a password for, other people's sessions open, is refused rather than asked, and
said: « Impossible de mettre l'ordinateur en veille… » or « …d'éteindre… », in the
journal too). **Sleep goes through the lock:** the interface does not lock, it asks logind, whose
`PrepareForSleep(true)` the compositor (the same one in both modes) answers by locking the session
and darkening the screens before it releases its delay inhibitor (`compositor/src/triggers.rs`,
`before_the_sleep_the_session_locks_then_lets_the_machine_sleep`): the lid, the lock screen's
« Veille » and the media key take the same path. No other call puts the machine to sleep. The
panel's list scrolls to follow the focus (`PANEL_LIST`), as the menu grew by two rows. A row
whose logind answer (`CanSuspend`, `CanPowerOff`, read when the menu opens) is « na » or « no »
is not shown; unread, it shows. Tests:
`system-services/tests/machine.rs` (a fake logind on a private bus: the method, never
interactive, a refusal kept) and `the_menu_sleeps_at_once_and_powers_off_held` (`app/tests.rs`:
the rows, the sentences only when true, a press and an early release do nothing, the hold
closes the menu). Capture `games-menu-power-<theme>-<size>`.

**SherlockOS never changes a launcher's account.** Steam's client has no address or option that
switches or signs out an account: its `steam://` addresses (`open/…`, `settings/…`, `nav/…`)
and its options were looked through in the client of December 2026, and its change of account
and sign-out are only in its own menus (« Steam » at the top left, and the account's name at the
top right). The menu therefore opens Steam's window rather than writing its files.

**Tests**: the persona name read from a fake home (`app/accounts.rs`); the card kept in the
state file (`onboarding.rs`); ≡ and the round button open the panel, its rows in order, the
account's page and back on its row, « Carte graphique » with two cards only, a card chosen and
kept, B and ≡ from a second page, the click on the dimmed screen, « Manettes », Discord shown
but not focused while it installs, the sign-in when signed out (`app/tests.rs`). **Captures**
(`captures_of_the_menu`): `games-menu-<state><theme>-<size>`, the states `` (signed in, two
cards, a controller), `account-`, `card-` and `signed-out-`, in `dark` and `light`, at `1080p`
(laid out at 1600 by 900) and `720p`; their words found in the rendering, none of the panel's
texts cut. References: `games-menu-dark-1080p` and `games-menu-light-720p`.

**Not verified on a machine**: the panel under the game mode's compositor, Steam's window shown
from it, its account menu reached with Steam Input's pointer, the change of account through it
(Steam restarts on the new account, which the library reads at its next full reading); a real
suspend and power off from the game mode (the lock showing at wake-up, the games' processes
ended by logind's power off), on a machine with one session and with two.

## « Paramètres »: the settings of the game mode (lot J-59)

A console never sends its player to a desktop to join a network or pair a headset. « Paramètres »
holds what the PS5's, the Xbox's and the Steam Deck's settings hold, as far as it works reliably
from a controller (`src/settings.rs`, `src/app/settings.rs`, `src/view/settings.rs`, texts in
`locales/<lang>/games-settings.ftl`). It opens from « Menu » (group « Ordinateur ») over the
interface, and from « Accès rapide » in that surface, over a game too: the page then covers the
game until B gives the panel back.

Two panes, as the Steam Deck's: the sections on the left, the one shown in cream; the rows of the
section on the right, drawn as the panels' rows (`view/panel.rs`, G-13's sizes), a value on the
right, a chevron when a row opens a page under it. Up and down move in a pane (in the sections,
the section shown follows), right or A enters the rows, left or B goes back to the sections; B
there closes the page. LB and RB change the section from anywhere. Hints at the bottom: A
(« Choisir », « Maintenir » on a row held), B (« Retour », « Fermer » on the sections), LB RB
« Sections ». The page is read every second while it shows (`settings::read`, off the interface
thread); a row keeps the focus when the list moves (a network list read again).

| Section | Rows | Through |
| --- | --- | --- |
| « Wi-Fi », with a Wi-Fi device | The switch; « Se connecter au réseau » while a captive portal holds the network (below); « Réseaux »: each network with its signal and what it asks (« Connecté · 5 GHz », « Enregistré », « Sécurisé », « Ouvert », « Entreprise »). A joins an open network (an Enhanced Open one too, lot Q-282) or a saved one at once; a WPA one asks its password on the on-screen keyboard, asked again when the network refuses it; an enterprise or WEP network says « … demande un identifiant d'entreprise. Rejoins-le une fois depuis le bureau, dans Control Room ; il sera ensuite rejoint d'ici. » (its form needs certificates and identities a controller cannot type reliably). A on the network joined opens its page: signal, security, band, IP address, gateway, « Oublier ce réseau » | `system_services::network` (`read`, `join`, `forget`, `details`, `reach`) |
| « Son » | « Volume » (left and right by 5 %, A mutes and unmutes), « Sortie audio » (its page: the speakers, the HDMI output of a television, a Bluetooth headset, as PipeWire lists them; the streams playing move with the choice), « Microphone » (its switch), « Volume du microphone », « Entrée audio » | `system_services::audio::Pactl` (`set_default_moving`, as Control Room) |
| « Affichage », with a backlight | « Luminosité » by 5 %, never below 5 %; « La définition et la fréquence de l'écran se règlent depuis le bureau. » | logind (`backlight`) |
| « Énergie » | The battery (« 76 %, en charge ») on a laptop; « Mode d'énergie » (its page, power-profiles-daemon); « Mettre en veille » at once, through the lock (lot J-53); « Redémarrer » and « Éteindre » held 1.2 s; a row logind answers « na » or « no » for is not shown; « Le jeu en cours sera fermé. » while a game runs | `system_services::machine` (`Suspend`, `Reboot`, `PowerOff`, not interactive) |
| « Manettes » | Each controller plugged in, how it is joined and its charge; A makes it vibrate half a second, to tell which one it is; « Appairer une manette Bluetooth » opens the pairing page of « Manettes » (lot J-52b) | `pad::rumble`, `app/controllers.rs` |
| « Système » | « Premiers pas » from « Menu » (the first start's steps again, lot J-50: moved here so that « Menu » still fits a 720p screen); « Version » (`PRETTY_NAME` of `os-release`), « Noyau », « Nom de l'ordinateur », « Langue »; « Stockage »: the system's file system and the home's when it is another one, free and whole, a bar of the share used | `statvfs`, `/proc/sys/kernel` |

**The on-screen keyboard's symbols** (lot J-59): a Wi-Fi password holds `!`, `@`, `.`, `_`. ⇧ once
types one capital, twice shows the symbols on the letters and digits (`osk::SYMBOLS`, its key reads
« #+= »), which stay until ⇧ again; the last row types itself. The library's search keyboard is
the same one.

**A captive portal in the game mode** (lot Q-282 for the desktop). The game mode runs no bar and
no notification daemon: the page itself says it. While NetworkManager's check says a portal
holds the primary connection (`network::reach`), the Wi-Fi's rows start with « Se connecter au
réseau » and its line « Maison demande de se connecter sur sa page. »; A opens the page
(NetworkManager's check address, which the portal answers with its login page) with `xdg-open`,
in the default browser: a window of the game mode, which the compositor shows in front and
« Fenêtres » of « Accès rapide » brings back (lot J-47). The page closes so that the window
shows; « La page de connexion s'ouvre dans le navigateur. » in a toast. A browser that does not
start says « Impossible d'ouvrir la page de connexion du réseau. Réessaie depuis les Paramètres. »

**Left out, and why.** The resolution, refresh rate and scale of a television: the compositor
offers them through `wlr-output-management` with Control Room's 15-second confirmation, and a
wrong mode on a television with no way back from the sofa is worse than going to the desktop
once; the row says where it is set. Changing the language: it takes a new session to apply.
The updates of the system are left to Control Room for now: their state is read by Control
Room's `updates.rs`, which would have to move to a shared crate first rather than be copied.
Bluetooth comes with a later lot.

Tests: `settings.rs` (the sections the machine has, the panes and LB RB, a network joined by
what it asks, the focus kept when the list moves, the output chosen on its page, the power rows
and the hold, `os-release` and the disks), `osk.rs` (the symbols),
`the_settings_open_from_the_menu_and_from_quick_access` (`app/tests.rs`),
`system-services/tests/network.rs` (`details` against a fake NetworkManager on a private bus) and
`tests/machine.rs` (`Reboot`, never interactive). Captures (`captures_of_the_settings`):
`games-settings-<state>-<theme>-<1080p|720p>`, the states `wifi`, `password`, `network`,
`sound`, `power`, `system` and `quick` (from « Accès rapide » over a game); references:
`games-settings-wifi-dark-1080p`, `games-settings-wifi-light-720p`,
`games-settings-password-dark-1080p`, `games-settings-power-light-720p`,
`games-settings-system-dark-1080p`, `games-settings-quick-light-720p`. **Not verified on a
machine**: a real network joined and forgotten from the page, a portal's page in the browser
over the game mode, the output moved to a television's HDMI, the restart.

## The password polkit asks for, in the game mode (lot J-60)

The desktop's password sheet (`sherlockos-auth`, lot UX-01, `docs/auth-agent.md`; KDE's dialog
before it) needs a keyboard and a pointer. In the game mode the
Games interface started by the session (`--session`) is the session's polkit agent itself
(`system_services::agent`, `src/app/polkit.rs`, `src/view/auth.rs`); the session does not start
the desktop's there (`sherlockos-session`). It registers with polkit for its logind session
(`XDG_SESSION_ID`, subject `unix-session`); when another agent holds the session already, it
leaves it to that one and says so in the journal. A question shows as a page of its own over the
interface: « Mot de passe demandé », polkit's message (in the session's language when the action
has a translation), « Pour le compte : joueur », the field and the on-screen keyboard. With a game
or another window in front, the surface of « Accès rapide » opens for it and closes once it is
over. A types, ≡ or « OK » sends, B cancels; a physical keyboard types and Enter sends. The
password goes to polkit's helper (`polkit-agent-helper-1`, through `admin::answer`, as Control
Room's own agent), never checked by the interface; a wrong one is asked again with « Mot de passe
incorrect. Réessaie. », three times at most (`agent::TRIES`). polkit taking the question back
(the program gave up) closes the page.

Tests: `system-services/tests/agent.rs` (against a fake polkit on a private bus and a fake
helper: registered for the session, a second agent refused, a wrong password asked again, the
right one accepted, cancelled by the user and by polkit, the helper never run then),
`polkit_s_password_is_typed_with_the_controller` (`app/tests.rs`),
`the_game_mode_starts_only_the_games_interface` (`compositor/tests/session.rs`: the desktop's
agent not started in the game mode). Captures: `captures_of_polkit_s_password`, `games-polkit-<theme>-<size>`
and `games-polkit-again-<theme>-<size>` (over a game). **Not verified on a machine**: a real
polkit asking (`pkexec`, an update, NetworkManager's system connection), PAM's answer.

## A game's page (lot J-41)

After the boards `JeuFiche` and `JeuFicheTelechargement` (`view/page.rs`, `app/page.rs`). The
game's picture across the top, the back button naming the section it came from. On the left: its
logo or title, its state in one line, its buttons, then the figures that are known (« Temps de
jeu », « Dernière partie », « Taille »; a figure not known is not shown). On the right, « Sur cet
ordinateur »:

| Row | Value | Read from |
| --- | --- | --- |
| « Système » | « Linux », « Windows, avec Proton 9.0 » (the version chosen for the game or Steam's default one, « Proton » when none is written) | The game's systems and `config.vdf` (issue #876) |
| « Carte graphique » | « Dédiée NVIDIA » or « Intégrée AMD »: the card the game was seen rendering on after its launch, otherwise the one it will start on (its choice, or « Menu »'s); « Intégrée » when the dedicated card has no driver; not shown with one card | `/sys/class/drm`, the game's processes (lot J-43) |
| « Emplacement » | « Disque interne · 212 Go libres » (the library's name in Steam, the internal disk for a library in the home folder, its folder otherwise), « Non installé » | `Source::library_of`, read as the page opens |
| « Dernier lancement » | « Jamais lancé », « Hier, sans erreur » (ran 15 s or more, exit code 0), « Hier, arrêté après 8 s » (amber, and « Demander à Sherlock » under the card), or only the day when the log no longer holds that start | `Source::last_launch`: Steam's game process log (« What is read » above) |

The facts are read off the interface's thread when the page opens and again when a game
running ends while its page shows. The states:

| State | Line | Buttons |
| --- | --- | --- |
| Installed | Green dot, « Installé » | « Jouer », « Options », the favourite |
| Running | Green dot, « En cours » | « Options », the favourite (« Revenir au jeu » and « Quitter le jeu » held are J-44's) |
| Not installed | « Non installé · environ 24 Go » | « Installer », « Options », the favourite |
| Waiting (our queue or Steam's) | « En attente · 8,2 Go » | « Voir les téléchargements », « Annuler » |
| Downloading, paused | « Téléchargement · 24 % », « En pause · 24 % », the bar, the bytes, speed and time left | « Reprendre » for a download Steam paused (lot J-45), « Annuler » held while the download is under way |
| Stuck (#886) | Amber, the download's own sentence | As downloading |
| Verifying, uninstalling | « Vérification des fichiers… », « Désinstallation… » | None |
| Files missing | Amber, « Fichiers manquants » | « Vérifier les fichiers », « Options » |

**« Options »** (X, F2, the button with X's mark): the panel of lot J-42 (below), always
offered since it holds the favourite. The main hint says what the focused button says.

**Tests**: the buttons of the installed, not installed, waiting and downloading states, « Options »
and the focus given back, a failed start offering Sherlock, the facts of
another game not shown (`app/tests.rs`). **Captures** (`captures_of_a_game_page`):
`games-page-<installed|failed|download>-<theme>-<1080p|720p>`, their words found in the
rendering and none cut. References: `games-page-installed-dark-1080p`,
`games-page-installed-light-720p`, `games-page-failed-dark-1080p`,
`games-page-download-dark-1080p`, `games-page-download-light-720p`.

**Not verified on a machine**: the format of `gameprocess_log.txt` was taken from logs published
by users; the laptop's log held no start when this was written. Not built here: « Revenir au
jeu », « Quitter le jeu » held, « Mise à jour requise », the state of an install asked to Steam,
« Relancer Steam » on a stuck download, the anti-cheat line after Sherlock's diagnosis.

## The « Options » panel of a game (lot J-42)

X, F2, the Menu key or the page's « Options » open the panel of the focused game
(`app/options.rs`, `view/options.rs`) on the panel component of « Menu », over whatever shows: a
cover of « Bibliothèque », a tile of « Accueil », a row of « Téléchargements », the page. Its
title is « Options », the game's name under it. A row its source cannot do is not shown. A
chooses, B goes back one page then closes it, ≡ and X close it, the focus goes back where it was.

| Row | Shown | A does |
| --- | --- | --- |
| « Ajouter aux favoris » / « Retirer des favoris » | Always | At once, the panel stays |
| « Carte graphique » · the choice | Two cards, the dedicated one with its driver, a game of Steam (lot J-43), added by hand (G-14) or of Heroic (G-21) | Its page: « Automatique » (« Suit le réglage du Menu : carte graphique dédiée. », or the integrated chip when « Menu » says so, or beside an NVIDIA card for a game outside Steam, lot G-21), « Carte graphique dédiée », « Puce graphique intégrée » (« Consomme moins d'énergie. Moins rapide. »), the one made checked; help « S'applique au prochain lancement. Steam redémarre alors une fois. » for Steam's, « S'applique au prochain démarrage de Heroic. » for Heroic's, « S'applique au prochain lancement. » otherwise |
| « Version de Proton » · « Celle de Steam » or the version | Not for a Linux game running natively | Its page: « Celle de Steam » and each version installed, the one chosen checked. Chosen: `CompatToolMapping` written with Steam's client stopped (« What is changed »); refused while a game runs, which the stop would end |
| « Compteur de performances », a switch | MangoHud installed, a Steam game or a game added by hand (lot G-14e: the interface starts it with MangoHud's variables) | Kept in `$XDG_CONFIG_HOME/sherlockos/games-counter` (one id per line). On, MangoHud goes into the game's launch options at its next launch (Steam restarts once for it, lot Q-321); over a game running without it, the row says « S'applique au prochain lancement du jeu. ». With the frame limit's file (`$XDG_STATE_HOME/sherlockos/mangohud.conf`): « Jouer » writes `no_display` in it or not for that game, the end of the game writes it back, the frame limit kept. Switched over a game started with MangoHud, it shows or hides at once (MangoHud reads its file again) |
| « Demander à Sherlock » | Installed, its source keeps a log. Never launched: shown, not chosen, « Lance le jeu une fois d'abord. » | Sherlock's sheet over the page |
| « Vérifier les fichiers » | Installed, no download under way | `steam://validate/<appid>` |
| « Ouvrir dans Steam » | The source opens a game's page | Steam's page of the game, in our frame |
| « Désinstaller », in salmon | Installed, no download under way | The sheet « Désinstaller Nébuleuse ? » over the page, « Annuler » focused; A held 1.2 s on « Maintiens pour désinstaller » hands Steam `steam://uninstall/<appid>`, and « Confirme la désinstallation dans la fenêtre de Steam. » is said |

« Déplacer » and « Réparer » are gone from the interface: Steam's own page (« Ouvrir dans
Steam ») moves a game, and putting a prefix aside is one of Sherlock's fixes, where its cost is
said.

**Tests**: the rows by what the source can do, the uninstall sheet with « Annuler » first and
the focus given back to « Options » (`an_installed_game_offers_what_its_source_can_do`); X over a
section, the favourite at once, the Proton page and its choice, refused over a running game, the
counter kept and shown at once, Sherlock not chosen before a first launch, a download's rows
(`the_options_panel_sets_the_game`); the counter's file and MangoHud's (`app/options.rs`,
`quick.rs`); `steam://uninstall/620` handed to the client, which is not stopped, the game's files
left to it (`games`, `source/steam.rs`). **Captures** (`captures_of_the_options`):
`games-options-<state><theme>-<size>`, the states `` (every row), `proton-` and `uninstall-`, in
`dark` and `light`, at `1080p` (laid out at 1600 by 900) and `720p`, their texts whole.
References: `games-options-dark-1080p` and `games-options-light-720p`.

**Not verified on a machine**: Steam's uninstall question under the game mode's compositor (its
title and size, so that it is shown as a question and not hidden as a view), MangoHud's overlay
shown by its file over a real game.

## The launch screen (lot J-44, issue #866)

« Jouer » always opens it, over the screen it was pressed on (`app/launch.rs`, `view/launch.rs`,
boards `JeuLancement` and `JeuLancementEchec`): the game's picture blurred, its title, one state
line, the hints at the bottom.

| State | What shows | Read from |
| --- | --- | --- |
| The checks found something | Amber lines, « Jouer quand même », « Vérifier les fichiers » (files missing), « Retour » | `App::ready` |
| Asked | « Lancement… », after 30 s « Le lancement prend plus de temps que d'habitude. » | — |
| Steam not running | « Démarrage de Steam… » | `steam.pid` |
| Cloud saves | « Steam synchronise les sauvegardes du jeu… » | `logs/console_log.txt`: `GameAction [AppID <id>, …] : LaunchApp changed task to SynchronizingCloud` |
| Shaders | « Steam prépare les shaders du jeu · 55 % » and why it takes minutes | `ProcessingShaderCache` in the console log, the percentage from `logs/shader_log.txt` (`Still replaying <id> (55%, …)`) |
| Steam asks something | Amber « Steam attend une réponse », « Réponds dans la fenêtre de Steam pour lancer le jeu. » | `LaunchApp waiting for user response to <task>`, any task but the shaders, read twice in a row (a second): Steam asks itself and answers in the same second for `ShowInterstitials` and `CreatingProcess`. Cleared when the game starts |
| Nothing after 90 s | « Nébuleuse n'a pas démarré », « Réessayer », « Demander à Sherlock », « Retour » | 90 s (`START_SECONDS`) counted from Steam's last step: the shaders and a question hold the wait |
| Closed within 15 s | « Le lancement de Nébuleuse a échoué », « Le jeu s'est fermé après 8 secondes. … », « Demander à Sherlock » first | the game's processes seen, then gone (`EARLY_END`) |

Only what the client logged after « Jouer » counts: the source keeps where both logs ended then.
Once the game's processes ran 15 s the screen leaves. B cancels a launch under way (« Annuler le
lancement »); a game cancelled that starts within 90 s all the same is ended, as « Quitter le
jeu » does. B on a game already running ends it. The guide button opens « Accès rapide » over the
screen, as everywhere.

**The game's journal.** Every game run by the client the interface started gets `PROTON_LOG=1`
(`steam::JOURNAL`), so `~/steam-<appid>.log` exists after the first launch and Sherlock's first
answer is no longer « no journal » (issue #873). Proton replaces the file at each launch.
It stays small (issue #934):

- **Wine's errors only.** The client also gets `WINEDEBUG=+timestamp,+pid,+tid,fixme-all`
  (`steam::JOURNAL_CHANNELS`), which Proton keeps. These are the `err:` lines Sherlock reads.
  Proton's default with `PROTON_LOG` traces `+seh`, `+debugstr`, `+loaddll` and `+mscoree`:
  thousands of lines a minute, and some processor time.
- **A size cap.** Every second while the game runs, past 20 MB (`JOURNAL_CAP`) the file keeps
  only its last 4 MB (`JOURNAL_KEPT`), from the start of a line, never through a link
  (`Source::bound_log`). Proton appends, so what it writes after the cut follows the end kept.
  Sherlock reads the last 256 KB.

`PROTON_LOG` only after a failed launch was not chosen: the variable is the client's, given at
its start. Changing it for one launch would mean restarting Steam, or rewriting the game's launch
options with Steam stopped.

Tests: `the_launch_screen_follows_the_game_to_its_two_failures`,
`the_checks_before_the_launch_show_on_the_launch_screen`, `the_steps_of_a_launch_from_the_client_logs`.
Captures (`captures_of_the_launch`): `games-launch-<checks|shaders|question|not-started|failed>-<theme>-<1080p|720p>`;
references `-dark-1080p` and `-light-720p` (the shaders' spinner turns: a few hundred pixels,
under the default tolerance).

**Not verified on a machine**: Steam's own « Processing Vulkan shaders » window under the game
mode's compositor; whether `PROTON_LOG=1` reaches a game through the Steam Linux Runtime (Proton's
documented way); a client started by the user, not by the interface, does not give it.

## The graphics card of a game (lot J-43, issue #874)

Stability rule 9 (the driver). With two cards and the dedicated one's driver, each game gets the
card chosen for it in « Options », or « Menu »'s (« Automatique » is the dedicated card, except
for the games outside Steam beside an NVIDIA card since lot G-21: « Hybrid machines » below), and
Steam's client gets none: given to the client (lot J-44), the variables made its web helper
open NVIDIA's card, which stayed awake with no game (seen on the reference laptop: the web helper
in `nvidia-smi`, 19 W at P8).

| Card | Variables (`offload.rs`) |
| --- | --- |
| Dedicated, bound to `nvidia` | `__NV_PRIME_RENDER_OFFLOAD=1 __VK_LAYER_NV_optimus=NVIDIA_only __GLX_VENDOR_LIBRARY_NAME=nvidia`, then (lot G-21) `MESA_VK_DEVICE_SELECT=10de:<device>`, `DXVK_FILTER_DEVICE_NAME=NVIDIA VKD3D_FILTER_DEVICE_NAME=NVIDIA` |
| Dedicated, another driver | `DRI_PRIME=1`, then `MESA_VK_DEVICE_SELECT=<vendor>:<device>`, and the two filters when the vendors differ |
| Integrated | `MESA_VK_DEVICE_SELECT_FORCE_DEFAULT_DEVICE=1`: Mesa's device selection layer lists only the chip that drives the screen to Vulkan, whatever the other card's vendor (DXVK and VKD3D would pick the dedicated card first); then (lot G-21) `MESA_VK_DEVICE_SELECT=<vendor>:<device>` of that chip, and `DXVK_FILTER_DEVICE_NAME` and `VKD3D_FILTER_DEVICE_NAME` (`RADV` or `Intel`) when the vendors differ, which hold where the layer is missing. OpenGL stays on that chip by itself |

**Given to the game alone.** « Jouer » writes them first in the game's launch options
(`Software/Valve/Steam/apps/<appid>/LaunchOptions` of the account's `localconfig.vdf`), closed by
`SHERLOCKOS_CARD=<card>`, the user's own options after them (before `%command%`, or with
`%command%` added before arguments): `__NV_PRIME_RENDER_OFFLOAD=1 … SHERLOCKOS_CARD=dedicated
%command% -novid`. At the next change everything up to `SHERLOCKOS_CARD=` is replaced; nothing
else of the user's is touched (`source::steam::with_card`). Steam's client keeps that file in
memory and writes it again as it stops: when the options must change, the client is stopped
first (« What is changed »), the file written, and the client started again with the game
(`steam://rungameid/<appid>`); the launch screen says « Démarrage de Steam… » meanwhile. Options
that hold the card already are not written: the client is stopped once per game, at its first
launch from the interface and after a change of card. Not while another game runs, which the
stop would end: the game keeps its options then. The choice per game is kept in
`$XDG_CONFIG_HOME/sherlockos/games-cards` (`<id> <card>` a line, « Automatique » not written).
A game started from Steam's own interface before its first launch from ours has no card of
ours.

**Steam's client on the dedicated card (lot Q-321).** The launch options alone were not enough:
on the owner's laptop (AMD Renoir, RTX 3060 Mobile, NVIDIA 620.85, Proton Experimental), Detroit:
Become Human ended 6 to 10 s after its start, no window, `vkGetSwapchainImagesKHR` faulting in
`win32u.so` under `winevulkan.so` in the game's own process, whenever Steam's client ran without
the card's variables (the game mode's interface, or a terminal), and ran when the client was started
through `sherlockos-gpu-run`, as the desktop's launcher starts it from `steam.desktop`
(`PrefersNonDefaultGPU=true`). So the interface starts the client the same way (« Steam's client »
above), and a client found running off its card (its `/proc/<pid>/environ` without the runner's
variables) is stopped at « Jouer » and started again on it, unless a game runs. The cost of #874
comes back: the client's web helper opens the RTX, which stays awake while Steam runs, as on the
desktop. MangoHud's variables no longer go to the client (they hooked every game's swapchain, its
counter off), only to a game that wants them (« Frame limit » below).

**Read back after a launch.** 15, 45 and 105 s after the game's processes appear (the processes
under Steam's `reaper` for it), until one read answers, the interface reads the memory they hold
on each card: on an AMD or Intel card from the `fdinfo` of their files open under `/dev/dri`
(`drm-pdev`, `drm-total-vram` and `drm-total-gtt`, a file shared counted once), on NVIDIA's from
`nvidia-smi --query-compute-apps=pid,used_memory`, asked only when the card is awake
(`power/runtime_status`): asleep, nothing runs on it and asking would wake it. The card holding
the most, 64 MiB at least, is the one the game renders on (the other holds a few MiB: the frames
shown, the devices listed). It is what « Carte graphique » of the game's page says until its
choice changes.

**Tests**: the card's words first and replaced, the user's own kept, `%command%` once
(`the_card_goes_first_in_the_launch_options_and_is_replaced`); « Jouer » writes the options with
the client stopped, never the client's environment, and leaves them when they hold it, the
game's processes (`the_card_is_given_to_the_game_not_to_the_client`, `games`); the card read from
a fake `/proc` and `/sys/class/drm` as on the laptop, NVIDIA asleep never asked
(`the_card_a_game_renders_on_is_read_from_its_processes`); the choice kept per game and its
variables (`the_card_of_each_game_is_kept_and_given`, `offload.rs`); the row and its page in
« Options » (`the_card_is_chosen_per_game_and_given_at_its_next_launch`). **Captures**:
`games-options-card-<theme>-<size>` (`captures_of_the_options`); references
`games-options-card-dark-1080p` and `games-options-card-light-720p`.

**Not verified on a machine**: a launch through the launch options written here (the laptop was
only read: Detroit, under Proton Experimental, ran on the NVIDIA card with the variables given
to the client, `nvidia-smi` listing it with 1465 MiB and the web helper with 5 MiB, AMD's
`fdinfo` 12 KiB of VRAM and 2 MiB of GTT); the integrated chip's variable inside the Steam
Linux Runtime (checked with `vulkaninfo` on the host only); an AMD dedicated card.

## Hybrid machines (lot G-21, ADR 0068)

A laptop with an integrated chip that drives the screen and an NVIDIA card. The case: the author's
ASUS laptop (AMD Renoir, RTX 3060 Mobile, NVIDIA 620.73.04, supergfxd), Heroic's Flatpak 2.22.4,
Petit Planet from Epic on GE-Proton11-17. HoYoPlay stayed white (its Chromium, refused a Vulkan
surface once by Wine, tried both adapters again 1495 times), then the game stayed white (DXVK on
the RTX: `Presenter: Failed to query present modes: -13`, under XWayland and Wine's Wayland driver,
with or without the PRIME variables). `DXVK_FILTER_DEVICE_NAME=RADV` made both work.

**What the compositor offers the NVIDIA card** (read in `desktop/compositor` for this lot):

| What | The compositor | What NVIDIA's driver needs on a hybrid laptop |
| --- | --- | --- |
| linux-dmabuf | version 5, a default feedback: the main device is the render node of the chip that renders (the AMD chip), one tranche of every format and modifier its EGL imports, `LINEAR` included, external-only ones too (`dmabuf.rs`, `udev.rs::enable_dmabuf`); each buffer checked then imported by the renderer | a main device that is not its own tells it to draw then copy into a linear buffer the AMD chip reads (PRIME); `LINEAR` among the main device's formats. Mutter and KWin offer the same, the integrated chip's node first |
| Explicit sync | `linux-drm-syncobj-v1` on the AMD chip's DRM device, when its driver waits on a timeline with an eventfd (`syncobj.rs`); a syncobj is a DRM object of the kernel, its file imported across devices | used by NVIDIA's Wayland WSI when offered (kernel 6.8 or later for its two fixes) |
| XWayland | started with Mesa's EGL vendor only and the GBM backends without NVIDIA's (`mesa.rs`), its glamor on the AMD chip; DRI3 names the main device | an X11 client on the RTX allocates its buffers itself and hands them over through DRI3 and Present; XWayland imports them on the AMD chip |
| The environment of what the session starts | `__EGL_VENDOR_LIBRARY_FILENAMES` of Mesa (EGL of OpenGL programs only); never `VK_DRIVER_FILES` (the shell's own, given back to children) | Vulkan's ICDs untouched: DXVK saw both cards |

Nothing there refuses the NVIDIA card's buffers, and the same session on the same laptop showed a
Steam game drawn by the RTX (Detroit, lot J-43). What differs in the failure is Heroic's Flatpak
(NVIDIA's userspace from `org.freedesktop.Platform.GL.nvidia-620-73-04`), umu and GE-Proton. NVIDIA's
open-gpu-kernel-modules issue 698 is alike: Vulkan games of Flatpaks failing beside a sleeping NVIDIA
card, until `vulkaninfo` runs once on the host, or `nvidia-persistenced` runs. So the compositor is
not changed (ADR 0068, « Not chosen »).

**The policy** (`sherlock_ui::gpu`, `offload.rs`):
- Every game started by SherlockOS sees one card: the variables of « The graphics card of a game »
  above, from `sherlock_ui::gpu::game_environment`.
- « Automatique » is the dedicated card for Steam's games, the integrated chip for every other
  launcher's when the dedicated card is bound to `nvidia` (`automatic_game_card`); « Menu »'s line
  says « Les jeux de Steam utilisent la carte graphique dédiée, les autres la puce intégrée. »,
  and a game's « Automatique » « Suit le réglage du Menu : puce graphique intégrée. ». A dedicated
  card of another driver takes every game, as before.
- **Heroic's games** offer « Carte graphique » in « Options » (help: « S'applique au prochain
  démarrage de Heroic. »). `sherlockos-heroic fix-games` (run by `open` and before each launch from
  the interface, only while Heroic is not running) writes, into each installed game's settings
  (Epic, GOG, Amazon), the variables of its card (`games-cards`, else « Menu »'s `card=` of
  `games-onboarding`, else « Automatique »), taken from `sherlockos-gpu-run --game <card>` and
  closed by `SHERLOCKOS_CARD=<card>`; at the next change ours are replaced, nothing else. A game
  whose settings hold one of these variables without the mark (the author's
  `DXVK_FILTER_DEVICE_NAME=RADV`) is left alone. Before Heroic's first start, its defaults get
  « Automatique »'s card too, for the games installed while it runs.
- **The Windows launchers** (the EA app, Ubisoft Connect, Battle.net, the Rockstar Games Launcher,
  `wine-launcher.sh`): the launcher and the games it starts get « Menu »'s card, unless a card's
  variable is set already. HoYoPlay is part of its game in Heroic. Star Citizen's RSI Launcher is
  not changed.

**Tests**: `a_game_sees_one_card_on_a_hybrid_machine` and `the_name_filter_needs_two_vendors`
(`sherlock_ui::gpu`, a fake sysfs of the laptop); `the_game_variables_are_printed_for_the_helpers`
(`gpu-run`); `the_card_of_each_game_is_kept_and_given` (`offload.rs`, a Heroic game on the
integrated chip by « Automatique »); `test-heroic.sh` (every game its card, Fortnite chosen
dedicated, the user's own kept, « Menu »'s change replacing ours once, Heroic's defaults);
`test-wine-launchers.sh` (« Automatique », « Menu »'s card, the user's kept).

**Not verified on a machine**: everything on the laptop. The desktop has one card, where nothing
changes. To test there, in this order:
1. Petit Planet with nothing of the user's: remove `DXVK_FILTER_DEVICE_NAME=RADV` from its
   settings in Heroic, close Heroic, open it from « Lanceurs »; its settings then hold
   `SHERLOCKOS_CARD=integrated` and the variables; HoYoPlay and the game show.
2. Whether the RTX presents from the Flatpak once it is awake: with the card « Carte graphique
   dédiée » for the game, run `vulkaninfo --summary` on the host (not in the Flatpak), then
   launch; or `sudo systemctl start nvidia-persistenced` first. If it shows, the cause is the
   sleeping card seen from the Flatpak (issue 698), not the compositor.
3. A Windows game added by hand with « Carte graphique dédiée » (umu on the host, outside any
   Flatpak) says whether umu and GE-Proton present from the RTX.
4. `ls -l /dev/nvidia*`, `cat /sys/bus/pci/devices/0000:01:00.0/power/runtime_status` before the
   launch, and the game's `DXVK` lines (`PROTON_LOG=1` in Heroic), for the record.

When 2 or 3 shows the RTX presenting, `automatic_game_card` goes back to the dedicated card for
those launchers (ADR 0068, « Consequences »).

## « Téléchargements » (lot J-45, issue #864)

The section (`app/downloads.rs`, `view/downloads.rs`) shows three groups, each only when it has a
row:

| Group | Row | Buttons on the row |
| --- | --- | --- |
| « En cours » | Cover, name, bar, « 24 % · 6,1 Go sur 24,4 Go · 31 Mo/s, encore 9 min »; « En pause · … » for a download Steam paused; the stuck sentence in amber | « Reprendre » (a download Steam paused), « Annuler » held |
| « À suivre » | « En attente · 8,2 Go », « Mise à jour en attente · 1,4 Go » (an installed game) | « Annuler », at once |
| « Terminés » | Green, « Installé à 21:12 »: the downloads that left Steam's list installed since the interface started, the last six, the last first. A cancelled one is not there | « Jouer » |

A on a row opens the game's page; right reaches its buttons. « Annuler » on a download under way
is held 1.2 s (`games::HOLD`, « Maintiens pour annuler »), on the page too: its files go. The
list shows the rows that fit whole, from the focused one when they do not all fit. With nothing,
« Aucun téléchargement. », « Les jeux que tu installes apparaissent ici. » and « Ouvrir la
bibliothèque ». The section's count in the header is what downloads or waits.

**The pause is Steam's own.** The global « Mettre en pause » stopped Steam's client: every
download and a game running with it (#864). It is gone, with `Source::pause_downloads`. As
measured on Steam (#913, #915): `steam://install/<appid>` does nothing on a paused game, and only
the « Resume » button of Steam's page of the game takes it up again. « Reprendre » therefore
writes `resume <appid>` in `$XDG_RUNTIME_DIR/sherlockos-steam-install` and opens
`steam://nav/games/details/<appid>`, Steam staying hidden; the compositor presses the button
(#915) and answers `accepted` (« Téléchargement repris. Il avance dans Téléchargements. ») or
`shown`. Without an answer in 30 s: « Steam n'a pas répondu. Réessaie dans un instant. ». Steam
has no address that pauses one download, so « Mettre en pause » is not offered.

**Tests**: the groups, the rows' buttons, no pause row, the held « Annuler » on a download under
way and not on a waiting game, « Terminés » with its time and without a cancelled game
(`downloads_show_three_groups_and_buttons_on_their_rows`); « Reprendre » only with the request's
file and a page to open, its line in the file, its sentences
(`a_download_steam_paused_is_resumed_by_steams_own_button`). **Captures**
(`captures_of_the_downloads`): `games-downloads-<theme>-<1080p|720p>` and
`games-downloads-empty-<theme>-<1080p|720p>`, their words found in the rendering and none cut,
the list following the focus down to « Terminés ». References: `games-downloads-dark-1080p`,
`games-downloads-light-720p`, `games-downloads-empty-dark-1080p`,
`games-downloads-empty-light-720p`.

**Not verified on a machine**: « Reprendre » needs the compositor of #915 to press Steam's
button; without it the request is not answered. The banners « Pas de connexion » and « Steam est
arrêté » of the design, « Espace insuffisant » and « Relancer Steam » on a row are not built.
