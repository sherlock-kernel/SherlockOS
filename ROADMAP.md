# Roadmap

Everything planned for SherlockOS, by milestone and by area, with its state and the ID of its
lot. A lot is one unit of work that fits in one pull request; its ID prefixes the commits
(`D-10: …`). The detailed plan, in French, is `docs/plan.md`; the decisions are in `docs/adr/`.

States:

- **Done**: merged into `main`.
- **In review**: a pull request is open, or a contributor is working on it now.
- **Planned**: not started.
- **Partly done**, **Paused**, **Open question**: said as such; an open question waits for a decision.

A milestone is reached when its exit criterion is checked, not when its lots are written.
The first public beta, `2027.0.x` (ADR 0046), is the merge of both tracks (J10): the desktop,
developed first on an existing distribution, running on the project's own base.

| Milestone | Content | Exit criterion | State |
| --- | --- | --- | --- |
| J0 Foundations | Repository, CI, build container, QEMU bench, toolkit choice | CI green, a minimal image boots in QEMU unattended | Reached |
| J1 Nested compositor | Windows, moving, corners, shadows, XWayland | A browser and a terminal run in the compositor, in a window | Reached |
| J2 Shell | Bar, dock, launcher, notifications, component library | The desktop of the design is reproduced, animated dock included | Reached |
| J3 Real session | DRM, login, lock, portals, settings, files | A week of daily work on it without going back to another desktop | In progress: the features done, the week of daily work to check |
| J4 Sherlock v1 | Daemon, consents, journal, five MCP servers, animated mascot | The "restart front-next" scenario works end to end, consent included | Nearly done: the real trials remain |
| J5 Bootable base | Arch Linux base, our signed pacman repository, archiso image factory | The image rebuilds from scratch in CI and takes a package update | Nearly done: the image builds and boots in CI, the signed repository, the updates and the upgrade test, multilib and Docker are in `main` |
| J6 Desktop on our base | Arch's graphics stack, sound, network, our session by default | The desktop starts on our base in QEMU, then on real hardware | In progress: the key and the installed disk boot to our login screen in QEMU; installed on the reference laptop with beta 1 |
| J7 NVIDIA, Steam, Proton | Driver, 32-bit libraries, Steam, gamepads | Three Proton games start on an NVIDIA card | Planned |
| J8 Game mode | Games app, fullscreen session, NVIDIA profile, containers paused | From boot to a game with a gamepad, without touching the keyboard | Planned |
| J9 Lab | Native Docker, sandboxes in microVMs (ADR 0069), tools, project templates | A sandbox is created, frozen and thrown away; a project template starts in one click | Planned |
| J10 First public beta, `2027.0.x` | Dual-boot install, updates, hardware tests | Two weeks of daily use without going back | In progress: beta 1 published (see "Betas" below) |
| J11 Boot and installer | Themed boot menu, boot splash, graphical installer | A full install beside an existing system, without a command line | In progress: the boot menu theme, the splash, the installer and the network install key are in `main` |

### Betas

The versions are cut by hand from `main` (`docs/releases.md`); every one is kept.

| Beta | Content | State |
| --- | --- | --- |
| `v2027.0.0-beta.1` | The first public preview: what `main` held then | Published on 30 November 2026 |
| `v2027.0.0-beta.2` | Everything planned up to J6, with NVIDIA's modules (J-10), Secure Boot and the disk unlocked by the TPM, the network install key, Sherlock's application (A-28) and the base with its modules (S-30, ADR 0060) | Published on 2 December 2026 |
| `v2027.0.0-beta.3` | J7 to J9: Steam and Proton, game mode, Inquiry, Sherlock everywhere | Published on 5 December 2026 |
| `v2027.0.0-beta.4` | The game mode rebuilt, the other launchers on GE-Proton, the Lab, desktops with an NVIDIA card; its notes (Q-274) | Published on 14 December 2026 |

From beta 1 on, an installed system is never asked to install again: what changes outside the
packages goes through a migration of `sherlockos-update`, and the CI updates a system of the last
preview to each run (S-25d to S-25f).

---

## J0: foundations (reached)

