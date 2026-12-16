# The remote workspace: servers in Inquiry and Evidence (gap analysis, 15 December 2026)

The owner's request: the remote features of Inquiry and Evidence are bolted on. Inquiry's SSH
hosts sit behind Ctrl + Shift + H, a form and a quick connect (T-04, T-05); Evidence's servers
are a line of the sidebar and a sheet (E-33 to E-36); the commands asked in words are behind a
choice that is off (T-10). He wants them assumed: dedicated views, found without knowing a
shortcut, at the level of Termius. This page compares what the best clients do with what we
have, and says what we build, lot by lot. The lots are also in `ROADMAP.md`.

**How it was looked at.** The public documentation and sites of Termius, Royal TSX, Tabby,
Warp, Transmit 5 and Cyberduck, read on 15 December 2026 (sources at the end), and our code:
`desktop/remote-hosts`, `desktop/terminal`, `desktop/evidence`. Nothing of theirs is copied:
the table says what each sets as the expectation.

## What they have

| Feature | Termius | Royal TSX | Tabby | Warp | Transmit 5 | Cyberduck |
| --- | --- | --- | --- | --- | --- | --- |
| A home of hosts | Vault: Hosts, Groups, Keychain, Snippets, Port Forwarding, Known Hosts | Documents of folders and connections, a dashboard | Profiles in nested groups, a filter, a play button on hover | None | Servers in folders, « Shared » and « History » | Bookmarks, « History », « Bonjour » |
| Groups, tags, search | Nested groups that hosts inherit from; tags under the name, searched and filtered | Folders; filter by text, state, favourite | Groups, filter | | Folders | Search by name, host, labels |
| Icon, OS | The OS detected sets the icon | Custom icons and colours | Icon and colour per profile | | | |
| Identities and keys | Keychain: keys and identities apart from hosts; Ed25519, ECDSA, RSA, FIDO2 made; « Export to host » installs a key | Credentials, inherited from the folder | Key files per profile, an encrypted vault | | Ed25519, RSA, ECDSA, FIDO2 made; installed by hand | A key file per bookmark |
| Known hosts | A list in the vault | A fingerprint per connection | A prompt, kept in its own file | | | `~/.ssh/known_hosts` |
| Port forwarding | Local, remote, dynamic rules, started and stopped by a double click | SSH gateways, « Active Tunnels » | Local, remote, dynamic per profile, started with it; changed live | | | |
| Snippets | Packages; paste or run, in one tab or all, on hosts chosen and kept | Command tasks | A plugin | Workflows with `{{arguments}}`, pasted not run | | |
| SFTP beside the terminal | Two panes, drag and drop, transfers with conflicts | Dual pane, a separate connection | A panel slid in from a toolbar button, a drop zone | | | |
| Jump hosts, multiplexing | Host chains, proxies, Mosh | Chained gateways | Jump host, proxies; one connection for several tabs | | ProxyCommand only | ProxyJump from `~/.ssh/config` |
| History | Recent connections on the new tab's page | | Recent profiles | | « History » | « History » |
| Split views, broadcast | Up to 16 terminals, broadcast (Ctrl + Alt + B) | Key sequence broadcaster | Split panes, focus all tabs | Synchronized inputs (Ctrl + Alt + I) | | |
| `~/.ssh/config` | Imported with `known_hosts` and keys; jump hosts become chains | | Imported into its own group | Completions read it | Read | Read, `Include` and `Match` honoured |
| Per host | Theme, startup snippet, environment, agent forwarding, inherited from groups | Colours, tasks at connection, environment | Agent forwarding, X11, login scripts, colours | | | |
| File transfers | Progress, errors, conflicts | A status bar | Uploads | | Pause, resume, cancel per item; replace, resume, keep both, skip | Resume, stop, bandwidth, history kept |
| Commands in words | | | | `#` (« Generate »), nothing sent before Enter; now detected by itself, turned off in its settings | | |

## What we have

- **One store of hosts** (`desktop/remote-hosts`, T-04): a JSON file, OpenSSH's own
  `~/.ssh/sherlockos-hosts` included once from `~/.ssh/config` without touching what the user
  wrote; imports of `~/.ssh/config` and `known_hosts`; secrets in the keyring; host keys checked
  before connecting; ed25519 keys made with the passphrase typed on a pseudo-terminal.
