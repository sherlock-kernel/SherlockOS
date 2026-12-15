# Sherlock v2: the application, and Sherlock in Inquiry and Evidence (lot SH-01, 15 December 2026)

The owner, after lots A-50 to A-53: « vraiment pour l'instant les interfaces Sherlock et Labo sont
éclatées au sol. Sherlock doit plus ressembler à Codex, Claude Desktop genre, et Inquiry doit
évoluer et Sherlock doit y avoir une vraie intégration aussi bien visuelle que fonctionnelle, tout
comme dans Evidence. »

This page compares Sherlock's application with the agents people use every day, says what is
missing, and draws the target: the application in three zones, one set of Sherlock components
shared by the application, the launcher's panel, Inquiry and Evidence, and what Sherlock does in
those two. The lots that build it are SH-02 onwards (end of this page, and `ROADMAP.md`, section
« Sherlock v2 »). The Lab is redone apart (lots L-21 onwards) and is not looked at here.

**How it was looked at.** The application's references in `desktop/visual-check/references`
(`sherlock-app-*`, taken from the CI), its code (`desktop/sherlock-app`, `sherlock_ui::sherlock`,
`sherlock_ui::sherlock_app`), Inquiry's panel and cards (`desktop/terminal/src/explain.rs`,
`docs/terminal.md`), Evidence's « Demander à Sherlock » and search tokens (`docs/evidence.md`),
the event stream of `sherlockd --ask` (`docs/sherlockd.md`), ADRs 0015, 0031, 0058 and 0070, and
the two earlier audits (`sherlock-audit.md`, `launcher-sherlock-audit.md`). The others are
described from their public pages as of December 2026 (Claude's help centre and Claude Code's
desktop docs, Codex's docs, Cursor's changelog, Zed's agent panel docs, Warp's docs): nothing of
theirs is copied, only the expectations they set. None publishes its measurements; the widths
below are ours.

## What the others set as the expectation

| | Claude Desktop | Codex (app, CLI, web) | Cursor's agent | Zed's agent panel | Sherlock today |
| --- | --- | --- | --- | --- | --- |
| Layout | Sidebar (New chat, Pinned, Recents, Projects; search on Ctrl+K), a centred column, artifacts in a pane beside it | Projects and threads on the left, the thread, a review pane on the right (diffs by scope) | A side panel of the editor | Threads grouped by project (a sidebar of its own), the thread, a review multibuffer | A list on the left under a title bar of its own, the conversation on the right; the journal replaces the conversation |
| Composer | Multi-line; « + » (files, connectors, tools), model picker, Research; paste and drop images | Multi-line, images by paste; model, effort and folder shown | Multi-line; mode (Agent, Ask, Plan) and model pickers; @-mentions; queued messages | @-mentions of files, folders, symbols, threads, diagnostics; model and profile pickers; queue and « Steer » | Multi-line (A-34), drops (A-47), « Envoyer » / « Arrêter ». No button to attach, no model in sight, no mention, no mode |
| Tools | Calls folded into one line (« Used 3 tools »), opened on demand; Ctrl+O cycles the detail | Commands and diffs stream into the transcript; a plan as a checklist that updates | Tool cards; to-dos the agent ticks off | A card per call with its output and a menu | A stream of short lines (A-31) folded once ended (A-51): no duration, no output, no grouping by kind |
| Plan | Plan pane (Claude Code) | Checklist in the transcript | To-dos in the chat | — | A card in the thread (A-28e) that scrolls away |
| Changes | Changes pane with diffs | Review pane: unstaged, staged, last turn; per hunk | Keep or undo, per file | Review per hunk | Nothing: what he wrote is not shown |
| Approvals | In place, « Allow once / for the session / always / deny » | Presets (read only, auto, full) | Run modes, cards with « Allow » | Allow, deny, confirm by rule | The compositor's consent window, which no program can draw nor click (ADR 0031); the thread says where it is (A-35). **Ours is safer and stays** |
| Empty state | Greeting, suggestions, the composer in focus | The folder, model and effort | — | — | His head, four fixed requests, the keys (A-38) |
| Settings | Model, connectors, extensions with their state | `/permissions`, `/model` | Models, run modes | Profiles, rules per tool | The model (A-53); servers in Control Room (A-44) |

