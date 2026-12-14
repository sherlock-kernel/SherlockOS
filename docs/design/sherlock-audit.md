# Sherlock's interface: an audit (lot A-33, 14 December 2026)

The owner's verdict: Sherlock's UI and UX are bad. This audit looks at every surface where the
user meets Sherlock, compares them with the assistants people already know, and ranks what to
fix by how much it costs the user. The fixes follow as lots A-34 to A-39 (end of this page).

**How it was looked at.** The application's own captures (`cargo test -p sherlock-app`,
`tests/window.rs`: `sherlock-app-empty`, `-running`, `-markdown`, `-attached`, `-search`,
`-journal`, `-project`, `-project-settings`), the launcher's panel
(`desktop/launcher/screenshots/i18n-*-sherlock.png`), the consent window
(`desktop/compositor/screenshots/consent-plan-*`), the game mode's sheet
(`desktop/visual-check/references/games-sherlock-*`), the companion
(`desktop/companion/screenshots/`), Control Room's Sherlock page
(`control-room-sherlock-wide-light`), and the boards `docs/design/planches/Sherlock.dc.html`,
`SherlockClair.dc.html` and `JeuSherlock.dc.html`, rendered headless. Then the code of each
(`desktop/sherlock-app`, `desktop/launcher/src/sherlock.rs`, `sherlock_ui::sherlock`,
`desktop/companion`, `sherlock/sherlockd`) and the docs `docs/sherlock*.md`, ADRs 0011, 0031,
0057 and 0058.

**Compared with**: ChatGPT's desktop application (macOS and Windows), Claude's desktop
application, Copilot on Windows 11, Raycast AI, and macOS's Siri and Spotlight. What they do is
described from their public behaviour as of late 2026; nothing of theirs is copied, only the
expectations they set.

## The surfaces

| Surface | Where | What it is |
| --- | --- | --- |
| The application | `desktop/sherlock-app`, `/usr/lib/sherlockos/sherlock-app` | A window: conversations on the left, the one open on the right, the field at the bottom (ADR 0058) |
| The launcher's panel | `desktop/launcher/src/sherlock.rs` | « Demande à Sherlock », the launcher grown into a short conversation; Tab from a search, or the head in the bar, or Sherlock in the dock |
| The companion | `desktop/companion` (lot A-24d) | Sherlock's head on the desktop, dragged or hidden; off by default |
| The conversations' service | `sherlock/sherlock-conversations` (ADR 0058) | Keeps, searches and runs the conversations of the app, the launcher and Inquiry |
| sherlockd and its broker | `sherlock/sherlockd` (ADRs 0011, 0031, 0057) | Runs the model and the tools; every call through the broker; the consent window is the compositor's |
| Inquiry | `desktop/terminal`, Ctrl+Shift+S and « Expliquer » | A panel of the terminal drawn with the app's `view::thread` |
| The game mode's sheet | `desktop/games-app` (J-51a/b) | « Sherlock a lu le journal de … », fixes one by one, « Annulable » |
| Notifications | `sherlockd --watch`, `sherlockos-update-notify` | « Expliquer », « Réparer » open the launcher's panel with a request written |

## What the others set as the expectation

