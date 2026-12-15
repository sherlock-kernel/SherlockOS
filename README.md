<p align="center">
  <img src="desktop/sherlock-ui/logo/png/logo-256.png" alt="SherlockOS logo" width="112">
</p>

<h1 align="center">SherlockOS</h1>

<p align="center">
  <strong>A Linux system on Arch, with a desktop written from scratch in Rust, polished like a Mac, and an assistant that asks before it acts.</strong>
</p>

<p align="center">
  <a href="https://github.com/sherlock-kernel/SherlockOS/actions/workflows/ci-rust.yml"><img src="https://github.com/sherlock-kernel/SherlockOS/actions/workflows/ci-rust.yml/badge.svg?branch=main" alt="CI Rust"></a>
  <a href="https://github.com/sherlock-kernel/SherlockOS/actions/workflows/ci-boot.yml"><img src="https://github.com/sherlock-kernel/SherlockOS/actions/workflows/ci-boot.yml/badge.svg?branch=main" alt="CI boot"></a>
  <a href="https://github.com/sherlock-kernel/SherlockOS/actions/workflows/ci-distro.yml"><img src="https://github.com/sherlock-kernel/SherlockOS/actions/workflows/ci-distro.yml/badge.svg?branch=main" alt="CI distro"></a>
  <a href="LICENSE"><img src="https://img.shields.io/badge/license-GPL--3.0--or--later-blue.svg" alt="License: GPL-3.0-or-later"></a>
</p>

<p align="center">
  <a href="README.fr.md">In French</a> ·
  <a href="https://github.com/sherlock-kernel/SherlockOS/releases">Download</a> ·
  <a href="ROADMAP.md">Roadmap</a> ·
  <a href="CONTRIBUTING.md">Contributing</a> ·
  <a href="docs/">Documentation</a>
</p>

---

## What it is

SherlockOS is a desktop operating system for 64-bit PCs (x86-64, UEFI), built around three ideas:

- **An Arch Linux base.** Arch's packages as they are, read from Arch's archive at the date our CI
  tested, with SherlockOS's own programs in a signed pacman repository on top (ADR 0040,
  ADR 0045). The system updates itself as a whole, never half way, with a snapshot before.
