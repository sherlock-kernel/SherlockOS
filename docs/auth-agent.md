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

## A device that asks to pair (lot UX-06)

The same program is BlueZ's default agent for the session
(`system_services::bluetooth_agent`, served at `/org/sherlockos/auth/bluetooth`, capability
`KeyboardDisplay`). The bar serves an agent of its own for each pairing it starts, and for
nothing else: a pairing started by the device (a keyboard that asks to pair, a phone that
sends its code) and a service of a paired device that asks to connect had nobody to ask, and
BlueZ refused them.

![A device that asks to pair, its code to check](../desktop/visual-check/references/auth-sheet-bluetooth-dark.png)
![A code the device asks for, in the light theme](../desktop/visual-check/references/auth-sheet-bluetooth-code-light.png)

No password is typed. The sheet shows the Bluetooth rune, the name the device gives itself
(on one line, without hidden characters, bounded; its address is under « Détails »), and:

| BlueZ asks | The sheet shows | Buttons |
| --- | --- | --- |
| `RequestConfirmation` | The code both sides show, in two halves | « Refuser », « Confirmer » |
| `RequestPasskey`, `RequestPinCode` | A code drawn here (`/dev/urandom`), to type on the device | « Refuser », « Confirmer » |
| `DisplayPasskey`, `DisplayPinCode` | The code the device asks to be typed on it | « Fermer » alone |
| `AuthorizeService`, for a paired device | What the service is for (sound, keyboard or mouse, files, a shared connection, contacts and messages), its UUID under « Détails » | « Refuser », « Autoriser » |

Under the code, « N'accepte que si cette demande vient de toi. »: the question comes without
having been asked for. So:

- **Only a click accepts**, and not at once: « Confirmer » comes alive 0.6 s after the
  question shows (`bluetooth::ARMING`, the consent window's delay), so that a click meant for
  what was under the sheet accepts nothing. There is no field, so Enter alone does nothing;
  Escape refuses.
- **A pairing without a code is refused, always** (`RequestAuthorization`): there is nothing
  the user could check, and the bar's agent refuses it too.
- **A service of a device that is not paired is refused** without a question, as before.
- **A device refused is refused for a minute** without a question (`REFUSED_FOR`): one that
  insists cannot hold the screen.
- **A caller that is not BlueZ is rejected** (the unique name that owns `org.bluez` now).
- A question waits behind the one shown, like any other, and BlueZ's `Cancel` (the device
  gave up, its time passed) closes it.

A device accepted is trusted once BlueZ says it is paired, as the bar does for the devices it
pairs: its services then connect without a question each. A service allowed for a paired
device that is not trusted is allowed that time only. A code shown leaves when the device is
paired, when BlueZ cancels, at « Fermer », or after a minute.

The pairings the bar, Control Room and Games start are unchanged: BlueZ asks the agent of the
program that called `Pair` before the default one, and theirs still answers in their panel.

When the agent cannot register (BlueZ refuses it, or refuses to make it the default one),
nothing of it stays on the bus: BlueZ is as without a default agent. BlueZ that starts after
the session, or again, is registered with then.

## The keyring's password, and GnuPG's (lot UX-04)

`gnome-keyring-daemon` asks for the password of a keyring that did not open with the session,
for the password of a new one, and for a yes or a no, through gcr's prompter: the name
`org.gnome.keyring.SystemPrompter` on the session bus, which the bus gave to `gcr-prompter`,
GNOME's dialog. GnuPG's `pinentry` asks the same way (`/usr/bin/pinentry` picks
`pinentry-gnome3` in this session, which draws nothing itself and calls the prompter), and so
does anything else built on gcr. `sherlockos-auth` now serves that name
(`system_services::prompter`), and the question shows on the sheet.

