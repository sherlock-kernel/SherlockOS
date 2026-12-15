//! The saved hosts for OpenSSH, and the user's own files read for the import.
//!
//! The saved hosts (`Origin::Saved`) are written in a file of their own, `~/.ssh/sherlockos-hosts`,
//! which only SherlockOS writes; `~/.ssh/config` gets one line, `Include sherlockos-hosts`, at
//! its top (an `Include` under a `Host` would only apply to that host), once, and nothing else:
//! the hand-written entries stay as they are. A saved host never takes an alias written by hand
//! (`Store::upsert`), so the order of the two files never changes what a hand-written entry
//! does.

use std::io;
use std::path::{Path, PathBuf};

use crate::store::{Host, Origin, Store};

/// The managed file, in `~/.ssh`.
pub const MANAGED: &str = "sherlockos-hosts";
/// The line `~/.ssh/config` includes it with.
pub const INCLUDE: &str = "Include sherlockos-hosts";
/// Most bytes read from an OpenSSH file.
const MAX_FILE: u64 = 1 << 20;

/// `~/.ssh`.
pub fn ssh_dir() -> Option<PathBuf> {
    std::env::var_os("HOME").map(|h| PathBuf::from(h).join(".ssh"))
}

/// The managed file's text: a host block for each saved host.
pub fn managed_text(store: &Store) -> String {
    let mut out = String::from(
        "# Written by SherlockOS from ~/.config/sherlockos/remote-hosts.json (Inquiry's hosts).\n\
         # Changes made here are replaced: edit the hosts in Inquiry, or write your own in\n\
         # ~/.ssh/config.\n",
    );
    // Only SSH hosts: Evidence's other servers are not OpenSSH's. A host's identity gives it
    // the user and key it has none of (lot T-16).
    for host in store
        .hosts
        .iter()
        .filter(|h| h.origin == Origin::Saved && h.protocol.has_shell() && h.check().is_ok())
        .map(|h| store.resolved(h))
    {
        out.push_str(&format!("\nHost {}\n", host.alias));
        out.push_str(&format!("    HostName {}\n", host.hostname));
        if let Some(port) = host.port {
            out.push_str(&format!("    Port {port}\n"));
        }
        if let Some(user) = &host.user {
            out.push_str(&format!("    User {user}\n"));
        }
        if let Some(key) = &host.identity_file {
            out.push_str(&format!("    IdentityFile \"{}\"\n", key.to_string_lossy()));
            out.push_str("    IdentitiesOnly yes\n");
        }
        if let Some(jump) = &host.jump {
            out.push_str(&format!("    ProxyJump {jump}\n"));
        }
        if host.agent_forwarding {
            out.push_str("    ForwardAgent yes\n");
        }
        for var in &host.env {
            out.push_str(&format!("    SetEnv {}={}\n", var.name, var.value));
        }
    }
    out
}

/// `config` with the `Include` of the managed file at its top, when it has none yet.
pub fn with_include(config: &str) -> Option<String> {
    let has = config.lines().any(|l| {
        let mut words = l.split_whitespace();
        words
            .next()
            .is_some_and(|k| k.eq_ignore_ascii_case("include"))
            && words.any(|w| w == MANAGED || w.ends_with("/sherlockos-hosts"))
    });
    if has {
        return None;
    }
    let mut out = format!("# The hosts saved in Inquiry (SherlockOS).\n{INCLUDE}\n");
    if !config.is_empty() {
        out.push('\n');
        out.push_str(config);
    }
    Some(out)
}