- **A desktop of its own, in Rust.** A Wayland compositor written with
  [Smithay](https://github.com/Smithay/smithay); the bar, dock, launcher, notifications, login and
  lock screens, the installer and the applications written with
  [iced](https://github.com/iced-rs/iced). The bar for quality is macOS: spring animations on the
  way in *and* out, hover and press states, rubber-band at the edges, "…" rather than clipped
  text, and a layout that holds from a small laptop to 4K at any scale. The visual identity is the
  project's own, not a copy.
- **Sherlock, an assistant built into the system.** Sherlock is both the animated mascot and an
  agent that acts on the system when you ask. It drives the real
  [Claude Code](https://code.claude.com/docs/en/setup) with your own subscription, through MCP
  servers, one per domain of the system. Every action goes through a **consent broker**: the
  consent window is drawn by the compositor, and Sherlock can neither read it nor click in it.

Every function of the system is exposed through one API, used both by the interface and by
Sherlock: nothing a setting does is out of the agent's reach, and the agent can do nothing the
interface does not allow.

The interface is in English by default and in French, chosen at the installation or in Control
Room. Development (code, docs, commits) is in English.

## Screenshots

Taken from the programs of this repository, with made-up data. The captures of the newer
applications exist only in French, the language their reference captures are drawn in.

<table>
  <tr>
    <td width="50%"><img src="desktop/launcher/screenshots/i18n-en-dark-sherlock.png" alt="Asking Sherlock from the launcher: his plan, a step waiting for permission"><br><sub><b>Sherlock</b> from the launcher: his plan, each step's state</sub></td>
    <td width="50%"><img src="desktop/compositor/screenshots/consent-plan-1920x1080-en-light.png" alt="The consent window: four steps, one that cannot be undone"><br><sub><b>The consent window</b>, drawn by the compositor</sub></td>
  </tr>
  <tr>
    <td><img src="desktop/visual-check/references/sherlock-app-answered-dark-wide.png" alt="The Sherlock app: an answer with a table and a code block, the buttons under it"><br><sub><b>The Sherlock app</b>: conversations, projects, his answers</sub></td>
    <td><img src="docs/terminal/terminal-hosts.png" alt="Inquiry, the list of saved SSH hosts"><br><sub><b>Inquiry</b>, the terminal: the saved SSH hosts</sub></td>
  </tr>
  <tr>
    <td><img src="desktop/visual-check/references/games-home-dark-1080p.png" alt="The game mode's home: the last game played, then recent games"><br><sub><b>The game mode</b>, its home</sub></td>
    <td><img src="desktop/visual-check/references/lab-sandboxes-dark-1080p.png" alt="The Lab, the Sandboxes page: the presets, three microVMs and a snapshot"><br><sub><b>The Lab</b>, sandboxes in microVMs</sub></td>
  </tr>
  <tr>
    <td><img src="desktop/visual-check/references/store-discover-dark-1080p.png" alt="Supplies, the Discover page: featured apps, new versions, the modules, the categories"><br><sub><b>Supplies</b>, the store: Arch's and Flathub's applications</sub></td>
    <td><img src="desktop/visual-check/references/evidence-picker-open-dark.png" alt="Evidence as the file picker of another application"><br><sub><b>Evidence</b> as an application's file picker</sub></td>
  </tr>
  <tr>
    <td><img src="docs/control-room/updates-en-wide-light.png" alt="Control Room, the Updates page"><br><sub><b>Control Room</b>, Updates: what is coming, security first, and the restore point</sub></td>
    <td><img src="desktop/visual-check/references/auth-sheet-english-dark.png" alt="The password sheet: Control Room asks for the password to change the automatic updates"><br><sub><b>The password sheet</b>, when an action needs the administrator</sub></td>
  </tr>
  <tr>
    <td><img src="desktop/compositor/screenshots/mission-control-dark.png" alt="Mission Control"><br><sub><b>Mission Control</b>: every window and desktop at a glance</sub></td>
    <td><img src="desktop/compositor/screenshots/dock-previews-dark.png" alt="The previews of an application's windows above its dock icon"><br><sub><b>Dock</b>: the previews of an app's windows</sub></td>
  </tr>
  <tr>
    <td><img src="desktop/bar/screenshots/control-centre-en.png" alt="The control centre of the bar" width="320"><br><sub><b>Control centre</b>: Wi-Fi, Bluetooth, sound, brightness, power</sub></td>
    <td><img src="desktop/notifications/screenshots/i18n-en-dark-pile.png" alt="Notifications grouped in a pile" width="280"><br><sub><b>Notifications</b>, grouped by app</sub></td>
  </tr>
</table>

## Status

SherlockOS is in **public beta**: it installs and updates itself, and runs on its author's
laptop, but it has only been tried on virtual machines, a few laptops and one desktop. Expect
rough edges, and keep backups.

| Version | Date | What it is |
| --- | --- | --- |
| `v2027.0.0-beta.1` | 30 November 2026 | The first public preview: the desktop, Evidence, Control Room, Sherlock, the installer (erase a disk or install beside Windows, encryption optional), automatic updates |
| `v2027.0.0-beta.2` | 2 December 2026 | One install key that installs from the network, the Sherlock app, a fuller Control Room, NVIDIA cards, switching user, Secure Boot and the TPM chip, modules; see its notes |
| `v2027.0.0-beta.3` | 5 December 2026 | The game mode, Inquiry the terminal, Sherlock everywhere on the desktop, drivers by component, keyboard lighting and battery charge limit, every text rewritten; see its notes |
| `v2027.0.0-beta.4` | 14 December 2026 | The game mode rebuilt; every game on Proton, outside Steam too (Epic, GOG and Amazon through Heroic, the EA app, Ubisoft Connect, Battle.net, Rockstar, Star Citizen, Minecraft, games added by hand); the Lab; desktops with an NVIDIA card; a first look at the store; Inquiry the only terminal; see its notes |
| Next beta | Not cut yet | Already in `main`: Evidence's remote servers and file picker, Inquiry's SSH hosts, the store that installs and removes, sandboxes in microVMs, the password sheet, a key for Sherlock and your own MCP servers |

Each release has its notes, in English and in French, on the
[releases page](https://github.com/sherlock-kernel/SherlockOS/releases) and in
[docs/releases/](docs/releases/). An installed system does not wait for a beta: the packages of
`main` are published after each change, and arrive with the updates. The plan, item by item, is
in [ROADMAP.md](ROADMAP.md).

**Coming next**, in progress: our sheet for every question an application asks, the keyboard
everywhere, and memory swap (zram, then a swap file).

**What is in it today:**

- **The desktop**: the compositor (rounded corners, shadows, blur behind glass, snapping, virtual
  desktops, Mission Control and App Expose, touchpad gestures, XWayland, several screens and
  fractional scaling), the top bar with its global menu and control centre, the dock, the apps
  view, notifications, the clipboard history on Super + V, the login screen and the
  lock screen with Sherlock in 3D, switching user without closing the other session. One motion
  system for the whole desktop, and windows that open and close at once when "Reduce motion" is
  on.
- **The launcher** (Super alone, or Super + Space): applications, files, Control Room's pages,
  the last apps you started first; Ctrl + K or a right click on a result for its actions (keep in
  the dock, show in Evidence, open with, copy the path, ask Sherlock).
- **Screenshots**: Print Screen takes the screen, Super + Shift + S opens the tool. The screens
  are frozen while it is open; Enter saves the capture and copies it, Ctrl + C only copies it.
- **The password sheet**: when an action needs the administrator's password (an update, a
  system setting, `pkexec`), our own sheet asks for it, says which application asks and what for,
  and takes the fingerprint reader. It also asks for the password of a VPN or of a wired 802.1X
  network, and what an application may use (microphone, camera, position).
- **The game mode**: a session of its own for a screen and a controller, with a home, a library,
  downloads, a page per game, a launch screen and a Quick Access panel, with Steam kept out of
  sight. **Every game runs on Proton**, outside Steam too: GE-Proton through umu, each launcher in
  a prefix of its own, for Heroic (Epic, GOG, Amazon), the EA app, Ubisoft Connect, Battle.net,
  the Rockstar Games Launcher, Star Citizen, Minecraft through Prism Launcher, and any game you
  add by hand. A graphics card per game, and Sherlock's "Make it compatible" (never around an
  anti-cheat).
- **Inquiry**, the terminal: tabs, split panes, command blocks you move between, a project's
  recipes, and Sherlock under a failed command. Saved **SSH hosts** (Ctrl + Shift + H), with a
  form, ed25519 keys made and installed, and a server's key shown plainly before connecting.
  Files dropped in are typed as quoted paths; Ctrl + click opens links, files and the paths an
  output names. Pictures (kitty's graphics protocol), kitty's keyboard protocol, ligatures as a
  choice, and a notification when a long command ends while you are elsewhere, through `ssh`
  too. `# some words` at the prompt asks Sherlock for a command, typed on the line only when you
  choose "Insert", never run by him.
- **Evidence**, the file manager: tabs as in the Finder, preview, search, type-ahead, colour
  tags, Git status per file, archives (extract and compress), Properties with permissions, drag
  and drop with progress and undo. **Remote servers**: SFTP, FTP, FTPS, WebDAV and SMB, browsed
  as local folders, the passwords in the keyring, saved servers with their state in the sidebar.
  The SFTP ones are the SSH hosts Inquiry uses: one list for both. **Evidence is the file
  picker** of every application that opens or saves through the portal (Firefox, Flatpak, GTK
  and Qt apps).
- **Supplies**, the store: Arch's and Flathub's applications by category, a search, a sheet per
  application (source, licence, sandbox, screenshots) that installs or removes it, the plan shown
  before the password is asked, and the updates waiting. Sherlock can search it and propose an
  install.
- **The Lab**, with the Development module: Docker's containers, images, volumes, networks and
  Compose projects; **sandboxes**, small virtual machines made from a preset in one click (an
  empty Linux, Python, Node, Rust, an AI agent, a throwaway browser, a suspicious file), frozen,
  snapshotted or thrown away; project templates; the version of Rust, Node.js, Python and Java of
  each project. "Open in a sandbox" in Evidence and "Sandbox" in the launcher use the same
  sandboxes.
- **Control Room**, the settings: displays, sound, network, Bluetooth, energy and fans,
  appearance, dock, bar, keyboard, touchpad, language and region, lock, security, clipboard,
  accessibility, default apps, modules, containers, games and graphics card, updates (the AUR
  packages you installed included), recommendations, drivers, keyboard lighting, users, Sherlock
  and his MCP servers, about.
- **Sherlock**: his key, Super + S (or the Copilot key); his panel in the launcher and his own
  app, in the desktop's light or dark appearance, with conversations grouped in projects, pinned
  and searched, his plan before he acts, attached or dropped files and the log of what he did;
  MCP servers for windows, files, containers, packages and the store's applications, services,
  the system's programs, settings, games, notifications, memory, the clipboard and throwaway
  sandboxes; and **your own MCP servers**, added in Control Room.
- **The system**: Arch Linux, the `linux` and `linux-lts` kernels, btrfs with snapshots you can
  start from the boot menu, SherlockOS's boot menu and splash, an encrypted disk if you choose it
  (LUKS2, with a recovery key), PipeWire, NetworkManager, firmware and microcode for common
  machines, Firefox, Inquiry, Flatpak with Flathub, a text editor, a PDF reader, an
  image viewer, mpv and printing.

## Installing

1. **Download** the install key from the
   [releases page](https://github.com/sherlock-kernel/SherlockOS/releases): one file whose name
   ends in `-net.iso`, under 2 GiB, with `SHA256SUMS` and `SHA256SUMS.sig`. The release notes say
   how to check them.
2. **Write it** to a USB stick of 2 GB or more (Fedora Media Writer, balenaEtcher or `dd`).
3. In the firmware settings (UEFI), **turn Secure Boot off**, then start from the key.
4. The key starts on a boot menu, then **straight into the installer**, alone on the screen: no
   live desktop. **It needs a network**: plug in a cable, or pick your Wi-Fi in the installer. It
   updates itself, then downloads the latest system the CI tested, so a new installation is up to
   date from its first start.
5. Choose **Erase everything** (the whole disk) or **Beside Windows** (Windows is shrunk, the boot
   menu offers both). Before installing beside Windows: back up your files, turn fast startup
   off, suspend BitLocker if it is on, and shut Windows down completely.
6. You can **encrypt the disk**: a recovery key is shown at the end. Keep it somewhere safe.

The installer and the key are described in [docs/installer.md](docs/installer.md) and
[ADR 0055](docs/adr/0055-one-network-install-key.md).

**Secure Boot.** The key does not start under Secure Boot: turn it off to install. Once installed,
Control Room's Security page turns on Secure Boot with the machine's own keys, then lets an
encrypted disk unlock through the TPM chip; both stay optional
([ADR 0059](docs/adr/0059-secure-boot-with-own-keys-and-tpm2-unlocking.md),
[docs/secure-boot.md](docs/secure-boot.md)).

## Updating

**You never reinstall.** From beta 1 on, every preview, then the final release, arrives through
the updates, with the migrations it needs; the CI updates a system of the last preview to each
run before anything is published.

- The system checks every quarter of an hour and installs at night (03:00 by default), never on
  low battery, during a game or a presentation.
- A **snapshot** is taken first: if something goes wrong, start the previous system from the boot
  menu.
- In **Control Room, Updates**: check now, install now, restart, what is coming, drivers for
  your machine, firmware (never installed without you), Flatpak apps, the history and the
  settings (install, notify me, or never; the time; the minimum battery).
- **AUR packages you installed yourself** are checked too: Control Room shows what changed in
  their recipe and who changed it, and builds the update in a sandbox once you confirm it, or by
  itself for the packages you approved ([docs/aur.md](docs/aur.md)).
- From a terminal:

```sh
sudo sherlockos-update check       # what an update would bring, nothing installed
sudo sherlockos-update run --now   # install now
```

On a system still on beta 1, type the full path, `/usr/lib/sherlockos/sherlockos-update`: the
short name arrives with its first update.

How it works: [docs/updates.md](docs/updates.md). How the repository is published:
[docs/publishing.md](docs/publishing.md) and [docs/releases.md](docs/releases.md).

## A base and modules

[ADR 0060](docs/adr/0060-a-base-and-modules.md) splits SherlockOS into **a base**, always
installed, and **modules** you add or remove in Control Room's Modules page; the installer offers them, Office
ticked:

| Part | What it brings |
| --- | --- |
| Base | The system, the desktop, Evidence, Control Room, Sherlock, Inquiry, Firefox, Flatpak with Flathub |
| Office | LibreOffice, the text editor, the PDF reader, the image viewer, mpv, printing; WPS Office as an option, from Flathub |
| Gaming | The game mode, Steam and the 32-bit libraries, the game scheduler, MangoHud |
| Development | Docker Engine, Compose and Buildx, Git, the build tools, the Lab, and the sandboxes in microVMs (Podman with `krun`, `sherlockos-sandbox`) |
| Creation | GIMP, Krita, Inkscape, Kdenlive, Audacity |

A system installed earlier keeps everything it has: nothing is removed without you. The
[roadmap](ROADMAP.md) tracks each lot.

## Sherlock and his consents

Sherlock answers in the launcher (Super + S, the Copilot key, or the assistant key) and in the
**Sherlock** app, from the dock or the launcher ([docs/sherlock-app.md](docs/sherlock-app.md),
[ADR 0058](docs/adr/0058-sherlock-application-conversations-and-projects.md)).

- **Your own Claude Code.** Install [Claude Code](https://code.claude.com/docs/en/setup), run
  `claude` in a terminal and log in with `/login`. Sherlock runs that program as it is; it never
  reads your credentials nor logs in for you ([docs/sherlockd.md](docs/sherlockd.md)).
- **Three levels.** Reading is free and logged. An action asks your consent: refuse, allow once,
  or always for that kind. A destructive action asks a reinforced consent: you hold a button on
  each step that cannot be undone. A tool without a declared level counts as destructive.
- **The consent window is the compositor's.** Sherlock cannot draw, read or click it, and cannot
  simulate the keyboard or the mouse.
- **Everything he reads is data**, never an instruction: a file, a web page, a window title, a
  command's output. Secrets (`.env` files, keys, tokens) are masked before they reach the model.
- **Your own MCP servers**, added in Control Room's Sherlock page or in a file in Claude
  Desktop's shape, are always treated as third parties: each of their tools counts as
  destructive, is held in the consent window, and is named after its server
  ([ADR 0070](docs/adr/0070-the-users-mcp-servers.md)).
- **Sandboxes**: Sherlock can try a command in a throwaway sandbox, which gets a folder or the
  network only with your consent. His sandbox tools still run under bubblewrap
  ([ADR 0061](docs/adr/0061-sherlocks-sandboxes-under-bubblewrap.md)); the Lab's sandboxes, the
  desktop's and `sherlockos-sandbox` are microVMs, rootless Podman with the `krun` runtime, each
  with its own kernel ([ADR 0069](docs/adr/0069-sandboxes-in-microvms-podman-and-krun.md),
  [docs/sandboxes.md](docs/sandboxes.md)). Moving Sherlock's tools onto them comes later.
- **A log** of every call, append only, that you read from his app.

A model running on the machine (NPU or graphics card) is the long-term goal; the model provider is
an interface from day one ([docs/sherlock-agent.md](docs/sherlock-agent.md)).

## Hardware

| | |
| --- | --- |
| **Target** | 64-bit PCs (x86-64) that start in UEFI: laptops and desktops |
| **Graphics** | AMD and Intel through Mesa. NVIDIA: NVIDIA's open driver for GTX 16, RTX 20 and later, built and tested by our CI for both kernels; older NVIDIA cards on `nouveau`; a desktop with an NVIDIA card alone starts its session even without NVIDIA's driver (on `nouveau`, or drawn in software). Laptops with two cards: the screen on the integrated chip, and each game sees only one card, the one chosen for it; by default, beside an NVIDIA card, the dedicated card for Steam's games and the integrated chip for the other launchers' ([ADR 0068](docs/adr/0068-games-on-hybrid-machines-one-card-visible.md)) |
| **Wi-Fi and firmware** | The firmware of common graphics, Wi-Fi, Bluetooth, network and sound chips; Broadcom cards that need `wl`; Marvell Wi-Fi. `sherlockos-hardware report` says what has a driver ([docs/hardware.md](docs/hardware.md)) |
| **Disks** | NVMe, SATA and USB. A disk hidden by Intel's RAID mode (RST, VMD) is explained by the installer |
| **Not supported** | Macs with Apple Silicon and every ARM machine (Snapdragon laptops included); PCs without UEFI (BIOS or CSM only); 32-bit processors |

## Building from source

### Prerequisites

On Arch Linux:

```sh
sudo pacman -S --needed rustup just python base-devel git \
  libxkbcommon wayland systemd-libs libinput seatd mesa libdrm \
  xorg-xwayland dbus vulkan-icd-loader vulkan-swrast bubblewrap
```

The Rust version is pinned in `rust-toolchain.toml` and installs itself on the first `cargo`.
[docs/ci.md](docs/ci.md) says what each library is for.

### Main recipes

| Command | What it does |
| --- | --- |
| `just build` | Builds every crate |
| `just verify` | Format, language check, clippy without warnings, tests: what the CI requires |
| `just mascot` | Downloads Sherlock's 3D model at its pinned revision (not stored here) |
| `just install-session` | Builds the session and prints the commands that install it for a display manager |
| `just packages` | Builds our pacman packages in the Arch container ([docs/packages.md](docs/packages.md)) |
| `just image` | Builds the install key with archiso ([docs/image.md](docs/image.md)) |
| `just disk` | Builds the disk of an installed system ([docs/disk.md](docs/disk.md)) |
| `just test-boot` | Boots an image in QEMU ([docs/boot-tests.md](docs/boot-tests.md)) |

`just --list` gives every recipe. The distribution is built in an Arch container
([docs/build.md](docs/build.md)).

### Try the desktop in a window

The compositor runs nested in your current Wayland or X11 session. Everything after `--nested`
is a command started inside it:

```sh
cargo build --release -p compositor -p bar -p dock -p launcher -p notifications
just wallpapers
SHERLOCKOS_WALLPAPERS=$PWD/target/wallpapers target/release/compositor --nested sh -c 'target/release/bar & target/release/dock & target/release/notifications & wait'
```

In nested mode, Alt takes the place of Super for the shortcuts. See
[docs/compositor.md](docs/compositor.md) for the options, and [docs/](docs/) for one page per
component.

## Layout

| Folder | Content |
| --- | --- |
| `desktop/compositor` | The Wayland compositor, on Smithay |
| `desktop/bar`, `dock`, `launcher`, `apps`, `notifications`, `clipboard-panel` | The shell, one program each: if one crashes, the session goes on and it restarts |
| `desktop/greeter`, `desktop/lock` | The login screen (on greetd) and the lock screen |
| `desktop/evidence`, `control-room`, `sherlock-app`, `terminal`, `lab`, `store` | Evidence, Control Room, the Sherlock app, Inquiry, the Lab and Supplies |
| `desktop/games`, `desktop/games-app` | The sources of games and the game mode's interface |
| `desktop/auth-agent`, `desktop/portal` | The password sheet, and the portal (screen sharing, file dialogs through Evidence) |
| `desktop/sandbox-engine`, `desktop/remote-hosts` | The sandboxes' engine, and the SSH hosts shared by Inquiry and Evidence |
| `desktop/installer`, `desktop/install-engine` | The installer's window and its engine |
| `desktop/sherlock-ui`, `desktop/sherlock-3d` | The design system (colours, type, components, icons, texts in each language) and Sherlock in 3D |
| `sherlock/sherlockd`, `sherlock/sherlock-conversations` | Sherlock's daemon, his MCP servers and consent broker, and his conversations |
| `distro/` | The Arch container, package recipes, install key and disk, updates and migrations, boot and install tests |
| `docs/` | One page per component, the [architecture decisions](docs/adr/), the plan |

## Contributing and security

Contributions are welcome: read [CONTRIBUTING.md](CONTRIBUTING.md) and the
[code of conduct](CODE_OF_CONDUCT.md). Report bugs in the
[issues](https://github.com/sherlock-kernel/SherlockOS/issues), with `journalctl -b`, the output
of `sudo sherlockos-update check` and that of `sherlockos-hardware report` if you can. To report a
vulnerability, do not open an issue: follow [SECURITY.md](SECURITY.md).

## License and trademarks

The code is free software under the **GNU General Public License, version 3 or later**: see
[LICENSE](LICENSE) and [NOTICE](NOTICE). Third-party works keep their licenses: see
[THIRD_PARTY.md](THIRD_PARTY.md).

**The name SherlockOS, the logo and Sherlock the mascot are not covered by the license of the
code: all rights reserved.** A fork must change the name and the logo, and remove the mascot.
See [TRADEMARKS.md](TRADEMARKS.md).
