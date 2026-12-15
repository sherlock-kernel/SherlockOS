# The password sheet

Lot UX-01. The desktop session's polkit agent: what asks for the password when an action needs
one (an update, a system setting, a disk to unlock, `pkexec`). It replaces KDE's dialog, which
had neither our glass nor our type, named the action by its identifier, and knew nothing of the
application that asked. Program: `sherlockos-auth` (crate `desktop/auth-agent`), started with
the session and started again when it stops. The game mode keeps its own agent, the Games
interface (lot J-60, `docs/games.md`); both stand on the same code,
`system_services::agent`.

## What it shows

A sheet of glass in the middle of the screen, over a veil that dims everything else: a surface
of the layer `overlay` that covers the screen and takes the keyboard, so that nothing else can
be typed in or clicked while it is there (namespace `sherlockos-auth`). On a surface without
alpha (software rendering) the veil is the plain colour of the desktop.

![In the dark theme](../desktop/visual-check/references/auth-sheet-dark.png)
![A wrong password, the details open](../desktop/visual-check/references/auth-sheet-wrong-dark.png)
![A fingerprint reader, in the light theme](../desktop/visual-check/references/auth-sheet-fingerprint-light.png)

From top to bottom:

- **Who asks.** The icon of the application that asked, with a small padlock; a padlock alone
  when it is not known. The application is found from the process polkit names
  (`polkit.subject-pid`, else `polkit.caller-pid`) and up to six of its parents, by the same
  rules as the dock's icons (`mime_apps::identity::owner`): its Flatpak or its sandbox, its
  desktop entry, its program. Never the process 1, never a guess.
- **What is asked**, in one plain sentence of the session's language, as the title:
  « Changer les réglages des mises à jour automatiques », « Redémarrer le service cups »,
  « Déverrouiller un disque chiffré ». The sentences are the kit's (`sherlock_ui::auth`): one per
  action of ours, one per family of the actions a desktop meets (systemd, UDisks, NetworkManager,
  the accounts, the time, logind, Flatpak, PackageKit, fwupd, Thunderbolt, the printers, the
  fingerprints). An action without a sentence shows « Mot de passe demandé ».
- **Why**: « Control Room a besoin de ton mot de passe. », or « Ton mot de passe est nécessaire
  pour continuer. » when the application is not known. « Pour le compte : … » only when the
  password asked is another account's (an administrator's, for a standard account).
- **The field**, focused, with the eye that shows what is typed.
- **One line under it**: the fingerprint reader (« Ou pose ton doigt sur le lecteur
  d'empreintes. »), a wrong password (« Mot de passe incorrect. Réessaie. »), « Vérification… »,
  « Autorisé. », or what PAM says.
- **« Détails »**, closed at first: the action's identifier, the command or the service polkit
  gives (`program`, `command_line`, `unit`, `verb`, nothing else; hidden characters dropped,
  200 characters at most) and polkit's own message.
- **« Annuler »** and **« Autoriser »**.

## The keyboard

Enter sends, Escape cancels, Tab and Shift+Tab go through the field, the eye, « Détails » and
the buttons. The pointer does the same.

## The fingerprint reader

Nothing is asked of fprintd: polkit's helper runs the PAM stack of the system, and where
`pam_fprintd` is in it, PAM says to place a finger before it asks for any password. The sheet
then says so, keeps the field ready, and a finger recognised ends the question without a
password. A finger not recognised, or the reader's time passed, is said, and the password is
typed as usual. A system without a reader never shows the line.

This needs the conversation with the helper to stay open while it speaks
(`system_services::conversation`): its lines are read as they come (`PAM_TEXT_INFO`,
`PAM_ERROR_MSG`, `PAM_PROMPT_ECHO_OFF`, `SUCCESS`, `FAILURE`), and the password is sent only
when it asks. `agent::serve_conversing` is that agent; `agent::serve`, the game mode's, still
takes the password first.

## Motion

- The sheet comes on the spring of the panels, from 96 % of its size, the veil fading in with
  it; it leaves faster than it came.
- A wrong password shakes the field, empties it and gives it the focus back: three tries at
  most (`agent::TRIES`), as polkit's own agents.
- A password taken shows « Autorisé. » for a third of a second before the sheet leaves.
- Under « Réduire les animations » nothing moves: the sheet is there at once, goes at once,
  the field does not shake (the line under it says the same).

## One question at a time

A second question waits for the first to be over, then takes its place in the same sheet.
polkit taking a question back (the application gave up, or its time passed) closes it. The
password is never checked nor kept by the sheet: it goes to polkit's helper
(`/run/polkit/agent-helper.socket`, else `polkit-agent-helper-1`), and the memory that held it
is wiped (`secret::Secret`).

## In the session

`sherlockos-session` starts `sherlockos-auth`, next to it, before any other agent installed
(`SHERLOCKOS_POLKIT_AGENTS` still replaces the list). The agent registers with polkit for its
logind session (`XDG_SESSION_ID`). When it cannot be the session's agent (no session, no polkit,
another agent there already, or a compositor without layer-shell), it says why in the log and
ends with the status 3; the session stops starting it again after five times in a minute.

`sherlockos-shell` installs it and depends on `polkit`. `sherlockos-base` no longer depends on
`polkit-kde-agent`; the migration `0015-polkit-agent` removes it from a system installed
before, only when pacman lists it as a dependency nothing requires any more and
`sherlockos-auth` is installed (`docs/updates.md`).

## Tests

- `auth-agent/tests/sheet.rs`: the surface, a password typed and sent, a wrong one (said,
  shaken, asked again), Escape, a question taken back, « Autorisé. » then the sheet leaving,
  reduced motion, the fingerprint reader and its failure, a second question waiting, the
  sentences and the details, the application found through a stand-in for `/proc`, and the
  captures `auth-sheet-*` (dark, light, English, a wrong password with the details, the
  fingerprint reader, a surface without alpha).
- `system-services/tests/agent.rs`: the agent against a stand-in for polkit on a private bus
  and a stand-in for the helper: what PAM says reaches the interface, the password is sent when
  asked, a finger alone is enough, a cancelled conversation stops its helper.
- `system-services` (`conversation`): the helper's lines, their escapes, the fingerprint
  messages.
- `auth-agent/tests/end_to_end.rs`: from end to end without a screen: the real program's
  code in front of the compositor, polkit and its helper stood in for. The agent registers, the
  surface comes for a question and goes when a finger answers it, comes again and goes when
  polkit takes the question back.
- `compositor/tests/session.rs`: the session starts `sherlockos-auth` before any other agent.
- `distro/update/tests/test-migration-polkit-agent.sh`: the migration.

**Not verified on a real screen**: the sheet in a real session in front of the real polkit
(`pkexec true`, an update from Control Room, a disk unlocked from Evidence), PAM's own lines
with a real fingerprint reader, and the look of the veil over real windows on each graphics
card. The first thing to try after installing: `pkexec true` in Inquiry.
