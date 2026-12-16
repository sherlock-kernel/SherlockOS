# The interface and its motion: audit and plan (lot UX-00, 15 December 2026)

The owner's request: a complete look at the style of the applications and of everything else on
the screen, the animations (where there are some, where there are none), every window that does
not carry our style (the password asked during an update first), and a plan to make the whole a
polished, distinctive desktop. This page is the audit, the direction and the lots. The lots are
also in `ROADMAP.md`, section « Interface and experience ».

**How it was looked at.** The code of every program that draws (`desktop/compositor`, the shell
crates, the applications, `desktop/sherlock-ui`), the session script and the packages
(`desktop/compositor/session/sherlockos-session`, `distro/packages/sherlockos/PKGBUILD`), the docs
of each program, and the pictures the CI renders: the 191 references of
`desktop/visual-check/references` and the `screenshots/` folder of each crate (all taken from
CI runs), plus the boot captures of the `boot-screenshots` artifact. Nothing was looked at on a
real screen: what a capture cannot show (a transition's feel, a third-party dialog on the
installed system) is said from the code, and marked as such.

**Compared with** macOS Tahoe, iOS, Windows 11 (Fluent), GNOME 49, KDE Plasma 6, elementary OS,
Arc and Raycast, from their public behaviour as of late 2026. Nothing of theirs is copied; section
« Compared with the best » says what each sets as the expectation and what would be ours.

## Progress

The audit below is the state of 15 December 2026, before any lot. Done since, each in its own
pull request (`ROADMAP.md` keeps the state of every lot):

