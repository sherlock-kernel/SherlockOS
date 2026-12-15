# The launcher, Sherlock and his servers: a power user's audit (lot A-41, 15 December 2026)

The owner, after lots A-34 to A-39: « Améliore l'UI, l'UX et les fonctionnalités du lanceur, et
la façon dont Sherlock, l'agent, les MCP et tout sont gérés : l'intégration n'est pas encore
top, ni son utilisation, ni même l'aspect de l'application. » And first: « dans le lanceur il
faut faire Échap pour sortir du mode Sherlock, ce n'est pas rapide » (fixed by lot A-40).

This page looks at the launcher, Sherlock's application and the way his tools are managed as
someone who lives in Raycast or Alfred would, after A-33's audit of Sherlock's own surfaces
(`docs/design/sherlock-audit.md`), whose lots A-34 to A-39 are done. It ranks what is left and
plans the lots that follow (A-42 to A-49).

**How it was looked at.** The code (`desktop/launcher`, `desktop/sherlock-app`,
`sherlock/sherlockd/src/main.rs` and `mcp.rs`, `desktop/compositor/src/input.rs`,
`desktop/control-room`), the docs (`docs/launcher.md`, `docs/sherlock-app.md`,
`docs/sherlockd.md`, `docs/sherlock-everywhere.md`, ADRs 0015, 0031, 0058, 0061), and the
launcher's and the application's captures. The others are described from their public
behaviour as of late 2026: nothing of theirs is copied, only the expectations they set.

## What the others set as the expectation

### Launchers

| | Raycast (and Raycast AI) | Spotlight, macOS Tahoe | Alfred | Windows 11, Copilot key | Our launcher |
| --- | --- | --- | --- | --- | --- |
| Summon | One hotkey; a second one for Quick AI | Cmd+Space | One hotkey | The Copilot key opens Copilot (it sends Shift+Super+F23; it can be given to another application) | Super alone or Super+Space; no key opens Sherlock |
| Empty query | Favourites, then recent commands and apps | Suggestions, recent apps and documents | Nothing, or recent files with a key | Recent and recommended | Nothing (since A-40: « Reprendre la conversation » when there is one) |
| Ranking | Learns from what is chosen (frecency): « te » becomes Terminal after a few starts | Learns, per prefix | Learns, per query | Learns | Static scoring of the names; never learns |
| Sources | Apps, files, settings, windows, clipboard history, emoji, calculator with units and currencies, quicklinks, snippets, extensions | Apps, files, settings, actions of apps, clipboard history, calculator, units, quick keys | Apps, files with navigation, web searches, clipboard, snippets, workflows | Apps, files, settings, web | Apps, files (its own walk of the home folder), system commands, calculator, Sherlock. No settings pages, windows, clipboard, emoji, units |
| Actions on a result | Cmd+K: every action of the result (open with, reveal, copy path, quick look, move to trash…) | Actions under the result, Cmd+Return reveals | → opens the file's actions | Right click | A right click pins an application to the dock; nothing else |
| AI | Tab hands the query to Quick AI, a new chat each time; « Continue in chat » | Apple Intelligence through Siri, not in the search | — | Copilot is a separate app | Tab hands the query to Sherlock's panel (since A-40, a new conversation each time; « Continuer dans Sherlock » to the app) |
| Keyboard | Everything: Cmd+K, Cmd+number, Tab, Cmd+, | Mostly | Everything | Partly | Arrows, Enter, Tab, Escape; no action key |

### Chat applications

| | Claude Desktop | ChatGPT desktop | Sherlock's application |
| --- | --- | --- | --- |
| Summon | Double Option: a floating quick entry | Option+Space: a bar that grows into the chat | Its window from the dock; the launcher's panel from Tab |
| Composer | Multi-line, attach button, drop files and images, paste a screenshot | Same, plus « work with apps » and screenshots | Multi-line, writable while he answers (A-34); files only from Evidence or `--attach`: **no drop, no paste of an image, no « Joindre »** |
| Answer | Streams, Markdown, code with copy, copy and retry | Same, edit a request | Streams, Markdown, code with its language and « Copier », « Copier la réponse », « Réessayer » (A-34). **No edit of the last request** |
| Tools | Each call a collapsible block; approval in place; per-tool « Always allow », « Needs approval » | Few tools | A stream of steps (A-31), consents in the compositor's window (safer, A-35 says where it is) |
| History | Search, star, projects | Search, pin, projects | Search, pin, rename, delete, projects (A-28, A-37) |
| Settings | Cmd+, : model, connectors, developer (config file, logs) | Same | In Control Room's « Sherlock » page (presences, alerts, memory); **nothing about his tools** |

### Managing tools: MCP clients