## The gaps, ranked

Looked at on the references, as the owner sees them:

1. **The window is not laid out as a work tool.** A title bar of its own runs over the list and
   the conversation; the header repeats the title in Space Grotesk at 17 px with a 180 px
   dropdown « Aucun projet » and three big square buttons; the list's sections are in capitals.
   The column is 760 px but the composer is wider than it. Nothing has a place for context: the
   journal and the settings replace the conversation.
2. **The composer is a bare field.** No attach button, the model hidden in the settings, nothing
   that says what Sherlock will see, no mention. Claude, Codex, Cursor and Zed all show the model
   and a « + » in the composer's own row.
3. **Tool calls say what but not how long nor what came back.** Each step is a line; ended, they
   fold into « 3 étapes ». A user cannot see that `pacman -Qi steam` answered « non installé »
   in 0,4 s without the journal.
4. **The plan scrolls away.** Announced once, then lost above the answer while the steps run.
5. **Code blocks look raw**: a header band with « sh » and « Copier », no colours, no way to put
   the command in the field or in a terminal.
6. **Every answer starts with his head and « Sherlock »**: cartoon in the work area, and a line
   lost per answer.
7. **Nothing is shown of a change.** A file he wrote, a setting he changed: no diff.
8. **The welcome is generic**: four fixed sentences in wrapped chips, not tied to the machine.
9. **Inquiry's and Evidence's Sherlock are separate drawings.** Inquiry draws the thread with
   the application's `view::thread` in a panel that only explains; « Corriger » and `#` are
   cards of their own. Evidence only writes a sentence in the launcher's panel. Neither looks
   like the application nor keeps a conversation with the tab or the folder.
10. **Evidence's search takes words, not sentences.** « les PDF de la semaine dernière sur les
    impôts » finds nothing; the tokens exist (type, date, size) but nobody fills them for the user.

What is good and stays: the consent window (ADR 0031), the journal, the conversations' service
and its store (ADR 0058), the stream's states and their words (A-31, A-35), the drops (A-47), the
motion (`motion::Appear`), the folding list on a narrow window (A-36).

## The target

### The application: three zones

```
┌─────────────────────┬─────────────────────────────────────────────────────┬──────────────────────┐
│ [▤] Sherlock    [✎] │ Prépare tout pour Steam · Jeux ▾     [◫][☆][⋯]  – □ ×│ Contexte           × │
│ ┌─────────────────┐ │                                                     │ PLAN · 2 sur 4       │
│ │🔍 Rechercher  ⌃K│ │            ┌──────────────────────────────┐         │ ✓ Vérifier paquets   │
│ └─────────────────┘ │            │ Prépare tout pour Steam      │ (bulle) │ ◔ Installer Steam    │
│ Épinglées           │            └──────────────────────────────┘         │ ○ Activer multilib   │
│   ★ Disque plein    │  Je regarde d'abord ce qui est installé.            │ ○ Relancer           │
│ Projets             │  ┌ ✓ A lu 3 paquets ··················· 0,4 s ▸ ┐   │                      │
│   ▸ Jeux       3    │  └───────────────────────────────────────────────┘   │ FICHIERS             │
│ Aujourd'hui         │  ┌ 🔒 Installer Steam — attend ton accord ────────┐ │   /etc/pacman.conf   │
│ ▌ Prépare tout…     │  │ La fenêtre du système te le demande.           │ │                      │
│   Wi-Fi lent        │  └────────────────────────────────────────────────┘ │ JOURNAL              │
│ Hier                │                                                     │  21:04 A lu …        │
│   …                 │  ┌───────────────────────────────────────────────┐  │  21:05 Installer :   │
│                     │  │ Demande à Sherlock…                           │  │        en attente    │
│                     │  │                                               │  │                      │
│ ⚙ Réglages          │  │ [+] [@]  Sonnet ▾            Entrée ↵   (↑)  │  │                      │
│                     │  └───────────────────────────────────────────────┘  │                      │
└─────────────────────┴─────────────────────────────────────────────────────┴──────────────────────┘
   260, folds (Ctrl+B)          the column: 720 at most, centred           300, Ctrl+Maj+P
```