| ID | Item | State |
| --- | --- | --- |
| Q-01 | Repository skeleton, rules, ADR template, pinned Rust version | Done |
| Q-02 | Rust CI: format, clippy without warnings, tests | Done |
| Q-03 | Build container of the distribution | Done |
| Q-04 | QEMU boot bench: headless boot, serial marker, screenshot | Done |
| D-00 | iced against Slint: iced chosen (ADR 0014) | Done |
| Q-07 | All development in English (ADR 0017) | Done |
| Q-08 | Language check in `just verify` and in CI, sturdier boot marker | Done |
| Q-09 | CI runner disk space | Done |
| Q-05 | Visual tests of the desktop: screenshots compared with a reference, a rendering regression fails CI | Done (#677) |
| Q-06 | Weekly watch of package versions and security issues | Done |

## J1: nested compositor (reached)

| ID | Item | State |
| --- | --- | --- |
| D-10 | Minimal compositor: windows, keyboard, mouse, move, resize | Done |
| D-11 | Rendering: rounded corners, shadows, spring animations | Done |
| D-12 | Layer-shell, several screens, fractional scaling | Done |
| D-13 | XWayland | Done |
| D-17 | Window handling: grab band, cursors, snapping to edges, keyboard snapping | Done |
| D-02 | GPU rendering of the shell (ADR 0018) | Done |
| D-06 | linux-dmabuf in the compositor | Done |
| D-11b | Size-only snapping (animated since D-18c1); the blur and closing animation parts moved to D-34 and D-37 | Done |

## J2: shell (reached)

| ID | Item | State |
| --- | --- | --- |
| D-01 | `sherlock-ui`: colors, radii, type, base components, logo | Done |
| D-03 | Application icons | Done |
| D-04 | Wallpapers | Done |
| D-05a, D-05b, D-05c | Light theme, switched live, automatic mode by the hour (ADR 0019) | Done |
| D-07 | Cursor theme | Done |
| D-08 | Window decorations | Done |
| D-09, D-09b | GTK and Qt themes that follow the desktop | Done |
| D-18a | Private shell protocol `sherlock-shell-v1` (ADR 0021) | Done |
| D-18w | Virtual workspaces (`ext-workspace-v1`) | Done |
| D-18b, D-18c1, D-18c2, D-18d | Working bar, maximized windows, dock on the protocol, smart hiding | Done |
| D-19, D-19b, Q-14 | Genie effect when minimizing into the dock | Done |
| D-20, D-20b, D-20c, D-20d | Top bar, control centre, calendar, notification centre, battery, Bluetooth | Done |
| D-21, D-21b | Dock with magnification, bounce, smooth add and remove, reorder by drag | Done |
| D-22a, D-22b | Launcher and search, calculator, system commands, files | Done |
| D-23 | Notifications | Done |
| D-27, E-01a, E-01b, E-01c, Q-13 | Evidence, the file manager: views, multiple selection, context menu, "Open with" | Done |
| D-31 | Touchpad gestures | Done |
| D-33 | Mission Control | Done |
| D-34 | Window opening and closing animations | Done |
| P-01 | Compositor performance | Done |
| UI-01 to UI-07 | Design system audit: animated switch, ellipsis, hover and press states, exit animations everywhere, cursors | Done |
| C-01a, C-01b | Compositor fixes: windows under the bar, larger window buttons, default wallpaper | Done |
| Q-10 | The name SherlockOS (ADR 0022) | Done |
| Q-11, Q-15 | Pointer focus after restoring, small fixes | Done |

---

## J3: real session (in progress)

The features of the milestone are in `main` but a few; its exit criterion, a week of daily work
on the desktop, is still to be checked on the reference laptop.

### Session, security and power

| ID | Item | State |
| --- | --- | --- |
| D-14 | Real session: DRM, libseat, VT switching, entry for a display manager | Done |
| Q-12 | The session's own D-Bus | Done |
| D-35a, D-35c | Media keys with an on-screen display, simple screenshot | Done |
| D-35b | XWayland on by default, polkit agent, keyring, file portal | Done |
| D-55 | Open and save dialogs through the FileChooser portal in every toolkit (GTK 3, Qt), drawn by GTK's backend in the session's theme and language, the portal's color scheme that of the session (`docs/portal.md`) | Done |
| D-75 | Open and save dialogs in Evidence: `evidence --choose`, the picker of the portal's FileChooser (filters, choices, read-only, a folder, a save, several files), over the application's window (`docs/portal.md`, `docs/evidence.md`) | Done |
| D-35d | Elastic on-screen display, keyboard backlight | Done |
| D-25a, D-25b, D-25c | Secure lock: strict `ext-session-lock-v1`, PAM off the UI thread, Sherlock in 3D, rescue mode, lock on inactivity, before sleep and on the lid (ADR 0023) | Done |
| D-25d | Sherlock's bubble follows the theme | Done |
| D-25e | The lock comes down like a curtain | Done (#247) |
| D-25f | A hung lock program is replaced, PAM time limit, log on disk | Done |
| D-25g | Input watched while locked, a lock blind to keys is replaced | Done (#247) |
| D-25h to D-25m | Lock watchdog tolerant of a slow start under load, and the lock's follow-ups | Done (#247) |
| D-25i | Network, keyboard layout and battery at the bottom of the lock; Sherlock waves before power off | Done |
| D-25n | Wrong passwords counted and slowed by the lock itself, never locked for good (`pam_faillock` cannot work with the user's rights) | Done |
| D-25o | The screens darken with a countdown before inactivity locks the session | Done |
| D-38 | Screens off like an old television, a veil before inactivity, sleep and wake | Done (#247) |
| D-43 | No lock on inactivity while a video plays (idle-inhibit) | Done (#247) |
| D-47 | logind's idle inhibitor held during a fullscreen video, a game or a presentation | Done |
| D-44 | XDG autostart | Done |
| D-53 | Every application the session starts in a systemd scope of its own, its output in the user's journal (`docs/app-logs.md`) | Done (#748) |
| D-46, Q-39 | Layer-shell offered on the shell socket only; the session's programs out of `PATH` | Done (#247) |

### Login

| ID | Item | State |
| --- | --- | --- |
| D-24a | The compositor's greeter mode and a greetd client (ADR 0026) | Done (#247) |
| D-24b | Login screen: users, sessions (Desktop or Game mode), Sherlock | Done (#247) |
| D-24c | `just install-greeter`, arrival of the bar and the dock | Done (#247) |
| D-24d | A single bubble, Sherlock looks at the field, elements enter and leave one by one | Done (#247) |
| D-24e | The curtain: login, session and lock on one frozen picture | Done (#247) |
| D-24f | Session command quoted for greetd, bounded waits | Done (#247) |
| D-24g | The desktop revealed: the wallpaper zooms back under the blurred curtain, the windows reappear one by one | Done |
| Q-61, Q-62 | The keyboard and the form on the screen that shows it, the form follows the pointer's screen | Done |
| D-49 | Reopen the last session's applications | Done (#672) |
| D-24h | A way back from the password to the choice of the user | Done (#686) |
| D-24i | The login screen writes to the journal, as `sherlockos-greeter` | Done (#710) |
| D-24j | A commit drawn once its GPU work is done (the login screen frozen until the mouse moved) | Done (#721) |
| D-24m | Switching user starts our login screen on a free console from 8 to 12 (ADR 0056) | Done (#731) |
| D-24n to D-24r | "Switch user" from the lock screen and the bar, back to one's session, an administrator's password to power off with two sessions (`docs/greeter.md`, ADR 0056) | Done (#745) |
| Q-106, Q-107 | The lock screen checks the password through Arch's `system-auth`, shows the account's full name | Done |

### Bar and notifications

| ID | Item | State |
| --- | --- | --- |
| D-36a to D-36d | Global menu (DBusMenu, registrar), Sherlock menu wired to Control Room, lock and power | Done |
| D-36e | Global menu of GTK applications (`org.gtk.Menus`, `gtk_shell1`) | Done (#676) |
| D-45, D-45a, D-45b, D-45c | Notification area behind a chevron, our own StatusNotifierWatcher and host, tray menus, icons kept by drag and drop, old X11 icons through `xembedsniproxy` | Done |
| Q-27, Q-48, Q-49, Q-59b | Bar icons sized alike, tray clicks and chevron fixed, no first call lost by the tray watcher | Done |
| D-20e, D-20f, D-20g, Q-72 | Control centre: Wi-Fi passwords asked again and hidden networks, Control Room opened on the right page, sound outputs, inputs and microphone | Done |
| D-23c to D-23f | Notification bubbles: texts and actions inside, close and swipe, piles by application, notification centre, Do not disturb, the macOS « × » badge | Done |
| D-32 | Battery, brightness and power profiles: in the bar, and Control Room's « Énergie » page | Done |
| D-79a | « En cours de lecture » in the clock's panel: the MPRIS players of the session, the one shown, its track and its position counted from its rate (`docs/bar.md`) | Done (#1154) |
| D-79b | « En cours de lecture »: the players followed on the session bus without polling (`NameOwnerChanged`, `PropertiesChanged`, `Seeked`), and what the card asks of them | Done (#1157) |
| D-79c | « En cours de lecture »: the picture of a track from a file, HTTPS (YouTube's thumbnail) or a `data:` address, off the interface thread, bounded in bytes and time, cut square, kept | Done (#1159) |
| D-79d | « En cours de lecture »: its room in the clock's panel, the notification centre giving it up first; its glyphs (play, pause, previous, next) and words; the picture's corners rounded in its pixels | Done (#1164) |
| D-79e | « En cours de lecture »: the card's state in the bar, the player shown, its picture and the application's icon asked for while the panel is open, what its buttons ask as the player allows, the time that moves, how it arrives and leaves | Done (#1166) |
| D-79f | « En cours de lecture »: the card under the calendar, its picture or the application's icon, its title and artist or site, previous, play or pause and next as the player allows, the progress that seeks, a dot per player, a click that raises the player; it arrives and leaves with the motion of a row | Done (#1168) |
| D-79g | « En cours de lecture »: a click on the card brings the player's window forward through the compositor (the window of its process, else of its desktop entry), the player's own `Raise` last | Done (#1181) |
| D-79h | « En cours de lecture » with browsers: a YouTube video showed no progress until it was paused, Firefox giving the length after the track without a signal and no browser putting `Position` in `PropertiesChanged`. The player is read whole (`GetAll`) after each change, and every 3 s while its track plays under the open panel. The cover fades with the panel as it unfolds and folds, no longer the last thing seen as it closes: `sherlock_ui::picture` takes the opacity in force when it is drawn, for the card's cover, the bar's icons and AirDrop's preview. Tested against fake players made like Firefox and Chromium, and a capture halfway open | Done |

### Dock

| ID | Item | State |
| --- | --- | --- |
| D-21c1 | One icon per application, window list, "New window" | Done |
| D-21e | A fullscreen window covers the bar and the dock | Done |
| D-21g | A hidden dock reserves no space | Done |
| D-21d | Several windows of one application, reveal over fullscreen, pinning by drag with a "poof" | Done |
| D-21c2 | App Expose from the dock | Done |
| D-21f | The gap below the dock is part of it (Fitts's law) | Done |
| D-21h | Sherlock moves and leaves the dock like any pinned application, the dock's own menu | Done |
| D-21i | The dock's menu has its options, Hide and Force quit | Done |
| D-48 | App Expose with minimized windows and other workspaces; one dot per window, three at most | Done (#670) |
| D-21n, D-21o | Files dropped on the dock; a click on Sherlock asks the resident launcher | Done (#601, #719) |
| D-50, D-50b | Previews of an application's windows above its icon, when the pointer rests on it | Done (#690, #725) |
| D-51, D-52 | The dock reachable over the launcher; a click on the downloads stack opens it, the next folds it back | Done (#689, #692) |
| D-74 | Each window under its application: its sandbox, its names, its scope, its program (`sherlock_shell_v1` version 11 gives the process); applications installed during the session read at once; an open application without entry kept in the dock through an entry made for it | Done (#1075) |
| D-77 | Icons at one optical size in the dock, the launcher and the Applications view: margin cropped, shape read from its coverage (square, round, glyph), each shape scaled to look as large as the others, as macOS's grid | Done (#1093) |
| UI-16 | The dock legible on any background, a white window as a black wallpaper: a darker backing under its glass, a dark rim outside its border, a soft shadow that fades as it hides; the launcher's and the clipboard panel's light border firmer | Done (#1107) |
| UI-17 | The dock's edge one soft line, not a white outline: the dark rim of UI-16 taken out, the dark theme's border from white 0.26 to 0.12, the light theme's one night blue line at 0.26 where two lay; the same line around the window previews | Done (#1143) |
| D-21j, D-21k, D-21k2a to D-21k2d | The trash and the downloads stack at the end of the dock, as macOS's: menu, stack icon, fan, grid or list, drag out of the stack | Done |
| D-21l, D-21m | Icons shrink when they do not fit, a click on Sherlock opens the launcher | Done |
| Q-60, Q-69, Q-73 | The dock's saver, theme icons for the trash and the stack, the downloads as a fan whatever their count | Done |

### Launcher and applications view

| ID | Item | State |
| --- | --- | --- |
| D-41a, D-41b | Applications view: dock button, F4, search, "Keep in Dock" | Done |
| P-02a, P-02b | Launcher and applications view kept resident, open in about 10 ms | Done |
| Q-21 | Launcher centered | Done |
| P-02c, P-02d, P-02e | Blurred wallpaper, zoom in and out, launcher results slide, the panel fits every screen above the dock | Done |
| D-41c | Four-finger pinch opens the applications view | Done |
| D-41d | Drag an icon from the view or the launcher to the dock | Done |
| UI-15 | The applications view as macOS Tahoe's Apps: a floating glass panel, category chips, recent applications, a grid or a list | Done |

### Compositor

| ID | Item | State |
| --- | --- | --- |
| D-29, D-29b | Clipboard between Wayland and X11: images, large data, primary selection, bounded pastes | Done |
| Q-22 | Touchpad scrolling stops cleanly | Done |
| Q-26 | Fix of the XWayland test | Done |
| D-19c, D-19d, D-19e | A window raised from behind comes forward with an animation; the genie with the real dock, into the edge of a hidden dock | Done |
| D-37a, D-37b | Blur behind glass, asked with `ext-background-effect-v1` (ADR 0027); blur everywhere translucent, `org_kde_kwin_blur`, "Reduce transparency" | Done |
| D-28b, D-28c | Screen and window capture for screen sharing, `ext-image-copy-capture-v1`, cursor, dmabuf (ADR 0028) | Done |
| D-28d1 to D-28d4, D-28f, D-28g | Our own screen-sharing portal: PipeWire, our picker, « Arrêter le partage » in the bar, stale portals restarted | Done |
| D-29c | Drag and drop between X11 and Wayland (XDND) | Done |
| D-35e1 to D-35e3 | Screenshot v2: area, window or screen, timer, magnifier, handles, floating thumbnail | Done |
| D-76 | Screenshot tool: Enter or « Capturer » saves and copies, Ctrl + C only copies (no file), the « Copier seulement » choice gone from « Options », a tooltip of the keys | Done (#1086) |
| D-78 | Screenshot tool: the screens frozen when it opens, as in Windows' Snipping Tool (screens and windows drawn into textures kept on the GPU, only what is taken read back); « Zone », « Écran entier » and « Fenêtre » taken from them, the timer live; the dock, the bar and their menus hear nothing of the pointer while it is open | Done (#1112) |
| D-42a to D-42d | Clipboard history with Super+V: search, pins, privacy, its Control Room page (ADR 0030) | Done |
| D-42e | Clipboard history: the marks of a secret read from X11 applications too, `org.nspasteboard.AutoGeneratedType`, no item of a password manager ever shown, even read back from disk | Done (#674) |
| D-33b to D-33f | Mission Control: workspace strip and gesture, titles and close button, workspaces added and removed, three-finger swipe | Done |
| Q-31 | Super+comma opens Control Room | Done |
| Q-52 to Q-52d | An application brings its window forward (`xdg-activation-v1`, `_NET_ACTIVE_WINDOW`), else asks for attention; launches carry the click's token | Done |
| Q-57, Q-58, Q-63, Q-65 | Popups: the room around a menu kept clear, menus closing on a click elsewhere, one Wayland connection per application, a popup going away keeps the bar | Done |
| UI-14a, UI-14b | Continuous corners, in the compositor and in every component | Done |
| Q-35 | Check and fix: invisible but clickable X11 windows (a still pointer follows the windows), Super+click through the top layer (bar and dock only) | Done (#666) |
| Q-277 | Wine and Proton windows come back after hiding: `WM_STATE` withdrawn when an X11 application unmaps its window (ICCCM 4.1.4) | Done (#1013) |
| D-24k, D-24l, Q-143 | Windows' menus over the bar and the dock and on their own screen; minimize, maximize and close on windows that draw their own title bar | Done (#722, #730, #734) |
| - | Text input method and accent input beyond dead keys | Open question |
| J-16 | Key forwarding to XWayland applications: Discord's push to talk over a game, `x11-keys` never/safe/all (ADR 0064, proposed) | Done (#995) |
| J-16b | Control Room: « Touches en arrière-plan » on the keyboard page sets `x11-keys` (stacked on J-16) | Done (#1004) |
| D-80a | The lock keys: the LEDs of every keyboard follow Caps Lock, Num Lock and Scroll Lock (smithay lights none), those plugged in later and after a console switch included; a lock that changes shows in the media keys' pill, « Verr. Maj activé », « Verr. Num désactivé », never at the start of the session nor for a new keymap, which keeps the locks (`docs/media-keys.md`) | Done (#1196) |
| D-80b | Num Lock at the start of the session and on the login screen: on with a keypad on a computer that is not a laptop, off otherwise, the last state remembered; `numlock` in `keyboard.conf`; the login screen told by `sherlockos-login-numlock` (`docs/media-keys.md`) | Done (#1231) |
| D-80c | Control Room, keyboard page: « Verr. Num au démarrage : Automatique, Activé, Désactivé », `numlock` of `keyboard.conf` (`docs/control-room.md`) | Done (#1260) |
| D-80d | « Verr. Maj activé » under every password field: the login screen, the lock screen, the access sheet, the Wi-Fi password of the bar (a shared `sherlock-ui` hint), read in `$XDG_RUNTIME_DIR/sherlockos-lock-keys` that the compositor writes (`docs/media-keys.md`) | Done (#1235) |
| D-81 | During a drag (a file, text, a picture, from any application, X11 ones included), the dock comes up at its edge as for the pointer and stays while the drag is over it; held 600 ms on the icon of an open application, its most recent window comes forward, restored if minimized, then the others in turn; a ring fills around the icon meanwhile and flashes out (with reduced motion, its colour deepens); dropped on the icon, files still open with the application; Escape cancels. Compared with macOS's spring-loading and Windows 11's taskbar (`docs/dock.md`, « Spring-loading »; the compositor's side tested in `docs/compositor.md`, « Towards the dock ») | Done |
| - | GlobalShortcuts portal (push-to-talk for Wayland applications) | Planned |

### Evidence

| ID | Item | State |
| --- | --- | --- |
| E-01a, E-01b | Multiple selection drawn as one block, right-click menu | Done |
| E-02a to E-02c | Menus, submenus, completion lists and tooltips as real popups on Wayland (ADR 0029) | Done |
| E-03 | Drag and drop out of and into Evidence, copy and paste of files between applications | Done |
| E-04a to E-04d | Path bar: breadcrumb, field with completion, "Go to folder", folded folders | Done |
| E-05 to E-12 | Folding columns, safer files, network servers through gvfs, preview, folder watching, undo and redo, copies with progress, Quick Look | Done |
| D-27b | Tabs and more views | Done |
| E-13a to E-13d, E-14 | Icons, columns, gallery and list views remembered per folder, thumbnails in the freedesktop cache | Done |
| E-15a, E-15b | Search tokens; group and sort from a « Présentation » menu | Done (#429, #430) |
| E-16a to E-16c | Filled folders, file-type icons from the theme, SherlockOS's theme first | Done (#470, #473, #487) |
| E-17a, E-17b | Primary selection in Evidence's and Control Room's fields | Done |
| E-18a, E-18b | Colour tags as the Finder's, in the sidebar and the search | Done (#545, #546) |
| E-19 | Drag and drop everywhere: onto the sidebar, through the document portal | Done (#594) |
| E-20 to E-20d | SherlockOS's own icons for the file types, places and states; the author's icons in Control Room; Sherlock's application tile and desktop entry | Done (#625, #713, #724, #754) |
| E-21, E-22 | A press takes an item, the lasso on the background only, Evidence's own log; the sidebar's edge on the window's body | Done (#706, #738) |
| E-23 | Say why a drag is refused, tests of a drag after a Shift+click | Done (#777) |
| E-24 | Audit of Evidence against Files, Dolphin, the Finder and the Explorer: drag and drop bugs, missing features, code quality, the plan of lots (`docs/design/evidence-audit.md`) | Done (#1047) |
| E-25 | Drops and pastes from other applications through the transfer job: taken names asked, progress, stop, undo; a copy across disks; the folder under a drop kept by its path; Ctrl+drop duplicates; « Coller » for another application's files | Done (#1050) |
| E-26 | The keys held during a drag choose its action, for every Wayland client: the compositor reads Ctrl (copy), Shift (move), Alt (links in Evidence) | Done (#1052) |
| E-27 | Drops on the tabs, the path bar and the devices, each lit and springing open; the listing scrolls under files near its edges; the columns lit | Done (#1055) |
| E-28 | Archives: extract zip, 7z, rar and tar.* here or into a folder (menu, preview button, opening), compress to zip, CP437 names, permissions kept, password sheet, progress and stop, Evidence declared for the archive types | Done (#1063) |
| E-29 | « Propriétés » (Ctrl+I): kind, size of a folder counted, place, dates, owner; who may read, write and run it, changed at once | Done (#1067) |
| E-30 | Type-ahead: typing a name on the list goes to the item, case and accents aside, the same letter again to the next | Done (#1068) |
| E-31 | « Propriétés »'s captures held still: fixed dates, place and owner, no tolerance | Done (#1080) |
| E-32 | « Réseau » by names: mDNS, WS-Discovery metadata, NetBIOS, reverse DNS, kept a while; only machines that share over SMB; the first 5, the others behind « Tous les appareils »; the address on hover, an icon by kind | Done (#1085) |
| E-33 | Servers by address through gvfs (ADR 0069): « Se connecter à un serveur… » (Ctrl+K) for SFTP, FTP, FTPS, WebDAV and SMB, by address or by fields; the server's identity asked; the password in the keyring; « Serveurs » in the sidebar with disconnect | Done (#1094) |
| E-34 | Remote folders browsed as local ones: the server's name in the path bar, deleting for good after a question, no thumbnails, counts, git nor watching over the network, « Ouvrir un terminal ici » with ssh on the server | Done (#1096) |
| E-35 | Saved servers in « Serveurs » with their state, the SFTP ones being the desktop's SSH hosts shared with Inquiry (`remote-hosts`); servers mounted by other programs listed; network machines announcing SFTP open the sheet; an address typed in the path field connects | Done (#1101) |
| E-36 | Tests against throwaway local servers (SFTP, FTP, WebDAV) with gvfs in the CI | Done (#1097) |
| E-37 | Tabs found and complete, as the Finder's: their entries in the bar's menus, « Afficher la barre d'onglets », a « + », a tab's right-click menu (close, close the others, duplicate, move to a new window), « Ouvrir dans un nouvel onglet » on folders and places, the tabs reopened at launch | Done (#1106) |
| E-38 | « Serveurs » as a page of Evidence, Transmit's favourites: every server saved (SFTP, FTP, FTPS, WebDAV, SMB) in the desktop's vault shared with Inquiry, with its protocol; Evidence's old file folded into it once; cards by group, favourites first, searched, with their protocol and state, « Ouvrir », « Déconnecter »; the arrows, Enter and Escape; « Tous les serveurs », « Aller › Serveurs », Ctrl+Maj+K | Done (#1254) |
| E-39 | Two panes, as Transmit's: a server opened from « Serveurs » comes with a local folder on its left, its own path and items; Tab between them, F6 copies to the other pane, a drag from one to the other copies; « Deux volets » (toolbar, « Présentation », Ctrl+Maj+D) | Done (#1257) |
| E-40 | The queue of transfers: copies and moves wait their turn, one at a time; « Transferts » (status bar, « Fenêtre », Ctrl+J) lists them with their bar and bytes, « Pause » in the middle of a file and « Reprendre », « Annuler », « Réessayer » for one that failed, its failure in words | Done (#1259) |
| E-43a | The « Serveurs » leftovers: a saved server changed (« Modifier… »: name, group, machine, port, user, bookmarks' names), starred and removed (asked first) from the page and the sidebar, in the vault and OpenSSH's file Inquiry reads; Evidence's connections in the vault's history | Done (#1266) |
| E-43b | The « Serveurs » leftovers, second half: a long server or bookmark name cut with « … » in the sidebar, whole on hover; a bookmark of the sidebar renamed in place (its menu « Renommer », Enter keeps, Escape gives up) or removed | Done (#1279) |
| E-41 | A server's folder in Evidence: « Ajouter aux signets » into the vault's bookmarks, shown on the card and in the sidebar, a click goes there; « Ouvrir un terminal ici » opens Inquiry with ssh by the host's alias; `evidence sftp://…` connects at start | Done (#1258) |
| E-42 | « Ouvrir un terminal ici » on an SSH server opens Inquiry's tab of that host, not a bare ssh: `--host <alias> --cwd <folder>` for a saved host (its key checked, its secret, its colour, its files beside it), `ssh://[user@]machine[:port]/<folder>` otherwise (lot T-25's options); IPv6 keeps `-e ssh` | Done |
| E-45 | Addresses' `%XX` read strictly: two hexadecimal digits or the `%` kept as typed (`from_str_radix` took a sign, `%+5` became a control character); a `%XX` at the very end is read, which the tests now say (`percent_escapes_are_read_to_the_last_one`) | Done |
| E-44 | The queue's leftovers: tried again, a transfer goes on after the items it handled (a move called off partway no longer fails with « Ce fichier n'existe plus. »); a move on one disk says it is instant, without « Pause »; the transfers not over are kept in `$XDG_STATE_HOME/sherlockos/evidence-transfers` (atomic writes) and offered again at the next start with « Reprendre » and « Abandonner », a half-written copy to the trash first | Done (#1282) |
| E-46 | Columns sized by hand, as the Finder, the Explorer and Nautilus: the edge between two headers of the list dragged with the cursor of a width, the name taking the room left and never under its least; a double click on an edge fits the column to its content; in the columns view each column has its own edge, Alt gives them all the width; « Ajuster la largeur des colonnes » and « Largeur des colonnes par défaut » in « Présentation » for the keyboard; the widths kept per view in the views file | Done |
| UI-12a, UI-12b | Blur behind Evidence's popups, sidebar and sheets | Done |

### Control Room

| ID | Item | State |
| --- | --- | --- |
| D-26a, D-26a2 | Appearance, touchpad, sound, lock, default applications; every setting survives a restart | Done |
| D-26a3, D-26b1 to D-26b5 | Displays page: resolution, scale, refresh rate, layout, a change undone after 15 s, through `wlr-output-management` (ADR 0025) | Done |
| D-26c1, D-26c2 | Keyboard page (layout, repeat) and gesture settings | Done |
| D-26p, D-26q | Accessibility page: reduce motion and transparency, contrast, "Visual effects" (full, reduced, none); light mode by itself on a slow machine | Done |
| D-26d, D-26i, D-26j | Changes made elsewhere followed, files off the interface thread, search that scrolls to the setting | Done |
| D-26n1 to D-26n3, D-26o1, D-26o2 | Network and Bluetooth pages, shared with the bar through `system-services` | Done |
| CR-01a to CR-01c | Control Room on `iced_exwlshell` under Wayland: one connection, dropdown lists as popups, blur behind its lists and sidebar | Done |
| D-26l | « Dock »: size, magnification, hiding and edge moved from « Apparence », Sherlock and the downloads stack, how it opens, shows and sorts | Done |
| D-26e, D-26h | « À propos »: version, codename, build, kernel, release notes, model, processor, memory, graphics cards, disk | Done |
| D-26k1 to D-26k6 | « Mises à jour »: the state of `sherlockos-update`, « Rechercher », « Installer maintenant », « Redémarrer », the progress of a run, what is coming (security fixes first, ours, Arch's, drivers, firmware with consent, Flatpak's applications), the settings, the snapshot to go back to, the history | Done |
| D-26r | « Utilisateurs » on AccountsService: the accounts, a new one, a name, a picture, a password, a removal | Done (#742) |
| D-26s | « Barre » (date, seconds, battery percentage, followed live by the bar), « Conteneurs » (Docker through its socket: service, containers started and stopped, disk space), « Jeu et carte graphique » (cards, drivers, sleep, screens, NVIDIA's modules installed, the card that draws the desktop) | Done (#751) |
| D-26t | The sidebar in sections (« Connexions », « Écrans et son », « Personnalisation », « Saisie », « Sécurité et comptes », « Système »), each page declaring its own | Done (#756) |
| D-26u | « Utilisateurs »: an existing account made an administrator or a standard one, never the last administrator | Done (#757) |

### Design system and icons

| ID | Item | State |
| --- | --- | --- |
| UI-01 to UI-09 | Toggles, ellipsis, pointer shapes, panels under the bar, animated menus and panels, smooth icons, panels that fit the screen, GPU rendering on Intel and NVIDIA | Done |
| UI-11 | An overlay scrollbar in the manner of macOS, in every scroll area | Done |
| UI-12c | Blur behind the clipboard panel and the screen-share picker | Done |
| UI-13, UI-13b, UI-13c | SherlockOS's icon theme from 1024-pixel sources, the author's 49 icons, the desktop's continuous corners | Done |
| UI-13d | The icon theme made at the build, sources optimized without loss | Done (#540) |
| UI-13e | The developer file icons, their aliases and types | Done (#596) |

### Sherlock's mascot

| ID | Item | State |
| --- | --- | --- |
| D-30a to D-30d | `sherlock-3d`: glTF, wgpu, clips, gaze driven by code, one eye open, lights (ADR 0024) | Done |
| D-30e | Softer lights, the face no longer turns white | Done |
| Q-33, Q-50 | The still fallback picture stays in its frame; the eyes turn together | Done |
| M-01 | Sherlock's eyes and head follow the pointer, then rest and glance around | Done (#581) |
| M-02 | Seasonal outfits chosen by the local date: the ten of the model's repository, Christmas in the winter one until its own exists, « Tenues de saison » in Control Room | Done (#759) |

### Hardware

| ID | Item | State |
| --- | --- | --- |
| D-15 | Explicit synchronization and direct scan-out in fullscreen | Done |
| D-16 | Several GPUs: the HDMI screen on the NVIDIA card drawn on the AMD chip, the card opened only while a screen is plugged in | Done |
| D-39, D-39b | Super+P projection picker, remembered per screen; notifications only on the laptop while presenting | Done |
| D-40 | NVIDIA as the main card | Done |
| Q-67, Q-68 | The projection picker and each screen's frames in the log, tests of duplicated screens | Done |
| UI-09 | GPU rendering of the shell on Intel and NVIDIA chips | Done |
| D-26q | Performance detection for older PCs: the light mode by itself | Done |

### Quality and project

| ID | Item | State |
| --- | --- | --- |
| Q-18 to Q-30, Q-30b | Flaky tests fixed at their cause, made-up user name in tests, hotfixes, CI duration | Done |
| Q-32 | Investigate a dock panic at start without a screen | Done |
| Q-34 | The Arch Linux base decision: ADR 0040, ADRs 0002 and 0013 amended, plan | Done |
| Q-36, Q-36b | Public repository: README, license, roadmap, contributing, code of conduct, security policy | Done |
| Q-37 to Q-46 | Bounded reading of every file and stream, one atomic writer, nothing on the interface threads, fixes of the lock's input and the launcher's field | Done |
| Q-53 to Q-56, Q-59, Q-70, Q-71, Q-74, Q-75, Q-77 | `sherlock-ui` without iced checked in CI, ADRs accepted, every CI test bounded to five minutes, tests without timing the machine | Done |
| Q-76 | The rules gathered in `CONTRIBUTING.md`, identity and design in `docs` | Done (#544) |
| Q-78 | The preview tested without timing the machine | Done (#557) |
| Q-79 to Q-148 | The roadmap following `main`, the CI on the author's runners and GitHub's, heavy jobs only where needed, flaky tests fixed at their cause, the session's `PATH` and folders | Done |
| Q-110 | The user's journey on the installed disk: login with the keyboard, lock, every application of the menu | Done (#699) |
| I-01a, I-01b | Translations: ADR 0047 and their infrastructure, Evidence in French and English | Done (#554, #556) |
| I-02a to I-10 | The dock, the bar, the launcher, the compositor, the lock, Control Room, the notifications and Sherlock in French and English; the language and the keyboard chosen on the login screen; « Langue et région » in Control Room | Done |
| I-11 | The installer's `pacstrap` downloads `[multilib]`'s sync database with those of `[core]` and `[extra]`, the recipe checks every repository has one, and the store's test fails without it | Done (#1084) |
| Q-275 | Beta 3's known limitations checked again: the notifications of the updates and of the drivers, the snapshots' names, the color themes' names and five desktop entries in English too; the fans page's own icon | Done (#1010) |
| Q-291 | The README in English and in French brought to `main` after beta 4: beta 4's row and the next beta's, what is in it today (Evidence's servers and file picker, Inquiry, screenshots, the clipboard, Supplies, the Lab and its microVMs, the games on Proton, the password sheet, the motion, Sherlock's key, look and MCP servers), Sherlock's sandboxes said as they are (bubblewrap, the Lab's on ADR 0069), the Development module, hybrid machines, captures of the new applications | Done |
| Q-295 | The roadmap following `main`: the rows whose pull request is merged set to Done with its number (D-74, D-77, E-30, E-37, J-58, J-61, Q-284, Q-286, Q-287, AD-01, D-79a, EB-01, DL-01, S-30, Secure Boot); beta 2's date in the README from its GitHub release, 2 December 2026 | Done |
| Q-296 | The microphone's level stays where the user put it across reboots: the cause was not our volume path (`pactl` sets the device's route, which WirePlumber saves) but the gain control of Discord and the Chromium browsers, saved like the user's own; a drop-in of `pipewire-pulse` (`block-source-volume`) that the session copies at login, and Control Room › Son's switch « Empêcher les applications de changer le volume du micro », on by default (`docs/sound.md`) | Done (#1191) |
| Q-303 | PipeWire's realtime priority: `rtkit` in `sherlockos-base`'s dependencies, for the images and the updates; PipeWire's and WirePlumber's `module-rt` ask it with Arch's settings (no more `RTKit error: ServiceUnknown`, no crackles under load); the boot marker asks RTKit's `MaxRealtimePriority` on every installed system (`docs/sound.md`) | Done (#1276) |
| Q-299 | Two migrations numbered 0016 (`0016-swap` of S-40, `0016-login-keyring` of UX-04b, merged the same day): `sherlockos-migrate` refuses them and the image build failed on `main`. `0016-swap` was published (in the run of e730a593), so it keeps its number; `0016-login-keyring`, never published, becomes `0017-login-keyring`. `test-migration-numbers.sh` (`just test-update`, the `scripts` job) refuses two migrations with one number on the pull request | In review |
| W-01 | The project's site, built and published with GitHub Pages | Not merged (#548, #549 closed) |

---

## J4: Sherlock v1 (nearly done)

Every lot of the milestone is in `main` but the real trials (A-25); the "restart front-next"
scenario passes end to end against a fake Docker daemon, and is to be tried with the real Claude
Code and Docker.

| ID | Item | State |
| --- | --- | --- |
| A-10 | `sherlockd`: agent loop, MCP client, model provider interface (ADR 0015) | Done |
| A-10b | The model provider drives the real Claude Code with the user's subscription (ADR 0016) | Done |
| A-11a to A-11d | Consent broker: three levels (read, act, destructive), window drawn by the compositor, append-only journal, end to end (ADR 0031) | Done |
| A-12 | MCP server: windows, through a private socket of the compositor | Done |
| A-13 | MCP server: files, limited to the allowed folders | Done |
| A-14 | MCP server: containers, on the Docker API; the "restart front-next" scenario | Done |
| A-15 | MCP server: packages (read, plan, apply through polkit) (ADR 0038) | Done |
| A-15p | The packages server on pacman, the system updated whole by sherlockos-update; the updates watcher on its state (ADR 0057, proposed) | Done |
| A-16 | MCP server: services and system logs | Done |
| A-17 | MCP server: settings, network, sound | Done |
| A-18 | MCP server: games, and the compositor's activation token (ADR 0044) | Done |
| A-19a to A-19e2 | "Ask Sherlock" panel in the launcher: the conversation, the plan and the state of its steps, the journal | Done |
| A-20a to A-20g | Security review: a corpus of hidden instructions, the consent window's arguments, consent fatigue, sessions in the journal | Done |
| A-21 | One plan, one consent: the whole plan shown once, each destructive step held on its own (ADR 0031 amended) | Done |
| A-22a to A-22c | Useful alerts only: full disk, failed unit, worn battery, updates waiting; set in Control Room's Sherlock page | Done |
| A-23 | Local memory: a file of the user's, a fact kept with a consent on its exact sentence (ADR 0041) | Done |
| A-24a, A-24b | Sherlock's single state, published by `sherlockd`; his head in the bar shows it | Done (#491, #492) |
| A-24 | The mascot's other presences: animated in the panel, a small companion on screen, each with its switch in Control Room | Done (A-24c to A-24e; #593, #669) |
| A-25 | Real trials on the laptop: Claude Code, Docker (front-next), pacman, games, the showcase scenarios | Planned (the companion off by default until then, #647) |
| A-27 | MCP server: notifications, the recent ones read and one sent as Sherlock, each with a consent (ADR 0054, proposed) | Done (#667) |
| A-29 | MCP server: sandboxes, throwaway, under bubblewrap: sealed by default, a folder or the network only with a consent, each command of an open one asked (ADR 0061, accepted) | Done |
| A-26 | Sherlock searches the clipboard history, with a consent each time (ADR 0053, proposed) | Done |
| A-23b, A-23c | Control Room's page to see, change and erase Sherlock's memory, on the Sherlock page; a change made on the file as it is, a fact kept meanwhile left | Done |
| A-28 | Sherlock's application: conversations kept and searched, attached files, projects, the hand-over from the launcher (ADR 0058, accepted) | Done (A-28a to A-28f, #704 to #733) |
| A-33 | Sherlock's interface audited against the assistants people know, its problems ranked (`docs/design/sherlock-audit.md`) | Done |
| A-34 | The conversation view: a composer that stays writable while Sherlock answers, multi-line; his head as his mark; « Copier » and « Réessayer » under an answer; code blocks with their language | Done |
| A-35 | Consent cards: the step that waits says where the question is; sentences instead of tools' names in the stream and the journal | Done |
| A-36 | Summoning and the window: the field focused, « Échap », Ctrl+K, the list folded on a narrow window | Done |
| A-37 | History: pin, rename and delete from the list, a quieter header | Done |
| A-38 | Errors and empty states: failures with their action, a welcome with suggestions | Done |
| A-39 | Polish and wording across Sherlock's surfaces | Done |
| A-40 | The launcher never stays in Sherlock's panel: Super or Super + Space come back to a new search, every opening is a search, « Reprendre la conversation » or Tab bring the conversation back, a question from the search is a new conversation | Done |
| A-41 | The launcher, Sherlock and his servers audited as a power user would, against Raycast, Spotlight, Alfred, the Copilot key, Claude Desktop and ChatGPT (`docs/design/launcher-sherlock-audit.md`) | Done |
| A-42 | A key for Sherlock: Super + S, the Copilot key and the assistant key open his panel; with a query typed, they hand it over | Done |
| A-43 | The user's MCP servers in `sherlockd`: `mcp.json` in Claude Desktop's shape, each server third-party and named after itself, switched on or off, a tool switched off; `sherlockd --mcp-check` (ADR 0070) | Done |
| A-44 | Control Room's « Serveurs MCP »: the user's servers on Sherlock's page, switched, checked (tools and time, or why not), each tool on its switch, the server's log, added by a command line, removed, Claude Desktop's imported | Done |
| A-45 | The launcher learns: an application started ranks first among matches as good (frecency, `launcher-recents`), the last ones under « Récents » on an empty query, Control Room's pages under « Réglages » | Done |
| A-46 | Actions on a launcher result, Ctrl + K or a right click: the dock for an application; Evidence, copy the path, open with, ask Sherlock for a file | Done |
| A-47 | Sherlock's application takes drops: files attached, a picture without a file saved then attached, text written in the field (`wl_data_device`, as Inquiry); Up in the empty field brings the last request back | Done |
| A-48 | Conversions in the launcher: « 5 km en mi », « 72 f to c », « 3,5 go en mo » (lengths, masses, volumes, data, times, speeds, temperatures), first and copied on Enter as the calculator's | Done |
| A-49 | Sherlock from a selection and from a screenshot's thumbnail: Sherlock's key over text just selected writes « Explique-moi ce texte : « … » » in his panel; a button with his logo on the thumbnail opens his application with the screenshot attached | Done |
| A-55 | More launcher sources: « Fenêtres » (the open windows by title or application, Enter brings one forward), « Presse-papiers » (the clipboard's history, Enter puts an item back), « Émojis » (1,906 emoji by their French CLDR names and keywords, Enter copies) | Done |
| A-57 | The user's MCP servers at an address (ADR 0075): Streamable HTTP, then HTTP with SSE, in sherlockd (reqwest, rustls on aws-lc-rs and its post-quantum key exchange, the system's roots), no redirect, https or this computer only; a bearer token in the keyring, typed in Control Room's form, never in the file; every call still asks | Done |
| A-56 | The launcher's motion audited frame by frame and fixed: a row's tile, words, keys and veil fade and rise as one; no row travels across another, a new or moved one arrives in its slot (`motion::Appear::ROW`, `stagger`); the veil is under its row, slides only with the arrows (`spring::BRISK`); the panel fades out whole; Sherlock's panel's words fade in; reduced motion honoured | Done |
| A-58 | A picture pasted in Sherlock's application (Ctrl+V) attached as a dropped one, copied files too; pictures seen by Sherlock: PNG, JPEG, GIF, WebP up to 3.75 MB given to Claude Code as images (`--input-format=stream-json`) after the request's text, under the attached files' rules and journal | Done |
| A-59 | « Toujours autoriser » in the compositor's consent window: an action-level tool kept per tool and level (never destructive, never a plan), granted without the window afterwards, listed and taken back in Control Room › Sherlock (amendment of ADR 0031) | Done |
| A-50 | Sherlock's application, a new look (1/4): it follows the appearance file (light, dark, automatic, faded; the Accessibility settings live); a round « Envoyer » / « Arrêter » button; icon buttons under an answer (copy, regenerate) and for the journal; « Nouvelle conversation » a quiet row; a request without an edge; a conversation opened rises as a page (`motion::Appear::PAGE`) | Done |
| A-51 | Sherlock's application (2/4): an ended stream of steps folds into one line (« 3 étapes », a check or a cross) that opens it; live, each step shows, the consent waiting in amber in place (the consent window stays the compositor's, ADR 0058) | Done |
| A-52 | Sherlock's application (3/4): the list's rows with their actions under the pointer or held by a right click (the star, the pen, the bin; « Échap » closes them), the words a search found in the accent in a row's title and line | Done |
| A-53 | Sherlock's application (4/4): « Réglages » at the foot of the list, the model of Claude Code (default, Opus, Sonnet, Haiku) kept in `sherlock.conf` and passed by `sherlockd` as `--model` at the next request; the rest of his settings in Control Room | Done |
| A-54 | The launcher started by a key opens with « Récents » too: it computed them only when a resident launcher was shown again | Done |
| P-03 | The Sherlock panel measured: his words as they are written, his frames spared at rest | Done (#718) |

## Sherlock v2

The owner, on 15 December 2026: Sherlock's application should look and work like Codex and
Claude Desktop, and Sherlock should be part of Inquiry and Evidence for real, visually and in
what he does. The audit and the target are `docs/design/sherlock-v2.md`.

| ID | Item | State |
| --- | --- | --- |
| SH-01 | Sherlock v2 designed: the application, Inquiry and Evidence compared with Claude Desktop, Codex, Cursor and Zed, the gaps ranked, the target drawn (`docs/design/sherlock-v2.md`) | Done |
| SH-02 | The application in three zones: the list the whole height, folded by Ctrl + B; the header as the title bar; the column and the composer at 720; the context panel (project, plan as a checklist, files, journal), beside or over the conversation | Done |
| SH-03 | The composer: its row (« + » through the portal's file chooser, the model, send and stop), two lines at rest, the keys; the welcome around it with suggestions from the machine | Done |
| SH-04 | Messages: no header per answer, code cards with colours, « Copier » and « Insérer », the writing caret, tables | Done |
| SH-05 | Tool calls as cards, grouped, with their durations and an excerpt of what came back (bounded and masked by `sherlockd`); the consent's state as an amber card without a control | Done |
| SH-06a | The mode « Agir » or « Expliquer » in the composer (Ctrl + Maj + E): in the second, the request goes with `"mode": "explain"`, its proxy gets `--read-only`, and the broker refuses every call and plan beyond read unasked, journaled `read-only`, the model told to explain rather than act | Done |
| SH-06b | Mentions with « @ » in the composer: the files and folders of the conversation's folder (its project's, else home) offered as one writes, Up and Down then « Entrée » or « Tab »; a folder entered, a file written and attached as « Joindre des fichiers » does; never above that folder | Done |
| SH-06c | Mentions with « @ » of the open windows and of the applications, given to Sherlock as data | Planned |
| SH-07 | Diffs of the files Sherlock writes, computed by `sherlockd` (`diff.rs`: unified, 2 lines of context, bounded) and given back by `creer_fichier` and `ecrire_fichier`; their cards show them, lines added in green and taken off in salmon, in the application, Inquiry and Evidence | Done |
| SH-07b | A diff side by side, opened from its card in the context panel | Planned |
| SH-08a | The settings in sections: « Modèle », « Serveurs MCP » (the user's servers with their state, from `mcp.json`, managed in Control Room), « Autorisations » (what reads, what waits for the consent window), « À propos » | Done |
| SH-08b | Projects as a grid of cards, opened from « Projets » in the list: each its name, folder, conversations and last day, a click choosing it; « Nouveau projet » last | Done |
| SH-08c | The welcome as three steps when Claude Code is missing or not logged in (installed, logged in, ready), each checked from `claude auth status`'s exit code, with its button; the user logs in, never Sherlock | Done |
| SH-09a | Sherlock in Inquiry: a panel per tab (the title bar's head, Ctrl + Maj + S) with its own field and conversation; the last command joins a question only when the user checks it | Done |
| SH-09b | Sherlock in Inquiry: « Demander à Sherlock » on a selection, masked and removable; « Exécuter » on a one-line shell block, run only on « Lancer » | Done |
| SH-09c | Sherlock in Inquiry: « Expliquer », « Corriger » and `#` ask in the tab's conversation, the block's command read from the fix's own answer | Done |
| SH-10 | Sherlock in Evidence: a panel on the selection, quick actions with their previews, writes through the consent window | Done |
| SH-11 | Evidence's search in sentences, read on the machine without the model into the search's own filters, shown | Done |

## J5 and J6: our own base

The base is Arch Linux (ADR 0040; kernels, NVIDIA modules and boot in ADR 0042, network in
ADR 0043): Arch's packages as they are, read from the Arch Linux Archive at a pinned date; our
programs in our own signed pacman repository `[sherlockos]`, listed before Arch's; the image
built with archiso and started in the QEMU bench of Q-04. It amends ADR 0002 (no more
rebuilding the system from source) and ADR 0013 (the editor and the browser are Arch
packages). The lots below follow that decision.

J5 is nearly done: the image and the disk build in CI and boot in the bench; the signed
repository, the update service, the desktop's packages and the upgrade test are in `main`;
multilib and Docker too, with the base and its modules (S-30, ADR 0060).

| ID | Item | State |
| --- | --- | --- |
| S-10 | Base system: reduced to the package list of the image profile (Arch's `base`, `linux`) | Paused (taken by S-15) |
| S-11, S-11a, S-11b | Kernels: Arch's `linux` and `linux-lts` as the fallback; the disk of an installed system with GRUB, btrfs and snapper, booted with each kernel (ADR 0042) | Done |
| S-11c, S-11d | `/` from the default btrfs subvolume so that a snapper rollback boots; the disk image and the download retries fixed | Done (#525, #551) |
| S-12 | Our pacman repository: recipes of our programs, built in CI in an `archlinux` container | Done |
| S-12b, S-12c | `sherlockos-keyring` and ADR 0045: the signed repository published as a GitHub release, behind a signed index | Done (#502, #505) |
| S-37 | Only what changed is published: a package that installs what the published one does keeps its version and signature | Done (#746) |
| S-39 | `broadcom-wl` reproducible: the kernel set's modules built at the set's date, so that the publication keeps them | Done (#758) |
| S-13 | NetworkManager (ADR 0043), the account, wheel administrators, French and AZERTY by default | Done |
| S-14 | `sherlockos-desktop`: the graphics stack, PipeWire, the portals and the fonts | Done (#517) |
| S-15 | Image factory with archiso: minimal install key, built in CI and booted in the bench | Done |
| S-16 | Multilib: Arch's `[multilib]` repository, on the key and on installed systems (migration `0010-multilib`), no 32-bit package installed until Steam (J-12) | Done (#683) |
| S-17a, S-17b | Our desktop in packages: greeter and mascot packaged, greetd set up, `/usr/lib/sherlockos`; the key and the disk boot to our login screen | Done (#519, #520) |
| S-18 | Docker Engine, Compose, cgroups v2: the daemon started with the system, the administrators in the group `docker`, its data in subvolumes of its own | Done (#682) |
| S-40 | Memory swap (ADR 0071): zram by default (`zram-generator`, half the memory up to 8 GiB, zstd, the kernel tuned as Pop!_OS), then a swap file of 4 to 8 GiB in its own subvolume `@swap` at priority 10, made by the installer and the migration `0016-swap` on a disk with 64 GiB free; « Mémoire d'échange » in Control Room's « À propos » | Done (#1140) |
| S-40b | The migration `0016-swap` turns zram's swap on at once (`dev-zram0.swap`), not only its device | In review |
| K-03 | zswap off in front of zram: Arch's kernels turn it on, and it compressed the pages on their way to zram again; off before `dev-zram0.swap` only, so a system without zram keeps it; checked by the boot test | In review |
| S-19a to S-19d | Automatic updates: `sherlockos-update` follows the signed index, installs at the time set with snapshots before and after, its service and notifications, the weekly move of the Arch archive date | Done (#509, #510, #511, #521) |
| S-25c to S-25j | Updates without installing again: the installed system follows `[sherlockos]`, migrations of what no package owns, the upgrade test from the last preview, GRUB written again, Flatpak, `.pacnew` files, firmware told (ADR 0052, proposed) | Done (#636 to #644) |
| S-26 | The everyday programs with the desktop: a browser, a terminal, Flatpak and printing | Done (#648) |
| S-22 | Laptop: the lid and the power button through logind, a sleep and wake-up checked in the CI; what the reference laptop is to try (`docs/laptop.md`) | Done (#685) |
| S-23a | Generic hardware: microcode, firmware, sound, Bluetooth, power profiles, fwupd; `asusctl` and `supergfxctl` on ASUS machines | Done (#552) |
| S-23b | The machine's drivers (NVIDIA's modules, ASUS's tools) installed by the installer from the key; proposed in the session to a system installed without them | Done (#681) |
| S-35 | `sherlockos-hardware report` (the machine, its devices and drivers, the firmware not found, nothing personal) and a notification of the devices without a driver, which saves the report | Done (#728) |
| S-24 | `sherlockos-release`: `os-release` (« SherlockOS », `ID_LIKE=arch`) and the logo, kept over Arch's by a pacman hook; the releases of versions (betas, release candidates) with the ISO of a green `main` | Done (#637) |
| S-27 | Each release opens with its presentation, the pull requests folded below | Done (#654) |
| S-25 | Version numbers YEAR.MAJOR.MINOR (ADR 0046): `VERSION` 2027.0.0, `os-release` « 2027.0.0 (Lisbon) » | Done |
| S-32 | Wider hardware: NVIDIA cards before Turing left on nouveau with its firmware, Broadcom's `wl` built in the kernel set for the cards only it runs, Marvell's Wi-Fi firmware; TI and Awinic amplifiers, AIC8800 keys | Done (#707) |
| S-33 | The NVIDIA modules' version follows both kernels | Done (#709) |
| S-34, S-36 | The installer explains Intel's RAID mode (RST, VMD) when it hides the NVMe disk: AHCI in the BIOS, and how to keep Windows starting; the installation tested on NVMe, SATA and USB disks and with virtio-gpu | Done (#743) |
| D-25k | Hardening: `kernel.yama.ptrace_scope=1`, in `/usr/lib/sysctl.d` with `sherlockos-compositor` (back to 0 by Q-293, the programs that see the password closing their memory themselves) | Done |

## Kernel

Arch's `linux` and `linux-lts`, copied unchanged with our NVIDIA and Broadcom modules (ADR 0042,
`docs/kernels.md`): keeping them current, and using what each new kernel brings. What Linux 7.0
to 7.3 bring and what SherlockOS does with each: `docs/kernel-features.md`.

| ID | Item | State |
| --- | --- | --- |
| K-01 | The audit of Linux 7.0 to 7.3 for a desktop, a laptop and games: each feature, its kernel, Arch's configuration, SherlockOS's use and what to do (`docs/kernel-features.md`); 7.4's state and readiness | In review |
| K-04 | The kernel set follows Arch by itself: a daily workflow opens the pull request that moves `distro/kernels/set` when Arch's `linux`, `linux-lts`, `nvidia-utils` or `broadcom-wl-dkms` moved and the archive keeps them; the CI builds the modules and boots both kernels; merged by hand once green | Done (#1243) |
| K-04b | Where GitHub refuses Actions a pull request (the repository's setting), Kernel watch keeps one issue with the link that opens it from its branch | In review |
| K-05 | The next kernel tried before Arch ships it: every Monday, NVIDIA's and Broadcom's modules of the set built against Linus's latest release candidate, configured as Arch's `linux`; one issue when they no longer build; never a required check | In review |
| K-06 | HDR and colour management in the compositor: `wp_color_management_v1`, an output in BT.2020/PQ with its metadata when the screen's EDID allows it, the planes' colour pipelines (Linux 6.19) or a shader pass; only called supported once seen on a real HDR screen (`docs/kernel-features.md`) | Planned |
| K-07 | VRR and tearing for games, with J-11: `VRR_ENABLED` on a capable connector for a fullscreen game, `wp_tearing_control_v1` with atomic async page flips, adaptive sync in `output_management` | Planned |
| K-08 | LE Audio earbuds: BlueZ's experimental LE Audio profiles and the kernel's ISO sockets turned on, checked on real earbuds without changing classic pairing; with the earbuds' lots | Planned |
| K-09 | Landlock (ABI 11) for sherlockd's files server, as ADR 0033 foresaw; its path checks kept | Planned |
| K-10 | A monthly btrfs scrub of an installed system (`btrfs-scrub@-.timer`), on mains power only | Planned |
| K-11 | Broadcom's `wl` for Linux 7.4: Arch's `broadcom-wl-dkms` 6.30.223.271-50 does not build against 7.4-rc7 (`ndo_do_ioctl` gone, cfg80211's key operations changed); until Arch patches it, the set cannot take 7.4. Patch it in our recipe, or let the set move without `wl`, if Arch has not when 7.4 reaches `[core]` | Planned |

## J7 and J8: NVIDIA, Steam and game mode

| ID | Item | State |
| --- | --- | --- |
| J-10 | NVIDIA modules without DKMS: `nvidia-open` and `nvidia-open-lts` built by our CI for both kernels, published in `[sherlockos]` with their kernel only after the boot test, kernels, modules and `nvidia-utils` locked together (ADR 0042) | Done (#508) |
| J-11 | Compositor on NVIDIA: explicit sync, variable refresh rate, switching between cards | Planned |
| J-12 | Steam: package, gamepad rules, user namespaces | Planned |
| J-13 | Proton: test matrix, shader cache | Planned |
| J-14 | Games app, library: Steam files, covers, launch, gamepad navigation | Planned |
| J-15 | Games app, catalog: Steam store read-only, purchase sent to Steam | Planned |
| J-16 | Game mode session: fullscreen, notifications off, containers paused, frame limiter; voice chat overlay | Planned |
| J-17 | NVIDIA profile: driver settings, power, Proton options, measured before and after | Planned |
| J-18 | Power: the NVIDIA card sleeps outside games | Planned |
| J-19 | sched_ext: game mode switches `scx_lavd` on and off when it ends; Arch's `scx-scheds` in the image (ADR 0042) | Done (#522) |
| K-02 | NTSYNC for Wine and Proton: Arch's `ntsync` module, which nothing loaded, loaded at each start by `sherlockos-base`; Wine 11, Proton 11 and GE-Proton use `/dev/ntsync` by themselves; `options:no-sync` also turns it off; the device checked by the boot test | In review |
| Q-279 | Pointer lock and confinement (`zwp_pointer_constraints_v1`) and relative motion (`zwp_relative_pointer_manager_v1`) for games that look around with the mouse, native Wayland and through XWayland; a held pointer brings neither the dock nor the bar out | Done (#1015) |
| G-11 | Heroic Games Launcher (Epic, GOG, Amazon) as a launcher and a source of games: its Flatpak installed by « Lanceurs », GE-Proton through umu as its default, its library, covers, launch and the game running | Done (#1019) |
| G-12b | Tray icons in the game mode: the Games interface serves the `StatusNotifierWatcher` (shared with the bar), the icons in « Accès rapide », `Activate`, their menus as pages, `ContextMenu` (ADR 0066) | Done |
| G-14e | Every source as Steam, the rest: Heroic's downloads followed from its logs, covers drawn for the games whose art may not be shipped (Star Citizen, Minecraft, Lutris'), the MangoHud counter for the games added by hand, Lutris' running game by its processes | Done |
| J-55 | The Windows key alone (Super, pressed then released with nothing in between) opens « Accès rapide » in the game mode, as the guide button and Super + G do | Done |
| G-16 | The EA app on GE-Proton through umu, in a prefix of its own: `sherlockos-ea-app` installs it from EA's installer, its Authenticode signature checked; its games from their manifests, launch, the game running, its end; the EA app a companion of the game mode | Done (#1031) |
| J-56 | The projection test waits for the screens' file to hold the choice instead of reading it 100 ms after its save on another thread (flaky on a slow runner); Steam's card test removes its folder only once the fake clients wrote in it | Done |
| J-58 | The wheel and the touchpad in the game mode: the focused cover goes with its line instead of staying pinned at the edge, the view stays where they put it until the focus moves and comes back in a slide, the home's lines no longer slide under a sideways swipe | Done (#1054) |
| G-17 | Ubisoft Connect on GE-Proton through umu: `sherlockos-ubisoft-connect` from Ubisoft's installer, its signature under Microsoft's pinned root; its games from the prefix's registry, launch by `uplay://launch/<id>/0`; a companion of the game mode | Done (#1037) |
| G-18 | Battle.net on GE-Proton through umu: `sherlockos-battlenet` from Blizzard's installer, its signature checked; its games from the agent's `product.db`, launch by `Battle.net.exe --exec="launch <code>"`; a companion of the game mode | Done (#1040) |
| G-19 | The Rockstar Games Launcher on GE-Proton through umu: `sherlockos-rockstar` from Rockstar's installer, its signature checked; its games from the prefix's registry, launch by `Launcher.exe -launchTitleInFolder`; a companion of the game mode known by its mark | Done (#1041) |
| G-20 | The other stores in the documentation: Amazon covered by Heroic (Nile), itch.io not done (what a source would read), the Xbox app and Microsoft Store and Riot's games (Vanguard) impossible, and why | Done (#1042) |
| G-21 | Hybrid machines (an integrated chip and an NVIDIA card): every game sees one card (Mesa's device selection, DXVK's and VKD3D-Proton's filters); « Automatique » the integrated chip outside Steam until the RTX is seen presenting from Heroic's Flatpak and umu; the card per game for Heroic's games through `sherlockos-heroic`, the Windows launchers' Chromium on one adapter; the compositor's dmabuf feedback and explicit sync read (ADR 0068) | Done (#1079) |
| J-59 | « Paramètres » in the game mode, from « Menu » and « Accès rapide »: Wi-Fi (networks, password on the on-screen keyboard with its symbols, forget, details, captive portal), sound (output, microphone), brightness, power (sleep, restart, power off), controllers, system (version, storage) | Done (#1057) |
| J-60 | The game mode's polkit agent: the Games interface asks polkit's password with the controller and the on-screen keyboard, over a game too; KDE's agent not started in the game mode | Done (#1071) |
| J-61 | « Accès rapide »: the sound output chosen from the volume (X), with Wi-Fi and Bluetooth's switches the quick toggles of the game mode | Done (#1072) |

## J9: Lab

| ID | Item | State |
| --- | --- | --- |
| L-10 | Lab app: shell and navigation | Done (#997) |
| L-11 | Containers: list, start, stop, logs | Done (#998) |
| L-12 | Sandboxes: create, freeze, throw away, network cut | Done (#1001) |
| L-13 | Tools: Rust, Java, Node and Python, a version per project | Done (#1003) |
| L-14 | Project templates | Done (#1002) |
| L-14b | Project templates with a database: Spring Boot and PostgreSQL, Node.js and PostgreSQL (`compose.yaml`, `Makefile`) | Done (#1008) |
| L-15 | Inquiry, the terminal: segmented prompt, command blocks, project recipes, Sherlock's help on errors; a standard display test suite passes (esctest2, run by the CI: L-15b) | Done: the prompt, the blocks and Sherlock's help with T-02 (#820); L-15a, the recipes of pnpm, Yarn, Bun, Deno and Cargo (#1005); L-15b, esctest2 run by the CI against the emulation (#1007); L-15c, Cargo workspace members, `pyproject.toml` (uv, Poetry, PDM, Hatch, Poe), Composer, `deno.jsonc` and scripts in file order (#1006) |
| L-16 | Sandboxes in microVMs: the options surveyed (Docker Sandboxes, krun, Firecracker, Cloud Hypervisor, Kata, gVisor), rootless Podman with `krun` chosen, the sandbox model, one service for the Lab and Sherlock (ADR 0069, superseding ADR 0010) | Done (#1091) |
| L-17 | The sandbox engine: `sandbox-engine`, `sherlockos-sandbox create/run/shell/stop/start/freeze/snapshot/restore/clone/rm/ls`, the guest program (commands and terminals in the VM), the network cut, open or by allow-list through a proxy, one folder, ports, the fallback without KVM said; a real microVM booted by the CI (`docs/sandboxes.md`) | Done (#1099) |
| L-18 | The Lab's « Bacs à sable » on the engine: « Nouveau bac à sable » in one click with presets (« Linux vierge », « Python », « Node », « Rust », « Agent IA », « Navigateur jetable », « Tester un fichier suspect »), the advanced panel (resources, network, folder, ports), CPU and memory live, the snapshots' timeline, the shell in Inquiry; the agents' installs, « Ouvrir dans le navigateur » | Done (#1100) |
| L-19 | Sandboxes across the desktop: « Ouvrir dans un bac à sable » in Evidence's « Ouvrir avec » (`sherlockos-sandbox open`: the file in a throwaway microVM, its network cut), « Bac à sable » in the launcher with its presets as actions (`sherlockos-sandbox quick`); Sherlock's tools on the engine left for later | Done (#1102) |
| L-20 | The Lab's containers: images (pull, prune, disk used), volumes, networks, Compose projects with up and down, each container's CPU and memory | Done (#1105) |
| L-21 | The sandboxes' time, measured (`docs/sandboxes.md`, « How long it takes »): a pull's progress read from Podman's bars, the presets' images prepared ahead once per version (`sherlockos-sandbox prepare`), a stop that powers the VM off at once (it waited 3 s for a `SIGTERM` the VM ignores), one `podman start`, the guest tried every 25 ms, a VM gone at its start said; the budgets checked by `CI sandbox` | Done |
| L-22 | The Lab says how long: a creation's steps with a spinner and the download's bar, the presets' tiles « Prête », « À télécharger » or their share, their images prepared in the background (« Préparer tous les modèles »), each action's own word on its card (« Démarrage… », « Arrêt… »); the guest answers each command at once (it slept 100 ms when it had no child) | Done |
| L-23 | A sandbox's page in the Lab: « Détails » from its card, its state and actions (« Terminal » that starts it first, « Redémarrer »), tabs « Vue d'ensemble » (isolation, processor and memory live with their bars, disk, network and domains, folder, ports, image, age), « Instantanés », « Réglages » (sizes, network, ports, folder applied by `Engine::change`) | Done |
| L-24 | A sandbox's files in its page: « Fichiers » lists a folder (`Engine::files`, by the guest), « Dossier parent », « Envoyer un fichier… » and « Télécharger » (`Engine::put` and `take`, by `podman cp`) to the downloads folder under a free name | Done |
| L-25 | A sandbox's journal in its page, « Journaux »: its VM's and program's output and errors in order (`Engine::logs`), live every 3 s; « Dupliquer » makes a copy from its disk; without KVM, how to get a real microVM is said (the group, VT-x or SVM in the UEFI settings, nested virtualisation) | Done |
| L-26 | Projects in sandboxes: « Ouvrir dans un bac à sable » on a project made (its language's preset, its folder writable, made at once, its shell opened in `/projet`); the Go preset (`golang:1`, its module proxy) and the « Programme Go » template | Done |
| L-27 | A container's « Terminal » (`docker exec` in Inquiry), « Inspecter » (image, command, exit, restart policy, mounts, networks, variables' names without their values) and « Supprimer » asked first, as Docker Desktop has them | Done |
| L-28 | A sandbox's environment variables and start command, in its spec (`env`, `command`, checked) and in its « Réglages » | Done |
| L-29 | A sandbox exported to a file (its disk and spec, `podman save`) and imported back on any machine (`podman load`, a free name, its folder kept only when it is the account's): `export` and `import` in the CLI, « Exporter » and « Importer… » in the Lab | Done |
| L-30 | Models of one's own: « Enregistrer comme modèle » keeps a sandbox's disk and settings under a name; the models among the presets of « Nouveau bac à sable », « Retirer ce modèle » | Done |
| L-31 | An image of one's own: « Image » in « Options avancées » of « Nouveau bac à sable », any registry's image named as Docker names it, its program started | Done |
| L-32 | Sherlock reaches the user's sandboxes of the Lab: `lister_bacs_labo` (a read), `executer_dans_bac_labo` (an action asked each time, shown whole), through `sandbox-engine` | Done |
| L-36 | Models from a Dockerfile: « Depuis un Dockerfile… » builds one with `podman build` (its `RUN` in microVMs), each step said as it starts, a failure said in plain words with the step's last lines | Done |
| L-37 | The capture of a sandbox's variables shows them: a window tall enough for « Variables d'environnement » and « Commande de démarrage » (`lab-sandbox-variables-*-tall`) | Done |
| L-38 | The Lab at the keyboard, every page: the sandbox's pages and the containers' details reached whole, the focus seen and going down as the page reads, shortcuts (Ctrl + 1 to 4, Ctrl + N, Ctrl + T, Ctrl + Page Down or Up, F5) said in tooltips | Done |
| L-33 | Files dropped from Evidence on a sandbox's « Fichiers » are sent into its folder: the shared clipboard thread (`sherlock_ui::text_clipboard`) takes a `text/uri-list` drop while the window welcomes files; the Lab opens its own Wayland connection | Done |
| L-34 | ADR 0061's guarantees in the sandbox engine: a writable folder's `.git` mounted read only, the VM's mounts fixed (`CAP_SYS_ADMIN` dropped by the guest), no link followed at a mount (checked before each start); unit tests and the real VM's | Done |
| L-35 | `creer_bac` makes a microVM where the engine can (`sherlock-bac-N`, Debian, the network cut, `.git` read only): the tools of ADR 0061 on it with the same levels and consents; bubblewrap without KVM or the Development module | Done |
| L-39 | Tests click what lies beyond the window's edge as a person would: `probe::click_seen` brings it into sight with the wheel; the Lab's settings test runs in the window's own size, no longer a taller one | Done |
| L-40 | The sandboxes' microVM pair pinned: `libkrun` 1.19.8 and `libkrunfw5` 5.6.4 (Linux 6.12.115) ours, from their sources in the kernel set, `libkrun` on the exact `libkrunfw5` and refusing another ABI, Arch's `libkrunfw` 6 replaced (Arch's archive at our date paired libkrun 1.19.8 with libkrunfw 6: no sandbox started); `sandbox-vm` boots on Arch at our date with that pair, an outbound connect and a listen through TSI, and runs when they change | Done |
| L-41 | `status`, the Lab, a creation and Sherlock prove krun with a probe VM (no image, the guest's port answered through TSI), its verdict kept until krun, libkrun, libkrunfw, Podman, the guest or the kernel change; a failure makes sandboxes containers of `crun`, said « Isolation réduite » with the cause; `status --again` | Done |
| L-42 | A sandbox's failure said from its VM's own words (`podman logs`' error too, which was never read), the known causes in French (libkrunfw, a start command missing, memory, KVM, disk, port, `.git`); a throwaway no longer `--rm`, so it stays to be read; the failure kept and said « échec » on its card; « Figer » and « Reprendre » on a stopped sandbox said in French | Done |
| L-43 | The sandboxes' cards and page redrawn after OrbStack, Docker Desktop, GNOME Boxes and UTM: the state as a pill beside the name (« échec » in salmon), no gap across a large screen; one primary action for the state, one or two beside it, the rest in « Plus » with « Supprimer » apart; ports said « Port 5800 »; the presets as card tiles; « Nom » labelled; a snapshot's buttons beside it; Docker's card on « Conteneurs » only; captures of a failed sandbox and of microVMs that do not start | Done |
| L-44 | Our `libkrun` 1.19.8 renamed `libkrun1`, as Arch did when libkrun 2.0 took the name: at the archive's date of 2026/12/27 `krun` depends on `libkrun1`, which conflicts with ours, and could no longer be installed nor updated. It replaces the former one on installed systems. Moved with the date. `docs/sandboxes.md`. Test: `sandbox-vm` | Done |
| Q-281 | Inquiry: `ls` drawn as a terminal draws it. A TAB is room up to the next stop, not a missing glyph (HT, HTS, TBC, CHT, CBT through the engine); the blocks, the running command and the prompt draw every column the shell is told at every window width; finished blocks reflow on a resize; a copy keeps one TAB | Done (#1026) |
| T-03 | Inquiry takes drops: files from Evidence, a file manager or the screenshot's thumbnail type their paths quoted for the shell, text its text, in the pane under the pointer, bracketed as a paste; its own `wl_data_device` on the runtime's connection, which serves the text clipboard too | Done |
| Q-282 | Wi-Fi: Enhanced Open (OWE) and its transition mode are open networks, no longer « Entreprise ou WEP » (school hotspots), joined plain open when OWE fails; a captive portal opens its login page in the browser with a notification, and NetworkManager is asked to check again while it holds | Done (#1044) |
| Q-283 | Steam's menus and dialogs under XWayland stay open: a menu (override-redirect) is never activated by `_NET_ACTIVE_WINDOW`, and the X focus goes from one X11 window to another without `None` between, so a window the application focused itself sees no `FocusOut` | Done (#1045) |
| Q-284 | Bluetooth: a failed pairing or connection says why (no answer and how to enter pairing mode, AirPods' way for Apple's devices only; refused or wrong code; under way; no profile; keys lost; BlueZ really gone), `Pair` waits 120 s; Apple's « Find My » and Continuity beacons and LE devices not in pairing mode are counted, not offered to pair; in Control Room, the bar and the game mode | Done (#1048) |
| Q-286 | A click on a notification takes the user to the application: the notification daemon brings its window forward through the shell protocol (by `desktop-entry`, or its name), or starts it when the click runs no action of its own; the signals go to the sending application alone; the notification centre does the same as the bubble, even once it closed (`Open`); Sherlock's alerts, the updates (Control Room's updates page) and the captive portal (its page again) set a default action | Done (#1070) |
| T-04 | The saved SSH hosts, one store for Inquiry and Evidence's SFTP (`desktop/remote-hosts`, `docs/remote-hosts.md`): a JSON file, written for OpenSSH in `~/.ssh/sherlockos-hosts` included once from `~/.ssh/config` without touching hand-written entries; import of `~/.ssh/config` and `known_hosts`; secrets in the keyring; host keys checked (new, known, changed); ed25519 keys made with the passphrase typed on a pseudo-terminal | Done |
| Q-287 | Super + V opens the clipboard panel again: it opens its layer-shell surface on the shell socket (`shell_protocol::connect`), the only one that offers layer-shell since D-46, and says what is missing in the log instead of panicking; a compositor test checks that the program Super + V starts finds layer-shell and the history on its connection | Done (#1087) |
| Q-288 | Paste into the bar's fields: the Wi-Fi password and the hidden network's name take Ctrl+V and the middle button; the bar served no clipboard (`disable_clipboard` since D-20, before it had a field). Control Room's clipboard thread moved to `sherlock_ui::text_clipboard`, served on the bar's connection to the shell socket, asleep until a field asks; password fields still never copy nor cut out. Tests: a paste into a secure field, and an anchored surface of the shell socket offered the clipboard on focus | Done (#1092) |
| Q-289 | No gap between Control Room's sidebar and its page: the translucent line between the glass sidebar and the page lay on the window's transparent surface, and the desktop showed through it on a pixel's width (as in Evidence before E-22). `sherlock_ui::glass::sidebar_window` lays both windows: the body painted in one piece right of the glass, from top to bottom, so no fractional scale opens a seam either. Lab, Store, Sherlock and Inquiry paint their whole window on one body: not affected. Tests: the window over black then white at 100, 125, 150 and 200 %, both themes, in sherlock-ui, Control Room and Evidence | Done (#1103) |
| Q-290 | No dark band at the foot of Control Room's glass sidebar: the fade that says the list goes on below (Q-193) was drawn inside the sidebar's padding, in the opaque sidebar's color, over the translucent glass: a band with square ends, short of the window's foot, inside its rounded corner and border, which looked doubled. `sherlock_ui::glass::sidebar_list` lays the list of both glass sidebars (Control Room, Evidence) over the whole glass, padding inside, its foot reaching the window's edges, where the compositor cuts it with its continuous corner; the foot fades into the glass only where the glass is opaque (no color melts into translucent glass), and into the opaque sidebar when it folds over the page. Test: the window over a color of no theme, cut and bordered as the compositor does, at 100, 125, 150 and 200 %, both themes, translucent and opaque glass: only that color outside the corner, the glass alone inside it, one border ring | Done (#1127) |
| Q-292 | Notifications name their application: Discord's said « Application ». The daemon finds the application of each notification (`origin.rs`): the `desktop-entry` hint, a name that is not generic (`Electron`, `chromium`, `notify-send`, empty), then the process that sent it (`GetConnectionUnixProcessID`: its Flatpak by `/.flatpak-info` or cgroup, the dock's rules, a launcher's systemd scope; never a relay such as the portal's backend), then the name as it came written sensibly, « Application » last; the desktop file's name and icon in the user's language, kept per sender, bounded. The bubble, its pile, the notification centre (name and icon over `List`), a click (Q-286) and Sherlock's reading use it. Tests on a private bus with fixture desktop files and `/proc`: empty and `Electron` names with the hint, a Flatpak sender by `.flatpak-info` and by cgroup, an unknown sender, one pile « Discord »; the usual applications native and as Flatpaks | Done (#1167) |
| Q-293 | Games under Wine and Proton start again: `kernel.yama.ptrace_scope` back to 0 (it was 1, Yama's own default on Arch's kernel and our `60-sherlockos-ptrace.conf` since D-25k), as on Fedora; HoYoPlay could not start its game (`hyp_create_process_ret ret:false`), and other launchers, anti-cheats, overlays and injectors read the memory of processes that are not their descendants. ADR 0023 amended: the compositor, `sherlockos-lock`, `sherlockos-auth` and `sherlockos-greeter` close their memory themselves, their files mode 0711 (not dumpable from the `execve` on) and `system_services::private_memory::keep` at start (a program traced before stops). Migration `0018-ptrace-scope` applies 0 at once and removes a development install's copy in `/etc`. Tests: a private child's memory refused to its parent; the boot test (scope 0, the login screen and its compositor not dumpable, mode 711); the journey (while locked, the lock, the compositor and the sheet closed to the user's processes, another process's memory open to them); the migration's | Done (#1173) |
| Q-297 | Evidence always shows its window: main's user journey waited 45 s for none (run 49600442235, its log stopping at `drag and drop: the pointer is followed`). The thread of the drag and drop read the Wayland socket it shares with the runtime: when it took the runtime's events off it between the runtime's look at its queue and its wait on the socket, the runtime waited on a silent socket. The thread no longer reads it: the runtime reads and wakes it through its queue, and the text Evidence put on the clipboard or the primary selection is answered from what the thread keeps. `tests/startup.rs` reproduces the wait (some 17 000 rounds before) and checks that nothing else takes the runtime's events; the journey says where each thread of a program without a window waits. The migration of UX-04b becomes `0017-login-keyring`: S-40's `0016-swap`, already published, had its number, and `sherlockos-migrate` refused two (`just disk` failed on main) | Done |
| Q-294 | The shell's renderer choice no longer reaches the user's programs: `VK_DRIVER_FILES` (the chip that drives the screen only), `vk_wsi_force_bgra8_unorm_first`, `WGPU_*` and `ICED_BACKEND`, set by `sherlock_ui::gpu` for the shell's own drawing (ADR 0018), went into Inquiry's shell (alacritty's pseudo-terminal can only add variables) and the files the dock's stack opens, and through a shell program started by another (a second Inquiry window, Control Room from the Store) into all it started: on a hybrid laptop, `vulkaninfo`, Heroic and its Proton games saw only the AMD chip, not the RTX. `apply` writes the values before in `SHERLOCKOS_SHELL_GPU` and undoes an inherited choice first; `for_child` gives them back and removes the mark, also in programs that draw nothing (`sherlockos-gpu-run`, the conversations service); Inquiry starts the shell through `env -u`; the session's script removes the choice from its environment and from the user's systemd manager. ADR 0018 amended. Tests: from a process given the laptop's choice, a program started by the launcher, the dock (Evidence, the stack), the bar, Control Room, Inquiry (the shell, `-e`) and the conversations' client gets none of the shell's variables and the user's `DRI_PRIME` back; a second shell program undoes the first's choice; the session cleans its environment and the manager's | Done (#1206) |
| Q-300 | The bar always shows on a lit screen (« des fois la barre du haut ne s'affiche pas alors qu'elle est démarrée »): with no screen lit (the last one unplugged, its card probed again on a hybrid laptop, a resume, or before the first one), the compositor closed the bar, which stopped and was started again by the session into the same void after 1, 2, 4 and 8 s, then given up. The bar, the dock and the notifications are now parked and placed on the first screen lit, configured at its width; anchored surfaces waiting for a commit on a screen that goes are closed rather than forgotten; no configure of 0 is ever sent; a fullscreen window without a buffer no longer hides the bar. A watchdog in the compositor stops a bar process that has shown nothing on a lit screen for 15 s, and the session starts it again. The bar logs its surface's life (`bar: no output yet`, `bar: surface configured WxH on OUTPUT`). Tests in the headless compositor: bar before any screen, only screen unplugged and plugged in again, a screen of another width, parked before its first commit, no configure of 0, fullscreen without a buffer, leaving fullscreen, a game minimized, the watchdog | Done (#1252) |
| Q-300b | The bar's watchdog no longer stops a bar that shows: it judged each connection of the bar alone, and the bar holds two on the shell socket (its surfaces, and the workspaces and windows), so the one without a surface had the bar stopped every 16 s on every machine (CI's install journey of #1202: the bar restarted again and again; in the same run Control Room's window missed its 45 s). The bar is judged as a process, all its connections together; before its first frame it has 60 s (lavapipe on a loaded VM took 17 s), 15 s once it has drawn. The bar no longer writes every size of its shape sliding in the log. Tests: two connections of one bar, a first frame slow to come, then a surface lost | Done (#1277) |
| Q-301 | Flaky tests fixed at their cause; `verify` failed on PRs that did not touch them. **The sandbox guest**: `a_wrong_key_or_program_is_refused` gave « Broken pipe » for « key refused »: the guest closed a refused connection with the host's request unread, a reset, and the host's next write failed before it read the refusal (45 of 400 runs under load before L-29's drain; L-29 made it read the rest, up to 1 MiB). Both refusals (the key, a program that does not start) now read the rest before closing, and the client no longer counts on it: a write cut by the guest's close is followed by a read of what the guest said, the refusal, or the output and code of a command that stopped reading its input. After a command's end the guest shut its connection for reading too, so it stopped telling the host it had room: a host still sending input waited on a closed window some 100 s, until the kernel dropped the connection; it shuts only its writing side and reads what is left (1 MiB, 10 s). `run` counts its time from the start, input included, in frames of 64 KiB (one frame past 1 MiB was refused). **The dynamic lock**: its BlueZ tests timed out at 10 s: the watcher's first read and its signals' rule were on two threads, so a `Disconnected` sent just after the phone was seen could reach the bus before the rule (8 of 120 runs under load). The first read waits until the bus sends BlueZ's signals and its name's changes to the watcher; BlueZ that stops is read at once, not at the 5 s read; the notification subscribes to « Annuler » before `Desktop::new` returns, its test's 300 ms sleep gone. Supersedes Q-298 of #1219 and #1222. **`check-language`** checks the name of a link out of the repository (the image's `/etc/resolv.conf`) but no longer reads the runner's file it points to. Tests: a refusal with 3 MiB of input, a guest that closes at once, a command that stops reading 8 MiB of input, links in and out of a repository; under load (24 busy cores, 40 copies at once) 0 failures in 1200 runs of the guest's tests, 800 of the BlueZ tests and 400 of the notification's | Done |
| Q-302 | Evidence's password reaches gvfs every time: gio prints `Password: ` and only then turns its terminal's echo off with `TCSAFLUSH`, which throws away what was typed in between; Evidence wrote the password as soon as the prompt showed, so on a loaded machine it was sometimes lost and the connection ran out of time with the right password (« délai dépassé »), what made the CI's `servers_are_reached_browsed_and_left` fail now and then (`Err(Timeout)` at its second or third mount, 33 s instead of 7); the password is now written once the echo is off (2 s at most), a stand-in for gio with a pause between the two shows it | Done |
| Q-304 | Photos shown the right way up everywhere: a photo taken upright on an iPhone and received by AirDrop showed on its side in Evidence. A phone stores it on its side with the EXIF tag `Orientation` = 6; every program decoded the pixels alone. `sherlock_ui::photo` (feature `photo`) decodes and turns as the tag says (values 1 to 8, JPEG, PNG and WebP), as GNOME's Files and Loupe and macOS's Finder always do; Evidence's thumbnails, preview, Quick Look and drag picture, the AirDrop request's preview, a notification's PNG (turned by its SVG), the wallpaper, the lock picture, the Applications backdrop, Control Room's wallpaper thumbnails and account picture, the clipboard history's thumbnail, the bar's track picture, the store's screenshots, the games' pictures and a photo attached to Sherlock use it. Evidence's kept thumbnails carry `Software = SherlockOS Evidence 2`: those of before are made again once. A portrait photo stays within a square in the preview panel, its buttons in sight. HEIF is not decoded on the desktop. Tests: the eight orientations on JPEGs tagged in the test, a thumbnail turned, the cache made again, each program with a photo on its side, the capture `evidence-photo-upright-dark` | Done (#1291) |
| Q-305 | The user's journey fails when a program of the desktop stops or crashes while it runs: the bar's watchdog of Q-300 (#1252) stopped the bar every 30 s on every machine, and the journey passed, its windows came all the same (run 49710700211 on #1202, main's 49728906312), so it was published. After the journey, `session.log`, the journal of the boot, the applications' output and `coredumpctl list` must have no line of the session starting a kept program again or giving it up (`stopped (status N), started again`, `given up`), of the watchdog stopping the bar, of the lock program started again or its rescue, no Rust panic, segfault or core; each line found is listed, `expected_stops` keeps those expected in the virtual machine, each with why (none). `guest-journey.sh --self-test` (`just test-update`, and `journey.sh` before the boot) checks the rules on lines of the bench's logs; `--scan` reads a serial log again: the 11 lines of the bar stopped in run 49710700211, none in the journeys before #1252 (`docs/user-journey.md`, `docs/ci.md`) | In review |
| Q-306 | Two more flaky tests fixed at their cause. **The earbuds**: `earbuds_that_leave_end_the_conversation` gave `Failed("Broken pipe")` for `Closed`: the fake earbuds close on the request for notifications, and the driver sends the keys' request right after it, to a channel already closed (41 of 400 runs under load). Real earbuds leaving between two frames did the same, logged as an error of the channel. A send refused with `EPIPE`, `ECONNRESET` or `ENOTCONN` is now their closing, as a read already said (`link::closed`); test: earbuds gone before the first frame. **The game mode's front**: `a_game_that_minimizes_itself_comes_back` timed out while the game was in front, restored, with the keyboard and the X focus: it asked that the last `WM_TAKE_FOCUS` carry the server's time, but smithay's own, with `CurrentTime`, goes through smithay's connection, and the X server orders the requests of one connection, not those of two (3 of 768 runs under load, its time 0 last each time). The compositor's timed message follows `NormalState` on one connection, so the game always gets one it accepts; the test now asks that the game took the focus on a timed message since it was last minimized. Under load (24 busy cores, 40 or 16 copies at once): 0 failures in 400 runs of the driver's tests and 1168 of the game's | Done |
| Q-307 | iPhone photos in HEIC shown everywhere: an iPhone takes and sends HEIC by default, and Evidence showed only its icon. `sherlock_ui::photo::heif` decodes it with libheif's `heif-dec` in a process of its own (no library linked: a crafted file crashes nothing, a slow one is killed), libheif applying `irot` and `imir`, the EXIF tag that says the same turn never applied again. Evidence's thumbnails (kept in the shared cache), preview, Quick Look and drag picture; the AirDrop request's preview; a HEIC attached to Sherlock, sent to the model as an upright JPEG of 2,048 pixels at most. `libheif` and `libpng` in the PKGBUILD (Evidence, the shell for `sherlockos-share`, sherlockd); `libheif-examples` and `libheif-plugin-libde265` on the CI. Tests on a 555-byte HEIC stored on its side with an `irot` and an EXIF tag 6: upright in each program, a `.jpg` holding a HEIC found by its bytes | In review |
| Q-318 | The desktop's icons from the top left, edge to edge, and its launchers run (« tout spawn a droite et les icons vont pas plus loin que ca a gauche »): the grid of DK-01 filled from the top right as macOS and counted its cells from the right, so everything not moved by hand (the trash, `steam.desktop`) stood against the right edge, and the room left over, 68 points on 1,920, was on the left, where no icon could go. Cells now fill from the top left, a column downwards, places first, as Windows and KDE, and share the whole work area (12 points of margin, whole pixels); a drop past an edge lands in the cell along it; nothing is written before the compositor gives the surface its size. The places' file gets `version 2`: one from DK-01, counted from the right and holding every item's automatic place, is left once. A `.desktop` file shows its application's `Name` in the session's language and its icon, never its file name; a double click starts it, asked once (« Lancer « Steam » ? », the command shown) and remembered by the SHA-256 of its content, asked again once rewritten; « Autoriser le lancement » in its menu, as GNOME's. Tests: every edge cell reached on five screens, the owner's desktop in the first column and dragged to each edge, the old file left, the name and icon, the question, its answers and its memory; the capture `desktop-icons-launcher`. Also the dock's folder watcher (`trash::follow`, the trash and the downloads stack): a folder removed between its read and its watch kept what was read and waited for the folder forever, which hung `the_stack_comes_once_its_folder_is_made_and_goes_with_it` three times on this PR's CI; it is said gone first, a test removing it in that moment | Done |
| Q-315 | The dock's drag thread no longer reads the Wayland socket: the thread of the drags (lot D-41d, the stack's files, the files dropped on the dock) read the socket of the runtime's `wl_display` every 16 ms, a second reader that took the runtime's answers off it, the pattern that kept Evidence's window from coming (Q-297). It now never reads it: the runtime reads, the thread dispatches its queue at each tick, its first roundtrip a sync the runtime reads. `tests/startup.rs`, Evidence's test of Q-297 on the dock's thread, fails before | Done |
| Q-317 | The dock's startup test of Q-315 no longer crashes now and then (SIGSEGV on the CI, #1318's first run): the drags' thread stops once its link is gone and destroys its event queue on the runtime's `wl_display`, which the test disconnected as it ended, freeing the display under the thread when the thread came late. The test keeps the display open until the process ends, as the dock does. 14 crashes in 1,200 runs side by side before, none in 1,200 after | Done |
| Q-314 | Inquiry always shows its window: the thread of its drops and its text clipboard (lot T-03) read the Wayland socket it shares with the runtime, and could take the runtime's answers off it between the runtime's look at its queue and its wait, as Evidence's thread did (Q-297). It now never reads it: the runtime reads, the thread's queue wakes it; the text it copied is read back without the compositor. `tests/startup.rs`, Evidence's test of Q-297 on Inquiry's thread, fails before | Done |
| Q-309 | A selected area copies exactly what was selected: Ctrl + C (and Enter) on a Control Room card gave a strip of the page above it. The frozen screen's region was read from GL's other end (`read_region` turned the rows over, but the texture is drawn with its top row at GL's row 0): every area came back mirrored top to bottom, the loupe too; the tests' areas were centred, so no test saw it. The region is read at its own rows; the area's pixels come from one function, its corners rounded as the scene draws the outline (`screenshot_area_pixels`), for Enter, Ctrl + C and the timer. Tests: on Mesa's renderer, a window in a pattern under an area high on a screen placed right of and below the first, at 1, 1.25, 1.5 and 2, and on the first screen, Ctrl + C's and Enter's images equal to the screen cut at the area, pixel for pixel; the rectangle alone without a renderer | Done (#1312) |
| Q-310 | The swap file is there whenever fstab names it: on the owner's laptop `swap-swapfile.swap` failed at every start (« swapon: impossible d'ouvrir /swap/swapfile »), fstab naming the file and `@swap` mounted on `/swap`, empty; `sherlockos-swapfile` said « in fstab already » and made nothing. fstab lives in `@`, which a rollback takes back in time, the file in `@swap`, which none touches. `sherlockos-swapfile` now checks the file fstab names first: on, or a swap's signature, left; not there or not a swap, made again under its line; when a rule forbids it (`/swap` not `@swap`, less than 64 GiB free), its line removed. `--repair` does that check alone; `sherlockos-swapfile.service` runs it at each start before the swap unit (a drop-in of `swap-swapfile.swap`); migration `0019-swapfile` repairs the systems already in that state with `--now`; `0016-swap` mounts `/swap` before making the file when its line was there already. ADR 0071 amended. Tests: the laptop's state (made again, turned on, its line kept once; run twice), not a swap, a folder, no room, `/swap` not `@swap` or not mounted, swapon failing, `--repair` with nothing listed; the migration's from the laptop's state | In review |
| Q-312 | Sherlock's application always shows its window: main's user journey failed now and then with `sherlock-app: no window within 45 s (sherlock-app --attach)`, its main thread in `poll`. Not the single instance: the thread of the drops and the text clipboard (lot A-47) read the Wayland socket it shares with the runtime, and could take the runtime's answers off it between its look at its queue and its wait, as Evidence's thread did (Q-297). It now never reads it: the runtime reads, the thread's queue wakes it; the text it copied is read back without the compositor. `tests/startup.rs`, Evidence's test of Q-297 on this application's thread | Done |
| Q-316 | A file chooser belongs to the application that asked for it: the picker Evidence draws for the portal showed in the dock as Evidence, its own icon beside Firefox's. A dialog now has an owner (its xdg-shell parent through xdg-foreign, its X11 `WM_TRANSIENT_FOR`, or the window the portal's claim gives: `sherlock_dialog_owner_v1` on the shell socket, for an `x11:<xid>` parent or none, by the calling process read from the request's handle, else the app id, else the window active), as a sheet on macOS and an owned window on Windows. The shell is told the dialog with its owner's `app_id` and process: one dock icon holding both windows, its previews and App Expose with them. It opens centered over its owner, stays above it, minimizes, comes back, changes workspace and closes with it; modal (the portal's `modal`, or `xdg_dialog_v1`, now offered), it takes the keyboard in its owner's place. GTK's backend is claimed the same way when it takes the call. The other dialogs of the portal, polkit's and the keyring's are anchored sheets and never had an icon. Tests: the compositor (handle exported, picker over it: one application for the shell, above, modal, minimized, brought back and closed with it; no parent: the application's window by its app id, not the one in front), the dock (one icon holding both windows), the portal (the caller from the handle) | Done |
| Q-313 | The windows of the Lab, Control Room and the bar always come: the toolkit's text clipboard (`sherlock_ui::text_clipboard`, the Lab's drops too) ran a thread that read the Wayland socket it shares with the runtime, and could take the runtime's answers off it between the runtime's look at its queue and its wait, as Evidence's thread did (Q-297) and Sherlock's application's (Q-312). It now never reads it: the runtime reads, the thread's queue wakes it through the pipe the fields already write to, so the bar still sleeps while no one types; the text the program copied is read back without the compositor. `tests/startup.rs`, Evidence's test of Q-297 on this thread, fails before | Done |
| Q-319 | Sherlock's actions are asked again: in Evidence's Sherlock panel `mettre_a_la_corbeille` ended « Action impossible », and so did every action, Sherlock saying the consent window did not answer. **Regression of Q-293 (#1173)**: the compositor is not dumpable, so its `/proc/<pid>/exe` is closed to the user's processes, and `sherlockd`'s `window::peer_is`, which named the peer of the consent socket by that link, took it for another program (`consent socket held by another program`, `Unavailable`); the windows (A-12) and clipboard (A-26) servers too. The peer is now accepted by its uid, its program (`exe` when shown, else `comm`) and being the process that serves the Wayland socket beside the private one; the compositor stays not dumpable. ADR 0031 amended (the options weighed, polkit, xdg-desktop-portal and GNOME Shell compared, the threat model), ADR 0023's consequences say that `/proc/<pid>/exe` no longer names the four programs. The tree's other `/proc/<pid>/{exe,environ,maps,fd}` read dumpable processes or run as root. Tests: a fake compositor not dumpable is asked (fails without the fix), one of another name or that does not serve the display is not; the end-to-end test of A-11d (`verify`) runs its compositor not dumpable and serving its Wayland socket (fails with main's `sherlockd`); the user's journey makes one consent round trip against the real compositor (`mettre_a_la_corbeille` through `sherlockd --proxy`, Enter, the file in the trash), the compositor writing `consent asked` | Done (#1336) |
| Q-320 | The launcher's selection is already on its row: as it opened the veil was put at the list's top, on « Récents »'s label, and the rows' places forgotten, so the first batch after the opening (the sources rebuilt, the files walked) made every row arrive again and the veil come down to its row. An opening now settles every row in its slot and the veil under the selected row; while the panel is hidden, opening or closing the list is at its place at once, the panel's height (Sherlock's too) with it. A late batch keeps the selected result selected wherever it now is (the first row stays the best match's) and never slides the veil; only the arrows do. `tests/selection_motion.rs` steps openings, late batches and the arrows frame by frame, and fails before | Done |
| Q-321 | Detroit: Become Human starts in the game mode as on the desktop: on the owner's laptop (AMD Renoir, RTX 3060 Mobile, NVIDIA 620.85) it ended 6 to 10 s after « Jouer », no window, `vkGetSwapchainImagesKHR` faulting in `win32u.so` under `winevulkan.so`, with the RTX's variables in its launch options all the same. Tests on the laptop: it crashed whenever Steam's client ran without the card's variables (started by the game mode's interface, or from a terminal), MangoHud or not, and ran with the client started through `sherlockos-gpu-run`, as the desktop's launcher starts it from `steam.desktop` (`PrefersNonDefaultGPU=true`). The interface now starts Steam's client the same way, from its entry by the rule the dock and the launcher share (`dock::launch::runner_for`, `offload::steam_runner`), « Ouvrir Steam » and a game's page too; a client found running off its card (its environment without the runner's variables) is stopped at « Jouer » and started again on it, unless a game runs. The cost of #874 comes back (the web helper keeps the RTX awake while Steam runs), as on the desktop. MangoHud's variables no longer go to Steam's client, which gave them to every game, its layer hooking the swapchain with the counter off: a game gets them in its launch options only when its « Compteur de performances » is on or a frame limit is chosen; over a game started without them the counter's row says « S'applique au prochain lancement du jeu. »; MangoHud's file is written only when its values change (MangoHud issue 2253: every instance reloads it at once, without a lock). xalia keeps the game's variables: it draws with SDL's software renderer, and `PROTON_USE_XALIA=0` would take the controller away from launchers. Tests: the client through its runner and one off its card seen (`client.rs`), stopped and started again on it before the game (`source/steam.rs`), nothing of the interface's renderer, MangoHud's or a card's to a client without runner (`games/tests/gpu_children.rs`), Steam's entry and its runner (`offload.rs`), a game's variables in both modes with MangoHud on and off (`app/tests.rs`), the file left alone (`quick.rs`). Not verified on the laptop | In review |
| Q-322 | Projectors and small screens, « Dupliquer » as Windows and macOS do it: on the owner's laptop (1920 × 1080) the classroom's NEC NP-V302X (1024 × 768, 4:3) got a scale of 0.5 (0.533 rounded down to the quarter) and showed the laptop's desktop shrunk into 960 × 540, text 6 or 7 pixels high and blurred; « Étendre » afterwards kept the 0.5, and `displays.conf` brought it back. The smaller screen in points is now the desktop both show, at its own scale (the projector at 1, sharp), the other mirrors it scaled up with black bars; the bar, the notifications, the chooser, the pointer and the windows go to the desktop shown. A screen other than the laptop's never goes under 1 (left aside when saved, refused from clients, never saved) and takes its natural scale from its EDID (about 110 dots per inch per point) when it has none. Tests: a virtual 1024 × 768 projector beside the laptop (duplicated, « Étendre » after « Dupliquer », the old 0.5 in `displays.conf`), the math of 1920 × 1080 + 1024 × 768, 2560 × 1600 + 1280 × 800, 1366 × 768 + 1920 × 1080 | Done |
| Q-323 | The edges of televisions and projectors, without a setting: the classroom's projector cropped the bar and the dock off the wall (HDMI overscan). The card says the picture is a computer's (`content type` = `Graphics`) wherever the connector offers it; a television or a projector (its EDID: a size of 0, 32 inches or more, or its video capability block) is underscanned by the card by 2.5 % on each side on amdgpu and nouveau (`underscan`, its borders in pixels, set again at each mode); the compositor draws it inset only when the connector offers neither. `screen-edges.conf` keeps the edges chosen by hand (« Ajuster les bords », Q-324), followed every half second. Tests: the EDIDs and the plan, the file, the virtual 1024 × 768 projector inset, told, underscanned through a fake card and chosen by hand | Done |
| Q-324 | « Ajuster les bords » on Control Room's « Écrans » page, the manual last resort as on Windows and in AMD Software: on every screen but the laptop's own, a slider from 0 to 10 % on each side by halves, « Automatique » until one is chosen and a button back to it; written to `screen-edges.conf` under the screen's EDID names off the interface thread, followed by the compositor within half a second (the card's underscan or its inset, Q-323). Test: the slider on the monitor, none on the laptop's screen, the file by halves, back to automatic; the capture `displays-edges-wide-dark` | Done |
| Q-330 | Memory full never ends the session: on 19/12 the owner's 31 GiB PC ran out of memory twice (a Wine installer and a build) and the kernel's OOM killer stopped dbus-broker, pipewire, wireplumber and gnome-keyring (at 200, the applications at 0): the session ended. systemd-oomd on as Fedora and Ubuntu set it (swap 90 %, the applications' pressure 50 % for 20 s, the user's manager's 80 % as a backstop), the session at -900 from greetd, the user's manager at -900 and its vital services (bus, sound, keyring, portals) at -900, its other services at 200, every application at 300 (`choom` in `mime_apps::launch`, the Games interface); `sherlockos-memory-watch` warns before oomd acts (« Mémoire presque saturée », the heaviest application named with « Fermer … ») and names the application stopped (« Mémoire saturée »). Migration `0020-memory` starts oomd at once. `docs/memory.md`. Tests: thresholds on the owner's figures, the heaviest scope, the notices' texts, the score of a launched application and of a game, the migration | Done |
| Q-331 | Players and games know when their picture is really shown (`wp_presentation`): the kernel's timestamp of the vertical blank on the monotonic clock, the refresh from the mode's timings to the nanosecond, zero copy told for direct scan-out; a replaced or dropped picture « discarded ». Not covered: the drag icon, the video wallpaper, variable refresh rates. `docs/compositor.md`. Tests: the refresh of interlaced and doubled modes, missing timestamps, a client told its picture was shown or not; not tried yet on a real screen | Done |
| Q-332 | Discord and other chats know when the user is away (`ext-idle-notify-v1`): the same inputs as the lock, told at most ten times a second; a visible video, a game or an inhibitor of the bus or of logind keeps the user present, but for the clients that ask for the inputs alone. `docs/compositor.md`. Tests: away, back and away again, nobody away in front of a video; not tried yet with Discord | Done |
| Q-333 | Chinese, Japanese and Korean can be typed, and on-screen keyboards work (`text-input-v3`, `input-method-v2`, `virtual-keyboard-v1`): for Fcitx 5 and Squeekboard alone, known by the file they run; never at the login screen, no key read nor typed while locked. `docs/compositor.md`. Not shipped and no page in Control Room yet; not tried yet with Fcitx 5 | Done |
| Q-334 | An Arch packager's signing key that expires no longer stops the installation nor the updates: on 2026-12-31 Caleb Maclennan's did, and beta 5's key could not install any more. The installer and `sherlockos-update` read the keys of the newer `archlinux-keyring` before they download the rest; the upgrade test installs the last preview on the day it was published, then updates it today. `docs/updates.md`, `docs/installer.md` | Done |
| Q-340 | A game controller counts as an input: libinput leaves joysticks and gamepads out, so the session darkened, locked and turned its screens off while someone played with one. The compositor reads their event devices, without grabbing them, on a thread of its own: a button, a trigger, a cross or a stick moved starts the inactivity again, lifts the veil and brings dark screens back; a stick that drifts does not, nor do the motion sensors; locked, the session stays locked (`docs/compositor.md`, "Session lock") | In review |
| T-05 | Inquiry's SSH hosts, as Termius: Ctrl+Shift+H lists them (favourites, then recent), Enter opens a tab named and colored after the host; a form to add and edit them, make an ed25519 key, copy it and install it with `ssh-copy-id`; secrets from the keyring through `SSH_ASKPASS`; a new or changed host key shown plainly before connecting; import from `~/.ssh` | Done |
| T-06 | Inquiry tells the end of a command of 10 s or more when its window is elsewhere: a notification (« Commande terminée », « Commande en échec », the command and its status) that brings Inquiry forward and shows the command's tab; and the plan of what comes (`docs/terminal.md`, « Coming », T-07 to T-14) | Done |
| T-07 | Inquiry opens a `file://` link on Ctrl+click: a folder in Evidence, a document in its application, never a program (its folder instead); only this machine's files, from a pane that runs here | Done |
| T-08 | Inquiry opens the links programs mark (OSC 8: `ls --hyperlink`, GCC, systemd): underlined over their whole text with Ctrl held, opened on Ctrl+click under the rules of the other links | Done |
| T-09 | Inquiry goes from block to block: Ctrl+Shift+Up/Down (or a click on a header) choose a command's block, its edge in the accent, and its list scrolls to it; copying the output (Ctrl+Shift+C with nothing selected, the palette, the menu) and running again take the chosen block | Done |
| T-07b | Inquiry and files: an Alt+drop of a folder (or a file's) runs `cd` to it at an empty prompt; a click on a folder's pill opens it in Evidence; with Ctrl held the links of finished blocks show and open (addresses, OSC 8, the paths an output names such as `src/main.rs:12:5`, only when they exist) | Done |
| T-13 | Inquiry speaks kitty's keyboard protocol to the programs that ask for it (Neovim, Helix, Kakoune, fish 4): Esc, Ctrl+I and Shift+Enter told apart, repeats and releases, alternate keys, every key as a code with its text | Done |
| T-12 | Inquiry's fonts: the Powerline separators (U+E0B0 to U+E0BF) drawn on the cells, the fallback to the session's fonts (`noto-fonts-cjk` optional for CJK), and JetBrains Mono's ligatures as a choice of the View menu and the palette, kept in `inquiry.conf` | Done |
| T-11 | Inquiry shows pictures: kitty's graphics protocol (`kitten icat`, timg, chafa, yazi, Neovim's image plugins), PNG, RGB and RGBA sent in chunks or from a file, shown at the cursor or over the cells asked for, scrolled and kept in the blocks with the text, answered when the program asks | Done |
| T-10 | A command asked in words: with the choice made (« Affichage » menu), `# some words` then Enter at the prompt asks Sherlock for one command, shown on a card above the prompt and typed on the line only on « Insérer », never run by him | Done |
| T-14 | Inquiry takes the files a Flatpak application drags: the document portal's key read with the list, the paths the portal gives for it typed (`RetrieveFiles`), the list as before without it | Done |
| T-06b | Inquiry shows the notifications programs ask for (OSC 777 `notify`, OSC 9), which pass through `ssh`: a remote command's end told, by hand or from the remote `~/.bashrc` (snippet in `docs/terminal.md`); only when the window or the pane is elsewhere, one every 3 s a pane at most | Done |
| T-15 | Inquiry's choices assumed, as the owner asked (« comme les ligatures, active par défaut »): JetBrains Mono's ligatures and the commands asked in words (`#`) on by default, the second when Sherlock's service is there; `inquiry.conf` now keeps only what the user chose (`version = 2`), so an explicit « off » stays and those who never chose get the new defaults; the empty prompt says « # pour demander une commande à Sherlock »; the first request waits on a card that says what is sent where (the words and the folder's name, to Sherlock then Claude Code), with « Demander » and « Désactiver » | Done |
| T-16 | The remote workspace, planned and its store ready (`docs/design/remote-workspace.md`: Termius, Royal TSX, Tabby, Warp, Transmit 5 and Cyberduck against what we have, and the lots T-15 to T-22, E-38 to E-41); `remote-hosts` version 2 and its migration: a host's protocol (Evidence's FTP, WebDAV, SMB too, never written for OpenSSH), group, system, identity, port forwarding rules, startup command, variables, agent forwarding, text size, folder and bookmarks; identities apart from hosts, snippets and the connections' history beside them; `probe`, whether a host answers and the system its SSH banner names; Inquiry's form keeps what it does not show | Done |
| T-17 | « Serveurs » in Inquiry, a tab of its own as Termius's vault: the « Serveurs » button of the title bar, the menu of the chevron beside « + » (a tab, « Serveurs », the recent hosts), the palette, the bar's « Fichier » menu, Ctrl+Shift+H; the hosts on cards by group, favourites first, with the square of their system, their colour, tags, whether they answer (a TCP connection and the SSH banner, `remote_hosts::probe`, the system kept) and their last connection; a click connects; the search by name, address, tag or group; the history of Inquiry's and Evidence's connections; the empty state; the arrows, Enter and Escape | Done |
| T-18 | « Serveurs » in Inquiry, keys and known hosts: « Clés et identités », identities (a name, a user, a key) that hosts choose in their form and take their user and key from, the passphrase in the keyring under the identity, a new ed25519 key in their form; the keys of `~/.ssh` with their kind, `SHA256:` fingerprint and comment, « Copier la clé publique », « Installer sur un serveur… » (`ssh-copy-id` in a tab); « Hôtes connus », the lines of `known_hosts` (hashed names said so, markers shown), one forgotten after a question, `known_hosts.old` kept (`remote_hosts::inventory`) | Done |
| T-19 | « Serveurs » in Inquiry, port forwards: in a host's form, its rules (« Locale » `-L`, « Distante » `-R`, « SOCKS » `-D`, a name, « Au démarrage »), its group and its startup command (run by the server's shell, the shell kept after it); the rules « Au démarrage » on the tab's `ssh`, never in the file OpenSSH reads; « Redirections », every host's rules by host, each opened alone in a tunnel's tab (`ssh -N`, the key checked first); the host's square, its system in its colour, on a connected tab | Done |
| T-20 | « Serveurs » in Inquiry, snippets: « Extraits », the commands kept with a name and tags in the file shared with Evidence, their form; Ctrl+Shift+I (the palette, the bar's « Fichier » menu) offers them, those used on the tab's host first, searched by name, command or tag; the one chosen waits on the line, pasted as the shell asks, never run; one of several lines refused where the shell would run each | Done |
| T-21 | Files over a terminal's connection: Inquiry's shell tabs hold their host's connection as an OpenSSH ControlMaster (`$XDG_RUNTIME_DIR/inquiry-ssh`, a minute after the last tab), tunnels their own; `remote_hosts::sftp` lists, sends, fetches and makes folders through it with `sftp -b -`, never asking anything (`BatchMode`), its errors said plainly; tested against a real `sshd` run as the user on the loopback, required on the CI (`INQUIRY_SERVER_TESTS`, `openssh-server`) | Done |
| T-22 | « Serveurs » in Inquiry, a host's files beside its terminal (Termius's SFTP panel): Ctrl+Shift+O, the title bar's folder button, the palette and the « Fichier » menu show the focused tab's host's files over the tab's connection; folders entered and left with the mouse or the keyboard, a file fetched to the downloads folder, files dropped on the panel sent, a folder made, « Aller ici dans le terminal » writing `cd` on the line; follows the tab; empty, local-tab and error states with « Réessayer »; both themes captured | Done |
| T-23 | « Serveurs » in Inquiry, broadcast input: Ctrl+Shift+M, the palette and the « Fichier » menu make what is typed or pasted in a tab's pane go to all its panes (keys and pastes only, never Inquiry's own writes); a band over the panes says to how many with « Arrêter », their borders amber; a lone pane is told to split; tested with two real shells | Done |
| T-24 | « Serveurs » in Inquiry, Evidence from the files: « Ouvrir dans Evidence » at the foot of a host's files' panel (E with the keyboard) starts `evidence sftp://<alias>/<folder>`, the path percent-encoded, so the same saved host's folder opens in Evidence's two panes and queue of transfers; a failure to start said at the panel's foot | Done |
| T-25 | « Serveurs » in Inquiry, a host's tab from the command line: `--host <alias> [--cwd <folder>]` or `ssh://[user@]alias[:port]/folder` (`sftp://` too) opens the tab « Serveurs » opens, its key checked, its secret from the keyring, its colour, its files beside it, the shell started in the folder (`cd -- '<folder>' && exec $SHELL -l`, its startup command after); a host not saved is what ssh knows by that name; nothing of this machine opened first; for Evidence's « Ouvrir un terminal ici » | Done |

## Store

Supplies, the store of Arch's and Flathub's applications (ADR 0065, `docs/store.md`), for beta 4.

| ID | Item | State |
| --- | --- | --- |
| ST-01 | `desktop/app-catalog`: AppStream collections parsed with bounds, `desktop-application` only, fixtures of Arch and Flathub; `archlinux-appstream-data` in `sherlockos-base` | Done (#1033) |
| ST-02 | The catalog merged by id and desktop id, the installed state (pacman's local database, `flatpak list`), the cached index | Done (#1035) |
| ST-03 | `sherlockos-update app plan\|add\|remove`, the unit, its polkit rule and state, the fingerprint; the Flatpak polkit rule of the base | Done (#1034) |
| ST-04 | The window: sections, search with the launcher's dictionary, categories, the cards; `supplies.desktop` | Done (#1039, #1043) |
| ST-05 | The sheet: description, source, licence, sandbox, plan before the password, progress, removal with its data box; screenshots from Flathub's mirror | Done (#1053, #1058) |
| ST-06 | « Mises à jour » and « Installées », the offline states, the modules on the home page | Done (#1064, #1066) |
| ST-07 | Sherlock: `chercher_applications`, `details_application`, the plans of an application through `sherlockos-update app`, `appliquer_plan` on the unit | Done (#1038) |
| ST-08 | The CI: the catalog read on the reference disk; an Arch application and a Flatpak from a local test remote installed and removed | Done (#1036) |
| ST-09 | « Désinstaller… » in the Applications view opens the store's sheet; installed games of the `Game` category in the Games app | Done (#1069) |

## The AUR

The AUR packages the user installed himself, updated after he read what changed (ADR 0067,
`docs/aur.md`).

| ID | Item | State |
| --- | --- | --- |
| AU-01 | ADR 0067; `sherlockos-update aur check` as the user: the RPC a hundred names a request, once a day, offline and 429; the diffs since the installed version, the maintainer and the new hosts; the user timer | Done (#1073) |
| AU-02 | Control Room's « Mises à jour »: the section « AUR », the diff, the maintainer and its warnings, the confirmation; the notifications | Done (#1076) |
| AU-03 | `aur plan`, the build in the user's sandbox, the root units of the dependencies and of the install, the polkit rule, the fingerprint | Done (#1074) |
| AU-04 | The automatic option for the approved packages: the setting, the approvals, the build by a dynamic user | Done (#1077) |

## J10 and J11: the first public beta (`2027.0.x`), boot and installer

| ID | Item | State |
| --- | --- | --- |
| - | Dual-boot install, updates, hardware tests | In progress (beta 1) |
| S-19 | Boot menu theme: SherlockOS's GRUB theme at two scales, the other systems, the firmware's settings, the menu hidden after a good boot | Done (#561) |
| S-31b | GRUB's theme on machines without a serial port | Done (#714) |
| S-42 | The boot menu's countdown bar: thin, in a band of its own under the entries, never over the countdown's text; the compact theme read again by GRUB; the layout checked at the build on 18 screens in both languages | In review |
| S-20 | Boot splash: SherlockOS's on two-step, the maker's logo kept, from the boot to the login screen and at shutdown | Done (#563) |
| S-21 | Installer: the engine and its automated install, tested in the CI (S-21a, S-21b); the window, beside Windows, LUKS2, Wi-Fi, keyboard, English first (S-21c to S-21m, S-21s, S-21x) | Done |
| S-28, S-29 | The install key opens the installer without a login; the encrypted volume closed whatever held it | Done (#679, #684) |
| S-31 | The installed initramfs holds the machine's drivers, the rescue kernel's every one | Done (#711) |
| S-31c | No serial console on installed systems | Done (#747) |
| S-31d | linux's initramfs is systemd's, the disk's question in the splash; GRUB in the system's language | Done (#752) |
| S-38 | The presentation of beta 2 | Done (#755) |
| S-21n to S-21v | One install key per release, from the network, in one file: the installer alone in kiosk mode, GRUB in SherlockOS's theme, a key under 2 GiB (ADR 0055) | Done (#744) |
| - | Secure Boot with the machine's own keys (`sbctl`), the encrypted disk unlocked by the TPM2 | Done (#715, #765, #769) |
| S-30 | A base and modules (Office, Gaming, Development, Creation), chosen at the installation and changed in Control Room (ADR 0060) | Done (#712, #683, #768) |
| S-41a | Beside another Linux system, the probe: Pop!_OS, Ubuntu, Fedora, Mint… found by their `os-release` (each file system mounted read-only, nothing replayed), their layout (ext4, btrfs and its subvolumes, LUKS, LVM, XFS, swap, Pop!_OS's recovery), their least size, what starts them (systemd-boot, shim and GRUB), a hibernated or unclean system, the disk's free space, Secure Boot; tested on disk images | Done (#1394) |
| S-41b | Beside another Linux system, the engine: ext4 shrunk (`e2fsck -f`, `resize2fs`, then the partition), btrfs shrunk mounted (`btrfs filesystem resize`), LUKS, LVM and XFS refused; SherlockOS in the free space; the CI's installation beside a Pop!_OS disk | Done (#1395) |
| S-41c | Beside another Linux system, the window: « À côté de Pop!_OS » (its real name) with the slider, « Dans l'espace libre », the refusals in plain words, the Secure Boot warning on the summary | Done (#1400) |
| S-41d | Beside another Linux system, the boot: the EFI partition shared or SherlockOS's own, an entry of GRUB's menu for each system found (its loader chainloaded, systemd-boot included), the fallback path and the firmware's entries kept | In review |

## Wireless earbuds

Earbuds as on a Mac, AirPods first (ADR 0073): the battery of each earbud and of the case, the
listening mode, wear detection that pauses and resumes, « Connecter » when the case opens, and
calls that keep the earbuds in listening quality when the computer has a microphone.

| ID | Item | State |
| --- | --- | --- |
| EB-01 | ADR 0073: a session service, one interface and a family per protocol, the microphone policy, the case opening, Fast Pair's feasibility | Done (#1151) |
| EB-02 | The `earbuds` library: AAP's frames, a bounded parser of everything the earbuds send, the shared model, tests on recorded frames (`docs/earbuds.md`) | Done (#1152) |
| EB-03 | `sherlockos-earbuds`: the AAP channel opened when AirPods connect, the state on the session bus, tested against a fake channel | Done (#1160, #1161, #1162) |
| EB-03a | The channel (L2CAP, bounded reads) and the conversation with one pair on a thread, tested against fake earbuds on a socket pair | Done (#1160) |
| EB-03b | Which devices get a channel and when one is tried again; the entries on the session bus and their readers | Done (#1161) |
| EB-03c | The service's loop, the program, the session and the package | Done (#1162) |
| EB-04 | The control centre and Control Room's Bluetooth page: the batteries with their charging, the listening mode as a segmented control | Done (#1170, #1175) |
| EB-04a | The control centre: the batteries and the listening mode under the earbuds' line, the drawing shared with Control Room | Done (#1170) |
| EB-04b | Control Room's Bluetooth page: the same, with the modes' full names | Done (#1175) |
| EB-05 | Wear detection: the playback paused and resumed through MPRIS, the player that played to the earbuds only, a setting | Done (#1177, #1185) |
| EB-05a | Wear detection in the service: when to pause and resume, the players whose sound goes to the earbuds, the setting in `earbuds.conf` | Done (#1177) |
| EB-05b | « Mettre en pause quand tu retires un écouteur » in Control Room's Bluetooth page | Done (#1185) |
| EB-06 | The microphone in calls: the computer's when it has one, « Micro des écouteurs » in Control Room › Son | Done (#1199) |
| EB-07 | The case opening: « Connecter » for one's own earbuds, « Appairer » for earbuds in pairing mode | Done (#1193, #1208) |
| EB-07a | The case opening, what is read: the pair's key asked over AAP and kept 0600, the advertisement of an open case, its private address resolved | Done (#1193) |
| EB-07b | The case opening, what is done: BlueZ's advertisement monitor, « Connecter » and « Appairer » as notifications | Done (#1208) |
| EB-08 | Other families: Fast Pair's battery over its Message Stream; the common base for the rest | Done (#1214) |
| EB-09 | Wear detection on real AirPods: a log line at each step, the earbuds' sink in every naming, a fallback to the players that play on the default earbuds, the minimum handshake for AirPods without the adaptive mode | Done (#1288) |
| EB-10 | The earbuds' battery in the bar: the lowest earbud's level or each one's, a popup with the case's, a click to their settings, « Afficher la batterie des écouteurs » in Control Room › « Barre » | Done (#1290) |
| EB-11 | The headphones' buttons (the owner, 18 December: « les raccourcis AirPods genre skip music marchent pas »): no AVRCP player was registered with BlueZ, so AirPods sent no next or previous; the earbuds' service registers one that sends play, pause, next and previous to the session's player through MPRIS and shows BlueZ its status and track (`docs/earbuds.md`) | Done (#1365) |

## Peripherals and their batteries

Every device's battery in one place, as iOS's « Batteries » widget and Windows 11's Bluetooth
devices show them: the phone, earbuds and headsets (AirPods as left, right and case), mice,
keyboards, controllers and pens, with their charging, a warning when one runs low, and the
Bluetooth page at the level of Windows 11 and macOS (`docs/batteries.md`). The phones' levels
come from Phone Link (PL-*) and KDE Connect (AN-*) through the interface of PH-01.

| ID | Item | State |
| --- | --- | --- |
| PH-01 | The devices' batteries, one source: `system_services::batteries` reads UPower's devices (mice, keyboards, controllers, pens, headsets, BlueZ's batteries among them), BlueZ's `Battery1` where UPower lacks one, the earbuds' service (left, right, case), and the programs that give a phone's level through `org.sherlockos.BatterySource1`; one entry per device, by its address; the interface documented for the phones' agents (`docs/batteries.md`); tested on private buses with a fake UPower, BlueZ, earbuds' service and source | Done (#1368) |
| PH-02 | « Batteries » in the bar: the earbuds' battery of EB-10 becomes the devices' one, and its popup lists every device with its type's icon, its gauge, its level and its charging, AirPods as left, right and case | Done (#1369) |
| PH-03 | A device's battery running low: a notification at 20 % and at 10 %, once each on the way down, never while it charges; « Batteries » in Control Room › Bluetooth with every device and « Prévenir quand un appareil est presque vide » | Done (#1373) |
| PH-04 | Peripherals at the level of Windows 11 and macOS: the type's icon of each device in the bar's and Control Room's lists, connect and disconnect from the bar, a headset's codec and profile (« Haute qualité (AAC) », « Appel (mSBC) » while its microphone is used), AirPods' own settings over AAP (wear detection, press speed and hold duration, the modes of the long press) | Done: PH-04a to PH-04d below; connecting and disconnecting from the bar's control centre was there since D-20d; PH-04e not planned |
| PH-04a | The captures no reference names: `visual-check check` lists them, keeps them in `screenshots-diff` and fails, unless `references/unreferenced.txt` lists them with why (`docs/ci.md`); `control-room-bluetooth-batteries-wide-dark` of PH-03, never compared, gets its reference | Done (#1386) |
| PH-04b | Each device's icon in the bar's and Control Room's lists and the batteries: earbuds (AirPods by Apple's product, LE appearances), headphones, a headset, a speaker, a watch (classes and appearances BlueZ leaves vague), mouse, keyboard, phone, controller (`docs/batteries.md`) | Done (#1387) |
| PH-04c | A headset's codec and profile on its line in the bar and Control Room: « Haute qualité (AAC) », « Appel (mSBC) » while an application uses its microphone (WirePlumber's switch, kept off by EB-06 while the computer's microphone serves calls), « LE Audio (LC3) »; read from PipeWire's nodes, following `pactl subscribe` (`docs/batteries.md`) | Done (#1389) |
| PH-04d | AirPods' own settings over AAP: automatic ear detection, conversation awareness, the modes of the long press, the press speed and the hold duration, read from the earbuds and set from Control Room › Bluetooth under « Mode d'écoute » (`Settings()`, `SetSetting`), tested against fake AirPods (`docs/earbuds.md`) | Done (#1388) |
| PH-04e | Logitech's HID++ read by us when UPower lacks a level: not done. The kernel's `hid-logitech-hidpp` already reads HID++ for Unifying and Bolt receivers and gives UPower the level, and Logitech's Bluetooth mice give BlueZ theirs through the Battery Service; reading HID++ ourselves would need `hidraw` access for the user (a udev rule) and a protocol per generation, for the few devices the kernel does not know. To reconsider if a mouse is reported without a level | Not planned |

## Files with Apple devices

Sending files to and receiving files from iPhones, iPads and Macs, through Owly (ADR 0072):
receiving opened from the control centre for a short time, a sheet before the Wi-Fi is cut,
each request accepted or refused with its preview, sending from Evidence, the launcher and the
screenshots.

| ID | Item | State |
| --- | --- | --- |
| AD-01 | ADR 0072: Owly packaged and driven through its JSON interface, in the base; the modes onto the owner's rules; the Wi-Fi always given back; the name | Done (#1148) |
| AD-02 | The `owly` package (pinned, upstream pull request 149, the preview in JSON, the MT7921 tested) with `hostapd`, in `sherlockos-hardware`; nothing enabled, the radio for the active local session only; merged once green with the owner's go, his test on the reference laptop after the update (`docs/apple-devices-test-plan.md`) | Done (#1149); his test to come |
| AD-03 | `owly-session`: the card, the events, the processes and their time limits, tested against a fake `owly` | Done: AD-03a the card, the events and the cleaning (#1153), AD-03b the processes (#1155), AD-03c the receiving window (#1158) |
| AD-04 | `sherlockos-share`, the sharing agent: receiving, the confirmation and request sheets, the notifications | Done (#1171) |
| AD-05 | The bar: the « Appareils Apple » tile, the indicator while receiving is open, the Wi-Fi line | Done (#1192) |
| AD-06 | Sending: the device picker and the progress, from Evidence and the launcher (the screenshots have no menu for it) | Done (#1200) |
| AD-07 | Control Room's « Appareils Apple » page: the card, the name others see, who can send | Done (#1209) |
| AD-08 | The documentation and the manual test plan for the reference laptop | Done with AD-07 (#1209): `docs/apple-devices.md`, `docs/apple-devices-test-plan.md` (the desktop steps); the owner's test on the reference laptop to come |
| AD-09 | Where the time of a receive goes: one journal line per step with its duration and the transfer's KB/s; the agent woken by Owly's output; the MT7921's speed explained (hidden access point, no Block Ack) and its tests in the plan | Done (#1286); the owner's timed receives and step 9 to come |
| AD-10 | AirDrop on the MediaTek cards without an mt76 of our own (ADR 0081): the desktop's MT7925 was refused for its router's channel (60), not for its driver; Owly's patch 0004 runs exclusive mode there; Owly's hwsim test in the CI (`ci-owly.yml`); the owner's checks on both cards (test plan, step 10) | In progress; the owner's test to come |

## iCloud

iCloud Drive and iCloud Photos in Evidence, signed in from Control Room's « Compte Apple » (ADR
0077, `docs/icloud.md`, `docs/icloud-threat-model.md`): a client of our own of iCloud.com's web
services, a session service that keeps the session in the keyring and mounts the files with
FUSE, the state of each file, a fake iCloud server for every test.

| ID | Item | State |
| --- | --- | --- |
| IC-01 | ADR 0077: a client of our own in a session service, not rclone; the FUSE file system outside the home; the session in the keyring, the password never kept; ADP and the web access; the errors; the threat model; the lots | Done (#1362) |
| IC-02 | The `icloud` crate: the sign-in (SRP `s2k` and `s2k_fo`, the code of a device or a text message, the trust, `accountLogin`, `validate`, the web access and ADP read), the session and its cookies, the errors; the fake iCloud server and the tests of every case | Done (#1367) |
| IC-03 | iCloud Drive's calls: folders listed, a file downloaded with a bound, sent in three steps, folders created, items renamed, moved and put in the trash; names cleaned; against the fake server | Done (#1370) |
| IC-04 | `sherlockos-icloud`: `org.sherlockos.ICloud1` on the session bus, the session in the Secret Service keyring, renewed at the start, after a sleep and every 6 hours, « Se déconnecter » that wipes everything, the pause after Apple refuses; the session and the package | Done (#1375) |
| IC-05 | Control Room: « Compte Apple » first on « Appareils Apple » (shown always): the form, the six boxes of the code, « Recevoir un SMS », the errors in French, the account once signed in, « Se déconnecter » | Done (#1379) |
| IC-06 | The FUSE file system of iCloud Drive: the tree from the cache, a file downloaded when opened, sent when closed, the state of each file as an extended attribute, the cache's room, offline | Done (#1392) |
| IC-07 | Evidence: the « iCloud » section with « iCloud Drive », the state of each file, « Télécharger maintenant », « Conserver le téléchargement », « Libérer de l'espace », the offline banner, the onboarding card | Done (#1424) |
| IC-08 | iCloud Photos' calls: the library by pages, the smart albums, the user's albums, the originals, the Live Photos' videos, the renderings; against the fake server | Done (#1391) |
| IC-09 | « Photos iCloud » in the file system and Evidence: « Photothèque » by month, « Favoris », « Vidéos », the albums, thumbnails from Apple's renderings, HEIC and Live Photos | Done (#1428) |
| IC-10 | Advanced Data Protection: the approval on a trusted device (`enableDeviceConsentForPCS`, `requestPCS`), asked again when it expires | Done (#1431) |
| IC-11 | Calendars: CalDAV with an app-specific password, the events in the bar's calendar panel | Done (#1418) |
| IC-12 | Contacts: CardDAV with the same password, in the launcher's search | Done (#1419) |
| IC-13 | The owner's test plan on his account (`docs/icloud-test-plan.md`) | Done (#1425) |

## Phone Link

The iPhone on the desktop as with Microsoft's Phone Link, over the Bluetooth pairing and nothing
installed on it (ADR 0078, `docs/phone.md`): its notifications with their actions (ANCS), its SMS
and iMessages read and answered (MAP), its calls taken and made through the computer's audio or
the AirPods (HFP), its contacts' names (PBAP); a « Téléphone » application and a guided set-up in
Control Room. iOS' limits said in the interface: only the messages received while connected, no
group conversation, no media.

| ID | Item | State |
| --- | --- | --- |
| PL-01 | ADR 0078 and the benchmark (Phone Link, Intel Unison, KDE Connect, ancs4linux): the profiles iOS gives, PipeWire's telephony for the HF role, obexd for MAP and PBAP, memory only, the lots | Done |
| PL-02 | The `phone` library: ANCS's events, commands and answers (reassembled), bMessage read and written, vCards, phone numbers compared; every input from the phone bounded, tests on recorded frames | Done |
| PL-03 | `sherlockos-phone`, notifications: the phone chosen (`phone.conf`), the LE advertisement that solicits ANCS, the GATT client through BlueZ, the desktop's notifications with the iPhone's actions, every application by default, the muted ones dropped (`muted`); `org.sherlockos.Phone1`; tested on a private bus against a fake BlueZ and a fake iPhone's ANCS | Done |
| PL-04 | Messages: MAP through obexd (`bluez-obex` in `sherlockos-hardware`), the new messages fetched and shown with « Répondre », the reply pushed, the conversations in memory; tested against a fake obexd | Done |
| PL-05 | Contacts: PBAP through obexd, in memory, the names on messages and calls; tested against a fake obexd | Done |
| PL-06 | Calls: HFP's hands-free role through PipeWire's `org.pipewire.Telephony`, the incoming call's notification with « Répondre » and « Refuser », dialling, hanging up, « Muet », the keypad; tested against a fake telephony service | Done |
| PL-07 | « Téléphone », the application: conversations and replies with iOS' limits said, calls and the dial pad, the call window; captures | Done |
| PL-08 | Control Room › « Téléphone »: the guided set-up (pairing, the iPhone's « Afficher les notifications » and « Synchroniser les contacts »), the state and switch of each part, the iPhone's applications each with « Muet », « Tout effacer »; the owner's test plan | Done |
| PL-09 | The iPhone's battery (BlueZ's `Battery1`: HFP's `battchg`, or the BLE Battery Service; charging unknown) fed into the desktop's shared « Batteries » surface once it lands | Done |

## Android phones

An Android phone as the iPhone is (ADR 0079, `docs/android.md`): KDE Connect's protocol spoken
by a session service of ours, with the free KDE Connect application on the phone; every
notification with its reply, the SMS history, the battery, the clipboard, the music, files,
ringing the phone, the phone as a touchpad; in the same « Téléphone » application and Control
Room page as the iPhone's (ADR 0078). Quick Share for files with Android phones, beside AirDrop.

| ID | Item | State |
| --- | --- | --- |
| AN-01 | ADR 0079 and the benchmark (Phone Link, Samsung Flow, KDE Connect, GSConnect, Valent, Quick Share for Windows, rquickshare, Packet, NearDrop): KDE Connect natively rather than kdeconnectd or Valent, the keys in the keyring, the ports and trusted networks, one phone experience, Quick Share beside AirDrop, Samsung's possible and impossible, the lots | Done |
| AN-02 | The `kdeconnect` library: packets, the hello and the identity of protocol 8, the computer's certificate, TLS pinned, links both ways, pairing and its verification key (Android's vectors), payloads, UDP hellos; tested against a fake phone (TLS 1.2, P-384) on the loopback | Done |
| AN-03 | `sherlockos-android`: the computer's key and the phones' pins in the keyring, listening and announcing on private networks only, links kept and tried again, pairing asked in a notification with the eight characters, `org.sherlockos.Android1`, started by the session; tested on the loopback against a fake phone, with a keyring in memory, and on a private bus | Done |
| AN-04 | Notifications: every one of the phone's, no application filtered, with its picture; the phone's buttons, dismissed both ways, those already there at the link quiet; muted per application by `phone.conf`'s `muted` (the iPhone's list, by Android package); the plugins of `sherlockos-android` | Done |
| AN-04b | « Répondre » from the notification: an inline reply in the desktop's notifications (Plasma's `inline-reply` action and `NotificationReplied` signal, the field in the bubble with the keyboard), sent to the phone with `kdeconnect.notification.reply`; the iPhone's messages answered the same way (MAP's `Send`) | Done |
| AN-05 | Control Room › « Téléphone », Android: the set-up in French (the QR code to KDE Connect, the same Wi-Fi, the eight characters), the phones nearby, « Ajouter par adresse IP », the paired phone's state and parts, « Faire sonner », the applications muted, « Oublier ce téléphone »; the phone's signal (`kdeconnect.connectivity_report`) | Done |
| AN-06 | The battery with its charging fed into the shared « Batteries » surface (`org.sherlockos.BatterySource.KdeConnect`, PH-01), listed while the phone is linked; « Faire sonner » (`Ring` on `org.sherlockos.Android1`, the button in AN-05's page) | Done |
| AN-07 | The phone's music on the desktop: the phone's player that plays as an MPRIS player of the session (`org.mpris.MediaPlayer2.kdeconnect_<device>`), shown by the bar's card and driven by its buttons, the media keys and the earbuds' | Done |
| AN-07b | The clipboard both ways (a switch, on), which needs the compositor to give the shell socket the copied text and take one (`sherlock_clipboard_history_v1` version 2); the desktop's players on the phone | Done |
| AN-08 | Messages: the SMS and MMS history and sending, in « Téléphone » as a backend beside MAP (after PL-04, PL-07) | Done |
| AN-09 | Calls: ringing, missed, the caller's name, « Couper la sonnerie »; answering stays HFP's (after PL-06) | Done |
| AN-10 | Files over KDE Connect: received into « Téléchargements » (a bar, « Afficher dans Evidence »), texts and links shown; sent from the sharing agent's picker, where the linked phones come first beside the Apple devices, reached by « Envoyer à un appareil… » in Evidence, the desktop and the launcher | Done |
| AN-11 | The phone as touchpad and keyboard through the compositor; the commands the phone may run, listed by the user | Done |
| AN-12 | The `quick-share` library: the mDNS service and endpoint, UKEY2, the secure channel, the frames, the four-digit code; receiving and sending; tested against itself and a fake phone on the loopback | Done |
| AN-13 | Quick Share receiving in `sherlockos-share`: the same « Recevoir » window and tile as AirDrop's, on every computer (no card needed); mDNS (`mdns-sd`) and the BLE `FE2C` advertisement for its length only; the request's sheet with the four digits; « Recevoir de quel appareil ? » when one card would cut the Wi-Fi Quick Share needs; tested on the loopback, BLE against a fake BlueZ | Done |
| AN-14 | Quick Share sending: Android devices found by mDNS (the BLE advertisement waking the phones) beside the linked phones and the Apple devices in the same picker, the four digits while the device answers; « Envoyer à un appareil… » offered on every computer (Evidence, the desktop, the launcher) | Done |
| AN-15 | Quick Share with Galaxy phones: « Afficher un code QR » in the picker, the phone that scans it (visible, or hidden and its name sealed) recognized on the network and sent the files at once, signed with the code's key so it receives without asking | Done |
| AN-16 | Samsung's extras (`scrcpy`, the set-up's advice for One UI), what is not possible said, the owner's test plan with an Android phone and a Galaxy | Done |

## Interface and experience

The audit of every surface, of its motion and of the windows without our style, the direction and
the lots: `docs/design/ux-plan.md` (lot UX-00).

| ID | Item | State |
| --- | --- | --- |
| UX-00 | The audit and the plan: surfaces, windows without our style, motion (what exists, what is missing, reduced motion), consistency, the comparison, the direction (motion principles and tokens, materials, sound, micro-interactions), the lots | Done |
| UX-01 | SherlockOS's polkit agent for the desktop session, in place of KDE's: the application that asks, the action in a plain sentence, the fingerprint reader, a shake on a wrong password; migration for installed systems | Done |
| UX-02 | The motion system: role tokens, `shake`, `Appear` and `stagger` helpers; one shake instead of four; windows open and close at once under « Réduire les animations »; Supplies' pages | Done |
| UX-03 | Reduced motion everywhere: springs and fades settle at once, the compositor's slides, the programs that never read the setting | Done (UX-03a, UX-03b) |
| UX-03a | Reduced motion, the first part of UX-03: the kit's `Animation` and `Fade` are at their target at once when nothing may move (`motion::still`), with `Fade::always` for a fade that is the message and `motion::eased`, `motion::share` for a movement timed by hand; the whole compositor follows (snap, workspaces, Mission Control, on-screen display, arrival, curtain) | Done |
| UX-03b | Reduced motion, the rest of UX-03: the game mode and the companion follow the appearance file (Sherlock's application since A-50), the screen-share picker reads it when it opens; the dock's bounce (its dot says it instead) and smoke, the game mode's tweens, the lock screen's fades, the launcher's and Control Room's rows are still. Left: the login screen, which has no user's file to read | Done |
| UX-04 | What the keyring and GnuPG ask (a keyring's password, a new one, a GPG passphrase) is asked by our sheet: `sherlockos-auth` serves gcr's prompter, and `pinentry-gnome3` asks through it (`docs/auth-agent.md`) | Done |
| UX-04b | The keyring opens at the login, a part of UX-04: two `optional` lines of `pam_gnome_keyring` in greetd's PAM service, written by `sherlockos-login-keyring` (`apply`, `remove`, `status`; nothing else of the file touched, a file set by hand or of another layout left as it is), by the install recipe on a new system and by the migration `0017-login-keyring` on one installed before. The user's journey logs in on the login screen and finds the « login » keyring unlocked; the upgrade test compares the service's lines with a new installation's. What to do if a login breaks: `docs/greeter.md`. Not tried on a real machine yet | Done |
| UX-04c | The keyring follows a password that changes: an `optional` `password` line of `pam_gnome_keyring` in `/etc/pam.d/passwd` (the `shadow` package's file, which Control Room goes through for the user's own password), and what to do for an account's password set by an administrator through AccountsService. Today the keyring keeps the password of before and asks for it at the first secret | Planned |
| UX-05 | A NetworkManager secret agent in our sheet: the password of a VPN, of a wired 802.1X network or of a mobile connection is asked by `sherlockos-auth`, only for NetworkManager, only when the user asked to connect; Wi-Fi secrets stay with the panels that join networks; when the agent cannot register the session is as before (`docs/auth-agent.md`) | Done |
| UX-05b | A saved Wi-Fi network whose password changed says so when NetworkManager fails alone (a notification that opens the bar's field), and the VPNs are listed where the networks are | Planned |
| UX-06 | The Bluetooth agent lives with the session: `sherlockos-auth` is BlueZ's default agent, and a pairing started by the device (its code to check, to type or shown) and a service of a paired device are asked in the sheet; only a click accepts, after a delay; a pairing without a code stays refused; the bar's own pairings are unchanged; when the agent cannot register the session is as before (`docs/auth-agent.md`) | Done |
| UX-07 | The sheet as a component, and the portal's questions on it (Access, Account, AppChooser, Screenshot, the share remembered) | In progress (UX-07a, UX-07b, UX-07c) |
| UX-07a | The access sheet, a first part of UX-07: what an application is allowed (the microphone, the camera, the speakers, the position) is asked by `sherlock-portal --ask` in our words, no longer by a GTK dialog; only a click allows, after a delay; GTK's backend takes the question when the sheet cannot show (`docs/portal.md`) | Done |
| UX-07b | Who the user is, a second part of UX-07: an application that asks for the user's name and picture (`org.freedesktop.impl.portal.Account`) is asked by the access sheet, which says who would be told and the application's own reason; told only after « Partager »; read from AccountsService; GTK's backend takes the call when the sheet cannot show (`docs/portal.md`) | Done |
| UX-07c | « Ouvrir avec », a third part of UX-07: the application that opens a file or a link (`org.freedesktop.impl.portal.AppChooser`) is chosen in the access sheet, from a list with each application's icon and name, the last choice first under the eye; a click or the arrows choose, « Ouvrir » or Enter opens; only an application of the list can be the answer; GTK's backend takes the call when the sheet cannot show (`docs/portal.md`) | Done |
| UX-08 | Errors of the installer, of Evidence and of the Lab in our words, the tool's line under « Détails » | Done (UX-08a, UX-08b) |
| UX-08a | Errors in our words, a first part of UX-08: the kit's `component::failure` (the sentence, the tool's line under « Détails »); the installer says a closed password question, a refused authorization, and a step's failure by its cause (the engine's `failed` event carries it), and offers « Réessayer » when nothing started | Done |
| UX-08b | Errors in our words, the rest of UX-08: `sherlock_ui::said` names what a line of `gio`, of `bsdtar`, of the system or of Docker means; Evidence says a server that is not reached, an archive that is not read and a refusal of the system in its words (the line goes to the journal), the Lab a refusal of Docker (its line under « Détails ») | Done |
| UX-09 | The keyboard everywhere: Supplies, the Lab, the consent's hold, dropdowns, sliders, list buttons | In progress (UX-09a, UX-09b, UX-09c) |
| UX-09a | Supplies' keyboard, a first part of UX-09: Escape goes back one thing at a time (the plan asked, the sheet, the search), Ctrl + F goes to the search field, Tab and Shift + Tab move the focus | Done |
| UX-09b | Supplies and the Lab without a pointer: Supplies' cards, tiles, rows and link are stops of Tab, the arrows go from card to card, what takes the focus is scrolled into view; the Lab reads Tab, Shift + Tab and Escape (it read no key). In the kit: `focus::advance_seen`, `reveal`, `on_arrow`, `grid_step`, `Stops`, and `probe` for the tests (a click every few pixels against Enter on every stop) | Done |
| UX-09c | The kit's slider, dropdown and list button at the keyboard: each a stop of Tab with the focus ring; the arrows move a slider by 5 of 100 and change the choice of a dropdown in place; Enter opens a list button's list. Everywhere they are used (Control Room, the bar's panels, the installer, the Lab, the games) | Done |
| UX-09d | The consent window's reinforced consent at the keyboard: Enter held for the hold's 1.5 s, begun once the window is armed, grants a destructive tool as « Autoriser » held does. Not written: ADR 0031 says « Enter does not grant it », and whether a held key may is the owner's decision (an amendment of the ADR, after checking that no tool of Sherlock can press a key). Until then a destructive tool is granted with the pointer only; a plan and an action are granted by Enter | Waits for the owner |
| UX-10 | Light theme controls at a contrast of 3:1, strengthened by « Augmenter le contraste »: the edge of a field, of an empty check box and of a toggle that is off, a deeper green for a toggle that is on, a slider and a progress bar; the dark theme as its boards draw it unless that setting is on | Done |
| UX-11 | Sheets and pages in Evidence, Inquiry, the game mode and the Lab, on the motion helpers: what opens arrives (UX-11a to UX-11d). What closes still leaves at once, and the game mode keeps its own tween, which reads the kit's easing, durations and « Réduire les animations » | Done |
| UX-11a | Evidence's dialogs arrive, a first part of UX-11: the seven that appeared at once (the trash emptied, a deletion for good on a server, an archive's password, the properties, a name taken, « Ouvrir avec », the picker's replacement) grow into place with their veil on `motion::Appear::SHEET`; there at once under « Réduire les animations » | Done |
| UX-11b | Inquiry's overlays arrive, a second part of UX-11: the palette and the cards (a host, an identity, a snippet, a host's key) grow into place with their veil on `motion::Appear::SHEET`, the context menu and the new tab's menu unfold from their corner on the new `motion::Appear::MENU`; there at once under « Réduire les animations » | Done |
| UX-11d | The Lab's pages arrive, a part of UX-11: a section that opens, a container's logs, a sandbox's page and the way back rise into place while they fade in on `motion::Appear::PAGE`, as Supplies; there at once under « Réduire les animations » | Done |
| UX-11c | The game mode's sheets and toast arrive, a part of UX-11: a sheet grows into place while its veil fades in and the toast rises into place, on the kit's `motion::Appear::SHEET` and `TOAST`; there at once under « Réduire les animations »; the other movements stay on the game mode's own engine | Done |
| UX-12 | Rows that arrive and leave, in every list | In progress (UX-12a) |
| UX-12b | More lists on the shared rows: the bar's notification centre (a notification cleared folds, its card with it when it was the last, one that comes opens its place, as in macOS), the clipboard's panel (an item removed folds; typing a search moves nothing), Control Room's other accounts. Left: Control Room's networks, the launcher's list, Sherlock's conversations | Done |
| UX-12c | Control Room's networks around arrive and leave: one that comes in reach opens its place, one that goes out of reach folds where it was (`docs/control-room.md`). The launcher's results stay as they are, replaced at once as Spotlight and Raycast do: they follow each key. Left of UX-12: Sherlock's conversations, with the Sherlock v2 lots | Done |
| UX-14a | The guard of UX-14: `just check-tokens` refuses a new local size, spacing, radius or sidebar width written as a bare number beside the kit's scales (`distro/tests/check-scales.py`, ceilings 79, 193, 77 and 6 today, lowered by each lot that moves constants to the scales; `docs/sherlock-ui.md`, « Tokens »). Left of UX-14: the scales closed (nine text sizes, 2-4-8 spacings, five radii, one sidebar width, one row height) and the constants moved to them | Done |
| UX-12a | The shared list, a first part of UX-12: `sherlock_ui::rows` (a row that was not there opens its place on `LIST_SPRING` while it fades in, one that is gone stays drawn, inert, while its place closes; the first list is there whole; nothing moves under « Réduire les animations »), and Control Room's Bluetooth devices on it. Left: Control Room's networks and accounts, the notification center, the clipboard, the launcher's list, the conversations | Done |
| UX-13 | Loading: skeletons and spinners in place of blanks and bare texts | In progress (UX-13a, UX-13b) |
| UX-13a | The loading line, a first part of UX-13: `component::busy_line`, the spinner and what is under way on one line, moves from Control Room to the kit; the Lab (Docker's state, what Docker keeps, the sandboxes, their snapshots) and Supplies (the catalog, the screenshots, the state of the updates) show it where they wrote a bare « Lecture… » or « Chargement… ». Left: the skeletons, Evidence's folder and transfer, the notification center | Done |
| UX-13b | Evidence's transfer, a second part of UX-13: a copy or a move under way shows its share on the kit's progress bar (`component::progress_bar`, its fill on a spring), no longer on iced's own. Left: the skeletons, Evidence's folder after 150 ms, the notification center | Done |
| UX-14 | Closed scales of type, spacing and radii; one sidebar width, one row height | Planned |
| UX-15 | Copy: one word per thing, non-breaking spaces and English sentence case checked in every file | In progress (UX-15a, UX-15b) |
| UX-15a | The non-breaking spaces, a first part of UX-15: every French file of the kit has them before « : ; ? ! % » and inside the quotes (174 lines in 17 files had a plain one), and the test that read two files reads them all (`docs/writing-style.md`, rule 13). Left: the quotes and percents that the code builds itself, the glossary, English sentence case | Done |
| UX-15b | The percents the code builds, a second part of UX-15: Evidence's copy under way and the game mode's volume, brightness and Wi-Fi signal wrote « 55 % » by hand, with a plain space (the game mode's signal with a French one, in English too); they go through `strings::percent` and `games-percent`, so French keeps the sign on its line and English writes « 55% ». The battery's advice has its space. `check-ui-strings.py` refuses a hand-built percent in the interface's code. The quotes built in code are only read by tests and by the log, and stay. Left: the glossary, English sentence case | Done |
| UX-15c | One percent in French: « 80 % » takes the narrow non-breaking space (U+202F) in every text, as `strings::percent` and the thousands of a number already did, where 36 texts had the wider one; Evidence's transfer no longer builds its percent by hand; the test of the French texts refuses the wider one before `%` (`docs/writing-style.md`, rule 13) | Done |
| UX-16 | Windows: inactive title bars, a window switcher, a window that stopped answering | In progress (UX-16a, UX-16b) |
| UX-16a | The active window is told apart: only the window with the keyboard draws its title and its window buttons at full strength; the others' are a step quieter, as on macOS and Windows; under the launcher or a panel, the window that had the keyboard stays active (`docs/compositor.md`, « Server-side decorations »). Left of UX-16: the title bars our programs draw themselves (Evidence, Inquiry, Control Room…), the window switcher (Alt + Tab) with previews, a window that does not answer dimmed with « Attendre » or « Forcer à quitter » | Done |
| UX-16b | A window that does not answer is said, a part of UX-16: after a key or a click, the compositor pings the application; silent for 5 s (as GNOME), its windows are dimmed and the one in front carries a card, « « Titre » ne répond pas », with « Attendre » (asked again after 10 s more) and « Forcer à quitter » (the dock's SIGKILL); the answer takes them away; Wayland windows only (`docs/compositor.md`). The bubble of a screen plugged in gets its hover right (`chip_hover`). Left of UX-16: the window switcher, the X11 windows' ping | Done |
| UX-17 | Colors: the theme fades in every program, hovers from the palette, `panels::Colors::of` | Planned |
| UX-17a | Colors that follow the palette shown: the panels' veils are picked by the window's luminance, so light glass keeps its light veils under « Augmenter le contraste », « Réduire la transparence » and a theme's fade; the consent window's and the screen-share picker's hover deepen towards the text on the light theme, where white did not show (`docs/sherlock-ui.md`). Left of UX-17: the theme's fade in every program, the sub-palettes' veils from the palette | Done |
| UX-18 | Notifications: keyboard, progress, inline reply, the application's icon; the share picker remembers | In progress (UX-18a, UX-18b) |
| UX-18a | A notification says a task under way: the `value` hint (0 to 100, as KDE's and Dunst's servers read it) shows the kit's progress bar and its share under the body, updated in place when the application replaces it (`docs/notifications.md`). Left of UX-18: a toast reached with the keyboard, inline reply, a fade with the slide, the share picker remembered, and our own downloads sending the hint | Done |
| UX-18b | A notification fades as it slides, a part of UX-18: in, out, and swiped away, its opacity follows the way still to go, its blur with it, as macOS's banners (`docs/notifications.md`). Left of UX-18: a toast reached with the keyboard, an inline reply, the share picker that remembers | Done |
| UX-19 | Accessibility's base: the ADR of the screen reader, a text size setting, a minimum target | Planned |
| UX-20 | GTK and Qt applications: our font, icons, accent, contrast and animation settings | Planned |
| UX-21 to UX-24 | Polish: the sound set, micro-interactions, materials and hairlines, icons | Planned |
| UX-24a | No glyph of the font is an icon, a first part of UX-24: the consent window's chevron after « Détails » is the kit's `Chevron` (`ChevronDown` once open), the arrow between a forward's fields in Inquiry is `ArrowRight`, the bar's dot before a share is `component::dot`; `check-ui-strings.py` refuses a glyph alone or a chevron after a word (`docs/sherlock-ui.md`, « Icons »). Left of UX-24: one stroke for every icon | Done |
| UX-25 to UX-29 | What would make it ours: motion with an origin, the case in the bar, the lens, the action panel, undo instead of confirm | Planned |
| UX-30 | The saved Wi-Fi networks apart from the others, in the bar's list and in Control Room, where every saved one is listed and managed (forgotten, joined automatically or not, metered, its password shown) | Done |
| UX-30a | The bar's Wi-Fi list in its parts, a first part of UX-30: the network in use, « Réseaux connus » (the saved ones around), « Autres réseaux » by signal with « Autre réseau… », then « Réglages Wi-Fi… »; a saved network around is never the one cut from a long list (`network::arranged`) | Done |
| UX-30b | Control Room's « Réseau », the second part of UX-30: the networks around in the bar's parts, and « Réseaux enregistrés », every Wi-Fi connection NetworkManager keeps, around or not, in the order it tries them (`autoconnect-priority`, then the last one used); each opens on « Rejoindre automatiquement », « Connexion limitée », its password (shown after polkit's `org.sherlockos.wifi.show-password`, hidden again by itself) and « Oublier ce réseau », which asks first (`system_services::saved_wifi`, `docs/control-room.md`) | Done |
| UX-31 | Evidence's captures no longer depend on the clock nor on the process: the benches date their items of a fixed day (`testing::still`), a capture refuses a listing dated of the run, the archive scenario's folder has a fixed path; the twelve tolerances of `references/tolerances.txt` are gone, the references are compared at 0.05 % like the others | Done |
| UX-32b | The programs' own buttons sink too (`component::pressable`): Inquiry's block, recipe, palette, host and new-tab buttons, Supplies' cards and tiles, the clipboard panel's rows and buttons, Sherlock's title and folded steps, Evidence's server cards | Done |
| UX-32c | Every click gives feedback, the rest of UX-32: the lock screen and the login screen (their buttons take the palette's press veil where the press was the hover), the bar (the notification centre's entries, the media card, the menu's header; a menu entry under the pointer says a press), a pile of notifications' links, the dock (an icon dimmed and sunk under the button, 180 ms at least), the launcher's rows, the applications' grid, Evidence's tags, the authorization sheet, the installer, « Ouvrir avec », the share sheet, Supplies' links; `component::pressable_area` and `text_link` in the kit (`docs/sherlock-ui.md`). Left: the game mode (UX-32d) | Done |
| UX-32d | The game mode says a press, the end of UX-32: its 38 buttons sink as the kit's controls do and take a press color a step past their hover; A or Enter shows the same press on what has the focus for 180 ms, so that the controller's click is seen as the mouse's; the color alone under « Réduire les animations » (`docs/games.md`) | Done |
| UX-32 | A control says that it is pressed (the owner, 16 December: « quand on clic sur un bouton il faudrait un petit retour, enfoncement, ou autre »): every control of the kit sinks to 0.97 (3 px a side at most) and takes its press color in 90 ms; a quick click, a tap and Enter or Space show the whole press; no sink under « Réduire les animations »; the four states told apart in both themes by a test, four styles changed for it (`danger`, `toolbar_button`, `menu_item` in the light theme, `column_header`); `component::pressable` for a program's own button | Done |
| UX-33 | What a click did is said (the owner, 16 December: « on sait pas si c'est bien copié quand on clique sur copier »): in the kit (`sherlock_ui::confirm`), a button that copies says « Copié » with a check for 1.5 s then is itself again (`copy_button`, `copy_icon_button`, `done_button`, `said` and `swap` for a program's own button), and a pill at the bottom of the window says what a shortcut or a menu entry did (`Notice`, `layer`); used by Sherlock's code blocks and answers, Inquiry's blocks, shortcut, menu and palette, and Evidence's status bar for copied files; at once and as long under « Réduire les animations » | Done |
| UX-33b | What to copy, a first part of UX-33b: in Control Room the network in use's IP address, router and MAC address, a paired Bluetooth device's address, and each card of « À propos » whole (as Windows copies its specifications); in the Lab a container's identifier; in the bar's Wi-Fi panel the IP address of the network in use; each with the kit's button that says « Copié » (`docs/control-room.md`, `docs/lab.md`, `docs/bar.md`). Screen readers: no live region is possible on iced 0.14 or our runtime; what it takes is written (`docs/sherlock-ui.md`). Left: a sandbox's address and identifier (the Lab shows neither), what is saved, sent or applied without a word | Done |

## Dynamic lock

The session locks by itself when the user walks away with his phone, as Windows' dynamic lock
(ADR 0074): one switch and the choice of the phone in Control Room › Verrouillage. The phone's
presence never unlocks.

| ID | Item | State |
| --- | --- | --- |
| DL-01 | ADR 0074: a session service without privilege, the link kept without a profile, the signal read over HCI, the timings, lock only, the edge cases, iPhone and Android | Done (#1163) |
| DL-02 | The setting `dynamic-lock.conf` and the presence state machine (near, weak, away, the notification, « Annuler », armed or not), tested with a fake clock; the locker, which can only lock | Done (#1172) |
| DL-03a | The service's parts: the L2CAP link and the signal over HCI, BlueZ's view and reasons, the notification with « Annuler », the service joining them; tested on a private bus with a fake BlueZ, a fake notification daemon and a fake locker | Done (#1180) |
| DL-03b | `sherlockos-dynamic-lock`: the program, the lock mark, sleep, the state on the session bus, started with the desktop session (not the game mode) | Done (#1190) |
| DL-04 | Control Room › Verrouillage: « Verrouiller quand mon téléphone s'éloigne », the phone, « Sensibilité », the state | Done (#1194) |
| DL-05 | The phone in the desktop: its state and battery beside it, where BlueZ gives one | Done (#1201) |

## Desktop

The files of the desktop folder on the wallpaper, as on macOS and Windows 11 (ADR 0076,
`docs/desktop.md`): thumbnails and names on a grid, the places kept, selection with the pointer
and the keyboard, the actions and menus of Evidence, drag and drop, the live folder, a page in
Control Room and « Afficher le bureau ».

| ID | Item | State |
| --- | --- | --- |
| DK-01 | ADR 0076 and the benchmark; `desktop-icons` on the background layer of the main screen, started with the session: `~/Bureau` read and watched, type icons and thumbnails, names on two lines, the grid filled from the top right with the places kept, « Ranger par » and « Aligner » in the code, click, Ctrl, Shift, lasso, keyboard with a focus ring, icons moved by hand, arrivals animated; the compositor gives it the room the bar and the dock leave | Done (#1320) |
| DK-02 | Actions and menus: open on a double click or Enter and « Ouvrir avec », rename in place (F2) with the place kept, the trash with a toast and « Annuler » (Ctrl+Z), cut, copy and paste through the session's clipboard shared with Evidence, « Nouveau dossier » and « Nouveau document » (templates) where the menu was opened; the desktop's menu and the items' menu in popups drawn over the windows | Done (#1323) |
| DK-03 | Drag and drop out of the desktop and into it, with Evidence, the dock and the applications (`text/uri-list`, Evidence's thread); dropped back on the desktop under the pointer, from elsewhere in the cell of the drop, a move from another disk a copy; onto a folder, lit, with a toast and « Annuler », spring-loaded into Evidence; the trash through the dock | Done (#1324) |
| DK-04 | Control Room › Bureau and `desktop.conf`, followed live: icons on or off, icon and label sizes (Ctrl + the wheel too), previews, « Ranger les icônes par », « Aligner sur la grille » (off: icons stay where dropped), hidden files; the home folder, the trash, external disks and servers beside the files, opened, taking drops, ejected or disconnected from their menu; « Réglages du bureau… » in the desktop's menu | Done (#1329) |
| DK-05 | AirDrop and downloads landing on the desktop, when the owner chooses it (Control Room › Bureau › « Ce qui arrive »: share-agent receives into the desktop folder, Firefox's profiles told by `user.js`), new items marked by a dot of the accent until selected, a ring as they land | Done (#1332) |
| DK-06 | « Afficher le bureau »: Super + D and a hot corner (bottom right by default, any corner or none in Control Room › Bureau) slide the windows of the workspace aside, each to its nearer side, and back with the keyboard; a window activated or Mission Control brings them back | Done (#1334) |

## Personalisation

The look of the desktop chosen by its owner, at the level of macOS Sequoia, Windows 11,
KDE Plasma 6 and GNOME 47: the audit of what existed, the benchmark and the order of the lots
are in `docs/appearance.md` (« Personalisation »). Each setting is live, found by Control
Room's search, kept in its program's settings file, and keeps today's look by default.

| ID | Item | State |
| --- | --- | --- |
| PZ-01 | The accent colour: eight colours and the wallpaper's (drawn from its thumbnail), in every shell program and the compositor, live (`Accent`, `AccentColor` of `appearance.conf`); the green untouched by default; « Personnaliser aussi » on « Apparence » leads to « Bureau », « Dock », « Barre », « Accessibilité » and « Utilisateurs » (picture and name) | Done (#1338) |
| PZ-02 | The accent in the applications of others: the GTK 3 and 4 themes, libadwaita (GNOME's `accent-color`), the qt5ct and qt6ct palettes and the KDE colour schemes written again by `toolkit-theme follow` when the accent changes | Done (#1342) |
| PZ-03 | Own wallpapers: « Ajouter une image… » through the file chooser portal, the user's pictures first in the picker with their thumbnails (and their accent), « Retirer de la liste », « Remplissage » (« Remplir », « Ajuster », « Centrer », the file's `mode`); the lock screen's own picture (`lock.conf`'s `background`), the compositor's curtain read again live | Done (#1341) |
| PZ-04 | A wallpaper that changes: a folder of the user's or the collection as a slideshow, its interval (5 minutes to a day, or at each login), shuffled or not, crossfaded by the compositor; own day and night pairs that follow the theme | Done (#1343) |
| PZ-05 | Windows: corner radius (square to round), glass transparency and blur strength, animation speed (slow, normal, fast) beside « Réduire les animations », focus follows the pointer; the compositor and the shell follow live | Done (#1344) |
| PZ-06 | Text: interface size (90 to 150 %), the interface font and the monospace font among the installed ones, for the shell (sherlock-ui's typography made live) and GTK and Qt (`text-scaling-factor`, `font-name`, `monospace-font-name`) | Done |
| PZ-06a | The live source: sherlock-ui's `typography` gives the sizes and families of the moment (`ui_size()`, `ui()`, `scaled`, `generation`), `TextSize`, `InterfaceFont` and `MonospaceFont` of `appearance.conf` applied to every process by `follow` and `theme_now` | Done |
| PZ-06b | sherlock-ui's components read the live typography (`typography::ui_size()`, `ui()`…), and the measures derived from it become functions (`decorations::title_size()`, `panels::title_size()`, `unresponsive::title_line()`…); the compositor draws its titles again when the text changes | Done |
| PZ-06c | Evidence, the terminal and the lab read it; the terminal draws its zoom at the text size and lays its cells on the advance of the monospace family chosen, measured (`typography::code_advance`) | Done |
| PZ-06d | The games and the store read it; the game mode's own sizes (`games::body_size()`, `hero_title_size()`…) follow the text size | Done |
| PZ-06e | Control Room, the bar, the dock, the launcher, the lock screen, the greeter, the installer, Sherlock's application, the notifications, the portal and the agents read it; the sizes of their screens in sherlock-ui (`launcher::query_size()`, `lock::…::date_size()`, `consent::title_size()`…) follow the text size, the compositor's consent and projection cards too | Done |
| PZ-06f | « Texte » on « Apparence » (size, fonts among the installed ones), found by search; the allures' text size; GTK and Qt follow; captures at 150 % | Done |
| PZ-07 | Bar: 24-hour or 12-hour clock, the status icons shown (Wi-Fi, Bluetooth, sound, battery, Sherlock, notification area), its glass (translucent, tinted, opaque) | Done (#1347) |
| PZ-08 | Dock: the recent applications shown or not, the open applications' dots on or off, minimise into the application's icon; size, magnification, edge and hiding stay on « Dock » | Done (#1349) |
| PZ-09 | Pointer: size (24 to 64) and theme (SherlockOS's or an installed Xcursor theme); the compositor, XWayland, GTK and Qt follow live | Done (#1350) |
| PZ-10 | « Allures »: looks that set several of these at once (accent, wallpaper, corners, glass, dock, text), as Plasma's global themes, previewed, applied and undone in one click | Done (#1351) |
| PZ-11 | Icon theme for the applications: SherlockOS's or an installed freedesktop theme, for the dock, the launcher, Evidence and GTK (`icon-theme`) | Done (#1353) |
| PZ-12 | Sounds: a sound theme (SherlockOS's, freedesktop's), the desktop's sounds on or off (notification, volume keys, screenshot, trash) | Done (#1352) |
| PZ-13 | Video wallpapers: `video` of `wallpaper.conf` played in a loop without sound over its still (`path`), with the fit modes; mpv out of the compositor, in bubblewrap's sandbox, decoding on the GPU (VA-API, NVDEC), its window's dmabuf drawn as the wallpaper without a copy; paused while locked or dark; the benchmark and the plan in `docs/appearance.md`, ADR 0080 | Done (#1384) |
| PZ-14 | The video's power: paused under a fullscreen or maximized window on every screen, while a game shows, in the game mode, on battery (`video-on-battery`: always, below a percentage, never); a lower frame rate (`video-fps`); its cost measured (`measure_the_cost_of_a_video_wallpaper`) | Done (#1393) |
| PZ-15 | « Apparence »: « Ajouter une vidéo… » (file chooser), the still and a short preview made by mpv in its sandbox, video tiles animated on hover, « Retirer de la liste », « Vidéo sur batterie », « Fluidité de la vidéo », found by search | Done (#1398) |
| PZ-16 | « Ajouter depuis un lien… »: yt-dlp downloads the video alone, at the screen's height at most, without cookies, into a cache of its own, in bubblewrap's sandbox with the home folder hidden, with its progress and its errors in French; the cache's size, « Supprimer » | Done (#1405) |
| PZ-17 | A collection of free animated wallpapers, if their licences are clean and their size reasonable; otherwise none: none, the licences found forbid redistribution or are not loops, and the size would weigh on every image (`docs/appearance.md`) | Done (#1417) |

## Beyond the first beta

- **Local AI.** Sherlock running on the machine, on the NPU or the GPU: offline and private.
  Today's NPUs are not there yet, so Sherlock uses the cloud meanwhile; the model provider
  stays an interface so that a local one can be added without a rewrite. A "local AI" module
  will detect the NPU, pick a model for the memory, switch between local and cloud, with a
  setting in Control Room.
- **Other model providers**, after checking their terms.
- **Postponed**: fine game tuning on AMD and Intel cards, HDR, ARM, buying games
  in our interface, games with kernel anti-cheat, a home-made browser and code editor (existing
  ones are packaged).