- **Inquiry** (T-05): Ctrl + Shift + H lists the hosts in the palette; a form adds and edits
  them; a tab connected to a host is named and coloured after it; the key installed with
  `ssh-copy-id`. Nothing shows the hosts without that shortcut; there is no place for keys,
  known hosts, tunnels, snippets nor history.
- **Evidence** (E-33 to E-36): « Se connecter à un serveur… » (Ctrl + K) for SFTP, FTP, FTPS,
  WebDAV and SMB through gvfs; « Serveurs » in the sidebar with their state; SFTP servers are the
  desktop's SSH hosts; the others in Evidence's own file. Transfers go through the same job as
  local copies, one at a time; no queue to pause, no two panes, no bookmarks inside a server.
- **Commands asked in words** (T-10): `#` at the prompt asks Sherlock, a card proposes, nothing
  runs by itself; off until found in a menu.

## What we build

The rule the owner gave: a feature is assumed, on by default and visible, unless a real
privacy or safety reason holds it back. Each lot is one pull request of about 600 lines.

| Lot | What it brings |
| --- | --- |
| T-15 | Ligatures and the commands asked in words on by default (those who turned them off keep their choice); `# pour demander une commande à Sherlock` in the empty prompt; a first card that says what is sent where, with « Désactiver » |
| T-16 | The store's version 2 and its migration: groups, the OS, identities apart from hosts, port forwarding rules, snippets, the connections' history, bookmarks, per-host settings (startup command, environment, agent forwarding), every protocol of Evidence; this page |
| T-17 | « Serveurs » in Inquiry, a view of its own: a toolbar button, the new tab's menu, the palette; the hosts by group, searched, with their tags, colours, OS and state (answering or not, last connection); a card connects in one click; real empty and error states |
| T-18 | « Serveurs »: identities and keys (ed25519 made, « Installer la clé sur le serveur »), known hosts (seen, removed), history |
| T-19 | « Serveurs »: port forwarding rules, groups and startup commands; a connection starts its jump hosts and its rules; the host's badge and colour on its tab |
| T-20 | Snippets in « Serveurs » and in the palette, run on one pane or several |
| T-21 | The SFTP backend over the connection a terminal holds (OpenSSH's multiplexing), and tests against a real `sshd` and SFTP server in the CI (`INQUIRY_SERVER_TESTS`), as E-36 did for Evidence |
| T-22 | The SFTP panel beside the terminal (Ctrl + Shift + O, since Ctrl + Shift + F is the search, or a button), drag and drop to and from Evidence and local folders |
| T-23 | Broadcast: what is typed goes to the panes chosen |
| E-38 | « Serveurs » in Evidence, a page of its own as Transmit's favourites: the same vault for SFTP, FTP, FTPS, WebDAV and SMB, each host with its protocol, Evidence's own file folded into the store; cards by group with their state, searched, and the keyboard |
| E-39 | Two panes, local and remote, side by side, drag and drop between them (the local one a compact list beside the listing; Tab, F6) |
| E-40 | The queue of transfers: progress, pause, resume, retry (done: a pause holds the copy mid-file, between two chunks) |
| E-41 | Bookmarks per server; « Ouvrir un terminal ici » opens Inquiry on the same host and folder; `evidence sftp://…` at start, for Inquiry's « Ouvrir dans Evidence » |

## What we leave out, and why

- **Passwords and passphrases in a file**: never; the keyring only, as T-04.
- **Rewriting `~/.ssh/config`**: never without asking. The import reads it; an export writes our
  own file, which the user's config includes once (T-04).
- **Syncing vaults through a cloud**, as Termius and Transmit do: not without an account
  service of our own; the store is a plain file the user can copy.
- **FIDO2 and RSA keys**: ed25519 only for now, the default of OpenSSH and enough for every
  server since 2014.

## Sources

- docs.termius.com: groups and tags, SSH keys and certificates, port forwarding and tunneling,
  snippets, import of existing hosts, workspaces, SFTP, glossary.
- royalapps.com/ts/mac/features; docs.royalapps.com (Royal TS reference, panels).
- github.com/Eugeny/tabby (README and the SSH plugin's templates).
- docs.warp.dev: Generate, terminal and agent modes, workflows, privacy.
- help.panic.com/transmit/transmit5 (servers, transfers), help.panic.com/general/ssh-keys.
- docs.cyberduck.io (bookmarks, transfers, browser, SFTP).
