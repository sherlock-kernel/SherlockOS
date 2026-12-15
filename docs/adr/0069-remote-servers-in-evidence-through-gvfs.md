# ADR 0069: Remote servers in Evidence through gvfs

- Status: accepted (the owner asked on 2026-12-15 for SFTP, FTP/FTPS, WebDAV and SMB in Evidence,
  « a real client like Cyberduck, Transmit or Nautilus's Other Locations », and left the choice
  of the backend to this record)
- Date: 2026-12-15
- Lots: E-33 (connection), E-34 (browsing), E-35 (saved servers)

## Context

Evidence browses the local file system: every module (`listing`, `ops`, `transfer_job`,
`trash`, `preview`, `thumbs`, `watch`, `properties`, the drag and drop) works on paths, with
`std::fs`. The network's SMB servers already open through gvfs (lot E-07): `gio mount` mounts a
share in the user's FUSE folder, `$XDG_RUNTIME_DIR/gvfs/smb-share:server=nas,share=photos`, and
Evidence browses that folder as any other.

Two ways were possible for SFTP, FTP, FTPS and WebDAV:

1. **Native Rust clients**: `russh` or `ssh2` for SFTP, `suppaftp` for FTP and FTPS,
   `reqwest_dav` for WebDAV, and SMB still through gvfs. Each protocol is a dependency tree to
   follow (two TLS stacks, an async runtime for `russh` and `reqwest`), and Evidence would need a
   second file model beside the paths: a « virtual file system » trait under each module, with
   remote listing, copy, move, rename, permissions, previews, thumbnails, opening (a cache and an
   upload on save), drag and drop of remote items to other applications (which only take paths
   or `file://` URIs). That is most of Evidence written again, and every protocol tested again.
2. **gvfs**, as E-07 does for SMB: one more scheme per protocol in the same call, the server
   shown as a folder through FUSE.

## Decision

1. **gvfs mounts every server**, by `gio mount <uri>` with `sftp://`, `ftp://`, `ftps://`,
   `dav://`, `davs://` and `smb://` (`src/remote.rs`). The folder gvfs shows it in, read from
   `gio info` (« local path »), is where Evidence goes. Everything Evidence does on a folder works
   there unchanged: listing, copies and moves with their progress, drag and drop both ways (other
   applications receive a path they can open), rename, new folder, permissions. An application
   opens a remote file by its FUSE path and saves it back the same way, so there is no download
   cache of our own.
2. **gio runs on a pseudo-terminal**, in the C locale, so that its questions come as it asks
   them: the name, the domain, the password, and the server's identity (an SSH key seen for the
   first time, a certificate that cannot be checked). The password is written once; a second
   question means it was refused. The identity is never accepted for the user: the sheet shows
   the key's fingerprint and only « Se connecter quand même » goes on, by answering the same
   question word for word. Hosts and users that `ssh` would read as options (`-oProxyCommand=…`)
   are refused before anything runs.
3. **gvfs, gvfs-dnssd, gvfs-smb and openssh are dependencies of `sherlockos-evidence`**: until
   now E-07 only worked when something else had installed gvfs. Arch puts WebDAV's backend in
   gvfs-dnssd and SMB's in gvfs-smb. FUSE comes with gvfs (`fuse3`).
4. **Passwords go to the Secret Service keyring** under the schema gvfs and Nautilus use
   (`org.gnome.keyring.NetworkPassword`: protocol, server, port when it is not the protocol's,
   user, domain), so that the three share them. Never in a file, a log, an address or a message.
5. **One store of saved connections per kind of host.** SSH hosts belong to the desktop's store
   of hosts shared with Inquiry (`desktop/remote-hosts`, lot T-04): an SFTP server saved in
   Evidence is a host Inquiry opens a terminal on, and a host saved in Inquiry is a server
   Evidence shows (lot E-35, `src/ssh_hosts.rs`): Evidence mounts `sftp://<alias>/`, which
   OpenSSH resolves through the file the crate writes, and reads the password under the host's
   alias in the keyring (`org.sherlockos.RemoteHost`). For the protocols that are not SSH,
   Evidence keeps the addresses (never a password) in `$XDG_CONFIG_HOME/evidence/servers`, one
   per line, their passwords under gvfs's schema.
6. **Every call runs off the interface thread**, with a time limit (30 s to connect, 15 s to
   look up and to disconnect).

## Consequences

- A remote folder has no inotify: Evidence rereads it after its own operations, not when
  another program changes it (E-34). Nothing remote goes to the trash, which is a local folder:
  deleting asks first and deletes for good, as Nautilus does on a server (E-34). Thumbnails,
  item counts and the git state, which read files and folders one by one over the network, are
  not computed there (E-34).
- gvfs's FUSE folder needs `/dev/fuse`; without it, the server is mounted but Evidence says it
  has no folder to show (`NETWORK_NO_FOLDER`).
- The tests start throwaway servers on the loopback (`rclone serve sftp`, `ftp`, `webdav`, an
  unprivileged `sshd`), a private D-Bus session and gvfs, in the CI where gvfs is installed;
  without gvfs they say so and stop (E-36).
- gvfs's English messages (the identity's question) are read, not shown: what the user reads
  is ours, in French, with the fingerprint or the certificate's reasons copied from them.