Claude Desktop's « Connectors » and « Developer » settings are the reference of an MCP client:
a list of servers with their state (running, failed) and their logs; « Add custom connector »
by URL; local servers from a JSON file (`claude_desktop_config.json`, `{"mcpServers": {"name":
{"command", "args", "env"}}}`) that every MCP server's README documents; each server switched
on or off; each tool switched off or given « Always allow » or « Needs approval ». Cursor,
VS Code and Zed read the same shape of file.

**Sherlock has none of it.** His servers are written in `sherlockd` (`servers()` in
`src/main.rs`): the user cannot add one, cannot switch one off, cannot see which tools he has.
The client already treats any server it did not write as third-party (`Trust::ThirdParty`: its
annotations ignored, every tool destructive, so every call asked and held, ADR 0015 and 0031),
which is the safe base an MCP manager needs.

## The problems, ranked by impact

### P1: in the way every day

1. **Sherlock's panel was a mode the launcher stayed in** (Escape only). Fixed by A-40: Super
   or Super+Space come back to a new search, every opening is a search, « Reprendre la
   conversation » or Tab bring it back.
2. **No key opens Sherlock.** Raycast has a hotkey for Quick AI, ChatGPT Option+Space, Claude
   a double Option, Windows a key of its own. Ours is a Tab away, after typing. Laptops sold
   since 2024 have a Copilot key that does nothing here.
3. **The user's own MCP servers cannot be added.** Everything that makes Claude Desktop useful
   to a power user (GitHub, a database, a browser, a notes app) is out of Sherlock's reach, and
   nothing shows which tools he has.
4. **The launcher never learns.** The application started ten times a day is not ranked above
   one never started, and an empty query shows nothing to start again.

### P2: costs time

5. **No settings pages in the launcher.** « wifi », « bluetooth », « fond d'écran » find
   nothing, though the board has a « Réglages » section and Control Room opens on any page
   (`control-room --page`).
6. **No actions on a result**: reveal a file in Evidence, copy its path, open it with another
   application, ask Sherlock about it. Raycast's Cmd+K and Alfred's → are what power users
   reach for most after Enter.
7. **Nothing can be dropped on Sherlock's application**, nor an image pasted: a screenshot's
   thumbnail, a log from Evidence. Inquiry takes drops since T-03; the same code serves here.
8. **No edit of the last request** in the application (Up in the empty field, as ChatGPT).

### P3: completes the picture

9. More sources: open windows (switch to one), the clipboard history (the compositor keeps
   it, Super+V), emoji, units and currencies in the calculator, web search quicklinks.
10. Sherlock from a selection (the primary selection, with the Sherlock key) and from a
    screenshot's thumbnail (« Demander à Sherlock » beside « Copier »).
11. Per-tool « Toujours autoriser » for a third-party tool: only once the journal shows what
    it did, and never for a tool that reaches outside the machine (ADR 0031's rule).
12. Extensions and quicklinks of the user's own.

## What is good and stays

- The launcher's speed and motion: resident, about 10 ms to its first frame, the rows and the
  selection on springs (P-02).
- The consent window drawn by the compositor, held for a destructive step: no chat
  application is as safe. An MCP manager must keep every third-party call behind it.
- The stream of steps, the journal, « Continuer dans Sherlock ».

## The lots

| Lot | What | Problems |
| --- | --- | --- |
| A-40 | The launcher never stays in Sherlock's panel (done) | 1 |
| A-42 | A key for Sherlock: Super+S, the Copilot key and the assistant key open his panel; with a query typed, they hand it over | 2 |
| A-43 | The user's MCP servers in `sherlockd`: `mcp.json` in Claude Desktop's shape, each third-party, switched on or off, a tool switched off; `sherlockd --mcp-check` (ADR 0070) | 3 |
| A-44 | Control Room's « Serveurs MCP » page: Sherlock's own servers and the user's, add by command, switch, per-tool switches, a check with its state and its log, import of Claude Desktop's file | 3 |
| A-45 | The launcher learns: what is chosen ranks first next time (frecency, kept in a small file), recent applications on an empty query; Control Room's pages as « Réglages » results | 4, 5 |
| A-46 | Actions on a result (Ctrl+K or →): open, reveal in Evidence, copy the path, open with, ask Sherlock about it | 6 |
| A-47 | Sherlock's application takes drops (files, images) and pasted images; Up edits the last request | 7, 8 |
| A-48 | More sources: windows, clipboard history, emoji, units | 9 |
| A-49 | Sherlock from a selection and from a screenshot's thumbnail | 10 |

Left for later: per-tool « Toujours autoriser » (11), MCP servers by URL (the client speaks
stdio only, `docs/sherlockd.md`), extensions (12).
