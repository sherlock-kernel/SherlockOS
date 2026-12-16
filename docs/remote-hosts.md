# remote-hosts: the saved SSH hosts

Lot T-04. `desktop/remote-hosts`, a library crate without iced: the one list of SSH hosts of
SherlockOS. Inquiry connects to them (lot T-05, `docs/terminal.md`); Evidence reads the same
list and saves its servers in it (lots E-35 and E-38, `desktop/evidence/src/hosts.rs`): an
SFTP server saved in Evidence is a host Inquiry lists, under an alias made of its address
(`ada-nas.local`), its password under that alias; since E-38 its FTP, FTPS, WebDAV and SMB
servers are hosts of their `protocol` too (below). A program that needs the hosts depends on the crate; a program in another language
reads the file below, which is the contract.

## The file

`$XDG_CONFIG_HOME/sherlockos/remote-hosts.json` (`~/.config/sherlockos/remote-hosts.json`),
mode 0600, written atomically (`mime_apps::file`), read with a bound of 4 MiB.

```json
{
  "version": 1,
  "hosts": [
    {
      "alias": "nas",
      "name": "Serveur de la maison",
      "hostname": "nas.local",
      "port": 2222,
      "user": "lea",
      "auth": "key",
      "identity_file": "/home/lea/.ssh/id_ed25519_nas",
      "jump": "bastion",
      "tags": ["maison"],
      "color": "amber",
      "favourite": true,
      "last_used": 1765800000,
      "origin": "saved"
    }
  ]
}
```

| Field | Meaning |
| --- | --- |
| `alias` | The name OpenSSH knows: `ssh nas`, `sftp nas`. Unique; letters, digits, `.`, `_`, `-` |
| `name` | The name shown |
| `hostname`, `port`, `user` | The machine; `port` and `user` may be absent (22, the local user) |
| `auth` | `default` (the agent and the default keys, then a password asked), `key` (`identity_file`), `password` |
| `identity_file` | Absolute or `~/…` |
| `jump` | `ProxyJump`: another alias, or `user@host:port` |
| `tags`, `color` | Groups, and the color of the host's tabs: `green`, `amber`, `salmon`, `blue`, `violet`, `grey` |
| `favourite`, `last_used` | The order hosts are offered in: favourites, then the most recent (seconds since 1970), then by name |
| `origin` | `saved` (written for OpenSSH by SherlockOS), `ssh-config` (written by hand in `~/.ssh/config`, imported) |

Unknown fields are ignored; a file of a newer `version` is refused, never written over. A host
whose values could not be written safely for OpenSSH (below) is left out when read.

### Version 2 (lot T-16)

The vault of Inquiry's and Evidence's « Serveurs » views (`docs/design/remote-workspace.md`).
A file of version 1 is read as it is, every new field empty, and written as version 2 at its
next change; fields left empty are not written, so a file of hosts alone stays as it was. New
fields of a host:

| Field | Meaning |
| --- | --- |
| `protocol` | `ssh` (absent), or Evidence's `ftp`, `ftps`, `webdav`, `webdavs`, `smb`: those are never written for OpenSSH |
| `group` | Its group in the vault, `Travail/Production` for nested ones |
| `os` | The system, from the SSH banner or `/etc/os-release` (`debian`, `ubuntu`, `raspbian`, `fedora`, `rhel`, `arch`, `alpine`, `opensuse`, `nixos`, `freebsd`, `openbsd`, `macos`, `windows`, `linux`); a name this version does not know is read as `other` |
| `identity` | The `id` of an identity: its user and key where the host has none of its own |
| `forwards` | Port forwarding rules: `kind` (`local`, `remote`, `dynamic`), `name`, `bind`, `port`, `to` (`host:port`, none for `dynamic`), `auto` (started with each connection). Passed to `ssh` as `-L`, `-R`, `-D` when started, never written in OpenSSH's file (an `sftp` would bind them too) |
| `startup` | One line typed at the shell's first prompt |
| `env` | `{name, value}` written as `SetEnv` (the server must `AcceptEnv` them) |
| `agent_forwarding` | `ForwardAgent yes`: the server's administrators could use the agent while connected |
| `font_size` | The terminal's text size for this host, 6 to 48 points |
| `path` | The folder it opens on, or an SMB server's share |
| `bookmarks` | `{name, path}`: folders of the server kept to go back to; Evidence writes them (« Ajouter aux signets », lot E-41) and renames them (« Modifier… » and the sidebar, lots E-43a and E-43b) |

Beside `hosts`:

| Field | Meaning |
| --- | --- |
| `identities` | `{id, name, user, key_file}`: logins apart from hosts (Termius's identities); their secrets in the keyring under `@<id>`, which no alias can be |
| `snippets` | `{name, command, tags, hosts}`: commands kept, pasted or run on one pane or several; `hosts` are the ones last chosen |
| `history` | `{alias, at, by, failed}`: the last 200 connections, by `inquiry` or `evidence` |

Every value is checked as the others: a group, a rule, a variable or a startup command with a
line end, a quote or a leading `-` is refused (`Host::check`), so none can write an option into
OpenSSH's file nor onto `ssh`'s command line.

**Evidence's protocols in the store** (lot E-38). Evidence saves every server it connects to
here, with its `protocol`: `ssh` for SFTP, `ftp`, `ftps`, `webdav` (gvfs's `dav://`),
`webdavs` (`davs://`), `smb`. Such a host has its `hostname`, `port` (absent for the
protocol's own: 21, 80, 443, 445), `user`, and `path`, the folder it opens on (an SMB server's
share: `/photos`). An SMB login in a Windows domain is written `DOMAINE;ada`, as gvfs does;
the `user` of a host that is not SSH may hold an `@` (an FTP login is often an e-mail
address), which an SSH host's may not. Their alias is made of the scheme and the address
(`ftp-lea-ftp.example.org`), free among the saved and hand-written aliases; they are never
written for OpenSSH, and Inquiry opens a terminal only on SSH hosts (`Protocol::has_shell`).
Their passwords are not under `org.sherlockos.RemoteHost` but under gvfs's own schema
(`org.gnome.keyring.NetworkPassword`: protocol, server, port, user, domain), which gvfs reads
when it mounts them (`docs/evidence.md`).

**Evidence's old file, folded once** (lot E-38). Before E-38, Evidence kept the servers that
were not SFTP in `$XDG_CONFIG_HOME/evidence/servers`, one address per line. At its start, off
the window's thread, Evidence adds each of them to this file as a host of its protocol, unless
a host already reaches that server as that user; then it renames its file `servers.migrated`
(kept, never deleted). Without the file nothing happens, so the step is idempotent; a store a
newer SherlockOS wrote is not touched and the old file stays.

**Whether a host answers** (`probe::probe`): a TCP connection to its port within a timeout, and
for SSH the first line the server sends, which often names the system
(`SSH-2.0-OpenSSH_9.2p1 Debian-2+deb12u3`). No login is tried, nothing else is sent; a host
behind a jump host is not tried from here.

## With OpenSSH

- **Saved hosts** are written in `~/.ssh/sherlockos-hosts` (0600), one `Host` block each
  (`HostName`, `Port`, `User`, `IdentityFile` with `IdentitiesOnly yes`, `ProxyJump`, and
  since version 2 `ForwardAgent` and `SetEnv`; the user and key of its identity when it has
  none of its own). Only SSH hosts. Only
  SherlockOS writes this file; it says so at its top.
- **`~/.ssh/config`** gets one line at its top, once: `Include sherlockos-hosts` (an `Include`
  under a `Host` line would apply to that host only). Nothing else in it is ever changed; a
  config that cannot be read is not written. `~/.ssh` is created 0700 when missing.
- **Hand-written hosts are never clobbered.** A saved host may not take an alias written by hand
  (`ssh_config::taken_aliases`, `Store::upsert` refuses it), so the order of the two files never
  changes what a hand-written entry does. Imported ones (`origin: ssh-config`) are connected to
  by their alias and never written again.
- **No injection.** Every value is one OpenSSH word: no space, quote, `#`, backslash, control
  character, nor a leading `-` (`Host::check`): a line end in a host name would otherwise write
  a `ProxyCommand` into the user's configuration.
- **Import** (`ssh_config::import`): the `Host` aliases of `~/.ssh/config` without patterns
  (`*`, `?`, `!`; `Match` blocks left out), with their `HostName`, `Port`, `User`,
  `IdentityFile`, `ProxyJump` (OpenSSH's first value wins); then the machines of
  `~/.ssh/known_hosts` written in clear (hashed names, `|1|…`, say nothing), `[host]:port`
  included. `Store::import` adds only what is not there by alias, or by machine and port.

## Secrets

Passwords and key passphrases go into the Secret Service keyring (GNOME Keyring in the session),
never in a file nor on a command line (`keyring`): schema `org.sherlockos.RemoteHost`,
attributes `alias` and `kind` (`password` or `passphrase`). Without a keyring, or with a locked
one, nothing is kept and ssh asks in the terminal.

An identity's passphrase (lot T-18) is kept under the alias `@<id>` (`Identity::keyring_alias`),
which no host can take: a host whose key comes from its identity asks that one
(`terminal::remote::secret_alias`), so changing it once serves every host that shares it.

## Host keys

`known_hosts::check(hostname, port, file)` reads the server's keys with `ssh-keyscan` and
compares them with what `known_hosts` holds for it (`ssh-keygen -F`, hashed names too):
`Known`, `New(keys)` with their `SHA256:` fingerprints, `Changed(keys)` (someone may stand
between, or the server was reinstalled), or `Unknown` (unreachable, behind a jump host: ssh
asks itself). `known_hosts::trust` writes the keys the user saw, after `ssh-keygen -R` for a
changed one (which keeps `known_hosts.old`).

## Keys

`keygen::generate(path, comment, passphrase)` makes an ed25519 key with `ssh-keygen`, never
over a file; its passphrase is typed on a pseudo-terminal, as a person would (`-N` would show it
in `/proc` to every program of the machine). `keygen::free_path` names it
`~/.ssh/id_ed25519_<alias>`; `keygen::public_key` reads the line to copy;
`keygen::copy_id_command` is the `ssh-copy-id` that installs it on the server, run in a terminal
where it asks the password once.

`inventory` (lot T-18) lists what `~/.ssh` holds, for « Serveurs »: `keys(dir)`, each `.pub`
whose private key lies beside it, with its kind and comment; `read_known_hosts(file)`, each line
of `known_hosts` with its names (none when hashed), its marker (`@cert-authority`, `@revoked`)
and kind. Fingerprints are computed as OpenSSH writes them (`SHA256:` and the base64 of the
blob's SHA-256, without padding), not by a program per line. `remove_known_host(file, entry)`
takes one line out, only if it is still the same, and keeps the file as it was in
`known_hosts.old`, as `ssh-keygen -R` does.

## Files over a terminal's connection (lot T-21)

`sftp` lists, sends and fetches a host's files over the connection an Inquiry tab already
holds. A shell's tab runs `ssh` with `ControlMaster=auto`, `ControlPath=$XDG_RUNTIME_DIR/inquiry-ssh/%C`
(the folder made 0700) and `ControlPersist=60`. The first tab of a host is the master, the
others go through it, and it stays a minute after the last. `Target::of(alias, control_dir())`
makes `sftp` go through that socket: no password is asked a second time. Without a master,
`sftp` connects alone with the keys and the agent, `BatchMode=yes`. It never asks anything: it
fails, and `Error::Login` says a tab must hold the connection.

- **What it runs.** `sftp -b -` reads its commands on its input: `cd`, `pwd`, `ls -lan`
  (drawn by `sftp` itself, the same whatever the server), `get -pR`, `put -pR`, `mkdir`. A path
  goes in double quotes, `"` and `\` escaped. Inside quotes `sftp` expands no `*`: a file named
  `*.log` is that file alone. A line break in a name is refused (`Error::Name`).
- **What comes back.** A listing has folders first, hidden names after the others, then names
  in order. Errors are said plainly: `Unreachable`, `Login`, `NotFound`, `Denied`, else `sftp`'s
  last line.
- **Tunnels.** A tunnel's tab (lot T-19) holds its own connection (`ControlPath=none`): closing
  it closes the rule.

## API

```rust
use remote_hosts::{Store, Host, ssh_config, known_hosts, keyring, keygen};

let path = Store::default_path()?;          // ~/.config/sherlockos/remote-hosts.json
let mut store = Store::load(&path)?;        // empty when absent
for host in store.ordered() { /* host.alias, host.name, host.address() */ }
let ssh = ssh_config::ssh_dir()?;
store.upsert(host, None, &ssh_config::taken_aliases(&ssh))?;
store.save(&path)?;
ssh_config::install(&ssh, &store)?;         // ~/.ssh/sherlockos-hosts and the Include
let password = keyring::find("nas", keyring::Kind::Password);
```

Everything that runs a program, reads the network or the session bus (`known_hosts`,
`keyring`, `keygen`) waits: never on an interface thread.

## Tests

`tests/sftp.rs` runs `sshd` as the user on a free port of the loopback, with its own host
key, configuration and allowed key; `ssh` and `sftp` read their own configuration (`-F`), never
`~/.ssh`. It lists a folder (names with spaces, quotes and `*`), says a missing one, opens a
master then removes the key: a direct connection is refused (`Login`), the master's still sends a
file and a folder, makes a folder and fetches `*.log` alone. Without the tools it says so and
passes, unless `INQUIRY_SERVER_TESTS=required` (the CI).


`cargo test -p remote-hosts`: values that would inject an option refused, the file read back as
written and kept 0600, a newer version refused, aliases written by hand or saved refused, the
order of favourites and recent hosts, the import of a config with patterns, `Match` and several
aliases a line and of `known_hosts` (hashed names and markers left out), the managed file, the
`Include` added once at the top of a config that stays as it was; with OpenSSH installed, a key
made with a passphrase typed on a pseudo-terminal (it opens it, the empty one does not), a key
trusted then found again (`ssh-keygen -F`) and replaced as changed.

Since version 2: a file of version 1 read and written back as version 2 without its empty
fields; an identity's user and key given to its hosts, its rename followed, its removal
leaving them; the history bounded; groups listed once, parents first; a startup command with a
line end refused; forwarding rules as one option for `ssh` (`-L 5432:db:5432`), an injected
one refused; variables, bookmarks, snippets and identities checked; the system read from a
banner and from `os-release`, an unknown one kept as `other`; the managed file with an
identity's user and key, `ForwardAgent` and `SetEnv`, without the servers of other protocols;
a probe of a local server that sends a Debian banner, of the closed port, and of a host behind
a jump host.