- **The sidebar runs the whole height**: its top row is the window's (the button that folds it,
  Sherlock's name, « Nouvelle conversation » as a pen); then the search with its key, « Épinglées »,
  « Projets » (each with its count), then the days. Sections in sentence case, tertiary, 12 px.
  Ctrl+B folds it on any width; under 860 px it lies over the conversation as today (A-36).
- **The header is the title bar**: the title (a click renames it), the project as a quiet chip
  with its menu, then three quiet icons (the context panel, the star, « Plus » with the journal,
  rename, move, delete) and the window's buttons. 52 px, one hairline.
- **The column**: 720 px at most, centred, with the composer on the same width. 15 px text, 1.55
  line height, 20 px between turns.
- **The context panel** (300 px, Ctrl + Maj + P or the header's icon): the plan as a checklist that
  follows the broker, the files attached or touched, the diffs, the journal of the conversation.
  Over the conversation, on a veil, when the column would be narrower than 520 px.

### The composer

```
┌──────────────────────────────────────────────────────────────────────┐
│ [rapport.pdf ×] [Capture 21-04.png ×]                                │
│ Demande à Sherlock…                                                  │
│                                                                      │
│ [+] [@]   ⬡ Sonnet ▾   ◐ Agir ▾                 Maj + Entrée ↵  (↑) │
└──────────────────────────────────────────────────────────────────────┘
```

- Two lines at rest, up to 10 then scrolls; the chips of the files above the words.
- **« + »** opens the system's file chooser (`file-chooser`, as the Lab): the files picked are
  attached as a drop is (A-47).
- **« @ »** (or typing `@`) opens a list under the caret: the project's folder and the recent
  files, the windows open, the applications; Enter or a click puts a mention in the field
  (« @rapport.pdf »), a file being also attached. Nothing is read before sending: sending is the
  consent to read the files named (ADR 0058).
- **The model** (« Par défaut », Opus, Sonnet, Haiku) is the one of the settings (A-53), changed
  here as there.
- **The mode**: « Agir » (every tool, each change through the consent window) or « Expliquer »
  (read tools only: `sherlockd` offers no tool above the read level for that request). The mode
  never widens anything.
- **Send and stop**: the round button (A-50), Entrée, Échap stops. Ctrl+Maj+A attaches, Ctrl+/
  shows the keys.
- Pasting a picture is the launcher agent's lot (A-47's « not yet »); the composer takes it once
  it lands.

### Messages

- The request in a soft bubble on the right, 80 % of the column at most.
- His answer **without a header**: his words start the turn. His head shows only beside
  « Sherlock réfléchit… » and on the welcome; his identity is the accent, the motion and the mark
  of the window, not a face per answer.
- Markdown as today (A-28d2), with: code blocks in a card whose header holds the language and,
  on the right, « Copier » and « Insérer » (into the field in the application, onto the prompt in
  Inquiry); keywords, strings, comments and numbers coloured by a small highlighter of our own
  (sh, Rust, Python, JSON, TOML, YAML, JavaScript: no syntect); tables with a header band and
  hairlines; a caret that blinks softly at the end of the words being written.
- Under the answer, on hover and always under the last: copy, retry (A-34).

### Tools, plan, diffs

```
┌ ✓  A lu 3 fichiers                                       1,2 s  ▸ ┐
└───────────────────────────────────────────────────────────────────┘
┌ ✓  A lancé « pacman -Qi steam »                          0,4 s  ▾ ┐
│    erreur : le paquet « steam » est introuvable                   │
└───────────────────────────────────────────────────────────────────┘
┌ 🔒 Installer Steam                                 Attend ton accord┐
│    La fenêtre du système te demande ton accord.                    │
│    Sherlock ne peut ni la voir ni y répondre.                      │
└────────────────────────────────────────────────────────────────────┘
```