| | ChatGPT desktop | Claude desktop | Copilot (Windows) | Raycast AI | Siri / Spotlight | Sherlock today |
| --- | --- | --- | --- | --- | --- | --- |
| Summon | Option+Space: a small floating bar, grows into the conversation | Double tap Option (quick entry), or the window | Alt+Space or the Copilot key | Tab from the search bar into Quick AI | Cmd+Space / hold Side | Super or Super+Space open the **launcher**, not Sherlock; Tab hands the query over. No key opens Sherlock directly, though `docs/overview.md` says Super+Space does |
| First run | Sign in, then a welcome with suggestions | Sign in, then suggestions | Signed in with the Windows account | A model picker in settings | Nothing to set | Nothing: the first request fails with « Claude Code n'est pas connecté. Lance `claude` dans un terminal… » |
| Composer | Multi-line, grows, Shift+Enter, attach, voice, paste images | Multi-line, attach, drag and drop, paste | Multi-line, voice, image | One line that grows | Voice or one line | One line; **locked while Sherlock answers**; no drop on the window, no paste of a file, no voice |
| Answer | Streams in, Markdown, code with language and copy, copy/retry/feedback under each answer | Same, artifacts beside | Same | Same, actions in a menu (Cmd+K) | Short spoken or card answer | Streams in, Markdown; code « Copier » floats over an empty band; **no action under an answer**: no copy of the answer, no retry, no edit of the request |
| Tool use | Shown as a step that can expand | A collapsible block per tool, approve in place | Rare | Extensions, approved in a dialog | Confirms with a sheet | A stream of steps (good); the approval is the compositor's window (right for safety), but the app's line only says « Attend ton accord », not where to answer nor what exactly is asked; tools outside the plan read « J'utilise l'outil container_restart » |
| Undo | Not for actions | Not for actions | Some settings revert | No | « Annuler » on a few | Nothing in the app; the game sheet has « Annulable » |
| History | Sidebar, search, rename, pin, archive, delete from the row's menu | Same, projects, star | Same | Search, pin, folders | None | Sidebar, search, rename, delete from the **header only**; no pin; « Projets » take the top of the list even when empty |
| Errors | An inline banner with « Réessayer » | Same | Same | Toast with retry | Spoken | A grey sentence in the thread, or under the field; **no retry**, no button that fixes it (open the terminal, open Wi-Fi) |
| Offline | A banner, sending queued or disabled | Same | Same | Same | « Je ne peux pas… » | Discovered only after sending |
| Latency | Dots then streaming; stop | Same | Same | Same | Animation | « Sherlock réfléchit… » with a spinner, then streaming; stop; no time shown, no « encore là » after a long silence |
| Keys | Cmd+N, Cmd+K search, Cmd+Shift+C copy, Esc stop, Up edits last | Similar | Similar | Cmd+K actions everywhere | — | Ctrl+N only |
| Accessibility | Screen reader labels, focus order, zoom | Same | Narrator | VoiceOver | Native | iced has no screen reader bridge yet; the focus does not go to the field when the window opens; reduced motion is honoured |
| Identity | One logo, one voice | One | One | One | One | Three marks: a green ring in the app (reads as a spinner), the 3D head in the launcher, the app tile in the game sheet and the consent window |

## The problems, ranked by impact

Impact counts how often the user meets it, how much it blocks, and how much trust it costs.

### P1: blocks or misleads

1. **The composer is locked while Sherlock answers.** The field greys out during a request: the
   user cannot write the next question, correct the request, or paste something while waiting.
   Every reference lets you type (and only holds the sending). It is a one-line `text_input`
   too: a pasted log or a two-line request becomes one line, and Shift+Enter does nothing.
2. **No first run.** Nothing tells the user that Sherlock needs Claude Code signed in until a
   request fails; the failure is a paragraph that asks to type `claude` then `/login` in a
   terminal, without a button. The references sign in before the first message.
3. **Failures are dead ends.** « Sherlock n'a pas pu répondre. Réessaie dans un instant. » sits
   in the thread in grey; the user must type the request again. No « Réessayer », no « Ouvrir le
   terminal », no « Réglages Wi-Fi ». The service's word under the field (`busy`, `full`,
   « introuvable ») never clears by itself and has no action either.
4. **The step that waits for consent does not say where the question is.** « Attend ton
   accord » in amber, nothing else: the consent window may be behind a full-screen game, on
   another screen, or already closed by a timeout. The game sheet says « Rien ne change avant ton
   accord »; the app should say that the system's window asks, and that Sherlock cannot answer
   it.
5. **Tool names leak.** Outside the plan, a step reads « J'utilise l'outil containers_list »
   (launcher capture), the journal reads « redemarrer_conteneur, avec ton accord ». The consent
   window has a sentence for each tool (`consent_steps`); the stream and the journal should use
   the same.