/// Writes the managed file of `store` in `ssh_dir`, and the `Include` in its `config` when
/// missing; `~/.ssh` is made private when it is created.
pub fn install(ssh_dir: &Path, store: &Store) -> io::Result<()> {
    use std::os::unix::fs::DirBuilderExt as _;
    if !ssh_dir.exists() {
        std::fs::DirBuilder::new()
            .recursive(true)
            .mode(0o700)
            .create(ssh_dir)?;
    }
    mime_apps::file::write_bytes_atomically(
        &ssh_dir.join(MANAGED),
        managed_text(store).as_bytes(),
        Some(0o600),
    )?;
    let config = ssh_dir.join("config");
    let text = match mime_apps::file::read_bounded(&config, MAX_FILE) {
        Ok(text) => text,
        Err(e) if e.kind() == io::ErrorKind::NotFound => String::new(),
        // A config that cannot be read is never replaced.
        Err(e) => return Err(e),
    };
    if let Some(new) = with_include(&text) {
        mime_apps::file::write_bytes_atomically(&config, new.as_bytes(), Some(0o600))?;
    }
    Ok(())
}

/// The keyword and the value of a line of an OpenSSH file (`Key value`, `Key=value`).
fn split(line: &str) -> Option<(String, &str)> {
    let line = line.trim();
    if line.is_empty() || line.starts_with('#') {
        return None;
    }
    let end = line.find(|c: char| c.is_whitespace() || c == '=')?;
    let key = line[..end].to_ascii_lowercase();
    let value = line[end..]
        .trim_start_matches(|c: char| c.is_whitespace() || c == '=')
        .trim();
    Some((key, value.trim_matches('"')))
}

/// The hosts written by hand in an OpenSSH `config`: each alias of a `Host` line without a
/// pattern, with its `HostName`, `Port`, `User`, `IdentityFile` and `ProxyJump`. `Match`
/// blocks and patterns (`*`, `?`, `!`) are left out.
pub fn hand_written(config: &str) -> Vec<Host> {
    let mut hosts: Vec<Host> = Vec::new();
    let mut current: Vec<usize> = Vec::new();
    for line in config.lines() {
        let Some((key, value)) = split(line) else {
            continue;
        };
        match key.as_str() {
            "host" => {
                current.clear();
                for alias in value.split_whitespace() {
                    if alias.contains(['*', '?', '!']) || hosts.iter().any(|h| h.alias == alias) {
                        continue;
                    }
                    let mut host = Host::new(alias);
                    host.alias = alias.to_owned();
                    host.origin = Origin::SshConfig;
                    current.push(hosts.len());
                    hosts.push(host);
                }
            }
            "match" => current.clear(),
            _ => {
                for &i in &current {
                    let host = &mut hosts[i];
                    // OpenSSH keeps the first value it reads.
                    match key.as_str() {
                        "hostname" if host.hostname == host.alias => {
                            host.hostname = value.to_owned();
                        }
                        "port" if host.port.is_none() => host.port = value.parse().ok(),
                        "user" if host.user.is_none() => host.user = Some(value.to_owned()),
                        "identityfile" if host.identity_file.is_none() => {
                            host.identity_file = Some(value.into());
                            host.auth = crate::Auth::Key;
                        }
                        "proxyjump" if host.jump.is_none() && value != "none" => {
                            host.jump = Some(value.to_owned());
                        }
                        _ => {}
                    }
                }
            }
        }
    }
    hosts.retain(|h| h.check().is_ok());
    hosts
}

/// The machines of a `known_hosts` file that are written in clear (a hashed name, `|1|…`,
/// says nothing): `name` or `[name]:port`, each once.
pub fn known_machines(known_hosts: &str) -> Vec<Host> {
    let mut hosts: Vec<Host> = Vec::new();
    for line in known_hosts.lines() {
        let line = line.trim();
        if line.is_empty() || line.starts_with(['#', '|', '@']) {
            continue;
        }
        let Some(names) = line.split_whitespace().next() else {
            continue;
        };
        // The first name of the list: the others are its addresses.
        let Some(name) = names.split(',').next() else {
            continue;
        };
        if name.contains(['*', '?', '!']) {
            continue;
        }
        let (hostname, port) = match name.strip_prefix('[') {
            Some(rest) => match rest.split_once("]:") {
                Some((h, p)) => (h, p.parse().ok()),
                None => continue,
            },
            None => (name, None),
        };
        let mut host = Host::new(hostname);
        host.port = port.filter(|p| *p != 22);
        if host.port.is_some() {
            host.alias = format!("{}-{}", host.alias, host.port_or_default());
        }
        if host.check().is_ok()
            && !hosts
                .iter()
                .any(|h| h.hostname == host.hostname && h.port == host.port)
        {
            hosts.push(host);
        }
    }
    hosts
}