| Lot | What changed |
| --- | --- |
| UX-01 | The administrator's password is asked by our sheet (`sherlockos-auth`, `docs/auth-agent.md`), no longer by KDE's dialog |
| UX-07a | The microphone, the camera, the speakers and the position are asked by our access sheet (`sherlock-portal --ask`, `docs/portal.md`), no longer by a GTK dialog; the account's information, « Ouvrir avec » and screenshots are the rest of UX-07 |
| UX-07b | An application that asks who the user is (the name and the picture) is asked by our access sheet, which shows what would be told before anything is (`docs/portal.md`). |
| UX-07c | « Ouvrir avec » is our access sheet with a list: the applications that can open a file or a link, with their icons and names, chosen by a click or the arrows (`docs/portal.md`). Left of UX-07: screenshots, the share remembered |
| UX-02 | The motion system exists (`motion::tempo`, `Appear`, `shake`, `stagger`, `breath`; `docs/sherlock-ui.md`); the four shakes are one; windows open and close at once under « Réduire les animations »; Supplies' pages arrive |
| UX-03a | « Réduire les animations » and « Effets visuels : Aucun » stop every spring and fade of the kit (`Animation`, `Fade`), so every program that follows the appearance file, and the whole compositor: snap, workspaces, Mission Control, on-screen display, arrival, curtain. The movements written by hand in the programs, and the five programs that do not read the setting, are UX-03b |
| UX-03b | The rest of UX-03: the game mode and the companion follow the appearance file (theme and Accessibility settings; Sherlock's application does since lot A-50), the screen-share picker reads it when it opens; the movements written by hand are still too (the dock's bounce, whose dot says an application starts, and its smoke; the game mode's tweens; the lock screen's fades; the launcher's and Control Room's rows). The login screen is left: it has no user's file to read |
| UX-05 | A VPN's, a wired enterprise network's or a mobile connection's password is asked by our sheet (`sherlockos-auth` is NetworkManager's secret agent, `docs/auth-agent.md`); Wi-Fi secrets stay with the panels, which already ask them again when refused; a saved Wi-Fi network that fails alone and a list of the VPNs are UX-05b |
| UX-06 | A device that asks to pair, and a service of a paired device that asks to connect, are asked by our sheet (`sherlockos-auth` is BlueZ's default agent, `docs/auth-agent.md`): the code, « Confirmer » alive after a delay, a pairing without a code still refused; the bar's own pairings stay in its panel |
| UX-04 | The keyring's and GnuPG's questions are asked by our sheet: `sherlockos-auth` serves gcr's prompter (`org.gnome.keyring.SystemPrompter`), `pinentry-gnome3` asks through it. The keyring opening at login is UX-04b, its own pull request since it changes greetd's PAM service |
| UX-04b | The password typed on the login screen opens the keyring: two `optional` lines in greetd's PAM service, on new and on installed systems (`docs/greeter.md`, with what to do if a login breaks). Tested in the virtual machines of the CI, not on a real machine yet. Left: the keyring does not follow a password that changes, which needs a line in another PAM file, `/etc/pam.d/passwd` (UX-04c) |
| UX-09a | Supplies takes Escape, Ctrl + F and Tab; the rest of UX-09 is to do |
| UX-09b | Supplies and the Lab can be used without a pointer: every card, tile, row and link of Supplies is a stop of Tab, the arrows move in the grid, the focus is scrolled into view; the Lab takes Tab and Escape. A test clicks all over each window and holds that the keyboard reaches the same. Left of UX-09: the kit's dropdown, slider and list button (UX-09c), the consent's hold (UX-09d) |
| UX-09c | Sliders, dropdowns and list buttons take the keyboard in every program: Tab stops on them, the arrows change them. A dropdown changes in place and does not open at the keyboard (iced's menu reads no key): a menu of our own is left to do. Left of UX-09: the consent's hold (UX-09d) |
| UX-30a | The bar's Wi-Fi list is in parts: the network in use, « Réseaux connus », « Autres réseaux » by signal, then « Réglages Wi-Fi… » (`docs/bar.md`). |
| UX-30b | Control Room lists every saved Wi-Fi network, around or not, in the order NetworkManager tries them, and each is managed: joined automatically or not, metered or not, its password shown after polkit, forgotten after a question (`docs/control-room.md`). Not tried against a real NetworkManager |
| UX-32b | The buttons the programs build themselves sink as the kit's do: Inquiry, Supplies, the clipboard's panel, Sherlock's application, Evidence's servers |
| UX-32 | A button answers the click: it sinks a little and takes its press color, a tap and the keyboard included; hovered, pressed and disabled are told apart in both themes (`docs/sherlock-ui.md`, « Pressed ») |
| UX-33 | A copy says that it is done: « Copier » becomes « Copié » with a check for 1.5 s, and a pill says what a shortcut or a menu entry copied; in the kit, used by Sherlock's answers, Inquiry and Evidence (`docs/sherlock-ui.md`, « Done ») |
| UX-09d | Not written, waits for the owner: a destructive tool of Sherlock granted by Enter held 1.5 s. ADR 0031 decided that Enter does not grant it; a held key changes that guard against the model, so it is an amendment to decide, not a detail of the keyboard. To check first: no tool of Sherlock may press or hold a key while the window is shown |
| UX-15a | Every French text keeps its punctuation on its line: a non-breaking space before « : ; ? ! % » and inside the quotes, in every file, held by a test that reads them all (`docs/writing-style.md`). Left of UX-15: what the code builds itself, the glossary, English sentence case |
| UX-15b | A percent is no longer built by hand: Evidence's copy under way and the game mode's volume, brightness and Wi-Fi signal take the language's form (« 55 % » with its space, « 55% » in English), and the check of the interface's texts refuses a hand-built one. Left of UX-15: the glossary, English sentence case |
| UX-10 | In the light theme, what shows a control and its state reads at 3 to 1 at least (WCAG 1.4.11): an edge around a field, an empty check box and the track of a toggle that is off; a deeper green for a toggle that is on, a slider and a progress bar. « Augmenter le contraste » strengthens these edges in both themes. Tested (`every_control_is_seen_at_3_to_1`). Left to the author: the same four edges in the dark theme, which stay as the boards draw them without that setting |
| UX-13a | A page that reads says so with the spinner and its words on one line (`component::busy_line`): the Lab and Supplies no longer show a bare « Lecture… » or « Chargement… ». Left of UX-13: the skeletons, Evidence's folder and transfer, the notification center |
| UX-13b | Evidence's copy or move under way shows its share on the kit's progress bar. Left of UX-13: the skeletons, Evidence's folder after 150 ms, the notification center |
| UX-11b | Inquiry's palette, cards and menus no longer appear at once: a sheet grows into place in 250 ms, a menu unfolds from its corner in 150 ms (`docs/terminal.md`, « Drawing »). They still close at once |
| UX-12a | The kit has a list whose rows arrive and leave (`sherlock_ui::rows`); a Bluetooth device found slides into Control Room's list and one that is gone folds (`docs/sherlock-ui.md`) |
| UX-11d | The Lab's sections, a container's logs and a sandbox's page no longer appear at once: the page rises into place in 250 ms (`docs/lab.md`) |
| UX-31 | Evidence's captures hold still: no date of the run, no process number in the picture, and no tolerance left in `references/tolerances.txt` (`docs/evidence.md`) |
| UX-11c | The game mode's sheets and its toast no longer appear at once: the sheet grows into place with its veil in 250 ms, the toast rises into place (`docs/games.md`) |
| UX-11a | Evidence's dialogs no longer appear at once: each grows into place with its veil in 250 ms, as every sheet of the desktop (`docs/evidence.md`, « Animations »). They still close at once. Left of UX-11: Inquiry, the game mode, the Lab |
| UX-08a | The installer says its failures in our words: a closed password question (it was « exit status: 126 ») and a refused authorization, with « Réessayer » since nothing started; a step's failure by its cause (no room, a disk that answers with an error, busy, gone, read-only, the network), which the engine's `failed` event now carries. The program's line is under « Détails » (`component::failure`, for every program). Evidence and the Lab are the rest of UX-08 |
| UX-08b | Evidence and the Lab no longer show a tool's line as their sentence: a server that is not reached, an archive that is not read, a refusal of the system and a refusal of Docker are each said by what the line means (`sherlock_ui::said`), with a plain sentence for the rest. The Lab folds Docker's words under « Détails »; Evidence's status bar has no room for it, its line goes to the journal |
| UX-32c | Every click gives feedback, wherever it lands: the lock and login screens, the bar's entries and menus, the dock's icons, the launcher's rows, the applications' grid, Evidence's tags, the authorization sheet, the installer, « Ouvrir avec », the share sheet (`docs/sherlock-ui.md`, « Pressed ») |
| UX-32d | The game mode shows a press: its buttons sink as the kit's do, and A or Enter shows the same press as the mouse for 180 ms (`docs/games.md`) |
| UX-33b | What is worth copying has its button that says « Copié »: Control Room's IP, router and MAC addresses, a Bluetooth device's address, each card of « À propos », the Lab's container identifier, the bar's Wi-Fi IP address. No screen reader can hear it yet: iced 0.14 has no live region (`docs/sherlock-ui.md`). Left of UX-33: what is saved, sent or applied without a word |
| UX-14a | The scales are guarded: `just check-tokens` refuses a new bare size, spacing, radius or sidebar width beside the kit's scales, with ceilings that only go down (`docs/sherlock-ui.md`, « Tokens »). Left of UX-14: the scales closed and the constants moved to them |
| UX-12b | More lists arrive and leave: the bar's notification centre (a notification cleared folds, its card with it when it was the last), the clipboard's panel, Control Room's other accounts |
| UX-16a | Only the window with the keyboard draws its title and its buttons at full strength; the others' are a step quieter, as on macOS and Windows (`docs/compositor.md`) |
| UX-17a | The veils and hovers of the compositor's own panels follow the palette: Sherlock's consent window and the projection chooser read in the light theme (`docs/compositor.md`) |
| UX-18a | A notification that carries a progress (the `value` hint) shows the kit's progress bar and its percent (`docs/notifications.md`) |

Still as the audit says: the keyring that does not follow a password that changes (UX-04c),
a saved Wi-Fi network that fails alone and a list of the VPNs (UX-05b), the
screenshot portal and a share that is remembered (UX-07), a destructive tool of Sherlock
granted from the keyboard (UX-09d, which waits for the owner), the skeletons and the other
blanks of UX-13, the glossary and the English sentence case of UX-15, the lists of UX-12
that are not on `sherlock_ui::rows` yet (the conversations), the scales of UX-14 themselves,
the window switcher of UX-16, the rest of UX-17 and UX-18, and the lots not started:
UX-19 to UX-29.

Open after UX-03: the login screen reads no appearance file (nobody is logged in), so it
stays dark and moving; a machine-wide copy of the Accessibility settings, written with the
administrator's rights, would be a lot of its own.

## Summary

The desktop already has a real design system and a real motion engine. The colors, the glass, the
springs of `sherlock_ui::motion`, the continuous corners and the visual tests are ahead of most
Linux desktops. What is missing is not taste, it is **coverage and one grammar**:

1. **Questions of authority are asked by strangers.** The administrator's password is asked by
   KDE's dialog, the keyring's password by GNOME's, the other portals by GTK's, and three kinds of
   question are not asked at all (a VPN's secret, a Bluetooth pairing started by the device, a
   window that stopped answering). Our own consent window, Wi-Fi field, pairing card and game
   mode sheet each look right, and each is built separately.
2. **« Réduire les animations » does almost nothing.** The setting reaches fourteen programs and is
   read by a handful of animations. Windows still open, close, snap and slide; panels, toasts and
   pages still move. The docs say the opposite.
3. **Motion is uneven.** Control Room, Evidence and the game mode move between pages; Supplies,
   the Lab and Inquiry swap them at once. A menu springs in Evidence and pops in Inquiry. Dialogs
   appear at once nearly everywhere. Rows never arrive nor leave. The same shake is written four
   times.
4. **Tokens stop at the component.** There are 85 local text sizes, 282 local spacings and 115
   local radii beside `metrics.rs`; six sidebar widths for six applications.
5. **Accessibility has holes** that a polish pass cannot hide: no screen reader, controls the
   keyboard cannot reach, and light-theme toggles and fields under the 3:1 contrast of WCAG.

## The surfaces

« Ours » means drawn with `sherlock-ui`. « Motion » sums up section « Motion: what exists ».

| Surface | Where | Style | Motion |
| --- | --- | --- | --- |
| Window decorations | `desktop/compositor/src/decorations` | Ours; no active or inactive state | Hover fades, buttons on a spring |
| Windows opening, closing, minimizing, snapping | `desktop/compositor/src/anim.rs`, `window_anim.rs`, `genie.rs` | Ours | Complete; the reduce-motion setting only stops the genie |
| Mission Control, workspaces | `desktop/compositor/src/mission_control`, `shell` | Ours; no empty state | Springs; no window switcher (Alt + Tab) |
| Lock screen, login screen | `desktop/lock`, `desktop/greeter` | Ours | Curtain, entrance, shake on a wrong password; the login screen reads no accessibility setting |
| Screenshot tool, thumbnail | `desktop/compositor/src/screenshot_tool.rs` | Ours; the toolbar has no keyboard focus | Complete |
| On-screen displays | `desktop/compositor/src/osd.rs` | Ours | Complete |
| Projection picker, second screen | `desktop/compositor/src/projection.rs` | Ours; the hover is a white veil, faint in the light theme | Complete, honours reduced motion |
| Consent window | `desktop/compositor/src/consent.rs` | Ours; same white hover | Springs in, leaves at once; a destructive step cannot be approved from the keyboard |
| Dock | `desktop/dock` | Ours | Complete (magnification, bounce, poof, genie target); no badges |
| Bar and its panels | `desktop/bar` | Ours | Panels unfold, pages slide; inline rows (password, forget, pairing card, errors) pop |
| Launcher, Applications view | `desktop/launcher`, `desktop/apps` | Ours | Open and close on a spring, rows glide; a row leaves at once |
| Notifications | `desktop/notifications` | Ours | Toasts slide and stack on springs; no fade, no progress, no keyboard |
| Clipboard panel | `desktop/clipboard-panel` | Ours | Opens on a spring; the selection jumps |
| Companion | `desktop/companion` | Ours | Pops in and out |
| Screen-share picker, file picker | `desktop/portal`, Evidence (`--choose`) | Ours | Picker grows in; asked again at every share |
| Evidence | `desktop/evidence` | Ours | The most complete application; five dialogs out of six appear at once |
| Inquiry | `desktop/terminal` | Ours | Almost none: tabs, palette, menu and cards appear at once |
| Control Room | `desktop/control-room` | Ours | Pages, search results and the folded sidebar move; lists do not |
| Supplies (the store) | `desktop/store` | Ours | None of its own; no keyboard handling at all |
| Lab | `desktop/lab` | Ours | None of its own; no keyboard handling at all |
| Games, game mode | `desktop/games-app` | Ours, its own tween engine | Screens, panels, shelves, skeletons; sheets and the toast pop |
| Sherlock's application | `desktop/sherlock-app` | Ours, follows the appearance file since lot A-50 | Parts fade in; a conversation opened rises as a page (`Appear::PAGE`); the Accessibility settings read live |
| Installer | `desktop/installer` | Ours, dark on purpose | Pages slide |
| Boot menu, splash, disk password | `distro/packages/sherlockos/boot-theme`, `plymouth` | Ours (lots S-19, S-20, S-31d) | The splash's bar |
| GTK and Qt applications | `desktop/toolkit-theme` | Our colors on their widgets; their fonts, icons and metrics | Theirs |

## The windows without our style

| What asks | Who draws it today | State | Lot |
| --- | --- | --- | --- |
| The administrator's password (updates, Supplies, Control Room's `pkexec`, the Lab's Docker, a disk mounted by Evidence) | `polkit-kde-authentication-agent-1`, the first of the list of `sherlockos-session`, a dependency of `sherlockos-base` | **KDE's dialog**, Qt, Breeze metrics, English or formal French sentences. The game mode has its own agent since J-60 (`system_services::agent`), reusable | UX-01 |
| The keyring's password | `gcr-prompter`, GNOME's dialog. The session starts `gnome-keyring-daemon --components=secrets` and nothing unlocks it at login: asked at the first secret of each session | **GNOME's dialog** | UX-04 |
| A VPN's or an enterprise network's secret, a Wi-Fi password that changed | Nobody: there is no NetworkManager secret agent in the tree, and `nm-applet` is kept out of the autostart | **Not asked**: the connection fails | UX-05 |
| A Bluetooth pairing started by the device, a service to authorize | Nobody: our agent exists only while the bar pairs; `RequestAuthorization` and `AuthorizeService` are always refused | **Not asked** | UX-06 |
| « Open with », access to a device or the microphone, account information, printing | `xdg-desktop-portal-gtk` (`sherlockos-portals.conf`: `default=gtk`) | **GTK dialogs** in our colors | UX-07 |
| Screenshot, global shortcuts, remote desktop portals | Nobody | Not served | UX-07 |
| A window that stopped answering | Nobody: client windows are never pinged | **Nothing shown**; « Forcer à quitter » in the dock only asks X11 windows | UX-16 |
| An SSH passphrase, a GPG passphrase | Inquiry answers ssh from the keyring (`SSH_ASKPASS`); otherwise ssh asks in the terminal. No `pinentry` of ours | Text prompts; a graphical `pinentry` would be GTK's or Qt's | UX-04 |
| An encrypted volume in Evidence | Not available: « Ce volume est chiffré. Son déverrouillage n'est pas encore disponible dans Evidence. » | Missing | E lots (Evidence) |
| Errors of the installer, of Evidence's servers and archives, of the Lab's Docker | Ours, but the text is the program's own English line, or « exit status: 126 » when polkit's question is cancelled | Raw | UX-08 |
| The file picker | Evidence since D-75 (#1089, #1095) | Done | |
| Wi-Fi password, Bluetooth pairing from the bar, the disk's password at boot, the boot menu | Ours | Done | |

## Motion: what exists

The engine is `desktop/sherlock-ui/src/motion.rs`: exact springs (`Spring`, `Animation`), timed
fades (`Fade`, four curves), and tokens. On the interface side, `animated.rs` gives `hoverable`,
`reveal` (opacity, offset, scale given by the program at each frame), `switch` and `glyph_fade`.

| Transition | Duration and curve | Token | Reduced motion |
| --- | --- | --- | --- |
| Window opens | 250 ms, ease-out cubic, scale 0.90 to 1 | `WINDOW_OPEN*` | **Ignored** (`window_anim.rs`: `opens_at_once` reads the command-line switch only) |
| Window closes | 180 ms, ease-in quad, to 0.92 | `WINDOW_CLOSE*` | **Ignored** (`start_closing`, same) |
| Minimize, restore | 300 ms genie | `MINIMIZE` | Honoured |
| Snap, maximize, restore, workspace slide, Mission Control | Spring 500 / 33.5 (3 % overshoot) | `SNAP_SPRING` | Ignored |
| Corners, border, shadow of a maximized window | Spring 700 / 53, no overshoot | `DECORATION_SPRING` | Ignored |
| Raise, and the windows behind stepping back | Spring 1000 / 63.3 from 0.99; 200 ms | `RAISE_SPRING`, `RECEDE` | Ignored |
| Lock curtain, unlock, session arrival | 400 ms; wallpaper zoom 700 ms; windows 250 ms staggered by 40 ms | Local to `curtain.rs`, `arrival.rs`, the greeter | Ignored |
| Menus of applications (xdg popups) | Fade in 110 ms, close at once | `MENU_FADE` | Ignored |
| Shell menus and panels closing | 150 ms to 0.96 | `POPUP_CLOSE` | Honoured |
| Bar panels | Spring 450 / 34 with a fade of 150 ms, from 0.96 and 8 px lower; pages slide 24 px | `OPEN_SPRING`, `FADE` | Ignored |
| Toggles, hovers, presses | Spring 600 / 38; 150 ms; 90 ms | `TOGGLE_SPRING`, `FADE`, `PRESS_FADE` | Ignored |
| Launcher rows, selection | Spring 520 / 44; new rows 160 ms | `LIST_SPRING`, `LIST_APPEAR` | Ignored |
| Toasts | Slide on spring 450 / 34; swipe end 120 ms | `OPEN_SPRING`; `SWIPE_END` local | Ignored |
| Dock magnification, bounce, poof | Spring 1740 / 52.6; 600 ms; 400 ms | Local to `sherlock-ui/src/dock.rs` | Ignored |
| Wrong password (lock, login, Wi-Fi field, Evidence's path bar) | 450 ms, three swings, 12 px (8 px in the bar) | Written four times: `lock.rs`, the greeter, `panels.rs`, `evidence.rs` | Ignored |
| Control Room page | Spring 450 / 34 with a fade, 12 px rise; the old page fades linearly | Local `PAGE_*` | Ignored |
| Evidence folder, view mode, preview, Quick Look | 150 ms with an 8 px rise; 180 ms; 220 ms; 200 ms | `FADE`; the rest local | Ignored |
| Game mode screens, panels, skeletons | 260 ms with an 18 px rise; 260 ms over 24 px; a breath of 1400 ms | Its own engine (`games-app/src/motion.rs`) | Never read |
| Sherlock's answers | 260 ms with a 6 px rise | `steps::APPEAR` | Honoured in the code; his application never reads the setting |
| Theme change | 250 ms cross-fade | `THEME_FADE` | Kept (a cross-fade is not a movement) |

## Motion: what is missing

- **No transition at all**: Supplies between sections and into an application's page; the Lab
  between sections; Inquiry's tabs, command palette, context menu and host cards; Evidence's
  dialogs (empty the trash, archive password, properties, name taken, « Ouvrir avec »); the game
  mode's sheets and toast; the consent window leaving; the companion; the bar's inline rows; the
  calendar's month; a notification replaced.
- **Rows never arrive nor leave**: Bluetooth devices, Wi-Fi networks, accounts, the notification
  center, the clipboard, Evidence's lists, conversations. `LIST_SPRING` and `LIST_APPEAR` are used
  by the launcher alone.
- **Loading**: skeletons exist in the game mode only. Supplies says « Chargement du catalogue… »
  in plain text, the Lab « En cours… », Evidence keeps the old folder, the notification center
  shows a blank. Evidence's transfer bar is iced's raw one.
- **Focus rings** appear at once; the ring of a text field (a border) and of a button (an outer
  ring) are two different drawings.
- **Reduced motion**: see the table. The flag is set in fourteen programs and read by scrollbars,
  the genie, the shell's closing popups, the projection picker, the consent window and Sherlock's
  thread. Sherlock's application, the game mode, the companion, the screen-share picker and the
  login screen never receive it. `Effects` (« Effets visuels ») is read by the compositor only.
- **Sound**: none anywhere. Volume keys, a screenshot, a wrong password, a device plugged in and
  the terminal's bell are silent.
- **Stale docs**: the tables of `docs/sherlock-ui.md` (« Motion ») and `docs/compositor.md`
  (« Animations ») still list `WINDOW_OPEN_SPRING`, 200 ms and 150 ms; `motion.rs` and
  `docs/sherlock-ui.md` still say « the desktop has no such setting yet ».

## Consistency

- **Type.** Callers pass constants, never numbers, which is good; but there are about 19 text
  sizes (11 to 44) through 85 local `*_SIZE` constants. A dialog's title is 15 in Evidence and 26
  in Inquiry.
- **Spacing and radii.** `metrics::GAP_*` is used 370 times, beside 282 local spacing constants
  and 115 local radii (30 in `metrics.rs`). Sidebars: 208, 210, 232, 240, 260 and 264 px. Cards:
  12 or 14. Rows: 40, 44, 48 or 56.
- **Colors.** The palette has 63 roles in both themes, and the applications use no raw color. 13
  surfaces keep a sub-palette whose veils drift (a panel's border at 0.10, 0.12 or 0.14).
  `panels::Colors::of` compares the palette with `Palette::LIGHT` by equality: with « Augmenter
  le contraste », « Réduire la transparence » or during a theme fade, light glass gets the dark
  veils.
- **Light and dark.** Dark passes every text contrast. In light, text passes (two known
  exceptions on a selected row, 4.2 and 4.35), but controls fail WCAG 1.4.11: toggle off 1.27,
  toggle on 2.02, a field's edge 1.14, a secondary button's border 1.38. « Augmenter le
  contraste » strengthens none of them. Sherlock's application and the game mode are always dark.
- **Keyboard.** Controls built on `component::Control` show the ring. The dropdown, the list
  button, the slider, about seventy raw buttons and forty `mouse_area` targets do not take the
  keyboard. Supplies and the Lab handle no key at all. Toasts take no keyboard.
- **Screen readers.** None: iced 0.14 has no AccessKit. Icon buttons are named by their tooltip
  only. There is no text size setting.
- **French copy.** The tone holds (« tu », infinitives, no « Veuillez », no three dots). Words
  drift: « Paramètres » against « Réglages » and Control Room; « Retirer » against
  « Désinstaller »; « Retour » against « Précédent »; « OK », « Valider » and « Terminé. ». About
  150 lines use a plain space before « : » or « ? » where the rule asks for a non-breaking one;
  the check reads the game mode's two files only. English mixes title case (the bar, the dock)
  and sentence case.
- **Icons.** Strokes run from 1.7 to 2.6 where `docs/identity.md` says 1.6 to 1.7; text glyphs
  stand in for chevrons in the consent window.
- **Fractional scaling.** Nothing snaps a hairline to the pixel: a 1 px border is expected to be
  soft at 1.25 and 1.5 (read from the code, to check on a screen). The Applications view reads the
  integer scale of its output.
- **Third-party applications.** GTK 3 and 4 and Qt 6 take our colors. Their fonts, icon theme,
  accent, contrast and animation settings are not passed on; libadwaita keeps its own colors.

## Compared with the best

| | What it sets as the expectation | What we take | What stays theirs |
| --- | --- | --- | --- |
| macOS Tahoe | One material everywhere; controls that float over content; corners concentric with their window; every transition has an origin | The origin: a thing comes from where it was asked and goes back there. Concentric corners (we have the continuous ones) | Glass that refracts everything, at the cost of legibility |
| iOS | Springs that a finger can interrupt at any time; the Dynamic Island as one place for what is running | Interruptible motion (our `retarget` already keeps the velocity); one place in the bar for what runs | Haptics |
| Windows 11 | Mica, an opaque material tinted by the wallpaper, cheap to draw; connected animations; snap layouts shown where the pointer is | A cheap tinted material for window bodies; the snap chooser on the maximize button | Acrylic everywhere |
| GNOME 49 | One dialog grammar (`AdwAlertDialog`), toasts with « Annuler », status pages for empty states | One grammar for every question; undo in a toast rather than a confirmation | Hidden menus |
| KDE Plasma 6 | Every prompt shows its details on demand; everything can be set | « Détails » under every question of authority | A setting for each pixel |
| elementary OS | A written guideline held by review; welcome views instead of blank pages | A check that holds the copy rules in every file | |
| Arc | A command bar that does everything; spaces with their own color; a link peeked before it is opened | Peek (Evidence's Quick Look, for links and notifications) | Tabs as the whole interface |
| Raycast | Keyboard first; one action panel on every item; forms inline; a small confirmation at the bottom of the screen | The action panel on every row of the launcher and of the applications (a key that lists what can be done) | Extensions as the product |

**What would be ours.** The names already tell a story: Evidence, Inquiry, the Lab, Control Room,
Sherlock. The desktop is an investigation, and its one rule is that **nothing happens without a
trace**. Three ideas follow, none of which the others have as a whole:

1. **One way to ask.** Every question of authority (an administrator's password, a consent of
   Sherlock, a pairing, a secret, a portal's access) is the same sheet: who asks, with its icon;
   what, in one plain sentence; what will change, on demand; then the answer. It comes from the
   window that asked and goes back to it.
2. **The lens.** Sherlock's magnifier is the system's way to point: the setting a search opens,
   the control Sherlock speaks of, the file a notification names are shown under the same lens
   (Control Room's spotlight already does it for a setting).
3. **The case in the bar.** What is running and will end (an update, a download, a recording, a
   long command, a timer) is one pill in the middle of the bar, which opens on its details.

## Findings, by priority

### P0: broken or without our style

| # | Finding | Where | Lot |
| --- | --- | --- | --- |
| 1 | The administrator's password is asked by KDE's dialog | `sherlockos-session`, `PKGBUILD` | UX-01 |
| 2 | « Réduire les animations » and « Effets visuels : Aucun » do not stop windows opening, closing, snapping, nor nearly any motion of the shell and of the applications; the docs say they do | `window_anim.rs`, `motion.rs`, every program | UX-02, UX-03 |
| 3 | The keyring asks its password in GNOME's dialog at the first secret of each session | `sherlockos-session`, greetd's PAM | UX-04 |
| 4 | A VPN's secret or a changed Wi-Fi password is never asked: the connection fails | no secret agent | UX-05 |
| 5 | A pairing started by a Bluetooth device, and a service's authorization, are refused without a question | `system-services/src/bluetooth.rs` | UX-06 |
| 6 | The installer shows « exit status: 126 » when polkit's question is cancelled; Evidence and the Lab show the English line of `gio`, `bsdtar`, the kernel or Docker | `installer/src/system.rs`, `evidence/src/smb.rs`, `archive.rs`, `ops.rs`, `lab/src/view/containers.rs` | UX-08 |
| 7 | Supplies and the Lab cannot be used from the keyboard; a destructive consent cannot be approved from it; dropdowns, sliders and list buttons do not take it | `store`, `lab`, `compositor/src/consent.rs`, `sherlock-ui/src/component.rs` | UX-09 |
| 8 | Light theme: toggles, fields and secondary buttons under 3:1; « Augmenter le contraste » does not help them | `sherlock-ui/src/color.rs`, `theme.rs` | UX-10 |
| 9 | Sherlock's application and the game mode ignore the theme and every accessibility setting; the companion, the screen-share picker and the login screen ignore the latter | each program's `shell.rs` | UX-03 |
| 10 | No screen reader can read anything | iced 0.14 | UX-19 |

### P1: inconsistent

| # | Finding | Lot |
| --- | --- | --- |
| 11 | Pages move in three applications and not in three others; dialogs appear at once nearly everywhere; there is no shared sheet | UX-11 |
| 12 | Rows never arrive nor leave | UX-12 |
| 13 | Loading is a skeleton, a spinner, a text or nothing, depending on the program | UX-13 |
| 14 | No closed scale of type, spacing and radii; six sidebar widths | UX-14 |
| 15 | Words drift; the copy check reads two files out of thirty | UX-15 |
| 16 | Title bars have no inactive state; no window switcher; a window that stopped answering is not said | UX-16 |
| 17 | The theme fades in the bar and the dock and snaps elsewhere; hovers of the consent window and of the projection picker are white veils; `panels::Colors::of` | UX-17 |
| 18 | Toasts: no keyboard, no progress, no reply, a letter instead of the icon in the center; the share picker asks every time | UX-18 |
| 19 | Tokens that compete: two `MENU_FADE`, two `PULSE`, 120 ms twice outside the tokens, the shake four times; the game mode's own tween | UX-02 |
| 20 | GTK and Qt applications: fonts, icons, accent, contrast, animations not passed on | UX-20 |

### P2: polish

| # | Finding | Lot |
| --- | --- | --- |
| 21 | No sound at all | UX-21 |
| 22 | No press scale on buttons, no drawn check on success, a focus ring that pops, the consent window that leaves at once, the companion that pops | UX-22 |
| 23 | One blur for every glass where `docs/identity.md` names three; soft hairlines at 1.25 and 1.5; the active window does not stand out from the others | UX-23 |
| 24 | Icon strokes from 1.7 to 2.6; text glyphs as chevrons | UX-24 |

### P3: what would make it ours

| # | Idea | Lot |
| --- | --- | --- |
| 25 | Motion with an origin: a window opens from the icon or the row that started it, a sheet from the window that asked | UX-25 |
| 26 | One sheet for every question of authority, with « Détails » | UX-07 |
| 27 | The case in the bar: what runs and will end, in one pill | UX-26 |
| 28 | The lens: one way to point at a control, a file, a setting | UX-27 |
| 29 | The action panel: one key lists what can be done with the selected thing | UX-28 |
| 30 | Undo instead of confirm: « Annuler » in a toast for what can be undone | UX-29 |

## Direction

### Motion principles

1. **Motion says where.** A thing comes from where it was asked and leaves towards where it goes.
   When there is no place, it rises a few pixels; it never falls from nowhere.
2. **Springs for places, fades for states.** What has a position or a size moves on a spring and
   can be interrupted (`retarget` keeps the value and the velocity). Opacity and color change on a
   timed fade.
3. **Leaving is faster than arriving.** An exit takes about 70 % of its entrance, on an ease-in;
   an entrance is an ease-out. Nothing lingers once nearly transparent.
4. **Short.** A press answers in 90 ms, a hover in 110 to 150 ms, a menu in 150 ms, a sheet or a
   page in 200 to 250 ms. Only a change of scene (unlocking, the session arriving) takes longer.
5. **One thing moves.** Rows arriving together are staggered by 30 ms, five at most; the rest
   arrive with the fifth.
6. **Nothing blinks.** A loop is for waiting only (a spinner, a skeleton's breath).
7. **« Réduire les animations » replaces a movement with its result.** No slide, no scale, no
   spring, no shake: the state changes at once, and a message says what a shake would have. With
   « Effets visuels : Aucun » the same, and the blur goes.

### Motion tokens

The tokens of `motion.rs` stay, each under the role below; local durations move to them.

| Role | Value | Today's tokens |
| --- | --- | --- |
| `tempo::PRESS` | 90 ms | `PRESS_FADE` |
| `tempo::QUICK` | 110 ms | `MENU_FADE`, the lower end of a hover; tooltips |
| `tempo::HOVER` | 150 ms | `FADE`, `GLYPH_FADE`, `POPUP_CLOSE`; replaces the local 120 ms |
| `tempo::EXIT` | 180 ms | `WINDOW_CLOSE`; a sheet or a page leaving |
| `tempo::ENTER` | 250 ms | `WINDOW_OPEN`, `EDGE_REVEAL`, `THEME_FADE`; a sheet or a page arriving |
| `tempo::SCENE` | 400 ms | The curtain; nothing in an application |
| Spring « gentle » | 450 / 34 (2 %) | `OPEN_SPRING`: panels, sheets, toasts, pages |
| Spring « standard » | 500 / 33.5 (3 %) | `SNAP_SPRING`: windows |
| Spring « brisk » | 700 / 42 | `PREVIEW_SPRING`: previews, selection |
| Spring « firm » | 520 / 44, 700 / 53, 1000 / 63.3, no overshoot | `LIST_SPRING`, `DECORATION_SPRING`, `RAISE_SPRING` |
| `Appear::SHEET` | Scale 0.96 to 1 with a fade, `ENTER`; leaves in `EXIT` | New: every dialog, sheet and system prompt |
| `Appear::PAGE` | 12 px rise with a fade, `ENTER`; the old page fades in `HOVER` | New: Control Room's `PAGE_*`, then every application |
| `Appear::TOAST` | 16 px from its edge with a fade | New |
| `Appear::ROW` | 8 px with a fade, 160 ms; `stagger` of 30 ms, five rows | `LIST_APPEAR` |
| `shake` | 450 ms, three swings that die out, 12 px (8 px for a field) | New, in place of the four copies |
| `breath` | 1400 ms, from 0.05 to 0.12 | The game mode's skeleton, for every skeleton |

### Materials and depth

- **Three materials, by height.** Body (opaque: windows, cards), glass (the bar, panels, sheets,
  the dock: blurred, with a 1 px light edge on top), and scrim (what dims the rest under a
  sheet). A sheet is always glass over a scrim; a menu is always the nearly opaque glass.
- **Four heights** (`surface::Elevation`): flat, card, menu, panel. The raw shadows left in the
  compositor and the game mode move to them. The active window keeps its shadow; the others lose
  a third of it (finding 16).
- **One light.** Every glass has its light edge at the top and its shadow below.
- **Hairlines on the pixel** at fractional scales.

### Sound

A small set, off by default until it is right, one setting in Control Room's « Son » page: a
tick for the volume keys, a shutter for a screenshot, a low note for a refusal (a wrong password,
a consent denied), two notes for a device plugged in and out, one for a notification of the
highest urgency. Played through PipeWire by the compositor, never over a call or a game.

### Micro-interactions

- A button pressed shrinks to 0.97 and comes back on the « brisk » spring (`press_scale` exists).
- A success draws its check; the sheet leaves 300 ms later.
- A refusal shakes the field, never the whole window, and says why under it.
- The focus ring arrives in 110 ms from 4 px further out.
- A number that changes (a percentage, a count) cross-fades.
- A row that leaves folds its height in `EXIT`; the rows below follow on `LIST_SPRING`.

## The lots

Each lot is one pull request, or says its parts. Every lot adds its tests, updates the docs of
the programs it touches and its row in `ROADMAP.md`. « Captures » are references of
`desktop/visual-check`, taken from the CI's artifact.

### P0

| Lot | Scope | Files | Tests | Done when |
| --- | --- | --- | --- | --- |
| **UX-01** | SherlockOS's polkit agent for the desktop session, in place of KDE's: a glass sheet over a scrim with the application that asks (icon and name), the action in a plain sentence, the account, the password field, the fingerprint reader when PAM offers it, a shake and a sentence on a wrong password, Escape to cancel, « Détails » | New `desktop/auth-agent` (`sherlockos-auth`); `system-services/src/agent.rs`, new `conversation.rs`; `sherlockos-session`; `PKGBUILD`; migration `0015-polkit-agent`; `docs/auth-agent.md` | The agent against a fake polkit and a fake helper (password, wrong then right, fingerprint alone, cancelled by the user and by polkit); the sheet's captures in both themes and both languages; the migration with pacman stood in for | An update asks its password in our sheet; KDE's agent is no longer installed with the base, and leaves the systems that only had it for that |
| **UX-02** | The motion system: role tokens, `shake`, `Appear` and `stagger` helpers that honour reduced motion by construction; the four shakes become one; windows open and close at once under « Réduire les animations », as the docs say; the docs' tables corrected; a first application without motion (Supplies) gets its pages | `sherlock-ui/src/motion.rs`, `animated.rs`, `lock.rs`, `panels.rs`; `lock`, `greeter`, `bar`; `compositor/src/window_anim.rs`; `store`; `docs/sherlock-ui.md`, `docs/compositor.md` | Unit tests of each helper, with and without reduced motion; a compositor test of a window opening at once; Supplies' captures unchanged at rest | One place defines a sheet's, a page's and a row's motion; no shake is written twice |
| **UX-03** | Reduced motion everywhere: `Animation` and `Fade` settle at once when it is on (fades that carry a meaning opt out); the compositor's snap, workspaces, Mission Control, on-screen displays, curtain and arrival; Sherlock's application, the game mode, the companion, the share picker and the login screen read the appearance file | `sherlock-ui/src/motion.rs`, `color.rs`; `compositor`; `sherlock-app`, `games-app`, `companion`, `portal`, `greeter` | One test per program: the setting on, nothing is mid-way at any instant | With the setting on, nothing on the screen slides, scales or bounces |
| **UX-04** | What is asked through gcr's prompter (a keyring's password, a new one, a GPG passphrase through `pinentry-gnome3`) is asked by our sheet: `sherlockos-auth` serves `org.gnome.keyring.SystemPrompter`, with gcr's secret exchange | `desktop/system-services` (`prompter`, `secret_exchange`); `desktop/auth-agent` | The prompter against a fake keyring on a private bus, and against the real `pinentry-gnome3` and gcr 4 | No GNOME dialog in a desktop session once the sheet runs |
| **UX-04b** | The keyring opens with the session: `pam_gnome_keyring` in greetd's PAM service, `optional` lines only, on new and on installed systems. Its own pull request: a login that breaks locks the user out | `distro/packages/sherlockos/greeter`; `PKGBUILD`; a migration | The user's journey in the CI's virtual machines: logged in, the `login` keyring is open; then the owner's machine | The keyring's password is never asked after login |
| **UX-05** | A NetworkManager secret agent in our sheet: VPN, 802.1X, a Wi-Fi password that changed | `system-services/src/network_agent.rs`; `desktop/auth-agent` | Against a fake NetworkManager on a private bus | `nmcli connection up` of a VPN without a saved password asks it in the sheet (no panel lists the VPNs yet: UX-05b) |
| **UX-06** | The Bluetooth agent lives with the session: a pairing started by the device and a service to authorize are asked in our sheet | `system-services/src/bluetooth.rs`; `desktop/auth-agent`; `bar` | Against the fake BlueZ of the bar's tests | A keyboard that asks to pair shows its code |
| **UX-07** | The sheet as a component (`sherlock_ui::sheet`) and the portal's questions on it: Access, Account, AppChooser; Screenshot served by the compositor's tool; the share remembered (`persist_mode`) | `sherlock-ui`; `desktop/portal`; `sherlockos-portals.conf` | The portal's tests against `xdg-desktop-portal`'s calls; captures | No GTK dialog for a portal we serve |
| **UX-08** | Errors said in our words: the installer (a cancelled password, the engine's failures), Evidence (servers, archives, copies), the Lab (Docker); the raw line under « Détails » | `installer/src/system.rs`, `install-engine`; `evidence`; `lab`; the `.ftl` files | Each known failure maps to its sentence | No English line of a tool in a French session |
| **UX-09** | The keyboard everywhere: Supplies and the Lab (Tab, Escape, arrows), the consent's hold with a key held, dropdown, slider and list button | `store`, `lab`, `compositor/src/consent.rs`, `sherlock-ui/src/component.rs`, `list_button.rs` | Simulator tests: every control reached by Tab, in order | Each application can be used without a pointer |
| **UX-10** | Light theme controls at 3:1: toggle, field edge, secondary border, checkbox; « Augmenter le contraste » strengthens them; the test of `theme.rs` covers non-text contrast | `sherlock-ui/src/color.rs`, `theme.rs` | The contrast test; every light capture reviewed | WCAG 1.4.11 holds in both themes |

### P1

| Lot | Scope | Files | Done when |
| --- | --- | --- | --- |
| **UX-11** | Sheets and pages in the applications, on UX-02's helpers: Evidence's five dialogs, Inquiry's palette, menu and cards, the game mode's sheets and toast (its tween replaced by `motion`), the Lab's sections. Coordinated with the lots open in Evidence, Inquiry and the Lab | `evidence`, `terminal`, `games-app`, `lab` | No dialog nor page appears at once |
| **UX-12** | Rows arrive and leave: a shared animated list (`sherlock_ui::rows`) on `LIST_SPRING`; Control Room's devices, networks and accounts, the notification center, the clipboard, the launcher's exits, conversations | `sherlock-ui`; each program | A device found slides in; a notification cleared folds |
| **UX-13** | Loading: the game mode's skeleton in `sherlock-ui`; Supplies' catalog and screenshots, Evidence's folder after 150 ms, the notification center; the spinner in the Lab; Evidence's transfer on `ui::progress_bar` | `sherlock-ui`; `store`, `evidence`, `bar`, `lab` | No blank and no bare « Chargement… » |
| **UX-14** | Closed scales: nine text sizes, a 2-4-8 spacing scale, five radii, one sidebar width, one row height; the local constants move to them; `check-tokens` refuses a new local one | `sherlock-ui/src/typography.rs`, `metrics.rs`; every crate | The counts of section « Consistency » fall under ten each |
| **UX-15** | Copy: one word per thing (the glossary grows), non-breaking spaces in every file, sentence case in English; the check reads every `.ftl` | `sherlock-ui/locales`; `sherlock-ui/tests/i18n.rs`; `docs/writing-style.md` | The check holds the rules in the thirty files |
| **UX-16** | Windows: an inactive title bar; a window switcher (Alt + Tab) with previews; a window that does not answer its ping for 5 s is dimmed and offers « Attendre » or « Forcer à quitter » | `compositor`; `sherlock-ui/src/decorations.rs` | The three are in the compositor's tests and captures |
| **UX-17** | Colors: the theme fades in every program; hovers from the palette in the consent window and the projection picker; `panels::Colors::of` by luminance; the sub-palettes' veils from the palette | `sherlock-ui`; `compositor` | Light captures of the consent and the picker show their hover |
| **UX-18** | Notifications: a toast reached with the keyboard, progress, inline reply, the application's icon in the center, a fade with the slide; the share picker remembers | `notifications`, `bar`, `portal` | A download shows its progress in its toast |
| **UX-19** | Accessibility's base: an ADR for the screen reader (AccessKit with iced, or AT-SPI beside it); a text size setting; a minimum target of 24 px | `docs/adr`; `appearance-config`; `sherlock-ui` | The ADR is decided; text size changes every program |
| **UX-20** | GTK and Qt applications: Inter, our icon theme, the accent, contrast and animation settings passed on; libadwaita's colors; Flatpak's overrides | `desktop/toolkit-theme` | The captures of `toolkit-theme` show our font and accent |

### P2

| Lot | Scope | Done when |
| --- | --- | --- |
| **UX-21** | The sound set and its setting (section « Sound ») | The five sounds play, never over a call or a game |
| **UX-22** | Micro-interactions (section of that name), the consent window's exit, the companion's arrival, the client menus' exit | Each is in a test of its values |
| **UX-23** | Materials: the three blurs of `docs/identity.md`, the active window's shadow, hairlines on the pixel, the Applications view at fractional scales | Captures at 1.25 and 1.5 show sharp edges |
| **UX-24** | Icons: one stroke, drawn chevrons | No text glyph is an icon |

### P3

| Lot | Scope | Done when |
| --- | --- | --- |
| **UX-25** | Motion with an origin: the dock, the launcher and the Applications view give the compositor the rectangle a window is started from (the protocol the genie already uses); a sheet grows from its window | A window opens from its icon and closes towards it |
| **UX-26** | The case in the bar: a small protocol on the session bus (`org.sherlockos.Activity`: a title, a progress, an action), the pill and its panel; updates, Supplies, Evidence's transfers, recordings and Inquiry's long commands use it | An update shows in the bar from its start to its restart |
| **UX-27** | The lens: `sherlock_ui::lens`, from Control Room's spotlight; Sherlock's answers and notifications can point at a setting, a file, a window | « Où est le réglage du pavé tactile ? » ends under the lens |
| **UX-28** | The action panel: one key (Super + K) lists the actions of the selected row in the launcher, Evidence, Supplies and the Lab, from each program's own menu | The same key works in four programs |
| **UX-29** | Undo instead of confirm: a toast with « Annuler » for the trash, a host or a conversation removed, a notification cleared | Three confirmations are gone |

### Asked by the owner since the plan

| Lot | Scope | Done when |
| --- | --- | --- |
| **UX-30** | The saved Wi-Fi networks apart from the others (15 December: « les wifi enregistrés gérés, ils sont pas séparés »). The bar's list: the network in use, « Réseaux connus », « Autres réseaux » by signal, « Réglages Wi-Fi… ». Control Room: the same parts in the networks around, and « Réseaux enregistrés », every saved connection whether around or not, each forgotten (confirmed), joined automatically or not, metered or not, its password shown after polkit, in the order NetworkManager tries them (`autoconnect-priority`, then the last one used) | A saved network out of reach is in « Réseaux enregistrés » and not in the networks around; tests on a stand-in for NetworkManager |
| **UX-32** | A control says that it is pressed (16 December: « quand on clic sur un bouton il faudrait un petit retour, enfoncement, ou autre »). In the kit, for every program: a sink to 0.97 and the press color in 90 ms, a quick click and the keyboard shown whole, no sink under « Réduire les animations »; hover, pressed, focused and disabled told apart in both themes | A test holds the timing, reduced motion and the states; captures of pressed controls in both themes |
| **UX-33** | What a click did is said (« on sait pas si c'est bien copié quand on clique sur copier »). « Copier » becomes « Copié » with a check for 1.5 s, then goes back: a kit component, used wherever something is copied (Inquiry, Evidence, the screenshot tool, Control Room, the Lab, Sherlock's answers, the clipboard); an inline check or a toast for what has no visible result | Every copy action found by `git grep` uses the component; tests of its timing and of reduced motion |

### Order

UX-01 and UX-02 first: the password of an update is what the owner named, and every later lot
builds on the motion helpers and on the sheet. Then UX-03 (the setting that does nothing), UX-04
to UX-07 (the other questions, on the sheet of UX-01), UX-08 to UX-10. P1 follows in the order of
the table; UX-11 waits for the lots open in Evidence, Inquiry and the Lab.