6. **No summon key for Sherlock himself.** Super and Super+Space both open the launcher; Sherlock
   is one Tab away, which nobody guesses (the row's line says it, once a query is typed). The
   docs promise Super+Space. The companion does nothing on a click.

### P2: costs time every day

7. **Nothing under an answer.** No « Copier » for the whole answer, no « Réessayer », no edit of
   the last request (Up arrow). Copying an answer means selecting nothing: iced's rich text is not
   selectable.
8. **The header is crowded and always destructive.** A project dropdown 180 wide, « Journal »,
   « Renommer » and a red « Supprimer » on every conversation, all at the same weight as the
   title. The references keep these in the row's menu or a « … » button.
9. **History lacks pin, and acts only on the open conversation.** Rename and delete need opening
   it first; there is no pin; « Projets » and « Nouveau projet » take the top of an empty list;
   « Conversations » then « Plus tôt » make two headings in a row.
10. **The welcome is empty.** A title and a sentence in the middle, far above the field; no
    suggestion, no shortcut, nothing about what Sherlock can do on this system (the references
    offer three or four starters). The empty list says « Aucune conversation. ».
11. **Keys.** Only Ctrl+N. Expected: Ctrl+K or Ctrl+F to search, Échap to stop, Ctrl+Maj+C to
    copy the last answer, Ctrl+L to the field; the field focused when the window opens or a
    conversation changes.
12. **Narrow windows.** The window may shrink to 560 wide, but the list keeps its 260: the
    conversation gets 300, its header's buttons overflow. The references fold the list away.
13. **Files only from outside.** A file comes by `--attach` (Evidence, the dock); dropping it on
    the window does nothing, and there is no « Joindre » button. The line « Ces fichiers sont
    envoyés à Sherlock avec ta demande. » sits between the chips and the field, outside the card.

### P3: polish

14. **Sherlock's mark** in the app is the colour logo at 18 px, read as a loading ring. The
    launcher shows his head; the app should too.
15. **Code blocks** keep an empty band above the code for « Copier »; no language shown.
    Headings in an answer are as large as the window's title. Tables have no outer frame.
16. **Double boxes**: the field's own background inside the composer's card; the chips' cards
    beside the field's card.
17. **Projects** read as a settings form inside the conversation (name, folder as a typed path,
    no folder chooser).
18. **Light theme** is never captured for the app: only dark, at one size.
19. **Consistency.** Two conversation views (the launcher's panel and the app) share the stream
    and the Markdown but not the composer, the failure display, nor the mark; the launcher's
    field shows a search magnifier for a question.
20. **French wording.** Mostly right and in « tu ». To fix: « Aucune conversation. » (say what
    to do), « Ta demande » (« Écris à Sherlock… » reads as an invitation), « Réponse
    interrompue. » / « Réponse arrêtée. » (say what happened and what can be done),
    « J'utilise l'outil … » (no tool names), « lanceur » in lower case as a place.

## What is good and stays

- The consent window (compositor-drawn, armed after 600 ms, hold for destructive steps): safer
  than any reference, and clear. The app never answers it; that rule stays (ADR 0031).
- The stream of steps (lot A-31): short first-person lines with their state.
- The journal: everything Sherlock did, by conversation or all.
- The game sheet (J-51): fixes one by one, each « Annulable » or not, Entrée/Échap. It is the
  best Sherlock surface today, and the model for consent cards.

## The lots

| Lot | Fixes | Problems |
| --- | --- | --- |
| A-34 | The conversation view: a multi-line composer that stays writable while Sherlock answers (Enter sends, Maj+Entrée a new line), his head as his mark, « Copier » and « Réessayer » under an answer, code blocks with their language in a header, smaller headings in answers, no double box; captures at two sizes and both themes | 1, 7, 14, 15, 16, 18 |
| A-35 | Consent cards: the step that waits says that the system's window asks and that Sherlock cannot answer it; a sentence instead of a tool's name in the stream and the journal | 4, 5 |
| A-36 | Summon and window: the field focused on show and on each conversation; Échap stops; Ctrl+K searches; Ctrl+Maj+C copies the last answer; the list folds away on a narrow window | 11, 12 |
| A-37 | History: pin; rename and delete from the row; the header reduced to the title and a « … »; « Projets » under the conversations when there are none | 8, 9 |
| A-38 | Errors and empty states: a failure as a card with its action (« Réessayer », « Ouvrir le terminal », « Réglages réseau »); the notice under the field clears and can be closed; a welcome with suggestions and the keys | 2, 3, 10 |
| A-39 | Polish and wording; the launcher's field without the magnifier | 19, 20 |

Left for later, ranked: a direct key for Sherlock (the compositor's shortcuts, shared with the
launcher's lot owners), a click on the companion opening the panel, drag and drop of files on the
window (needs the data device in `iced_exwlshell`), a first-run check of Claude Code in Control
Room, voice, selectable text in answers (iced), screen reader labels (iced has no AccessKit
bridge yet).
