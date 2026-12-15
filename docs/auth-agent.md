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

## A connection's password (lot UX-05)

The same program is NetworkManager's secret agent for the session
(`system_services::network_agent`, registered as `org.sherlockos.auth`). Until this lot the
session had none: a VPN, a wired 802.1X network or a mobile connection whose secret is not
saved had nobody to ask, and the connection failed without a word.

![A VPN's password, refused once](../desktop/visual-check/references/auth-sheet-network-dark.png)

The question is one of the sheet, in its own words: the title « Mot de passe du VPN », a
sentence that names the connection, the button « Se connecter », and « Le mot de passe a
été refusé. Réessaie. » when NetworkManager asks again because the one given was refused. A
secret that is not the usual password is named as its plugin names it (the connection's name,
then « demande : otp »), or by what the plugin says itself (`x-vpn-message`). Several
secrets are asked one after the other, four at most. « Détails » shows the connection's name
and the secret's key, nothing else. The padlock stands alone: no application is named.

Nothing is kept by the agent: what is typed goes to NetworkManager, which saves it with the
connection when the connection says so, and asks again at the next connection otherwise.

What the agent never does:

| Never | Why |
| --- | --- |
| Answer a caller that is not NetworkManager (the unique name that owns `org.freedesktop.NetworkManager` now) | Any program of the system bus could otherwise make the sheet ask a password |
| Ask when NetworkManager does not allow it (`ALLOW_INTERACTION` unset) | It only looks for a secret kept, and there is none |
| Ask when nobody asked to connect (`USER_REQUESTED` unset) | A sheet that takes the keyboard never comes by itself; what NetworkManager tries alone fails as before |
| Ask a Wi-Fi network's secret, personal or enterprise | The bar, Control Room and Games ask it where the network is chosen and ask it again there when it is refused (`docs/bar.md`); the agent answers that it has none, which is what NetworkManager got before the lot, and those panels go on unchanged |
| Ask a setting it has no question for (WireGuard's keys, more than four secrets at once) | Answered as without an agent |

When the agent cannot register (no NetworkManager, or its refusal), nothing of it stays on the
bus and the program goes on with polkit's questions alone: the session is as before the lot.
It registers again when NetworkManager starts again.

What is left: no VPN plugin is installed by default and no panel lists the VPNs, so the
question comes today from `nmcli connection up` or from another program that asks
NetworkManager to connect; a plugin that needs its own dialog (OpenConnect's web login) is not
served; and a saved Wi-Fi network whose password changed still fails when NetworkManager tries
alone, until it is chosen in the bar (lot UX-05b).

## Its memory closed (lot Q-293, ADR 0023)

Every password of polkit and of NetworkManager passes through this program, so no other process
of the user may trace it, open its `/proc/<pid>/mem`, nor use `process_vm_readv` on it,
whatever `kernel.yama.ptrace_scope` says (SherlockOS leaves it at 0, for Wine and Proton).
Packaged, its file is mode 0711, not readable by the user: the kernel makes the process not
dumpable from its `execve` on. `main` calls `system_services::private_memory::keep` before
anything is asked (`PR_SET_DUMPABLE` and `RLIMIT_CORE` at 0, for a build by hand); if that
fails, or a process traced it before, the sheet does not start, and the session starts it
again.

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
- `system-services/tests/network_agent.rs`: NetworkManager's agent against a stand-in for
  NetworkManager on a private bus: it registers under its name; a request becomes a question
  and its answer goes back under its setting, a VPN's in its own dictionary; « another one »
  is said; nothing is asked without leave, without a user's request, for a Wi-Fi network nor
  for another program of the bus; « Annuler » and a request taken back give no secret;
  without NetworkManager or refused by it, nothing is left on the bus; NetworkManager started
  again is registered with again. In `auth-agent/tests/sheet.rs`: the question's words, its
  button and its details, and the capture `auth-sheet-network-dark`.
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