![The keyring's password, refused once](../desktop/visual-check/references/auth-sheet-keyring-dark.png)
![A new keyring's password](../desktop/visual-check/references/auth-sheet-keyring-new-light.png)

- **The words are the caller's**: its message as the title, its description under it, its
  labels on the buttons (« Déverrouiller »), in the session's language already. Each is
  cleaned (no hidden character, no mnemonic mark) and bounded. What it leaves empty is ours
  (« Mot de passe demandé », « Continuer »). Anyone on the session bus may call the
  prompter, as with gcr's own: the details name the program that asks, by the name of its
  executable read from the kernel.
- **A password**: the field, and the caller's box when it has one (« Déverrouiller ce
  trousseau à chaque connexion »), a switch whose state goes back with the answer.
- **A password refused** is the same question again (one prompt keeps one place on the sheet):
  the field empties and shakes, and the line under it says why in the caller's words.
- **A new password** is typed twice; « Continuer » sends it once the two are the same, and
  the line says so while they differ. An empty one is an answer: the keyring then asks whether
  to store without encryption.
- **A yes or a no** has no field, and a click accepts it 0.6 s after it shows at the earliest.
- **The sheet leaves without « Autorisé »** when the prompt stops: nobody knows here whether
  the password was right, the caller does.

The password goes back under gcr's secret exchange (`system_services::secret_exchange`,
`sx-aes-1`): a Diffie-Hellman agreement on IKE's 1536-bit group, HKDF with SHA-256, AES-128 in
CBC, so that it never crosses the bus in clear. The arithmetic and the ciphers are RustCrypto's
crates. One detail is gcr's own: the shared value is hashed as its number is written, without
the zero byte it starts with one time in 256; padded, as other protocols do, gcr reads nothing
that time. It was found by sending thousands of passphrases through the real clients.

One prompt shows at a time, the others wait for their turn (16 at most); a program that leaves
the bus frees its turn and takes its question off the sheet. A prompt that stops is told
`PromptDone` before its `StopPrompting` is answered, without waiting for a reply, as gcr's own
prompter tells it: a program lets go of its connection once answered, and told after, the
message reached GLib in the middle of that. One time in some thousands the program's next
prompt then never began (found with a `Gcr.SystemPrompt` opened 4000 times in a row).

**Nothing changes when the sheet is not there.** The name is asked for without taking it from
a prompter already running, and `gcr-prompter` stays installed with its service file: before
`sherlockos-auth` runs, in the game mode (where Games is the agent) or if it stops, the bus
starts GNOME's dialog as before. A session without a session bus serves no prompter.

Not in this lot: the keyring opening with the session, which changes greetd's PAM service
and is lot UX-04b. Where the keyring does not open at the login, its password is asked at the
first secret of the session, now by the sheet.

## Its memory closed (lot Q-293, ADR 0023)

Every password of polkit, of NetworkManager and of the keyring (lot UX-04) passes through this program, so no other process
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

- `system-services/src/secret_exchange.rs`: two sides agree and the secret crosses sealed, a
  fresh IV each time; nothing is sealed before the key; a public value that gives the key away
  (0, 1, the prime less one) is refused; the key and the sealing are those computed by Python
  and OpenSSL for the same values, on a shared value that starts with a zero byte.
- `system-services/tests/prompter.rs`: the prompter on a private session bus with a stand-in
  for the keyring: a password goes back sealed with the box as ticked, never in clear; asked
  again it is the same question; a new password and a yes are their own questions; one prompt
  at a time, and a program that leaves frees the turn; what is not a prompt's turn is refused;
  a prompter already there keeps the name until it leaves. And gcr's own side, where it is
  installed: the real `pinentry-gnome3` (gcr 3) and a `Gcr.SystemPrompt` of gcr 4 opened from
  Python each give back what was typed. `PROMPTER_PINENTRY_TIMES=3000` repeats them that many
  times, which is how the zero byte was found, and the order of `PromptDone` (told before
  the stop is answered: a test reads the order of the two messages on the bus).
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
- `system-services/tests/bluetooth_agent.rs`: the Bluetooth agent against a stand-in for BlueZ
  on a private bus, with fictitious devices: it is registered as the default agent; a code to
  confirm, to type or shown is a question and its answer goes back; the device accepted is
  trusted once paired, not before; a pairing without a code, a service of a device that is
  not paired, a service that is not a UUID, another program of the bus and a device refused a
  moment ago get no question; `Cancel` takes the question back; refused by BlueZ, nothing is
  left on the bus; BlueZ that starts later or again is registered with. In
  `auth-agent/tests/sheet.rs`: the code, the words, the delay before a click accepts, the
  services' sentences, and the captures `auth-sheet-bluetooth-*`.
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
