# Sherlock's application

`desktop/sherlock-app` is Sherlock's application (ADR 0058): the conversations with Sherlock in
a window of their own, kept by the conversations' service of the session
(`docs/sherlock-conversations.md`). It comes in several lots: A-28d1a lays the conversation as
the window will show it, and the application's sizes, styles and texts; A-28d1b its state on
the service, and one application at a time; A-28d1c its window; A-28d2 formats Sherlock's words; A-28d3 searches the list, renames and deletes; A-28e shows the plan as on the Sherlock board; A-28f attaches files; A-28g its projects; the search, the plan,
attached files, projects and the hand-over from the launcher follow.

## The window (lot A-28d1c)

An `xdg_toplevel` window made by `iced_exwlshell`, as Control Room's (ADR 0029), app id
`sherlock-app`, 1100 by 720 at first. It draws its own title bar: Sherlock's icon, « Sherlock »,
the title of the conversation open, the three window buttons; a drag moves it, a double click
maximizes it. Its desktop entry, `sherlock-app.desktop` (lot E-20d), names its icon after it,
`sherlock-app`: the author's tile in SherlockOS's icon theme, Sherlock's drawing in hicolor. It
runs `sherlock-app --attach %f`: a file opened with Sherlock is attached to the next request,
and from the menu, without a file, the window shows itself. `sherlockos-shell` links
`/usr/bin/sherlock-app` to the program, as Evidence, so that the entry finds it (Q-105).

**In the session** (lot A-28h): the package `sherlockos-shell` ships `sherlock-app` and
`sherlock-conversations` in `/usr/lib/sherlockos`; `sherlockos-session` starts
`sherlock-conversations --serve` beside the watchers, started again if it stops. A click on
Sherlock in the dock opens the application, whose windows give his icon its dot
(`docs/dock.md`).

