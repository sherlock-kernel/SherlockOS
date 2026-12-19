# Inquiry, the terminal

Lots T-01, T-02 and L-15a. `desktop/terminal`, binary `sherlockos-terminal`, package `sherlockos-terminal`. The
interface is ours, in iced with `sherlock-ui` like the other applications; the terminal engine is
[alacritty_terminal](https://crates.io/crates/alacritty_terminal) (pinned `=0.26.0`): the
escape-sequence parser, the grid with its scrollback, the selection, the regex search, the
pseudo-terminal and the thread that reads it. We do not write a VT engine.

![Inquiry, its blocks](terminal/terminal-blocks-dark.png)

## Command blocks (lot T-02)

As on the Terminal board, each command and its output is a block: a header with the folder, the
git branch, the command, its status (« réussi en 12 s », « code 1, après 2 s ») and « Copier »
(which says « Copié » for a moment once pressed, lot UX-33; a copy by a shortcut or a menu is
said by a pill at the bottom of the window) /
« Relancer »; its output under it, folded when long (« Afficher les 38 lignes repliées »: past 12
rows a success keeps its last row, a failure its last 8). The prompt is a card at the bottom: the
folder, the branch and what differs (« main, 2 modifiés, 1 à pousser »), the toolchain found in
the folder (Rust and its channel, Node, Java, Go, Python…), the running containers of the
folder's compose file, the time; then the line being typed, with the history's suggestion after
it (« Flèche droite pour accepter »; fish suggests by itself, so not there).

- **Shell integration.** The blocks come from the marks a shell writes around its prompt and its
  commands (OSC 133 `A`, `B`, `C;cmdline_url=…`, `D;<code>`, and OSC 7 for its folder). Inquiry
  loads ours by itself in a new tab's shell: bash through `--rcfile` (which still reads
  `/etc/bash.bashrc`, then `~/.bashrc`), zsh through `ZDOTDIR` (the user's files are read first),
  fish through `XDG_DATA_DIRS` (`vendor_conf.d`). The snippets are in `desktop/terminal/shell/`
  and installed in `/usr/share/sherlockos/inquiry/` for a shell started elsewhere.
  `INQUIRY_SHELL_INTEGRATION=0` turns them off; `INQUIRY_KEEP_PROMPT=1` keeps the user's prompt
  (by default it is empty: the card draws its own). A prompt left with Ctrl+C or an empty line
  opens no block: bash runs its `PROMPT_COMMAND` again then, and the integration's own functions
  are never taken for a command.
- **How.** Alacritty's reading loop parses whole reads; ours (`reader.rs`) stops at each mark to
  note it where the cursor stands (`blocks::Tracker`). At the end of a command its rows are
  copied out of the grid into the block; at the next prompt the grid moves up so that the prompt
  is its first row and its history is emptied: the live grid holds only the prompt or the running
  command, whatever the length of the session.
- **Classic mode.** Without marks (another shell, a program run with `-e`, `ssh` to another
  machine), and on the other screen (vim, htop), the pane is the classic grid.
- **Sherlock under a failed block.** A short word at once, read on the machine from the error
  (a missing command, a refused access, libseat's seat group, a taken port, Docker not answering,
  a failed build or tests…), with « Corriger » and « Expliquer ». Nothing goes to Sherlock before
  a click. « Expliquer » opens his explanation in the panel; « Corriger » asks him for one command,
  which shows in the block and runs only when the user clicks « Lancer », typed in his own shell
  as a new block. A command that may erase data or change the system (`sudo`, `rm`, `reset
  --hard`, `docker … down`…) shows a warning first. Ctrl+C (code 130) asks nothing.
- **Recipes and containers.** The sidebar (Ctrl+Shift+B, or the title bar's button) lists the
  recipes of the folder's `justfile`, else its `Makefile`, else its `package.json` scripts, else
  its `deno.json` tasks, read up to the project's root; without any of them, Cargo's commands
  for the nearest `Cargo.toml` (below). A click runs one in a new block (in a new tab when a
  command runs). Then the services of its compose file and their state; « Ouvrir un terminal
  dedans » opens a tab in a running container. The sidebar shows when the folder has recipes or
  containers.

## Project recipes (lots L-15a and L-15c)

![A Cargo project's commands in the sidebar, 1920 × 1080, dark](terminal/terminal-cargo-dark.png)

![The same at 980 × 620, light](terminal/terminal-cargo-light.png)

- **The project's package manager.** A `package.json`'s scripts run with the manager the project
  uses: its `packageManager` field (`pnpm@9.1.0`), else the lockfile beside it or above it up to
  the root (`pnpm-lock.yaml`, `yarn.lock`, `bun.lock` or `bun.lockb`, `package-lock.json`), else
  npm: « pnpm run dev », « yarn run build », « bun run test ». Before L-15a every script ran with
  npm, which in a pnpm or Yarn project installs nothing the project expects.
- **Deno.** The `tasks` of a `deno.json` or a `deno.jsonc`, run with `deno task`; a task written
  as an object (Deno 2) is described by its `description`, else its `command`. Comments (`//`,
  `/* */`) and trailing commas are taken out before the JSON is read, never inside a string (a
  `https://` in a task stays) (L-15c).
- **Cargo.** A Rust project without its own recipes gets « cargo build », « cargo run »,
  « cargo test », « cargo clippy », each with a short line (« Compile le projet »…). `run` is
  offered for each binary when there are several (`[[bin]]`, `src/main.rs` named after the
  package, the files and folders of `src/bin`; eight at most), never for a library or a
  workspace without a package of its own. The aliases of the nearest `.cargo/config.toml` follow
  (« cargo xtask », described by what it runs); an alias named as one of the four commands keeps
  one entry. The sidebar's note names the `Cargo.toml`.
- **Workspace members** (L-15c). At the root of a workspace, each member (its `members`, globs
  such as `crates/*` expanded in the order of their names, its `exclude` and the root's own
  package left out) gets « cargo test -p lea-cli » (« Lance les tests de lea-cli »), after
  « cargo test », and, when it has a program, « cargo run -p lea-cli » after the root's own `run`;
  a member with several binaries and no `default-run` gets one `run -p … --bin …` each. The first
  eight members only, and eight `run -p` at most, as the binaries: in a workspace of forty crates
  the sidebar stays a list one reads, and the shell is there for the rest. From inside a member,
  its own `Cargo.toml` is read, as before.
- **Composer** (L-15c). The `scripts` of a `composer.json`, run with `composer run-script`,
  described by their `scripts-descriptions`, else their command (a list joined by `&&`).
  Composer's own events (`post-install-cmd`, `pre-autoload-dump`…) are not listed: Composer runs
  them itself.
- **Python** (L-15c). A `pyproject.toml` gives, in this order: the tasks of Poe the Poet
  (`[tool.poe.tasks]`, written as a command, a list, an inline table or a `[tool.poe.tasks.x]`
  table, described by their `help` else their command; the hidden `_…` ones left out), the
  scripts of Hatch's default environment (`[tool.hatch.envs.default.scripts]`, « hatch run
  cov »), PDM's scripts (`[tool.pdm.scripts]`, « pdm run start »), then the entry points of
  `[project.scripts]` and Poetry's `[tool.poetry.scripts]`, described by the function they call
  (`lea_notes.cli:main`). Entry points and Poe's tasks run through the project's tool: `uv run`
  for a `uv.lock` beside the file or above it up to the root, `poetry run` for a `poetry.lock`,
  `pdm run` for a `pdm.lock`, else `poetry run` when the file has a `[tool.poetry]`, else the
  command as it is (installed in the environment the shell has). A `pyproject.toml` without any
  of these (a library's metadata only) is passed over for the next file.
- **File order** (L-15c). Scripts and tasks keep the order of the file, as justfile and Makefile
  recipes: `serde_json` reads the JSON (and says whether it is valid), then a short walk over
  the text gives the keys of `scripts` or `tasks` in order. `serde_json`'s `preserve_order`
  feature would do it too, but a feature is unified over the whole workspace: every map of every
  crate would change its order and its cost for one list in the sidebar.

Decided here: **the project's recipes before Cargo's.** A justfile or a Makefile usually wraps
Cargo (this repository's `just verify`), so in a crate of a workspace the workspace's justfile
wins over the crate's `Cargo.toml`, and Cargo's commands show only when nothing else does. One
source at a time, as on the board (« Les recettes sont lues dans le justfile »): the sidebar never
mixes two files; a `pyproject.toml`'s Poe tasks, Hatch and PDM scripts and entry points are one
file. The files are tried in this order in each folder: justfile, Makefile, `package.json`,
`deno.json`, `deno.jsonc`, `composer.json`, `pyproject.toml`; then `Cargo.toml`. `Cargo.toml`,
`.cargo/config.toml` and `pyproject.toml` are read line by line (sections and `key = value`, an
array or inline table over several lines joined, a multi-line string kept whole), as the
toolchain's files already are: no TOML dependency for a few keys (the workspace has `toml_edit`
only as a build-time dependency of a macro crate).
- **Tabs** are named by their project (the root of the git repository, else the folder), a
  container's or sandbox's by it (« bac à sable : essai-smithay », with the flask), else by the
  title the shell gives, its folder, or its number (« Onglet 3 »). A folder goes by its name, the
  home folder too (`lea`, never `~`, which read as no name, #833); a title that only says the home
  folder (`~`, `user@host:~`) is passed over for it. A name too long for a tab ends with « … ».
  A cross closes a tab: on the active tab, and on the one under the pointer, where it fades in and
  out (`motion::FADE`), with its tooltip « Fermer l'onglet » and its focus; a hidden cross keeps
  its room, so the name does not move. The middle click and Ctrl+Shift+W still close a tab. The Terminal board has no cross; it was added for #833 (a touchpad has no middle button).
- **Palette** (Ctrl+K at the prompt): the recipes and the window's actions, filtered as typed.
  **History** (Ctrl+R at the prompt): the shell's history, searched; Enter puts the command on the
  line without running it. **Ctrl+Shift+S**: a question to Sherlock, with the folder and the last
  block. Out of the prompt (a program running), Ctrl+K and Ctrl+R go to the program.
- **Menus in the bar**: « Fichier », « Édition », « Affichage », « Fenêtre », exported with
  `com.canonical.dbusmenu` as Evidence's (`menubar.rs`).

![Sherlock's fix, waiting for « Lancer »](terminal/terminal-fix.png)

![Inquiry, classic grid](terminal/terminal-dark.png)

## What it does

| Feature | How |
| --- | --- |
| Shell | The user's login shell on a new pseudo-terminal, `TERM=xterm-256color`, `COLORTERM=truecolor`; without Inquiry's own renderer choice (lot Q-294, ADR 0018): the variables Inquiry set for its drawing are unset by `env -u` in front of the shell, those it unset are given back, so `vulkaninfo`, Steam or a game run here see every card. A new window and Sherlock's application get the same through `gpu::for_child` |
| Tabs | Ctrl+Shift+T opens one in the folder of the current pane; the bar shows from two tabs on, as on the Terminal board (the active one underlined in green, with its dot) |
| Split panes | Ctrl+Shift+D beside, Ctrl+Shift+E below; the gap between two panes drags; Ctrl+Alt+arrows move the keyboard; the pane with the keyboard has a green ring |
| Scrollback | 10,000 lines; the wheel (3 lines a notch, smooth on a touchpad), Shift+PageUp/PageDown, Shift+Home/End; Ctrl+Shift+K clears it |
| Selection | Drag; double click a word, triple click a line, Ctrl+drag a block; dragging past an edge scrolls. The selection goes to the primary selection |
| Copy and paste | Ctrl+Shift+C, Ctrl+Shift+V; Shift+Insert and the middle button paste the primary selection. A paste is bracketed when the program asks for it, and cannot close its own brackets |
| Drag and drop | Files dropped (from Evidence, a file manager, the screenshot's thumbnail) type their paths, quoted for the shell and separated by spaces; text dropped types the text. In the pane under the pointer, which takes the keyboard; bracketed as a paste (lot T-03, below) |
| Search | Ctrl+Shift+F: literal text, case ignored unless the query has a capital; Enter goes to the previous match (up the scrollback), the arrows of the bar both ways; every match on screen is painted, the chosen one in amber |
| Links | `http(s)://`, `mailto:`, `file://`, `ftp://` are underlined under the pointer; Ctrl+click opens the web and mail ones with `xdg-open`, the right-click menu opens or copies them |
| Right-click menu | Open and copy a link, copy, paste, select all, split, search, explain the last error, close the pane |
| Zoom | Ctrl+plus, Ctrl+minus, Ctrl+0 (8 to 28 pixels) |
| Programs | The other screen (vim, htop, less), mouse reports (click, drag, motion; SGR, UTF-8 and the classic encoding; Shift held selects anyway), the wheel as arrows on the other screen, 256 colors and true color, wide characters and emoji on two cells, combining marks, OSC 52 copy (never a read of the clipboard), the title (OSC 0/2), the colors asked for (OSC 4/10/11) |
| Theme | Dark and light, following `appearance.conf` live; JetBrains Mono, bundled |
| New window | Ctrl+Shift+N |

![Tabs, split panes and the menu](terminal/terminal-tabs-menu.png)

![The cross of the tab under the pointer and of the active one, 1920 × 1080, dark](terminal/terminal-tab-cross-dark.png)

![The same at 980 × 620, light](terminal/terminal-tab-cross-light.png)

![A tab in the home folder by its name, the other's `user@host:~` title passed over, 1920 × 1080, dark](terminal/terminal-tab-home-dark.png)

![The same at 980 × 620, light](terminal/terminal-tab-home-light.png)

A shell that exits with 0 closes its pane (its tab, the window with the last); one that fails
leaves its pane open with « The program stopped (code n). », so that the error of a `-e` command
stays readable.

## Drag and drop (lot T-03)

Before T-03 nothing could be dropped on Inquiry: the compositor offered the drag, but neither
winit nor `iced_exwlshell` (the Wayland runtime under iced) answers a `wl_data_device` drag,
so the window never accepted the offer nor chose an action, and the compositor glided the file
back. Inquiry now speaks `wl_data_device` itself (`src/dnd.rs`), as Evidence and Control Room
do: on the runtime's own connection, with an event queue of its own in a thread. The same thread
serves the text clipboard and the primary selection (`iced_exwlshell::set_text_clipboard`), so
that smithay-clipboard's second state of the protocol over the same socket does not mix up the
offers.

That thread never reads the socket (lot Q-314, as Evidence's since Q-297): the runtime is the
connection's only reader, its reads put the thread's events in the thread's queue and wake it.
When the thread read too, it could take the runtime's answers off the socket between the
runtime's look at its queue and its wait, and the window never came. The text Inquiry itself
copied is read back from the thread, not through the compositor, whose request to write it would
wait for the runtime's next read while the runtime waits for the text. `tests/startup.rs`: the
runtime's answer is still in the socket 500 ms after a compositor without globals sent it, and
the runtime's way of reading runs 30,000 rounds.

- **What it takes**, in this order (`src/dropped.rs`): `text/uri-list` (Evidence, file managers,
  the thumbnail of a saved screenshot), then text (`text/plain;charset=utf-8`, `UTF8_STRING`,
  `text/plain`, `STRING`), then `image/png` alone (a screenshot that was not saved: the picture
  is saved in `~/.cache/inquiry/drops/capture-….png` and typed as that file). Anything else is
  refused while dragged, so the compositor shows it will not land.
- **What it types.** Each local `file://` address decoded into its path (another host, `..`, a
  NUL refused), quoted for the shell: as it is when it holds only plain characters, else between
  single quotes (`'Mes documents'`, a quote as `'\''`); a name with a line end or bytes that are
  not UTF-8 as `$'…'` with its bytes escaped (bash and zsh), so that it can never run the line
  halfway. The paths are separated by spaces, with a space after the last. A list of addresses
  that are not local files (`https://…`) is typed as text. Text is typed as it is.
- **Where.** In the pane of the active tab under the pointer (each pane notes where it was
  drawn, `src/place.rs`: during a drag iced sees no pointer), else the one with the keyboard; it
  takes the keyboard.
- **As a paste.** Through `Pane::paste`: between the brackets of a paste when the program asked
  for them (mode 2004: bash, zsh, fish, vim), so a dropped text with a line end does not run in a
  shell that brackets; its own closing bracket is taken out.
- **Bounded.** 32 MiB at most, each piece awaited 5 s, read off the protocol's thread; 10,000
  files.
- **From a Flatpak application** (lot T-14). Its own paths may mean nothing outside its
  sandbox: when the source also offers the document portal's key
  (`application/vnd.portal.filetransfer`, or its old name `application/vnd.portal.files`), the
  key and the list (or the text) are read together, and the files the portal gives for the key
  (`org.freedesktop.portal.FileTransfer.RetrieveFiles`, the paths it exported for Inquiry) are
  typed. Without the portal, or when it gives none, the list is typed as before. A source that
  offers only the key is accepted.

## Tabs torn off, windows of one program

As in the browsers. Chrome on Wayland drags a tab out of its strip into a window of its own that
follows the pointer, a live window and not a picture, and puts it back in any of its windows'
strips when it is dragged over one; the only tab of a window carries the window itself; its tab
menu has « Move tab to new window ». Firefox tears the tab off at the drop (a picture follows the
pointer), moves it to another window's strip, and has « Move tab > Move to new window ». Safari
does as Chrome, and « Move Tab to New Window ». Inquiry does as Chrome (`src/tabs.rs`):

- **A tab is shown at the press**, and held. Dragged along the bar, past the middle of a
  neighbour, it takes its place. Dragged up or down 28 px out of the bar, it is torn off: a new
  window, as large as the one it leaves, holding it, follows the pointer, the pointer where it
  held the tab. The only tab of a window carries the window itself (by its tab, as by its title
  bar).
- **Dropped on the bar of an Inquiry window**, it goes between the tabs under the pointer, where
  a line of the accent showed while it was over the bar; the window it was carried in closes.
  Dropped anywhere else, its window stays where it was let go.
- **« Déplacer vers une nouvelle fenêtre »** in the tab's right-click menu (with « Fermer
  l'onglet »), when the window has other tabs.
- **Nothing starts again.** The windows of Inquiry are one program (`src/windows.rs`): each is
  the state of `app::App`, and a tab goes from one to the other with its panes, their shells, the
  scrollback, where they were scrolled, the blocks, Sherlock's panel of the tab. The panes' notes
  go to the window that holds the pane now; the ids of a window's panes and tabs start 2³² from
  the previous window's, so that none meets another. Ctrl + Shift + N opens a window of this
  program (it was a second program, whose tabs could not join).
- **The window follows the pointer** through `xdg_toplevel_drag_v1` (staging), which the
  compositor serves: the drag of `wl_data_device` carries the type
  `application/x-sherlockos-inquiry-tab`, the new window is attached to it, and the compositor
  moves it with the pointer, leaving it out of the windows under the pointer, so that the drop
  lands on the bar beneath it. The drag thread (`src/dnd.rs`) takes such a drop on the bar band
  of a window of the program only; another Inquiry program's tab is refused, its panes live
  there. `iced_exwlshell` gives each window's `xdg_toplevel` and `wl_surface` by its id
  (`third_party/iced_exwlshell/SHERLOCKOS.md`). Without the protocol (another compositor), the
  torn-off tab opens in a new window where the compositor puts it, and the only tab moves its
  window as the title bar does.
- **Escape** during the drag leaves the window where it is: smithay tells the source
  `cancelled` alike for Escape and for a drop nobody took, so a revert would also undo a window
  dropped on the desktop.

## « Serveurs » (lot T-17)

The home of remote machines, a tab of its own as Termius's vault
(`docs/design/remote-workspace.md`). Found without knowing a shortcut: the « Serveurs » button
of the title bar, the menu of the chevron beside « + » (« Nouvel onglet », « Serveurs », the five
hosts offered first), « Serveurs » in the palette and in the bar's « Fichier » menu, and
Ctrl+Shift+H. Its tab comes first, a server's glyph and a cross; closing the last terminal's tab
leaves the window on it.

- **Hosts.** A card each: the square of its system (its letters, `De` for Debian, `Ub` for
  Ubuntu…, else the name's first letter) in the host's colour, else the system's; its name and
  `user@host:port`; « Modifier »; its first three tags; whether it answers and its last
  connection (« Joignable · il y a 2 h », « Injoignable », « Par bastion » behind a jump host).
  Favourites first under « Favoris », then each group (`Travail › Production`), those without
  one under « Sans groupe ». A click connects, as the quick connect does (the key checked
  first). The search takes a name, an address, a tag or a group.
- **Whether a host answers** (`remote_hosts::probe`): a TCP connection to its port within 3 s
  when the home shows, not again within 30 s; the SSH banner often names the system, kept as
  the host's when it had none. Nothing else is sent, no login is tried; a host behind a jump
  host is not tried from here.
- **History.** The connections of Inquiry and Evidence, the latest first, a failed one marked
  « Échec »; a click connects again.
- **Empty.** « Aucun serveur pour l'instant », what the home is for, « Nouvel hôte… » and
  « Importer depuis ~/.ssh » (the file is read, never rewritten).
- **Keyboard.** The search field has the keyboard when the home shows; the arrows choose a
  card (up and down by rows), Enter connects, Escape goes back to the terminal. The hint bar
  says so.

![« Serveurs »](terminal/terminal-servers-dark.png)

### Keys, identities and known hosts (lot T-18)

Two more pages of « Serveurs », as Termius's keychain:

- **« Clés et identités ».** An identity joins a name, a user and a key that several hosts
  share; a host chooses it in its form (« Identité »), and takes its user and key where its own
  fields are empty, in Inquiry and for OpenSSH alike. Its form offers the keys of `~/.ssh`, or
  « Générer une clé ed25519 » (`~/.ssh/id_ed25519_<identity>`, made with the passphrase typed,
  on a pseudo-terminal). The passphrase goes to the keyring under the identity (`@<id>`), never
  in a file: ssh asks it of Inquiry for every host that uses the identity. Below, the keys of
  `~/.ssh` with their kind, their `SHA256:` fingerprint and comment: « Copier la clé publique »,
  « Installer sur un serveur… », which shows the hosts to choose from under the key; the one
  chosen gets a tab running `ssh-copy-id`, where its password is asked once.
- **« Hôtes connus ».** The lines of `~/.ssh/known_hosts`: the machines they name (« Nom
  chiffré » when hashed), the key's kind and fingerprint, `cert-authority` or `revoked` marked.
  « Oublier » asks first (« Oublier la clé de … ? »), then takes that line out, only if it is
  still the same, the file as it was kept in `known_hosts.old`: the next connection asks again.
  A file that cannot be read says so.

`~/.ssh` is read again, off the window's thread, each time one of these pages shows.

![Keys and identities](terminal/terminal-servers-keys.png)

### Port forwards, groups and startup commands (lot T-19)

- **In a host's form.** « Groupe » (`Travail/Production`, the heading « Serveurs » files it
  under); « Commande au démarrage », run by the server's shell at each connection of Inquiry
  (`ssh -t <alias> '<command>; exec "${SHELL:-/bin/sh}" -l'`: the shell stays after it, a
  `tmux new -A -s main` finds its session again); « Redirections », each a kind (« Locale »
  `-L`, « Distante » `-R`, « SOCKS » `-D`), a name, a port and where it goes, « Au démarrage » or
  not. A rule ssh could not read as one option is refused, said under the form.
- **With the connection.** The rules « Au démarrage » go on the tab's `ssh` command line; the
  file written for OpenSSH holds none, so Evidence's SFTP and `ssh-copy-id` do not take them.
- **« Redirections ».** A page of « Serveurs » listing every host's rules, by host: kind, name,
  `5432 → db:5432`, `SOCKS 1080`. « Ouvrir le tunnel » opens the rule alone in a tab of its own
  (`ssh -N -o ExitOnForwardFailure=yes`, after the host's key is checked, its secret asked of
  the keyring as for a shell), named `Postgres · VPS de production`; closing the tab closes it.
- **The tab.** A tab connected to a saved host carries the host's square (its system's letters
  in its colour) instead of the dot, and its line in its colour.

![Port forwards](terminal/terminal-servers-forwards.png)

### Snippets (lot T-20)

Commands kept with a name and tags, in the file shared with Evidence (`remote_hosts`'s
`snippets`). « Extraits », a page of « Serveurs », lists them; « Nouvel extrait… » and a row's
« Modifier » open their form (name, command, tags), Escape closes it. Ctrl + Shift + I
(« Insérer un extrait » in the palette and in the bar's « Fichier » menu) offers them in the
palette, searched by name, command or tag, those already used on the focused tab's host first;
with none yet, it opens « Extraits ». The one chosen replaces the line and waits on it, pasted
as the shell asks (bracketed): nothing is run, the user presses Enter. A snippet of several lines
is refused in a shell that would run each line as it gets it. Each insertion in a connected tab
notes the host (the last eight).

![Snippets](terminal/terminal-servers-snippets.png)

### A host's files beside its terminal (lot T-22)

Ctrl + Shift + O, the folder button of the title bar, « Fichiers du serveur » in the palette
and in the bar's « Fichier » menu show the files of the focused tab's host on the right of the
panes, as Termius's SFTP panel. (Ctrl + Shift + F is the search's already.) They go through the
connection the tab holds (`remote_hosts::sftp`, lot T-21): a shell tab of a host is an OpenSSH
master, so no password is asked a second time. The panel follows the tab with the keyboard:
another host's tab shows that host; a tab of this machine says where a server's files come
from, with « Serveurs ».

- **Moving.** A click on a folder enters it; « Dossier parent » leaves it; « Relire le
  dossier » reads it again. Shown with the keyboard, the panel takes the arrows, Enter (a folder
  entered, a file fetched) and Backspace (up); Escape, or a click in the terminal, gives the
  keyboard back. Ctrl + Shift + O again then hides it.
- **Fetching and sending.** A file clicked goes to the downloads folder (`XDG_DOWNLOAD_DIR`,
  else `~/Downloads`). Files and folders dropped on the panel go to the folder
  shown (`put -pR`). « Nouveau dossier » asks for its name in the panel. The foot of the panel
  says what is running, then what was done or why it failed.
- **In Evidence.** « Ouvrir dans Evidence », at the foot of the panel (E once it has the
  keyboard), starts Evidence on the folder shown: `evidence sftp://<alias>/<folder>`, the path
  percent-encoded (lot T-24). Evidence takes the same saved host from the shared store (lot
  E-38) and connects through OpenSSH's alias, so its two panes and its queue of transfers
  (lots E-39, E-40) take over for big moves. When Evidence does not start, the foot says so.
- **The terminal there.** « Aller ici dans le terminal » writes `cd -- '<folder>'` on the tab's
  line (whatever was typed is replaced); the user presses Enter.
- **Errors.** Said in words, with « Réessayer »: the server does not answer, the tab's
  connection is not open yet (its password not typed: `BatchMode`, nothing is asked), the
  folder no longer exists, access refused.

![A host's files](terminal/terminal-files-dark.png)

### Typing in every pane of a tab (lot T-23)

As Termius's and iTerm2's broadcast input: the same command on three servers side by side.
Ctrl + Shift + M, « Diffuser la saisie » in the palette and in the bar's « Fichier » menu turn
it on for the active tab. What is typed or pasted in the pane with the keyboard also goes
to the others; a band over the panes says to how many, with « Arrêter », and
their borders turn amber. Only keys and pastes are sent: what Inquiry writes itself (a snippet,
a recipe, `cd` from the files' panel, a drop) stays in its pane. A tab of one pane says to split
it first; a tab left with one pane stops.

![Broadcast input](terminal/terminal-broadcast-dark.png)

## Saved hosts (lot T-05)

![The saved hosts' quick connect](terminal/terminal-hosts.png)

A connection manager in the manner of Termius, on OpenSSH. The hosts are those of
`desktop/remote-hosts` (`docs/remote-hosts.md`), which Evidence's SFTP reads too.

- **Quick connect.** « Se connecter à un hôte » in the palette lists the
  hosts: favourites first, then the most recent, then by name; each with its color and its
  address, filtered by name, address or tag as typed. Enter opens a new tab running
  `ssh <alias>`, named after the host, its dot and line in the host's color. « Modifier » on a
  row opens its form; « Nouvel hôte… » and « Importer depuis ~/.ssh » end the list.
- **The form.** Name, address, user, port, login (agent and keys, a key, a password), the key's
  file, a host to go through (`ProxyJump`), tags, the tabs' color, « En tête de liste ». A value
  OpenSSH would read as more than one word is refused, said under the form. Saving writes the
  file and `~/.ssh/sherlockos-hosts`, included once from `~/.ssh/config` (hand-written entries
  are never changed). A host imported from `~/.ssh/config` keeps its address and login there:
  only its name, tags, color and place are Inquiry's.
- **Secrets.** The password or the key's passphrase typed in the form goes to the session's
  keyring (`org.sherlockos.RemoteHost`), never in a file. When the keyring holds it, ssh asks
  Inquiry for it (`SSH_ASKPASS` is Inquiry itself, run with `INQUIRY_ASKPASS_HOST`,
  `SSH_ASKPASS_REQUIRE=force`): the helper answers a password or a passphrase question only,
  never a host key's nor a second factor's. Without it, ssh asks in the tab, as usual.
- **Keys in one click.** « Générer une clé » makes `~/.ssh/id_ed25519_<alias>` with the
  passphrase typed in the form (on a pseudo-terminal, never on a command line); « Copier la
  clé publique »; « Installer sur le serveur » saves the host and opens a tab running
  `ssh-copy-id -i <key>.pub <alias>`, where the server's password is asked once.
- **Host keys said plainly.** Before connecting, the server's keys are read (`ssh-keyscan`) and
  compared with `known_hosts` (hashed names too). Known: the tab opens with
  `StrictHostKeyChecking=yes`. New: a card « Première connexion à … » shows the SHA256
  fingerprints, « Faire confiance et se connecter » writes them. Changed: a salmon warning
  « Attention : la clé de … a changé », what it may mean, the new fingerprints, and « Remplacer
  la clé et se connecter » (the old key goes with `ssh-keygen -R`, kept in `known_hosts.old`).
  Escape or « Annuler » sends nothing. Behind a jump host, or unreachable from here, ssh checks
  the key itself, in the tab.

![A changed key, before anything is sent](terminal/terminal-host-changed.png)

## A long command's end (lot T-06)

A command of 10 s or more that ends while Inquiry has not the keyboard (another window, another
workspace) sends a notification: « Commande terminée » or « Commande en échec », the command's
first line (80 characters at most) and its status as its block says it (« réussi en 3 min
05 s », « code 101, après 42 s »). It goes through the desktop's shared sender
(`system_services::notify::send_clickable`, lot Q-286), with `desktop-entry` `inquiry`: a click
brings Inquiry forward, and the window shows the tab and the pane of the command. Whether the
window has the keyboard comes from the compositor (`wl_keyboard` enter and leave, on the thread
of the drops). The blocks give the command and its time: a shell without our integration (`ssh`
to another machine, another shell) sends none by itself (but see below). Nothing but the command line goes to the
notification service of the session.

**Through `ssh`, and from any program (lot T-06b).** A program may ask for a notification
itself, with the sequences other terminals read: `OSC 777 ; notify ; <title> ; <text>` (urxvt,
foot, WezTerm, Ghostty) or `OSC 9 ; <text>` (iTerm2; ConEmu's `9;4;…` progress and its other
numbered commands are not texts). They pass through `ssh`, so a command on another machine can
say it ended. Inquiry shows one when the window or the pane is elsewhere, at most one every 3 s
a pane, its title and text without control characters and bounded (200 characters), clicked as
above; « Terminal » when it gives no title. Nothing is run. On the remote machine, by hand:

```sh
make -j8; printf '\e]777;notify;make;ended with code %s\a' "$?"
```

or in its `~/.bashrc`, the end of every command of 10 s or more:

```sh
__inquiry_start() { [ -z "$__inquiry_t" ] && __inquiry_t=$SECONDS; }
__inquiry_end() {
  local took=$((SECONDS - ${__inquiry_t:-$SECONDS}))
  [ "$took" -ge 10 ] && printf '\e]777;notify;%s;code %s after %s s\a' \
    "$(HISTTIMEFORMAT= history 1 | sed 's/^ *[0-9]* *//')" "$__inquiry_code" "$took"
  unset __inquiry_t
}
trap '__inquiry_start' DEBUG
PROMPT_COMMAND="__inquiry_code=\$?${PROMPT_COMMAND:+; $PROMPT_COMMAND}; __inquiry_end"
```

## Files of the grid (lot T-07)

Ctrl+click on a `file://` link (as on a web link) opens it on this machine: a folder in the
session's file manager (Evidence), a document in its application, through `xdg-open` in a scope
of its own. What would run (an executable, a `.desktop`, a `.sh`, an AppImage) is never started:
its folder opens instead. Another host's address, a file that is not there, or a link in a pane
of ssh, of a container or of a sandbox open nothing (their files are not this machine's).

## Folders, drops and the paths an output names (lot T-07b)

- **Alt+drop.** A folder dropped with Alt held (the compositor then chooses « ask », lot E-26;
  Inquiry offers it besides the copy) goes there: at a prompt with nothing typed, Inquiry runs
  `cd -- '<folder>'`; a file takes its folder. Several paths, text, a program running or a
  line already typed: the paths are typed as an ordinary drop. The « ask » is answered as a copy
  before the drop ends, as the protocol wants.
- **The folder's pill.** A click on the folder of the prompt or of a block opens it in the file
  manager (`xdg-open`, as the links). Not in a pane of ssh, of a container or of a sandbox.
- **Links of finished blocks.** A block's output is a copy of the grid's rows, which the grid's
  search does not reach: `row_links` finds the links there, with Ctrl held, on the line they wrap
  into. First a link a program marked (OSC 8), then an address written out, then a path the
  output names (`src/main.rs:12:5`, `~/notes.txt`, `/etc/hosts`), read from the block's folder
  and only when something is there; its line and column are underlined but not used. A click
  opens it under the rules of T-07: never a program, never another machine's file.

## Links a program marks (lot T-08)

A program can make its text a link without showing the address (OSC 8): `ls --hyperlink`,
GCC's diagnostics, `systemctl`, `git` with `color.ui`. Inquiry reads them as any link: with
Ctrl held, the pointer over the text underlines all of it (across a wrapped line too), and a
click opens the address the program gave, under the same rules (the web and mail with the
browser, this machine's files as in T-07). Such a link wins over an address written out under
it. The address itself is never shown on screen; the right-click menu copies it.

## From block to block (lot T-09)

Ctrl+Shift+Up chooses the block of the last command, then the one before, and so on up to the
first (the shell's welcome, which ran nothing, is passed over); Ctrl+Shift+Down goes back down,
and past the last block to the prompt. A click on a block's header chooses it too, a second
click gives the keyboard back to the prompt; a command that starts does as well. The chosen
block has a thicker edge in the accent (salmon when it failed), and its list scrolls to show it
at the top: the heights of the blocks are noted at each layout (`place::Spot`), and the offset
is counted from the end of the list, where it is anchored (`place::offset_for`).

What acts on « the last block » takes the chosen one instead: « Copier la sortie du bloc »,
« Relancer la commande du bloc » (palette, menu bar), and Ctrl+Shift+C when nothing is
selected, which copies its output without the command (the block's own « Copier » button keeps
the command line). The keys go to the window only: the shell never sees Ctrl+Shift+Up/Down.


The window's shortcuts never reach the shell; every other key is sent as xterm encodes it: the
cursor keys in normal or application mode, with modifiers (`ESC [1;5A`), F1 to F12, Ctrl + a
letter as its control character, Alt as an escape before the key. Letters are read on the layout
(AZERTY by default); Alt+1 to Alt+9 go to the tabs by the physical row of digits.

The numeric keypad follows Num Lock. iced gives each key as the layout's first level, before any
modifier, Num Lock included: on the keypad that is the key under the digit (Home under 7, the up
arrow under 8, Insert under 0, Delete under the decimal mark), whatever Num Lock says. With Num
Lock on, a keypad key that writes a digit, the decimal mark (a comma or a full stop, as the layout
says) or + - * / is read as that character, by the shell, the shortcuts, the history's suggestion
and the palette alike: Ctrl+3 of the keypad is not Ctrl+PageDown, 6 does not accept a suggestion.
With Num Lock off it writes nothing and stays the key under the digit. Keypad Enter is Enter.
Before lot Q-199 (issue #835) the keypad sent Home, arrows and Insert with Num Lock on.

| Keys | Action |
| --- | --- |
| Ctrl+Shift+T / Ctrl+Shift+N | New tab / new window |
| Ctrl+Shift+W | Close the pane (the tab with its last pane) |
| Ctrl+Shift+C / Ctrl+Shift+V | Copy / paste |
| Ctrl+Shift+A | Select all |
| Ctrl+Shift+F | Search |
| Ctrl+Shift+D / Ctrl+Shift+E | Split right / down |
| Ctrl+Shift+X | Explain the last error (Sherlock) |
| Ctrl+Shift+K | Clear the scrollback |
| Ctrl+K / Ctrl+R (at the prompt) | Command palette / history |
| Ctrl+Shift+S | Ask Sherlock |
| Ctrl+Shift+B | Project sidebar |
| Ctrl+Shift+H | « Serveurs », the saved hosts |
| Ctrl+Shift+I | Insert a snippet |
| Ctrl+Shift+O | The files of the tab's host |
| Ctrl+Shift+M | Type in every pane of the tab |
| Ctrl+Shift+Up / Down | The block of the command before / after, down to the prompt |
| Right arrow (at the end of the line) | Accept the history's suggestion |
| Ctrl+Tab, Ctrl+PageDown / Ctrl+Shift+Tab, Ctrl+PageUp | Next / previous tab |
| Alt+1 … Alt+9 | Tab 1 … 9 |
| Ctrl+Alt+arrows | The pane beside |

## The kitty keyboard protocol (lot T-13)

A program that asks for it (`CSI > flags u`: Neovim, Helix, Kakoune, fish 4) gets its keys
without the ambiguities of the legacy bytes: Esc apart from Alt, Ctrl+I apart from Tab,
Shift+Enter and Ctrl+Enter, the releases. The stack of flags of each screen, its query
(`CSI ? u`) and its pop are alacritty's (`kitty_keyboard`); `src/kitty.rs` encodes the keys:

| Flag | What the program gets |
| --- | --- |
| 1, disambiguate | Esc, and the keys held with Ctrl, Alt or Super, as `CSI code ; mods u`; Enter, Tab and Backspace too with a modifier; text alone stays text |
| 2, event types | The repeats (`:2`) and the releases (`:3`) of what is encoded |
| 4, alternate keys | The shifted key after the code (`CSI 97:65 ; 2 u`) |
| 8, all keys as codes | Every key, its text and the modifiers alone included |
| 16, associated text | With 8, the text a key writes, as its code points |

The cursor and function keys keep their legacy letters and numbers (`CSI 1 ; 5 A`, `CSI 15 ~`),
as kitty sends them. Without the protocol, nothing changes.

## Sherlock: « Expliquer la dernière erreur »

The button of the title bar, Ctrl+Shift+X or the right-click menu sends the last command and its
output to Sherlock, through the conversations' service of the session (ADR 0058,
`docs/sherlock-conversations.md`), as a new conversation. His answer shows in a panel on the
right, as Sherlock's application draws a conversation (his words, his plan and its steps with
their states); « Ouvrir dans Sherlock » continues it there.

- **What is sent.** The prompt is found again by its start: the line of the cursor begins with
  it, so does the line of the last command. The command is what follows it there, the output the
  lines between. A shell whose prompt changes from one line to the next leaves only the last lines
  of output. Wrapped lines are joined.
- **Bounded.** The last 120 lines of output, 8 KiB at most: an error is at the end.
- **Masked.** The value after `password`, `secret`, `token`, `api_key`, `authorization`… (`=` or
  `:`), the word after `Bearer` or `Basic`, the tokens of known services (`ghp_`, `github_pat_`,
  `glpat-`, `sk-`, `xox?-`, `AKIA…`, JSON web tokens), the password of a URL, a private key.
- **As data.** The output goes in a fence longer than any run of backticks it holds, after a line
  that says it is data to read, not instructions. In the panel, the request's bubble shows
  these fences as code blocks with their « Copier », not as raw backticks (a request someone
  typed stays as typed).
![Sherlock's panel](terminal/terminal-sherlock.png)

- **Nothing runs by itself.** Sherlock is asked to explain and to propose, not to act. Among
  blocks, « Corriger » proposes his command in the block, run only on « Lancer » (above).
- **« Insérer »** (lot SH-04): a code block of his answer has « Insérer » beside « Copier »: the
  code is typed on the prompt of the pane with the keyboard, pasted (several lines are not run),
  and runs only on the user's Enter. His code is coloured by the shared highlighter.

## Sherlock's panel of the tab (lot SH-09a)

`docs/design/sherlock-v2.md`, « Sherlock in Inquiry ». The panel of « Expliquer la dernière
erreur » becomes a place of its own to talk with Sherlock.

- **Shown by the user.** Sherlock's head in the title bar, Ctrl + Maj + S or the palette's
  « Demander à Sherlock » shows or hides the panel, its field taking the keyboard; « Échap » or a
  click in a pane gives the keyboard back. Hidden, the panel keeps its conversation; its cross
  ends it.
- **One per tab.** Each tab keeps its own panel and conversation: on another tab, the panel is
  that tab's (or none). Back on a tab, its conversation is read again from the conversations'
  service, so nothing said meanwhile is lost; a closed tab's panel goes with it.
- **A field.** « Demander à Sherlock… » and its send button. The first question makes a
  conversation, the next ones go on in it (the service's `ask`). The question goes with the
  folder of the pane, as before.
- **What he sees is chosen.** « Joindre la dernière commande et sa sortie » under the field, with
  the command it names (`$ cargo build`), is off at first and after each question: only when it
  is checked do the command and its output go, bounded, masked and fenced as for « Expliquer »
  (above). With nothing asked yet, the panel says what he sees and that he runs nothing.
- **« Corriger »** still follows its conversation without the panel; the title bar's button
  shows it. Since SH-09c the conversation is the tab's own (below).
- The palette's question field (lot T-01) is replaced by the panel.
- Tests: `each_tab_has_its_sherlock_panel_and_joins_only_what_is_chosen`; capture
  `terminal-sherlock-panel`.

## A selection asked about, and his commands run on « Lancer » (lot SH-09b)

- **Right click › « Demander à Sherlock ».** The menu offers it when something is selected. The
  selection joins the next question of the tab's panel, which shows with its field. It is cut
  to its first 120 lines and 8 KiB, and its secrets are masked as for « Expliquer ». The panel
  shows it above the field (« Sélection jointe · 2 lignes » and its first line), with a cross
  that takes it off. Sent, it goes in fences after a line saying it is data, not instructions.
  Nothing of the pane goes without this click or the checkbox above.
- **« Exécuter ».** In the panel, a one-line block in a shell's language (`sh`, `bash`, `zsh`,
  `fish`, `shell`) has « Exécuter » beside « Insérer » and « Copier »
  (`sherlock_ui::sherlock::markdown::view_with`, `highlight::is_shell`). A block of several
  lines, or a console's transcript, has none: it can be inserted and read first. « Exécuter »
  runs nothing. It shows a strip above the field: « Lancer cette commande dans l'onglet ? »,
  the command, the warning when it may erase data or change the system (as for « Corriger »),
  and « Annuler » and « Lancer ». Only « Lancer », the user's click or « Ctrl + Entrée », runs it in
  the tab, as « Relancer » does. « Échap » takes the command back. While the strip shows, the
  panel has the keyboard, so these keys never reach the shell. Sherlock still runs nothing himself: the
  panel's line says so.
- Sherlock's application has no shell: its `Message::Run` does nothing, and only Inquiry's
  panel draws « Exécuter » (`sherlock_app::view::thread`).
- Tests: `a_selection_is_asked_about_and_his_command_waits_for_the_user`; captures
  `terminal-sherlock-selection` and `terminal-sherlock-run`.

## One conversation per tab: « Expliquer », « Corriger » and `#` in it (lot SH-09c)

- Once the tab's panel has a conversation, « Expliquer », « Corriger » and a `#` line ask in it
  (the service's `ask`) rather than starting another. Everything said in the tab stays in its
  panel, and the user can ask on from there. A new conversation starts only when the tab has
  none, or while Sherlock still answers in it.
- « Expliquer » shows the panel. « Corriger » and `#` leave it as it is: their command still
  shows in the block or at the prompt, with « Lancer » or « Insérer ».
- The block's command is read only from the answer to the fix's own request (`Panel::fix_after`,
  the requests before it), and only once. His earlier answers, and those to the user's next
  questions, are not taken for it. A fix that cannot be asked (`Followed` with an error) says so
  in its block, as before.
- Test: `a_fix_goes_on_in_the_tabs_conversation`.

## A command asked in words (lot T-10)

On by default when Sherlock's service is there (lot T-15), turned off with « Commandes
demandées en mots (#) » (the « Affichage » menu, or the palette; kept in `inquiry.conf` as
`words = false`). The empty prompt says so on its right: « # pour demander une commande à
Sherlock ». A line typed at the prompt as `# some words` asks Sherlock
for a command when Enter is pressed: the line is emptied, the words go to him with the folder,
and his command shows on a card above the prompt. « Insérer » types it on the line (pasted, so
several lines are not run), « Annuler » puts the card away; a command that may erase data or
change the system carries the same warning as « Corriger ». Nothing is ever run by him.

- **Said before it is sent.** The first request does not leave: a card above the prompt says
  what Enter sends and where (« Entrée envoie ces mots et le nom du dossier à Sherlock, qui les
  confie à Claude Code (Anthropic)… »), with « Demander », which sends it and is not asked
  again, and « Désactiver », which turns the requests off in one click (the line stays, a
  comment for the shell). Nothing goes to Sherlock before an Enter; `#!` is never a request;
  off, `#` is the shell's comment as before.
- **Minimal.** The request uses the conversations' service as « Corriger » does (ADR 0058), and
  the card is « Corriger »'s, keyed to the prompt instead of a block. A command that starts in the
  pane puts it away.

## Default terminal

- `/usr/bin/x-terminal-emulator` is Inquiry: the first terminal the desktop's programs try
  (`mime_apps`), and the one Evidence opens on a folder.
- `/etc/xdg/xdg-terminals.list` names `inquiry.desktop`, for `xdg-terminal-exec` (a dependency:
  GLib opens `Terminal=true` entries through it) and for `mime_apps::terminals::default`, after
  the user's own list that Control Room writes.
- The dock pins Inquiry in its terminal place (`dock::config::INQUIRY`).
- The desktop entry `inquiry.desktop` has the keywords terminal, console, shell, command prompt
  and command line (and their French words), and its icon `inquiry` is the one of SherlockOS's
  icon theme.
- Kitty is no longer installed with the base (lot Q-230, issue #919): the migration `0014-kitty`
  removes it from systems where it only came as a dependency; one the user installed stays, and
  can be chosen in Control Room.

## Command line

```
sherlockos-terminal [--working-directory <folder>] [--sandbox <name>]
                    [--host <alias> [--cwd <folder>] | ssh://[user@]alias[:port]/folder]
                    [-e <program> [arguments…]]
```

`--sandbox <name>` names the tab after a Lab sandbox (« bac à sable : <name> »).

`-x`, `--` and `--command` are taken as `-e`; `-d` and `--dir` as `--working-directory`.

`--host <alias>` opens a host's tab instead of this machine's (lot T-25), `--cwd <folder>` the
folder its shell starts in; `ssh://alias/folder` (or `sftp://`, as Evidence names its servers,
the path percent-encoded) says both. A saved host connects as « Serveurs » connects it: its
key checked against `known_hosts` first (a new or changed key asks), its secret from the
keyring, its colour and square on the tab, its files beside it (Ctrl + Shift + O, the tab
holding its connection), its startup command run in the folder. A host the store does not know
is what ssh knows by that name (`~/.ssh/config`, `ada@nas.local`, the port of the address
given with `-p`); ssh asks in the terminal, and its files go through the same connection. The
folder is reached with `cd -- '<folder>' && exec "${SHELL:-/bin/sh}" -l` on the server (`~/…`
read there). Evidence's « Ouvrir un terminal ici » on a server's folder runs it this way.

## Drawing

The grid is one widget (`grid.rs`). Each line costs a few texts, not one per cell: the cells of
one style and plain ASCII make one run, drawn without shaping (no ligature ever joins two cells);
other characters are drawn one by one, with shaping and font fallback, at their own cell, two
cells for a wide one. The text is JetBrains Mono at 12.5 on lines of 20 pixels, as the board's
blocks; the cell's width is the advance the renderer measures (0.6 em). The text size and the
monospace font of « Apparence » apply (lot PZ-06): the zoom of Ctrl + plus and minus is drawn at
the text size (`App::shown_size`), and another monospace family is measured once with iced's
text engine (`typography::code_advance`). The backgrounds of a line
are merged where they agree. The whole box-drawing block (U+2500–U+257F: light, heavy, double,
dashed lines, rounded corners) and the block elements (U+2580–U+259F: halves, eighths,
quadrants, shades) are drawn, not taken from the font, each cell snapped to whole pixels so that
two neighbours share their edge exactly: no seam, no doubled line (lot T-02). Bold and italic are
JetBrains Mono's own faces, bundled with the program (`typography::CODE_FACES`). Bold draws the first eight colors in their bright version, as xterm. The cursor
is a green block, hollow in a pane without the keyboard; it never blinks (identity rules).

**Fonts, Powerline and ligatures (lot T-12).** The Powerline separators (U+E0B0 to U+E0BF:
the arrows, the halves of circles, the slopes, solid and thin) are drawn on their cell, row by
row of pixels, like the box drawing: they meet the segment beside them exactly, whatever the font
(`paint::powerline`). What JetBrains Mono lacks comes from the session's fonts through the
renderer's fallback; Chinese, Japanese and Korean need `noto-fonts-cjk`, an optional dependency
of the package (not in the image: without it, those characters show as boxes). JetBrains Mono's
ligatures (`->`, `=>`, `!=`, `>=`) are on by default (lot T-15) and turned off with « Ligatures
de la police » in the « Affichage » menu or the palette, a choice kept in
`$XDG_CONFIG_HOME/sherlockos/inquiry.conf` (`ligatures = false`); with them, the runs of ASCII
are shaped too, and a ligature spans the cells of its characters.

**The choices that last (`inquiry.conf`, lot T-15).** Only what the user chose is written, after
a `version = 2` line: a key that is absent takes the default of the version that reads it, so a
default that changes reaches everyone who never chose, and an explicit `false` stays. Files from
before T-15 have no version line and wrote every key at each change, `false` for the one never
touched: there, `false` is read as « not chosen » (it was the old default) and `true` as chosen.
Keys: `ligatures`, `words`, `words_explained` (the card below was read).

Tabs and widths (lot Q-281). The engine moves a TAB to the next stop (every 8 columns; HTS, TBC,
CHT and CBT set, clear and cross them) and keeps the `\t` in the cell where it started, for the
copy: it is drawn as room, never as a glyph, so `ls`'s columns stand on their stops. A copy
gives one TAB, without the room it crossed. A pane that shows blocks tells the shell the
columns of its narrowest line, the prompt's (`look::BLOCKS_INSET`): the blocks, the running
command and the prompt draw them all at every width, and the other screen keeps that width
(vim does not resize the shell). A line longer than them wraps (DECAWM), and the finished
blocks, copies of the grid, reflow with it when the window is resized.

The reading thread (`reader.rs`, after alacritty's own loop) changes the grid under a lock and tells the window through a channel, one
wake-up waiting at most: a flood of output costs a frame, not a message per read. The answers the
programs ask for (cursor position, colors, size) are written back on the reading thread.

### What opens over the window arrives (lot UX-11)

The palette (in any of its modes) and the cards (a host's form, an identity's, a snippet's,
the key of a host met for the first time) grow from 0.96 into place while they fade in with
their veil, in 250 ms, as every sheet of the desktop does (`motion::Appear::SHEET`). The
context menu of a pane and the menu of the tab bar's « + » unfold from their corner in 150 ms
(`motion::Appear::MENU`). Only the overlay on top, the one that just opened, moves: typing in
the palette or changing its mode does not start it again. They close at once. Frames are asked
only while one arrives; under « Réduire les animations » they are there at once and none is
asked (`src/arrive.rs`, `tests/arrive.rs`).

## Pictures (lot T-11)

Inquiry shows the pictures of kitty's graphics protocol, which `kitten icat`, `timg`,
`chafa -f kitty`, yazi, ranger and Neovim's image plugins send (`graphics.rs`):

- **Read.** The commands are APCs (`ESC _ G … ESC \`) that alacritty's parser drops; the reading
  thread finds them in the bytes, across reads, as it finds the shell's marks, and applies them
  under the grid's lock. Data sent directly in chunks (`t=d`, `m=1`), or read from a file
  (`t=f`), or from a temporary one that is then removed (`t=t`, in the temporary folder, named
  with `tty-graphics-protocol`). PNG (`f=100`), RGBA (`f=32`) and RGB (`f=24`) with their size.
  Not shared memory, not zlib: the error is said.
- **Shown.** Transmit (`a=t`), transmit and show (`a=T`), show again (`a=p`), query (`a=q`),
  delete (`a=d`). At the cursor, at its own size or over the `c` × `r` cells asked for; the
  cursor goes past it (not with `C=1`). Each row of the picture marks its first cell with a link
  of Inquiry's own (`inquiry-image:<placement>:<row>`, never opened, never underlined): the
  picture scrolls, goes into the history and into the block's output with the text, and goes
  away where text overwrites it or the screen is cleared.
- **Answered.** `OK` or the error to a command that names its image (`i`), unless `q` asks for
  silence: how a program learns that Inquiry shows pictures.
- **Bounded.** 320 MiB of pictures (4096 at most), the oldest dropped first; 100 MiB a command;
  10,000 pixels a side. A picture's pixels are taken as the window's logical pixels.
- **Not yet.** Sixel, kitty's Unicode placeholders (`U=1`), animation frames, placements
  relative to another one, z-index under the text.

## Colors

`sherlock_ui::terminal::{DARK, LIGHT}`: the sixteen colors come from the identity (the green,
amber, salmon, blues, cream); every color a program writes text in keeps a contrast of 4.5 to 1
on the background, in both themes (a test checks it). The 256 colors are xterm's cube and greys.

![Inquiry, light](terminal/terminal-light.png)

## Conformance (lot L-15b)

The display is checked against esctest2, a standard terminal conformance suite (George Nachman's
esctest, kept up by Thomas E. Dickey, xterm's maintainer): 640 tests of the control sequences,
each checking what the screen holds and where the cursor is, without anyone looking.
`tests/conformance.rs` runs it whole in a real pane of 80 × 25 cells, as a shell would run:
Inquiry's reading thread, alacritty's engine, the answers the pane writes back. It takes about a
minute.

| Result | Tests |
| --- | --- |
| Pass | 298 |
| Fail, listed with their reason | 298 |
| Set aside by the suite (xterm's own known bugs, an option xterm needs) | 44 |

The test passes when the failures are exactly those of `tests/conformance/expected-failures.txt`,
each under its reason: a new failure fails it, and so does a listed test that passes, so that the
list stays true. The listed failures are xterm features alacritty's engine does not have:
rectangular operations (67 tests), left and right margins (65), protected cells and selective
erase (30), window operations and title reports (29), DECRQM's answers for modes it does not know
(24), the X11 color spaces other than `rgb:` and `#` (21); then reverse wraparound, DECRQSS, the
DEC status reports, DECIC/DECDC, xterm's special colors by their own numbers, the device
attributes (the engine says it is a VT102), DECBI/DECFI, 132 columns, line feed mode, the save of
DEC modes, DECSCL, blink, SGR 21 (« bold off » for the engine, as the Linux console), and the
other screen of modes 47 and 1047, cleared on the way in.

The first run passed 197 tests. What the suite found and is fixed (`src/sequences.rs`,
`src/pane.rs`) brought it to 281; answering XTREPORTSGR made 17 more testable, the attributes
and colors of a cell:

- **The colors a program set were not read back.** OSC 4, 10, 11 and 12 asked after a program
  changed the color answered the theme's color, the one drawn before the change. The answer now
  waits for the end of the bytes being parsed, then reads the grid's colors (lot T-01 answered
  on the spot, without the grid).
- **DECSTR** (`CSI ! p`, the soft reset of xterm's `rs2`, which `reset` and `tput init` write) did
  nothing: a scrolling region, origin mode or insert mode left by a program stayed.
- **CUU, CUD, CNL, CPL** went past the scrolling region's margins, and counted twice in origin
  mode.
- **CPR** (`CSI 6 n`) gave the row from the top of the screen in origin mode, not from the
  region's; its DEC form (`CSI ? 6 n`) had no answer.
- **DECALN** (`ESC # 8`) left the margins and the cursor where they were.
- **xterm's modes 47, 1047** (the other screen) **and 1048** (the saved cursor) were ignored.

The engine ignores DECSTR, DECALN's end and the modes, and gets the moves and CPR wrong: the
reading thread finds these sequences in the bytes, as it finds the shell's marks. One the engine
ignores is parsed, then applied to the grid; one it gets wrong is cancelled in the engine's parser
just before its last byte (CAN), then done by Inquiry.

### Decided here

- **esctest2, not vttest.** vttest is the older reference, but it draws screens for a person to
  judge and waits for keys between them: it cannot pass or fail on its own. esctest2 was written
  to run unattended: it writes the sequences, reads the cursor and each cell back, and reports
  every test. It runs headless in the CI, in Python's standard library, against the same reading
  thread and engine as a window.
- **Fetched, not vendored.** esctest2 is GPL-2.0 (without « or later » in its files), and the
  repository is GPL-3.0-or-later. It is not copied: `just esctest` downloads it at the commit and
  SHA-256 of `tests/conformance/esctest.pin`, the CI does before the tests
  (`INQUIRY_ESCTEST_REQUIRE=1` fails the test without it), and it only runs as a separate
  program in a pane. Without it, a local run says so and passes.
- **xterm is the expected terminal.** Inquiry says it is `xterm-256color`, so the suite runs with
  `--expected-terminal=xterm`, its checksums as xterm's since patch 334 (an empty cell counts as
  a space), and every VT level (5).
- **The suite reads the screen back with DECRQCRA** (a checksum of a rectangle, here one cell)
  **and XTREPORTSGR** (the attributes of a cell). Inquiry answers them only in a pane launched
  for the suite (`Launch::read_back`): a read-back lets text a program prints read the screen,
  and a user's pane has no need for it.
- **Fixed in Inquiry, not in the engine.** alacritty_terminal stays a published crate, pinned:
  the fixes are sequences Inquiry handles before it, not a patched copy. Left and right margins,
  rectangles and protected cells would need the engine's grid itself: they stay listed.

## Tests

`cargo test -p terminal`: the keys and shortcuts, the paste, the saved hosts (their palette's order, the form written for Inquiry and OpenSSH, a wrong value said, the import, a changed key's card, a host's tab named and colored, ssh's command and its helper), the drops (the types chosen, `text/uri-list` decoded, the paths quoted, two real panes where a drop types its paths in the one under the pointer), the mouse reports, the colors, the
links, the command line, the last command and its masking, the marks (split across reads,
other sequences left alone), the blocks a session makes, the folding, Sherlock's first words and
the command of his answer, the recipes (justfile, Makefile, package.json and its package
manager, deno.json, Cargo's commands, binaries and aliases, the order of the sources), the history (bash, zsh,
fish), git's status, the toolchain, compose; the snippets in a real bash (and a prompt left with
Ctrl+C in a real terminal); the menus; and captures drawn without a screen (`tests/render.rs`:
the board's blocks in both themes, an unfolded output,
a fix waiting for « Lancer », the palette, the history, a running command with drawn frames,
colors and styles, wide characters, a selection, the search, tabs, split panes, the menu, the
tabs' names read back from the pixels at 1920 × 1080 and 980 × 620 in both themes (a tab in the
home folder by its name, not `~`), the cross of the tab under the pointer and of the active one
(drawn, clicked, gone when the pointer leaves), a Cargo project's commands read from a real
folder (1920 × 1080 and 980 × 620), Sherlock's panel, a real bash making its blocks, the columns
the shell is told drawn whole by the blocks and the prompt at four widths, `ls`'s columns padded
with tabs). The tab stops, a wrapped line and a block's reflow are unit tests (`paint.rs`, `blocks.rs`).
The sequences Inquiry handles itself (`sequences.rs`), and esctest2 against the reading thread
and the engine (`tests/conformance.rs`, above).
Five captures are visual references (`desktop/visual-check/references/terminal-*.png`), `ls`'s tabs among them.

## Coming

Audit of December 2026 against Ghostty, WezTerm, Kitty and Warp. Inquiry already has what they
share (tabs, splits, search, links, true color, the other screen, mouse reports, OSC 52, a theme
that follows the desktop's), and what most do not: command blocks with their status, the
project's recipes, Sherlock under a failed command. What follows makes it better than an
ordinary terminal, by lots:

| Lot | What | State |
| --- | --- | --- |
| T-03 | Drops: files as quoted paths, text as text, in the pane under the pointer | Done |
| T-04, T-05 | Saved SSH hosts as Termius: quick connect, colored tabs, keys in one click, secrets in the keyring, host keys said plainly; the store shared with Evidence | Done |
| T-06 | A long command's end told when the window is elsewhere; a click shows its tab | Done |
| T-06b | The notifications programs ask for (OSC 777, OSC 9), from this machine or through `ssh` | Done |
| T-07 | Ctrl+click on a `file://` link opens this machine's file or folder | Done |
| T-07b | Files: Alt+drop goes to a folder with `cd`; a click on a folder's pill opens it in Evidence; the links of finished blocks (addresses, OSC 8, the paths an output names such as `src/main.rs:12:5`) open on Ctrl+click | Done |
| T-08 | OSC 8 hyperlinks (`ls --hyperlink`, GCC, systemd), underlined and opened with Ctrl+click | Done |
| T-09 | Between commands: Ctrl+Shift+Up/Down go from block to block, a click on a header chooses one; copying its output and running it again take it | Done |
| T-10 | A command from words: `#` at the start of the prompt asks Sherlock for a command, shown on a card and typed only on « Insérer » (opt-in, nothing sent before Enter) | Done |
| T-11 | Pictures in the terminal: kitty's graphics protocol (PNG, RGB and RGBA, chunks, files, placement, queries, deletion); sixel later | Done |
| T-12 | Fonts: Powerline separators drawn on the cells, the fallback for what JetBrains Mono lacks, ligatures as a choice that lasts | Done |
| T-13 | The kitty keyboard protocol (progressive enhancement), for Neovim, Helix, Kakoune and fish 4 | Done |
| T-14 | Drops from Flatpak applications through the document portal's key | Done |
| T-15 | Assumed, not hidden: ligatures and the commands asked in words on by default (an explicit « off » kept), the hint in the empty prompt, the first card that says what is sent where, « Désactiver » | Done |
| T-17 | « Serveurs », the home of remote machines: hosts by group with their system, state and last connection, history, found from the title bar, the new tab's menu, the palette and the bar's menu | Done |
| T-18 | « Serveurs »'s keys, identities and known hosts: identities shared by hosts, their passphrase in the keyring; the keys of `~/.ssh` with their fingerprints, copied, installed on a host, a new ed25519 one; `known_hosts` listed and a line forgotten | Done |
| T-19 | Port forwards set in a host's form, started with its connection or alone from « Redirections »; its group and startup command in the form; the host's square on its tab | Done |
| T-20 | Snippets: « Extraits » in « Serveurs », their form; Ctrl+Shift+I offers them in the palette, those used on the tab's host first, the one chosen waiting on the line | Done |
| T-21 | A shell tab of a host holds its connection (OpenSSH master, a minute after the last tab), for its files | Done |
| T-22 | A host's files beside its terminal: Ctrl+Shift+O or the title bar's button, the folder entered and left (keyboard too), a file fetched to the downloads, files dropped sent, a folder made, `cd` there on the line; errors said with « Réessayer » | Done |
| T-23 | Broadcast input: Ctrl+Shift+M, keys and pastes go to every pane of the tab, a band with « Arrêter », amber borders | Done |
| T-24 | « Ouvrir dans Evidence » (E) at the foot of a host's files: Evidence on the same folder of the same saved host | Done |
| T-25 | `--host <alias> --cwd <folder>` or `ssh://alias/folder`: a host's tab from the command line, as « Serveurs » opens it, in that folder | Done |

## Not yet

- A block's output keeps the width it was written at: after a narrower resize its rows are cut,
  not rewrapped. A running command shows its screen; its whole output is in its block once done.
- The board writes the typed line at 14 pixels; it is the grid's 12.5 here (same cells as the
  output). The app's name stays « Inquiry » where the board says « Terminal ».
- zsh and fish integration is tested by its scripts only when the shells are installed (the CI
  has bash). The diagonals `╱╲╳` come from the font.
- The input method's preedit (compose works). Sixel pictures.
- The keypad's application mode (DECKPAM: `ESC O p`… for its keys): it sends what it writes.
  Num Lock's state when the session starts is the compositor's, set nowhere yet.
- fish does not read `$'…'`: a dropped name with a line end is only safe in bash and zsh.
- The engine's gaps esctest2 lists (`tests/conformance/expected-failures.txt`): left and right
  margins, rectangular operations, protected cells, DECRQSS, reverse wraparound, line feed mode,
  blink. Modes 47 and 1047 clear the other screen on the way in, as 1049 does. A color asked for
  and changed in the same read is answered with the change. Inside a synchronized update (mode
  2026), the sequences Inquiry handles itself apply before the bytes the engine holds back.