- **Cards, grouped**: calls of the same kind that follow each other are one card (« A lu 3
  fichiers »), each call a line inside; a call that changes something is a card of its own. Each
  card: its state (spinner, check, cross, lock), its sentence, its duration (from the events'
  times), a chevron. Open, each call shows its summary and the first lines of what came back
  (`sherlockd` sends 2 KiB at most of a tool's result, secrets masked, as data).
- **The consent is a state, never a control**: the amber card says where the question is; it has
  no button. The window stays the compositor's (ADR 0031, 0058).
- **The plan** is a checklist in the context panel and a one-line progress in the thread (« Plan :
  2 sur 4 »); a click opens the panel.
- **Diffs**: a file Sherlock writes is shown as a unified diff (green and salmon lines, hunk
  headers, 200 lines at most then « Voir tout »), side by side when the panel is 640 px or more.
  `sherlockd` computes it from the file before and after the call, never from the model's words.

### Empty states

- **Welcome**: « Que veux-tu faire ? » over the composer in the middle of the column; under it
  four cards from the machine: « Libère de la place » (with the free space of the home folder),
  « Pourquoi mon Wi-Fi est lent ? » (when there is Wi-Fi), « Installe une application… », « Explique
  la dernière erreur » (when the journal has one), else the fixed ones.
- **Projects**: a grid of cards (name, folder, count, last change), « Nouveau projet ».
- **Settings**, in place of the conversation, in sections: Modèle; Serveurs MCP (the user's, with
  their state, from `sherlockd --mcp-check`; « Gérer dans Control Room »); Autorisations (what
  needs the consent window, the journal); À propos.
- **Not logged in**: the welcome becomes three steps (Claude Code installé, connecté, Sherlock
  prêt), each with its check and its button (« Ouvrir Claude Code » in Inquiry, A-38): the user
  logs in, never Sherlock.

### One set of components

`sherlock_ui::sherlock` grows into the shared parts, each a function of plain data and a message
trait, as `markdown::Actions` already is:

| Component | What | Used by |
| --- | --- | --- |
| `chat::message` | A request's bubble, an answer's words, the actions under it | App, launcher panel, Inquiry, Evidence |
| `chat::tools` | Tool cards, grouped, with states, durations, outputs | Same |
| `chat::plan` | The checklist, and its one-line progress | Same |
| `chat::diff` | Unified and side-by-side diffs | App, Inquiry, Evidence |
| `chat::composer` | The card, its chips, its row of controls | App, Inquiry, Evidence |
| `chat::code` | The highlighter and the code card with « Copier » and « Insérer » | All |

The model of a conversation (`sherlock_app::thread::Thread`) stays where it is: Inquiry already
depends on `sherlock-app`, Evidence will too.

### Sherlock in Inquiry

```
┌ Inquiry ───────────────────────────────────────────────┬ Sherlock · cet onglet ──────── × ┐
│ ~/projets/site  main                                   │ [●] Voir ce terminal             │
│ $ cargo test                                           │                                  │
│   …                                                    │ Pourquoi ça échoue ?             │
│   error[E0425]: cannot find value `x`                  │ La ligne 12 utilise `x` avant…   │
│   ✗ 1 · 3,2 s     [Corriger] [Expliquer]               │ ┌ sh ─────── Insérer Exécuter ┐ │
│ $ █                                                    │ │ cargo test --lib            │ │
│                                                        │ └─────────────────────────────┘ │
│                                                        │ [Demande à Sherlock…        (↑)] │
└────────────────────────────────────────────────────────┴──────────────────────────────────┘
```

- **A panel per tab** (the title bar's Sherlock button, Ctrl+Maj+S): a real conversation of the
  service, kept with the tab, the same components as the application.
- **What it sees**, only with « Voir ce terminal » on (off at first, per tab): the folder, the last
  commands and their outputs, bounded and masked as « Expliquer » does, in fences, as data.
- **Commands** in his answers have « Insérer » (typed on the prompt, not run) and « Exécuter »
  (typed then run only after a question in Inquiry's own sheet, with the warning of « Corriger »
  for a command that changes the system). Sherlock runs nothing.
- **A selection** of the output: right click › « Demander à Sherlock » sends it to the panel, in a
  fence, as data.
- « Corriger » under a failed block and `#` (T-10) become entries of this panel: the same
  conversation, the same cards.
- Coordination: the servers' work in Inquiry (T-15) owns the hosts sidebar; this owns the panel.

### Sherlock in Evidence

```
┌ Evidence ────────────────────────────────────────────┬ Sherlock · 3 éléments ─────── × ┐
│ 🔍 les PDF de la semaine dernière sur les impôts      │ Résumer   Expliquer   Renommer   │
│ [Type : PDF ×] [Date : 7 jours ×] [Nom : impôts ×]    │ Trier   Doublons   Convertir     │
│ ┌──────┐ ┌──────┐ ┌──────┐                            │                                  │
│ │ PDF  │ │ PDF  │ │ PDF  │                            │ Renommer intelligemment :        │
│ └──────┘ └──────┘ └──────┘                            │  scan001.pdf → 2026-11 Impôts…   │
│                                                       │  scan002.pdf → 2026-12 Taxe…     │
│                                                       │ [Appliquer (fenêtre du système)] │
└───────────────────────────────────────────────────────┴──────────────────────────────────┘
```

- **« Demander à Sherlock »** on a selection opens a panel beside the files (not the launcher):
  the selection as chips, the quick actions, the conversation.
- **Quick actions**: résumer, expliquer ce code, renommer intelligemment, trier ce dossier,
  trouver les doublons, convertir. Each shows **its preview first** (the new names, the moves, the
  duplicates found) as a table; « Appliquer » sends the request, whose writes each go through the
  consent window. Nothing is changed by Evidence.
- **Search in sentences**: a sentence in the search field (a space and more than two words, or
  « ? ») is offered « Chercher avec Sherlock » (Entrée); Sherlock answers only with filters
  (`{"type": ["pdf"], "date": "7d", "name": "impôts"}`), never with files; Evidence sets its own
  tokens from them, shown as chips the user can remove. Without Sherlock, the words stay a search
  by name.

## What we do not copy

- **No approval in the thread.** Claude, Cursor and Zed let the chat grant a tool; a program that
  draws a consent can be clicked by another. Ours stays the compositor's window (ADR 0031); the
  thread shows the state only. « Toujours autoriser » is the launcher agent's lot, in that window.
- **No silent writes.** Every change is a preview, then the consent window, then a diff.
- **No AI entry in every menu.** One « Demander à Sherlock » per program, its actions inside.
- **No guessing in a shell**: `#` stays opt-in (T-10), sentences in Evidence's search are offered,
  never sent by themselves.

## The lots

| Lot | What |
| --- | --- |
| SH-01 | This page |
| SH-02 | The application's layout: the sidebar the whole height and folding on Ctrl+B, the header as the title bar, the column at 720, the context panel (plan, journal) |
| SH-03 | The composer: its row (« + », the model, send and stop), two lines at rest, the keys, the welcome around it |
| SH-04 | Messages: no header per answer, code cards with colours, « Copier » and « Insérer », the writing caret, tables |
| SH-05 | Tool cards: grouped, durations, the consent's amber card; `sherlockd` sends a bounded, masked excerpt of each result |
| SH-06 | Mentions (« @ ») and the mode (« Agir », « Expliquer ») with `sherlockd`'s read-only request |
| SH-07 | Diffs: `sherlockd`'s diff of a file written, the diff component, in the thread and the panel |
| SH-08 | Settings, projects and the setup when Claude Code is not logged in |
| SH-09 | Inquiry's panel per tab, what it sees, « Insérer » and « Exécuter », the selection; « Corriger » and `#` in it |
| SH-10 | Evidence's panel: the selection, the quick actions with their previews |
| SH-11 | Evidence's search in sentences |