| Part | What it shows |
| --- | --- |
| The list, on the left (260) | « Nouvelle conversation » in green, the search, « Projets » (each with how many conversations it holds), then the conversations, the most recent first under their day (« Aujourd'hui », « Hier », « Cette semaine », « Plus tôt »; not while a search ranks them). Each row has its title, semibold when open on the green of the entry open, and a quiet second line: the line a search found, else its time today or yesterday and « Depuis le lanceur » when it came from there (lot A-39). Hover and press fade in, as in every navigation; a hairline parts the list from the conversation (lot A-31c). Empty: « Aucune conversation. Écris à Sherlock pour en commencer une. » |
| The conversation, on the right | Its header: the title in Space Grotesk, its project or « Depuis le lanceur » under it, then its place, « Journal », the star that pins it and the bin (lot A-37), over a hairline; a click on the title renames it. The requests in a soft accent bubble on the right (a request holding a code fence, such as Inquiry's, shows it as a code block with « Copier »); under each, Sherlock's mark (his logo and name), the stream of his steps, his texts, the answer, or why there is none. 760 wide at most, centered, scrolled to its end |
| Nothing open | His head, « Demande à Sherlock » and its line, four requests to start from, the keys (lot A-38) |
| The field, at the bottom | « Ta demande », several lines (lot A-34); « Entrée » or « Envoyer » sends it, in the conversation open or in a new one made for it, « Maj + Entrée » goes to the line. While a request runs, « Arrêter » takes the place of « Envoyer » and the field stays writable |

- **The words as they are written**: the `delta` events of a request (lot A-28c) show at the end
  of the conversation while a text is written; the text takes their place once it ends.
  « Sherlock réfléchit… », with a spinner, shows while a request runs and nothing is being
  written nor any step running.
- **The answer once**: Claude Code gives its last texts, then the same words as the answer;
  the texts the answer repeats go (as lot Q-112 does in the launcher).
- **« Arrêter »** asks the service to stop the request: its whole process group goes, and the
  conversation says « Arrêté. ». A request the service lost (the session restarted) says
  « Interrompu avant la fin. ».
- **What went wrong** shows under the field: the service not found, three requests already
  running, a conversation too long, or written by a newer version.
- Ctrl + N opens a new conversation; the other keys are in « Summoning and the window ».

The consent window stays the compositor's: the application only shows what the broker decided,
it never answers a consent.

## Diffs on the cards (lot SH-07)

`docs/design/sherlock-v2.md`, gap 5. A file Sherlock creates or writes gives back its changes as
a unified diff (`docs/sherlockd.md`, files server); its card, opened, shows 60 lines of it at
most (`cards::MAX_DIFF_LINES`), the lines added in green, those taken off in salmon, the « @@ »
that place them quiet (`cards::kinds`). An output that is not a diff keeps its lines plain, its
« - » too. The same cards in Inquiry's and Evidence's panels show it the same way.

## Mentions with « @ » (lot SH-06b)

`docs/design/sherlock-v2.md`, gap 6. A word of the field that starts with « @ » (at the start
of a line or after a space, so never an address) names a path under the conversation's folder:
its project's, else the home folder, as « Joindre des fichiers » (`App::base_folder`). A list in
the composer offers 8 entries at most of the folder named up to the last « / », those whose name
starts with what follows first, then those that contain it, folders first, hidden ones only
after a « . » (`src/mention.rs`). Up and Down move in it, « Entrée » or « Tab » or a click
picks, « Échap » closes it. A folder picked is written with its « / » and its entries offered;
a file picked is written after « @ » and attached to the request, under the attached files'
rules (`docs/sherlockd.md`). A path that climbs (« .. ») or starts at the root offers nothing.

## Projects as cards (lot SH-08b)

`docs/design/sherlock-v2.md`. « Projets », in the list, opens the projects as a grid of cards in
place of the conversation: each its name, its folder (`~` for the home folder, « Sans dossier »
without one), how many conversations it holds and the day of the last (« 2 conversations · Hier »);
a click chooses it as the list does. « Nouveau projet » is the last card. « Échap », Ctrl + N or
the settings close the grid.

## Before the first request (lot SH-08c)

`docs/design/sherlock-v2.md`, settings and setup. At the start, and on « Vérifier à nouveau »,
the window runs `claude auth status` as `sherlockd` does before a request: its exit code alone
(0 logged in, 1 not), its output, which names the account, never read, no key in its environment,
10 s at most (`src/setup.rs`); the program missing is Claude Code not installed. Missing or not
logged in, the welcome is three steps in place of the suggestions: « Claude Code installé »,
« Connecté à ton compte », « Sherlock prêt », a check on each step done and its button on the first
left: « Installer Claude Code » opens the installation page, « Me connecter » a terminal running
`claude`, where the user logs in with `/login`. Sherlock never logs in in their place. Anything
else said by the check leaves the welcome as usual; a failure of a request still says what to do
(lot A-38).

## « Agir » or « Expliquer » (lot SH-06a)

`docs/design/sherlock-v2.md`, gap 6. Two chips in the composer's row, beside the model: « Agir »
(the default) and « Expliquer ». Ctrl + Maj + E swaps them. In « Expliquer », a line under the
card says that Sherlock reads and explains without changing anything, and each request goes
with `"mode": "explain"` (`Client::ask_in`): the conversations service keeps it with the
request and gives it to `sherlockd`, whose broker then runs only the reads (`docs/sherlockd.md`,
consent). Nothing in the application decides it: the chips only choose what is asked.

## Tool calls as cards (lot SH-05)

`docs/design/sherlock-v2.md`, gaps 4 and 5.

- **Cards.** `sherlock_ui::sherlock::cards` turns the calls of a request into cards: the calls of
  one tool that follow each other are one card (« Je lis ~/a.txt et 2 autres »), with the state's
  mark, its word (« Refusé », « Échec »…), its duration once every call ended (« 3 s »,
  « 2 min 5 s », from the events' times) and a chevron. A click opens it: each call's sentence,
  and the start of what it gave back in the code font, 12 lines at most.
- **What came back.** `sherlockd` adds to a call's end (`state` done or failed) an `output`: the
  first 2 Kio of the tool's result, each line with what looks like a secret masked
  (`own_server::masked`). It is for the user's eyes: the model already had the whole result, and
  it is stored with the conversation like the rest of its events.
- **The consent.** A call that waits for the consent is a card of its own, amber, that says the
  question is in the system's window. It has no button: the consent window stays the
  compositor's (ADR 0031).
- **The plan** shows above the cards on one line, « Plan · 1 sur 3 », which opens the context
  panel and its checklist (lot SH-02).
- The launcher keeps its stream of lines (lot A-31).
- Tests: the cards' tests in `sherlock-ui`, the output's test in `sherlockd`,
  `the_calls_are_cards_opened_by_a_click`; capture `sherlock-app-cards`.

## Messages (lot SH-04)

`docs/design/sherlock-v2.md`, gap 3.

- **No header per answer.** Sherlock's mark and name no longer stand above each answer: his words
  follow the request, as in the assistants people know. His head stays on the welcome and beside
  « Sherlock réfléchit… ».
- **Code in colour.** `sherlock_ui::sherlock::highlight`, our own small highlighter (no grammar
  engine): keywords, strings, comments and numbers for shell, Rust, Python, JavaScript and
  TypeScript, C and C++, JSON, TOML and INI, YAML; a diff's added, removed and hunk lines. An
  unknown language stays plain; past 400 lines, the rest of a block is plain. The colours are the
  theme's (`markdown::role_color`), in both themes.
- **« Insérer ».** A code block's header holds its language, then « Insérer » and « Copier ».
  « Insérer » puts the code at the end of the composer's field and focuses it: nothing is sent or
  run. The launcher has no field for it and shows « Copier » only (`Actions::insert` is `None`
  there).
- **Still writing.** While the words come, a dot in the accent stands under them.
- Tests: the highlighter's tests in `sherlock-ui`, `a_code_block_is_inserted_in_the_field`;
  capture `sherlock-app-code`.

## The composer and the welcome (lot SH-03)

`docs/design/sherlock-v2.md`, gaps 2 and 6.

- **The composer is a card.** The files attached on top (lot A-28f), the field (two lines at rest,
  then as high as the words up to 240 px, scrolled beyond), and under it one row: « + » (« Joindre
  des fichiers », Ctrl + O) opens the system's file chooser through the portal
  (`org.freedesktop.portal.FileChooser`, `chooser.rs`, several files at once, from the project's
  folder or home); the model, a quiet dropdown (lot A-28d1b's choice, moved out of the header);
  the keys' hint « Entrée pour envoyer, Maj + Entrée pour aller à la ligne » when the window is wider
  than 860 px; then send, or stop while Sherlock works. The notice (a file refused, no chooser)
  is under the card.
- **The welcome** (no conversation open) is centred: Sherlock's head at 44 px, « Que puis-je
  faire pour toi ? », the same composer card, then four suggestions in two columns, each a card
  with its icon, its title and a line that comes from the machine (`welcome.rs`): the space left
  on the home's disk (« 12,4 Go libres »), the Wi-Fi when the machine has a wireless card
  (otherwise « Pourquoi mon ordinateur est lent ? »), installing an application, the last error.
  A click puts its request in the field, sent by nobody but the user. The machine is read once,
  off the window's thread, when the window opens.
- Tests: the welcome's test (its title, the free space, the Wi-Fi card),
  `the_composer_attaches_files_and_chooses_the_model`; captures `sherlock-app-welcome`,
  `sherlock-app-composer`.

## Three zones (lot SH-02)

The owner, after A-50 to A-53: « les interfaces Sherlock … sont éclatées au sol. Sherlock doit
plus ressembler à Codex, Claude Desktop ». `docs/design/sherlock-v2.md` compares the window with
those and draws the target; this lot lays it out.

- **The list runs the window's whole height.** Its top row is the window's: the button that
  folds it (« Masquer les conversations », Ctrl + B), Sherlock's badge and name; a drag there
  moves the window. Its sections (« Conversations » or the project's name, « Projets », the days)
  are in sentence case, semibold, quiet: no more capitals. Folded on a wide window, the header
  shows « Afficher les conversations » and « Nouvelle conversation »; under 860 px it lies over
  the conversation as before (lot A-36), and Ctrl + B shows it there too.
- **The header is the title bar.** One row of 52 px: the title of the conversation open,
  semibold at 14.5 px, and where it is after a dot (its project, « Depuis le lanceur »), a click
  renaming it (lot A-37); then the context panel's button, the star and the bin, then the
  window's buttons. A drag moves the window, a double click maximizes it. The project's dropdown
  left the header for the panel.
- **The column** is 720 px wide at most, centred, and the composer has the same width, so that
  the words and the field line up.
- **The context panel** (300 px; the header's button or Ctrl + Maj + P): « Contexte » and its
  close button, then « Projet » (the dropdown that moves the conversation, and « Depuis le
  lanceur »), « Plan » (the steps of the last plan as a checklist, each in the state of the call
  that took it, « 1 sur 3 »), « Fichiers joints » (each by its name, its folder under it), and
  « Journal » (lot A-28e, which took the conversation's place before: the same filters and lines,
  a line on two rows at most). It stands beside the conversation while the column keeps 520 px
  (`MIN_COLUMN`), else it lies over it on a veil, and « Échap » or a click on the veil closes it
  (`App::panel_place`).
- Tests: `the_list_folds_and_the_context_panel_shows_the_plan` (the keys, the fold, the panel's
  sections, its place), the keys' test (« Échap » closes the panel when it lies over the
  conversation); capture `sherlock-app-panel`.

## A new look (lot A-50)

The owner found the window plain. The first of four lots (A-50 to A-53, `ROADMAP.md`):

- **The theme of the session.** The window reads the appearance file before its first frame
  (`appearance_config::theme_now`), then follows it (`shell::appearance`, on
  `appearance_config::follow_themes`): light, dark or automatic, a change faded in
  (`color::ThemeFade`), as every application. « Réduire les animations », « Réduire la
  transparence » and « Augmenter le contraste » are applied as the file changes them. It was
  always dark.
- **The field's button** is round, in the accent: an arrow « Envoyer », a square « Arrêter »
  while a request runs; their words are their tooltips (`sherlock_app::send_button`).
- **Under an answer**, icons: two sheets « Copier la réponse », the round arrow « Réessayer »
  (`view::answer_actions_of`). The journal is an icon beside the star and the bin.
- **« Nouvelle conversation »** is a quiet row with its pen at the top of the list: the green
  is the send's. A request's bubble has no edge.
- **A conversation opened** rises into place as a page of an application
  (`motion::Appear::PAGE`), at once under « Réduire les animations ».
- Tests: `the_window_follows_the_appearance_file` (the first theme at once, the next faded);
  the tests that found « Réessayer », « Arrêter » or « Envoyer » read them from
  `App::last_answer_actions` and `App::composer_action`.

**The steps fold** (lot A-51). Once a request ended, its stream of steps (more than one, none
running nor waiting) folds into one line: a green check when each was done, a salmon cross
when one was refused or failed, a grey one when the request stopped first; « 3 étapes »; a
chevron. A click opens it (`Message::Fold`, kept in `Thread::unfolded`), another folds it.
While Sherlock works each step shows, and a call waiting for the consent stays the amber line
in place: the consent itself is the compositor's window, which the application never answers.
Inquiry's panel shows the steps unfolded. Test `the_steps_fold_once_the_request_ended`,
capture `sherlock-app-steps-folded`.

**The list's rows** (lot A-52). Under the pointer, or held open by a right click, a row shows
its actions beside it: the star that pins it or unpins it, the pen that renames it, the bin that
deletes it (`view::row_actions`, `Message::Row`). Renaming and deleting open the conversation and
ask in its header, as before; « Échap » closes the actions held open first. A search tells the
words it found apart, in the accent and semibold, in a row's title and in its line, compared as
the service compares them, without case nor accents (`view::highlights`, on
`sherlock_conversations::fold`). Tests `a_row_s_actions_show_on_hover_and_act_on_its_conversation`
and `the_words_found_are_told_apart`; capture `sherlock-app-row-actions`.

**Sherlock's settings** (lot A-53). « Réglages », at the foot of the list, shows them in place
of the conversation (« Échap » closes them): the model of Claude Code, « Par défaut » (its own
choice), « Opus », « Sonnet » or « Haiku », each with what it is for. The choice is written at
once as the `model` line of `<config dir>/sherlock.conf`, the rest of the file as Control Room
wrote it (`desktop_config::sherlock::Model`); `sherlockd` reads it at each request and hands
Claude Code `--model=<alias>` (`docs/sherlockd.md`), so it counts from the next one. « Ouvrir
dans Control Room » opens Sherlock's page for the rest (alerts, presences, memory, MCP
servers). Test `the_model_chosen_in_the_settings_is_written_in_sherlock_s_file`; capture
`sherlock-app-settings`.

The settings in sections (lot SH-08a, `docs/design/sherlock-v2.md`): « Modèle » as above;
« Serveurs MCP », the user's servers by name with their state (« Activé », « Désactivé », « Par
adresse, pas démarré »), read from `$XDG_CONFIG_HOME/sherlock/mcp.json` each time the settings
open (`src/servers.rs`, read only: Control Room keeps them, its button beside them);
« Autorisations », what runs without asking (the reads), what waits for the consent window of the
system (every change, never asked in this window; the mode « Expliquer » only reads) and where
« Toujours autoriser » is taken back; « À propos », the version and that Sherlock answers with
Claude Code logged in to the user's account.

## The conversation view (lot A-34)

The audit of lot A-33 (`docs/design/sherlock-audit.md`) ranked the locked field first. Now:

- **The field takes several lines and stays writable while Sherlock answers.** It is a text
  editor in the composer's card, without a box of its own: « Entrée » sends, « Maj + Entrée » goes to the
  line, it grows up to 168 px then scrolls. While a request runs only sending waits: the next
  question can be written, and « Arrêter » stays beside it. The field empties of the request
  accepted only if it still holds it: what was written meanwhile is never lost.
- **Under each answer**, quiet buttons: « Copier la réponse » (his texts, one paragraph each,
  never his steps; `Thread::answer_after`; its two sheets turn into a check for a moment once
  pressed, as a code block's « Copier » says « Copié », and Ctrl + Maj + C is said by a pill
  at the bottom of the window: lot UX-33, `sherlock_ui::confirm`), and under the last one, once it ended or failed,
  « Réessayer », which sends the last request again with the conversation's files.
- **His mark** is his head, as in the launcher, not the colour logo that read as a spinner.
- **A code block** has a header: its language (« Code » without one) and « Copier »; no empty
  band above the code. Headings in his words stay a step above the text (19, 17, 15.5 px; in
  the launcher 1.2, 1.1 and 1 times its size), never as large as the window's titles.
- **Attached files** sit in the composer's card, above the field; the composer is lifted as a
  card in a window, not as a menu.
- Inquiry's panel draws the same conversation without the buttons under the answers
  (`view::thread`); the application uses `view::thread_with`.

## Summoning and the window (lot A-36)

- **The field has the keyboard** when the window opens, when it is shown again (a second
  start hands it `show`), on « Nouvelle conversation » and on each conversation chosen.
- **Keys**: Ctrl + N a new conversation; Ctrl + K or Ctrl + F the search of the list; Ctrl + L
  the field; Ctrl + Maj + C copies the last answer; « Échap » closes one thing at a time, the one
  over the others first (the new name, the question of a deletion, the journal, the list on a
  narrow window), then stops the request running. Ctrl + C stays the field's.
- **A narrow window** (under 860 wide, `sherlock_app::FOLD_WIDTH`) folds the list away: a
  button at the left of the title bar (« Afficher les conversations ») shows it over the
  conversation, on a veil whose click closes it; a conversation chosen closes it too. The
  project's dropdown leaves the header there. The window learns its size from iced's resize
  events.

## Wording (lot A-39)

- A request stopped says who stopped it: « Tu as arrêté Sherlock avant la fin de sa réponse. »;
  one lost with the session says so and what to do: « La réponse s'est arrêtée avec la
  session, avant sa fin. Réessaie pour la reprendre. ».
- A conversation of the launcher says « Depuis le lanceur », in the list and under its title.
- A step of a tool without a sentence names it as words (« vider le cache »), never
  `mcp__<server>__<tool>`.

## Pinned conversations (lot A-37)

- **The star** of the header pins the conversation open, or unpins it: the service's
  `{"op": "pin", "id", "pinned"}`, written as a `pin` event in the conversation's file (so that
  the list is rebuilt with it) and kept in the index's `pinned`; a pin moves nothing up. The
  star is in the accent while it is pinned; its tooltip says « Épingler la conversation » or
  « Retirer des conversations épinglées ».
- **The list** shows the pinned ones first, under « Épinglées », then the others by day; a
  search ranks them all as it finds them. « Projets » is above the conversations once there is
  a project, under them until then.
- Tests: `the_pinned_conversations_come_first_and_the_header_is_quiet` (the order, the header
  without « Renommer » nor « Supprimer », the title that renames), the store's rebuild with a
  pin; capture `sherlock-app-pinned`.

## Errors and empty states (lot A-38)

- **Nothing open**: his head (64 px), « Demande à Sherlock » and what he does, then four
  requests to start from (« Pourquoi mon ordinateur est-il lent ? », « Libère de la place sur le
  disque », « Prépare tout pour jouer avec Steam », « Explique la dernière erreur du système »):
  a click puts one in the field, focused, to send or to change; nothing is sent. Under them, the
  keys. The empty list says « Aucune conversation. Écris à Sherlock pour en commencer une. ».
- **A failure** is a soft amber card with its warning, in the conversation, with the button
  that fixes it when one does: « Réglages réseau » offline (`control-room --page network`),
  « Ouvrir Claude Code » when it is not logged in (`sherlockos-terminal -e claude`: the user logs
  in, Sherlock never does it in their place), « Comment l'installer » when it is missing (its
  setup page, as a link). « Réessayer » (lot A-34) is under the last. A request stopped or
  interrupted stays a quiet line. Each program starts in a systemd scope of its own, never
  through a shell (`outside::Fix`).
- **The notice under the field** (the service not found, three requests running, a
  conversation too long or newer) has its warning and a button that closes it; the service's
  absence goes by itself once the list is read again.

## The steps as a stream (lot A-31)

The plan and the calls of a request are no longer cards: they are one block of short lines,
`sherlock_ui::sherlock::steps`, which the launcher's panel shows too. Each line is an icon and
a sentence in the first person: the title of a step of the plan, as Sherlock wrote it, or for a
call outside the plan our own sentence for its tool (`sherlock-steps.ftl`, « Je relance
front-next », its values set in as in the consent window, cut the same way). Its icon says its
state: a ring for a step planned, a spinner while it runs, a lock in amber on an amber line
with « Attend ton accord » while the consent window is open, a green check once done, a
salmon cross with « Refusée » or « N'a pas abouti », a grey cross with « Interrompue » when the
request ended before it. A call waits 450 ms as running before it says it waits for the
consent: a call at the read level is granted by then, and never flashes amber.

What comes live comes in: each part of the conversation, each line of the stream and the words
being written fade in and rise by 6 px over 260 ms; a conversation opened fades in. What the
store kept shows at once. The window asks for frames only while something comes in
(`window::frames`); « Réduire les animations » shows everything at once. The composer is raised
above the conversation by a menu's shadow.

When nothing may move (« Réduire les animations », « Effets visuels : Aucun »; lot UX-03),
a part that comes asks for no frame (`thread::moving`), a step that waits keeps its own.

## From the launcher (lots A-28h, A-31)

The launcher's panel « Demande à Sherlock » is a client of the same service (`docs/launcher.md`,
« Sherlock »): its questions are conversations of the store with the source `launcher`, and
their answer stays in the panel, with the same stream of steps (lot A-31). On « Ouvrir dans
Sherlock », in the panel's header, it starts
`sherlock-app --open <id>` with an activation token and closes: a running application gets
`open <id>` from that start (`instance`), and follows the conversation from the service, what
was stored then what comes; the request keeps running, nothing is asked again.