/// The aliases written by hand in `~/.ssh/config`, which a saved host may not take.
pub fn taken_aliases(ssh_dir: &Path) -> Vec<String> {
    mime_apps::file::read_bounded(&ssh_dir.join("config"), MAX_FILE)
        .map(|text| hand_written(&text).into_iter().map(|h| h.alias).collect())
        .unwrap_or_default()
}

/// What `ssh_dir` holds for the import: the hosts of `config`, then the machines of
/// `known_hosts` that are not among them.
pub fn import(ssh_dir: &Path) -> Vec<Host> {
    let read = |name: &str| mime_apps::file::read_bounded(&ssh_dir.join(name), MAX_FILE).ok();
    let mut found = read("config").map(|t| hand_written(&t)).unwrap_or_default();
    for machine in read("known_hosts")
        .map(|t| known_machines(&t))
        .unwrap_or_default()
    {
        let there = found.iter().any(|h| {
            h.hostname == machine.hostname && h.port_or_default() == machine.port_or_default()
        });
        if !there {
            found.push(machine);
        }
    }
    found
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::store::Auth;

    const CONFIG: &str = "\
# My hosts
Host *
    ServerAliveInterval 30

Host perso vps
    HostName 203.0.113.7
    User lea
    Port=2222
    IdentityFile ~/.ssh/id_perso

Host bastion
    HostName bastion.example.org

Host interne
    HostName 10.0.0.5
    ProxyJump bastion

Match host *.corp
    User other
";

    #[test]
    fn identities_agent_and_variables_are_written_and_other_protocols_are_not() {
        let mut store = Store::default();
        store
            .upsert_identity(
                crate::Identity {
                    id: "travail".into(),
                    name: "Travail".into(),
                    user: Some("lea".into()),
                    key_file: Some("~/.ssh/id_ed25519_travail".into()),
                },
                None,
            )
            .unwrap();
        let mut vps = Host::new("vps.example.org");
        vps.alias = "vps".into();
        vps.identity = Some("travail".into());
        vps.agent_forwarding = true;
        vps.env = vec![crate::EnvVar {
            name: "LANG".into(),
            value: "fr_FR.UTF-8".into(),
        }];
        let mut share = Host::new("files.example.org");
        share.alias = "files".into();
        share.protocol = crate::Protocol::Webdavs;
        store.hosts.extend([vps, share]);
        let text = managed_text(&store);
        assert!(text.contains("    User lea\n"));
        assert!(text.contains("    IdentityFile \"~/.ssh/id_ed25519_travail\"\n"));
        assert!(text.contains("    ForwardAgent yes\n"));
        assert!(text.contains("    SetEnv LANG=fr_FR.UTF-8\n"));
        assert!(!text.contains("files"));
    }

    #[test]
    fn the_hand_written_hosts_are_read_without_patterns() {
        let hosts = hand_written(CONFIG);
        let aliases: Vec<&str> = hosts.iter().map(|h| h.alias.as_str()).collect();
        assert_eq!(aliases, ["perso", "vps", "bastion", "interne"]);
        let perso = &hosts[0];
        assert_eq!(perso.hostname, "203.0.113.7");
        assert_eq!(perso.port, Some(2222));
        assert_eq!(perso.user.as_deref(), Some("lea"));
        assert_eq!(perso.auth, Auth::Key);
        assert_eq!(perso.origin, Origin::SshConfig);
        assert_eq!(hosts[3].jump.as_deref(), Some("bastion"));
    }

    #[test]
    fn known_hosts_give_the_machines_written_in_clear() {
        let known = "\
github.com,140.82.121.3 ssh-ed25519 AAAAC3Nza
[nas.local]:2222 ssh-ed25519 AAAAC3Nzb
|1|abc=|def= ssh-ed25519 AAAAC3Nzc
@revoked old.example.org ssh-rsa AAAA
github.com ssh-rsa AAAAB3
";
        let hosts = known_machines(known);
        assert_eq!(hosts.len(), 2);
        assert_eq!(hosts[0].hostname, "github.com");
        assert_eq!(hosts[1].hostname, "nas.local");
        assert_eq!(hosts[1].port, Some(2222));
        assert_eq!(hosts[1].alias, "nas.local-2222");
    }

    #[test]
    fn the_managed_file_has_a_block_for_each_saved_host_only() {
        let mut store = Store::default();
        let mut nas = Host::new("nas.local");
        nas.alias = "nas".into();
        nas.user = Some("lea".into());
        nas.port = Some(2222);
        nas.identity_file = Some("/home/lea/.ssh/id nas".into());
        nas.jump = Some("bastion".into());
        store.hosts.push(nas);
        store.hosts.extend(hand_written(CONFIG));
        let text = managed_text(&store);
        assert!(text.contains(
            "Host nas\n    HostName nas.local\n    Port 2222\n    User lea\n    IdentityFile \"/home/lea/.ssh/id nas\"\n    IdentitiesOnly yes\n    ProxyJump bastion\n"
        ), "{text}");
        assert!(!text.contains("Host perso"));
    }

    #[test]
    fn the_include_goes_at_the_top_once_and_the_rest_stays() {
        let new = with_include(CONFIG).unwrap();
        assert!(new.starts_with(
            "# The hosts saved in Inquiry (SherlockOS).\nInclude sherlockos-hosts\n\n"
        ));
        assert!(new.ends_with(CONFIG));
        assert_eq!(with_include(&new), None);
        assert_eq!(
            with_include("").as_deref(),
            Some("# The hosts saved in Inquiry (SherlockOS).\nInclude sherlockos-hosts\n")
        );
    }

    #[test]
    fn install_writes_the_managed_file_and_keeps_the_users_config() {
        use std::os::unix::fs::PermissionsExt as _;
        let dir = std::env::temp_dir().join(format!("remote-hosts-ssh-{}", std::process::id()));
        let ssh = dir.join(".ssh");
        let mut store = Store::default();
        store.hosts.push(Host::new("nas.local"));
        install(&ssh, &store).unwrap();
        let mode = std::fs::metadata(&ssh).unwrap().permissions().mode() & 0o777;
        assert_eq!(mode, 0o700);
        assert!(
            std::fs::read_to_string(ssh.join(MANAGED))
                .unwrap()
                .contains("Host nas.local")
        );
        std::fs::write(ssh.join("config"), CONFIG).unwrap();
        install(&ssh, &store).unwrap();
        install(&ssh, &store).unwrap();
        let config = std::fs::read_to_string(ssh.join("config")).unwrap();
        assert_eq!(config.matches(INCLUDE).count(), 1);
        assert!(config.ends_with(CONFIG));
        assert_eq!(taken_aliases(&ssh), ["perso", "vps", "bastion", "interne"]);
        std::fs::write(
            ssh.join("known_hosts"),
            "203.0.113.7 ssh-ed25519 AAAA\nexample.net ssh-ed25519 AAAA\n",
        )
        .unwrap();
        let found = import(&ssh);
        // 203.0.113.7 on port 22 is not perso's port 2222: another entry.
        assert_eq!(found.len(), 6);
        assert_eq!(found[4].hostname, "203.0.113.7");
        assert_eq!(found[5].hostname, "example.net");
        std::fs::remove_dir_all(&dir).unwrap();
    }
}
