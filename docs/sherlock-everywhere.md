# Sherlock from every program (lot A-32)

Sherlock used to be reachable from the launcher, the dock and his application only. The other
programs now open him with a request already written, and the context of where it comes from.

| From | Entry | Request written in his panel |
| --- | --- | --- |
| Evidence, right click on files or folders | « Demander à Sherlock »: « Expliquer ce fichier », « Résumer », « Ranger ce dossier », « Renommer la sélection », « Convertir… », « Trouver les doublons » | One sentence each (`locales/*/sherlock.ftl`, `sherlock-ask-*`), the paths named between quotes, in Evidence's own panel beside the files (lot SH-10, `docs/evidence.md`), the files attached when sent |
| Control Room, every page | « Demander à Sherlock » beside the title | « Aide-moi avec : Réseau » |
| A failed unit or a full disk (`sherlockd --watch`) | « Expliquer », « Réparer » on the notification | Ask what happened without changing anything, or ask for a plan |
| A failed update (`sherlockos-update-notify`) | « Expliquer », « Réparer » | The same, from the update's journal |
| Inquiry (terminal), « Expliquer la dernière erreur » (button, Ctrl+Shift+X, right-click menu, a failed block's « Expliquer » and « Corriger ») | The last command and its output, bounded and masked, in fences (`docs/terminal.md`) | See « Inquiry » below: same service, same display, same consents; the request is sent on the click, in a panel of the terminal |
| Super + S, the Copilot key, the assistant key (lot A-42) | His panel in the launcher, at once; over a search being typed, the query handed to him | Nothing written: the field waits; the typed query is sent, as Tab sends it |
| The bar's Sherlock menu | « Demander à Sherlock », first entry | His panel as it was left; the entry says what he is doing |

## How it works

`sherlock_ui::ask` (`desktop/sherlock-ui/src/ask.rs`) is the one client. It sends one line,
`ask <request>`, to the launcher's resident service (`$XDG_RUNTIME_DIR/launcher.sock`,
`docs/launcher.md`), which opens Sherlock's panel with the request in its field. The request is
one plain line of 1024 bytes at most: control characters (a new line in a file's name) become
spaces; paths are named as far as they fit, the others counted (« et 12 autres »). Shell scripts
use `launcher --ask <request>`. The call runs on a thread of its own: a click never waits.

## Inquiry (terminal): the same flow, in a panel of its own

The terminal does not call `sherlock_ui::ask`, on purpose, and everything else is shared:

- **Same service and same display.** It creates its conversation in the session's conversations'
  service as Sherlock's application does (`Source::App`), follows it with the same client, and
  draws it with `sherlock_app::view::thread`: his words and his plan as animated step lines.
  « Ouvrir dans Sherlock » continues the same conversation in his application.
- **Same consents.** The terminal runs nothing for him and reads nothing for him: every action he
  plans goes through the compositor's consent window, as from any other entry. « Corriger » only
  shows his command in the block; it runs on the user's click on « Lancer », in his own shell.
- **Why the entry itself differs.** The shared line (`ask <request>`, one plain line of 1024
  bytes) would flatten the fences that mark the output as data and cut the end of the output,
  where the error is; and the fix has to come back into the block, which the launcher's panel
  cannot do. The user's click on « Expliquer » is the request being sent, as the user chose that
  entry for that command.

`desktop/terminal/tests/everywhere.rs` keeps these statements true: the terminal is listed here,
and its conversation is created and drawn through the shared pieces.

## What does not change

- **The request is written, never sent.** The user reads it, edits it and sends it.
- **Nothing is executed without the consent window.** Reading the paths goes through Sherlock's
  existing tools (the files server and its rules, `docs/sherlockd.md`); every action he plans
  still asks the compositor's consent window. No entry point reads or changes a file itself.
- A file name is data: it is part of the request the user sends, so it takes the same care as
  anything the user types, and Sherlock treats what he reads as data.
- Without a launcher service (a session without it) the call fails and is logged; nothing opens.

## Tests

- `sherlock_ui::ask`: one plain bounded line, the paths named as far as they fit, every question
  names its paths, the service gets exactly one `ask` line.
- Evidence (`src/ask.rs`, `scenarios::ask_sherlock_names_the_selection_in_his_panel`): the entries
  offered by what is selected, and the request written in its panel's field;
  `scenarios::sherlock_s_panel_asks_about_the_selection_and_shows_his_answer`: sent to a
  conversations' service with a fake `sherlockd`, the file attached, his answer drawn.
- Control Room: the button of the page sends « Aide-moi avec : <page> ».
- `sherlockd` (`tests/watch.rs`): an error has both actions, each writes its own request, the
  other alerts keep one; `distro/update/tests/test-package.sh`: the notifier's actions run
  `launcher --ask`.
- The bar: the first entry asks the launcher for his panel and closes the menu; its words follow
  his state.