## Attached files (lot A-28f)

A file is attached by `sherlock-app --attach <path>` (an absolute path): what Evidence's
« Ouvrir avec » and a file dropped on Sherlock in the dock will start, once the application's
desktop file declares it (lot A-28h); a running application is handed `attach <path>` and shows
it. It shows as a chip above the field, by its name, with a button « Retirer », and the line
« Sherlock lira ces fichiers avec ta demande. ». Four at most, each once.

- Sending the request with its chips is the user's consent to those files being read
  (ADR 0058 and the author's answer): the service hands their paths to `sherlockd --ask`, which
  reads them itself with the files server's rules, as data, and notes each in the journal
  (`docs/sherlockd.md`, « Attached files »). No tool of the model gets a new right.
- The files stay with the conversation: kept with its request in the store (their paths, never
  their content), they come back above the field when the conversation opens again, and are
  read again with each request, so that Sherlock sees them as they are now.
- Dropped on the window (lot A-47): files and folders from Evidence or the dock are attached
  as above; a picture without a file (the screenshot's thumbnail when the capture was not
  saved) is saved in `$XDG_CACHE_HOME/sherlock/drops` under a new name, then attached; text (a
  selection dragged from a browser or an editor) is written at the end of the field, a space
  before it. The application speaks `wl_data_device` itself on the runtime's connection, as
  Inquiry does since lot T-03 (`dnd.rs` and `dropped.rs` are its modules, their names changed),
  and serves the text clipboard on it too, so that two states of the protocol never mix the
  compositor's offers. That thread never reads the socket (lot Q-312, as Evidence's since
  Q-297): the runtime is the connection's only reader, its reads put the thread's events in
  the thread's queue and wake it. When the thread read too, it could take the runtime's
  answers off the socket between the runtime's look at its queue and its wait, and the window
  never came (main's user journey, `sherlock-app: no window within 45 s`, the main thread in
  `poll`). The text the application itself copied is read back from the thread, not through
  the compositor, whose request to write it would wait for the runtime's next read.
  `tests/startup.rs`: the runtime's answer is still in the socket 500 ms after a compositor
  without globals sent it, and the runtime's way of reading runs 30,000 rounds.
- Pasted in the field (lot A-58): Ctrl + V takes what a drop takes, a picture first
  (`dropped::pasted`). A copied picture (a screenshot, an image copied from a browser) is saved
  in the same folder and attached; copied files (Evidence's « Copier ») are attached; addresses
  that are not files, and text, are written as before. The paste is read on the same thread
  as the text clipboard (`dnd.rs`).
- Pictures are seen by Sherlock (lot A-58): sherlockd gives a PNG, JPEG, GIF or WebP attached,
  3.75 MB at most, to the model as a picture after the request (`docs/sherlockd.md`, « Attached
  files »).

## Projects (lot A-28g)

A project (ADR 0058, section 5) has a name, an optional folder, the instructions the user writes
for it and a memory of its own; the conversations' service keeps them
(`docs/sherlock-conversations.md`, « Projects »), sherlockd uses them (`docs/sherlockd.md`,
« A conversation's project »).

- **« Projets »**, in the list under the search: each project by its name, then « Nouveau
  projet ». A click chooses one: the list shows only its conversations, under its name, and
  « Nouvelle conversation » makes one in it; « Toutes les conversations », or a second click,
  shows every conversation again. Chosen with nothing open, the window shows its name, what its
  conversations get, and « Réglages du projet ».
- **Its settings** take the conversation's place: its name, its folder (« Sherlock pourra lire
  ce dossier… »), its instructions in a text editor (« Seules celles que tu écris ici
  comptent »), the facts of its memory, each with « Oublier », then « Garder », « Annuler » and
  « Supprimer le projet ». Fields the service refuses (a name of more than one line, a folder
  relative, `/` or the home folder, instructions over 8 KiB) say so under the form.
- **Its memory** is the file sherlockd's memory server writes (`projects/<id>/memoire.md` under
  Sherlock's data folder): read when the settings open, a fact forgotten written back at once,
  as Control Room's memory page does for the general memory (`sherlock-memory`).
- **Deleting it** asks about its conversations: « Les supprimer aussi » or « Les garder hors
  projet »; its memory goes with it.
- **A conversation moves** by the dropdown of its header: « Aucun projet » or a project.
- **A question of the launcher** (source `launcher`) is marked « Depuis le lanceur » in the list (the
  author's answer in ADR 0058).

## The plan, as on the Sherlock board (lot A-28e)

The plan Sherlock announces before acting (`plan` event) is a card: « Le plan de Sherlock » and
its count (« 2 étapes »), then each step with its number in a disc, its title, its description
and its tool in the code font, and on the right the state of the call that took it (the
`plan` field of its `step` event): « Prévue » before, then the broker's words (« Attend ton
accord », « Libre · fait », « Refusée »…). The disc is green once done, amber while the step
waits for the consent (its row on an amber veil with an amber edge, as on the board), salmon
when refused or failed. A call that takes a step shows only there; a call outside the plan
keeps its own card after it. The consent window stays the compositor's.

## The journal (lot A-28e)

« Journal », in the header of the conversation open, shows the consent journal in the
conversation's place, as the launcher's panel does: « Tout ce que Sherlock fait est noté »,
« Cette conversation » (the lines whose session is the conversation's id, ADR 0058) or « Tout »,
then each decision with its time, the newest first, in the launcher's words (« A lu : … »,
« …, avec ton accord », « … : refusé », « (erreur) »). The journal's end is read off the
interface thread (`sherlock_conversations::journal`, the launcher's reading moved there and
shared, 256 KiB, 60 lines), again at each decision of the broker while it is shown. A
conversation deleted leaves its lines: the journal is the record of what Sherlock did.

Since lot A-35 a line says what was done in the consent window's words, from the arguments the
broker journaled (`journal_action`): « Redémarrer le conteneur front-next, avec ton accord »,
« Lecture : Lire ~/notes.txt ». The tool's name stays only for a tool without a sentence, or
arguments the journal's bound (2 KiB) cut. The launcher's panel says the same.

## Consent cards (lot A-35)

The consent stays the compositor's window, which Sherlock can neither see nor click (ADR 0031):
no surface of his answers it. What the stream shows is where the question is. A line that waits
(« Attend ton accord », amber) says under its sentence « La fenêtre du système te demande ton
accord. Sherlock ne peut ni la voir ni y répondre. », in the application, the launcher's panel
and Inquiry (`sherlock_ui::sherlock::steps`).

## Up brings the last request back (lot A-47)

Up in an empty field writes the conversation's last request in it, the cursor at its end, to
change and send again, as ChatGPT's and a shell's history do. In a field that holds words, Up
moves the cursor as always; without a request yet, it does nothing.

## Search, rename, delete (lot A-28d3)

- **« Rechercher »**, under « Nouvelle conversation »: each change of the field asks the
  service (`Store::search`: every word, without case nor accents, in the titles, the requests
  and Sherlock's words, 50 at most). The conversations found replace the list, each with the
  line where the first word is, unless it only repeats the title; « Rien trouvé. » otherwise.
  An answer for a query no longer typed is dropped. The field emptied, the list comes back.
- **The header** of the conversation open: its title, then quiet icons (lot A-37): the star
  that pins it, the bin that deletes it; their names in their tooltips.
- **A click on the title** (« Renommer » before lot A-37) puts the title in a field, focused; Enter or « Enregistrer » sends the new name
  (the service keeps it on one line, 120 bytes at most). An empty name changes nothing.
- **The bin** asks first: « Supprimer définitivement », and the line « Le journal des actions de Sherlock
  est conservé. ». Confirmed, the service stops what runs there
  and removes the file; the window comes back to a new conversation, the list read again.

## Sherlock's words as Markdown (lot A-28d2)

iced's own Markdown (its `markdown` feature, on `pulldown-cmark` 0.12, a new dependency pinned
in the lock): titles, emphasis, lists, tables, links, inline code and code blocks. Each ended
text is parsed once, when it comes (`Thread::rendered`, by its place in the conversation): the
view never parses. The words being written are parsed as they come
(`markdown::Content::push_str`), then give way to the text.

- **Fonts and colours** are the interface's: Inter, JetBrains Mono for code, inline code on
  the inset colour, links in light blue (`markdown::settings`).
- **A code block** is on the window's code area (`theme::code_block`), in the code font,
  scrolled sideways when a line is long, with « Copier » above it: `wl-copy` gets the code on
  its standard input and keeps offering it once the window is closed, as the launcher's copy.
  No syntax colours: iced's highlighter would pull syntect.
- **A link** shows in blue and opens only on a click, with `xdg-open`, without a shell, and only
  for `https://`, `http://` and `mailto:`: a `file://` link or anything else Sherlock wrote
  stays closed (`outside::openable`).

## A conversation, from its events

`thread::Thread` is made from the events of a conversation as the service hands them (its
stored events, `live`, then the live ones):

| Event | What it does |
| --- | --- |
| `request` | A request of the user; a request runs |
| `delta` | Words of the text being written, shown at once (lot A-28c) |
| `text` | A text of Sherlock's; the words written give way to it |
| `plan` | The plan announced before acting |
| `step`, `state` | A call of a tool, and the state the consent broker gave it |
| `answer` | The final answer; the texts it repeats go (as lot Q-112 does in the launcher) |
| `failed`, `stopped` | Why there is no answer: offline, Claude Code missing or not logged in, no sherlockd, a failure, « Arrêter » |
| `live` | The stored events are read; a request stored as running that the service no longer runs was lost on the way: « Interrompu avant la fin. » |

## The application's state (lot A-28d1b)

`app::App`: the conversations of the list, the one open and its `Thread`, the field, what went
wrong last. Every call to the service (list, create, ask, stop) runs off the interface thread
(`Task::perform` on iced's pool).

- **Opening a conversation** follows it on a thread of its own (`conversations::follow`): its
  stored events, then the live ones; leaving it ends the following at once, through the
  client's `Following` handle. The list is read again at each request and each end.
- **Sending** the field asks in the conversation open, or in a new one made for it; nothing
  is sent while a request runs there or a request is being handed. Accepted, the field empties;
  refused, it stays, and the service's word is said: « Sherlock répond déjà à trois
  demandes… » (`busy`), a conversation too long (`full`) or of a newer version (`newer`), the
  service not found (anything else).
- **« Arrêter »** asks the service to stop the request: its whole process group goes.
- **The service not found**: the client (`Client::with_service`, shared with the launcher)
  starts `sherlock-conversations --serve` (`$SHERLOCKOS_BIN`, or the `PATH`) and tries again,
  10 times 300 ms apart; the session starts
  it (lot A-28h), but a window opened elsewhere still finds its conversations.
- **One application at a time** (`instance`): the first listens on
  `$XDG_RUNTIME_DIR/sherlock-app.sock`; a later start hands it one line and leaves: `show`,
  `new` (`--new`) or `open <id>` (`--open <id>`, the launcher's hand-over). Any other line, or
  an id that is not 32 hexadecimal digits, is ignored.

## Texts and sizes

`sherlock_ui::sherlock_app`: the window's sizes, the styles of a request and of the field, and
the texts (`desktop/sherlock-ui/locales/{fr,en}/sherlock-app.ftl`). The states of a step and the
reasons without an answer are the launcher's texts (`sherlock_ui::launcher::sherlock`).

## Running it

```sh
cargo run -p sherlock-conversations -- --serve &   # the session starts it
cargo run -p sherlock-app
```

## Coming

From the audit of lot A-41 (`docs/design/launcher-sherlock-audit.md`):

- **His tools in sight** (A-43, A-44): the servers he has and the user's own MCP servers,
  managed in Control Room's « Serveurs MCP » page, which the application links to.

## Tests

`cargo test -p sherlock-app`: `thread` (the words while written then the text, the steps
following the broker, a lost request said, only the texts the answer repeats dropped),
`instance` (the lines and the arguments), and `tests/app.rs` on a real service answered by a
fake `sherlockd`: a conversation followed whole; the field sent once, waiting while a request
runs, the service's word said. `tests/window.rs`, drawn without a screen: the welcome; a request
running with its plan, its steps and its words, « Arrêter », then « Arrêté. ». Captures:
`target/tmp/sherlock-app-empty` and `sherlock-app-running`. Since lot A-34 each capture is
written twice, dark at 1100 by 720 (`<name>-dark-wide`) and light at 820 by 600
(`<name>-light-narrow`); `empty`, `running`, `markdown`, `answered` and `attached` are visual
references (`desktop/visual-check/references`). With A-34: the field written while he answers,
on two lines, kept when an earlier request is accepted; « Réessayer » handing the last request;
« Copier la réponse » under each answer, « Réessayer » under the last once ended. With A-36:
the keys, « Échap » closing one thing at a time then stopping, the list folded on a narrow
window and shown by Ctrl + K; capture `sherlock-app-list-folded`. With A-47 (`tests/app.rs`): files dropped attached once each, text dropped written at the end of the field, Up bringing the last request back only in an empty field; `dropped`'s tests (the types of an offer and of a paste, a picture first (A-58), a `text/uri-list` decoded, addresses that are not local files taken as text, a picture saved under a new name). With A-38: a suggestion
put in the field and not sent; the failures' buttons and their commands; the notice closed,
and gone by itself once the service answers; capture `sherlock-app-failed`. With A-28d2: `outside` (only the web and mail open); the Markdown
of an answer and of words being written, parsed once, the code block's « Copier »; capture
`sherlock-app-markdown`. With A-28d3: the list searched through a real service (only the
answer to the query typed counts, the field emptied brings the list back), the conversation
renamed, deleted once confirmed; capture `sherlock-app-search`. With A-28f: chips shown, each once, four at most, taken off,
back with the conversation; capture `sherlock-app-attached`. With A-28g: a project kept from its
settings through a real service, chosen (only its conversations listed), its memory's facts read
and forgotten, a conversation moved into it, the project removed with its conversations; the
list's section, the launcher's mark and the settings drawn; captures `sherlock-app-project` and
`sherlock-app-project-settings`. With A-28e, the journal: the
conversation's lines, then all of them; capture `sherlock-app-journal`.
