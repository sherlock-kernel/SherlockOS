//! What a sandbox is made of (ADR 0069, « The sandbox »): kept whole, in JSON, in a label of its
//! container, so that the engine can make it again (a restore, a change of its settings, a
//! clone) without a state file of its own.

use std::path::PathBuf;

use serde::{Deserialize, Serialize};

use sandbox_guest::{proxy, wire};

/// The longest name; libkrun's bound on vCPUs; the memory a VM may have, in MiB; the disk, in
/// GiB; the ports a sandbox publishes.
pub const MAX_NAME: usize = 32;
pub const MAX_CPUS: u8 = 16;
pub const MIN_MEMORY: u32 = 256;
pub const MAX_MEMORY: u32 = 64 * 1024;
pub const MAX_DISK: u32 = 1024;
pub const MAX_PORTS: usize = 16;
pub const MAX_DOMAINS: usize = 64;
/// At most so many variables of one's own, each value so long, and a start command so long
/// (lot L-28).
pub const MAX_VARIABLES: usize = 64;
pub const MAX_VALUE: usize = 4096;
pub const MAX_COMMAND: usize = 4096;
/// Variables the engine sets itself: a sandbox's own would undo its key or its proxy.
const RESERVED: [&str; 7] = [
    wire::KEY_VAR,
    "HTTP_PROXY",
    "HTTPS_PROXY",
    "http_proxy",
    "https_proxy",
    "NO_PROXY",
    "no_proxy",
];

/// Who made a sandbox: the others see it too, with this.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Default)]
#[serde(rename_all = "lowercase")]
pub enum Owner {
    Lab,
    Sherlock,
    #[default]
    Cli,
}

/// What a sandbox's network is.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, Default)]
#[serde(tag = "mode", rename_all = "lowercase")]
pub enum Network {
    /// No route out: a network of its own, internal.
    #[default]
    Cut,
    /// Podman's outbound, through a network of its own.
    Open,
    /// The domains listed only, through the proxy.
    Allow { domains: Vec<String> },
}

/// The one folder of the machine a sandbox sees, at `/projet`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Folder {
    pub host: PathBuf,
    pub writable: bool,
    /// Its `.git` read only even when the folder is writable (Sherlock's sandboxes, ADR 0061,
    /// lot L-34): no hook nor configuration planted for a later `git` of the user's. The VM
    /// then keeps its mounts as they are made (`wire::FIXED_MOUNTS_VAR`).
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub git_read_only: bool,
}

/// Where a shared folder is, in the sandbox.
pub const FOLDER_INSIDE: &str = "/projet";

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Spec {
    pub name: String,
    /// The OCI image it was made from.
    pub image: String,
    /// The image it runs now, when not `image`: a snapshot restored, a clone's origin, its own
    /// disk kept through a change of settings.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub base: Option<String>,
    /// The preset it came from.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub preset: Option<String>,
    pub cpus: u8,
    pub memory_mib: u32,
    pub disk_gib: u32,
    pub network: Network,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub folder: Option<Folder>,
    #[serde(default)]
    pub ports: Vec<u16>,
    /// Deleted when stopped.
    pub throwaway: bool,
    /// The image's own command (a server) runs beside the guest.
    #[serde(default)]
    pub run_image_command: bool,
    #[serde(default)]
    pub owner: Owner,
    /// Its environment variables of one's own, `NAME=value` (lot L-28): every command run in
    /// it has them.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub env: Vec<String>,
    /// Its start command, a shell line run beside the guest once it starts (lot L-28): a
    /// server of one's own. In place of the image's command.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub command: Option<String>,
}

impl Spec {
    /// A sandbox of that image with the defaults: 2 vCPUs, 2 GiB, 10 GiB of disk, the network
    /// cut, no folder, throwaway.
    pub fn new(name: &str, image: &str) -> Self {
        Self {
            name: name.to_owned(),
            image: image.to_owned(),
            base: None,
            preset: None,
            cpus: 2,
            memory_mib: 2048,
            disk_gib: 10,
            network: Network::Cut,
            folder: None,
            ports: Vec::new(),
            throwaway: true,
            run_image_command: false,
            owner: Owner::Cli,
            env: Vec::new(),
            command: None,
        }
    }

    /// The image its container is made from.
    pub fn runs(&self) -> &str {
        self.base.as_deref().unwrap_or(&self.image)
    }

    /// What is wrong with it, before anything is asked of Podman. The folder is checked apart
    /// (`places::check`), against the machine.
    pub fn check(&self) -> Result<(), Invalid> {
        if !valid_name(&self.name) {
            return Err(Invalid::Name);
        }
        if !valid_image(&self.image) || self.base.as_deref().is_some_and(|b| !valid_image(b)) {
            return Err(Invalid::Image);
        }
        if !(1..=MAX_CPUS).contains(&self.cpus) {
            return Err(Invalid::Cpus);
        }
        if !(MIN_MEMORY..=MAX_MEMORY).contains(&self.memory_mib) {
            return Err(Invalid::Memory);
        }
        if !(1..=MAX_DISK).contains(&self.disk_gib) {
            return Err(Invalid::Disk);
        }
        let mut ports = self.ports.clone();
        ports.sort_unstable();
        ports.dedup();
        if ports.len() != self.ports.len()
            || ports.len() > MAX_PORTS
            || ports.iter().any(|p| *p == 0 || *p == wire::PORT)
        {
            return Err(Invalid::Ports);
        }
        if self.env.len() > MAX_VARIABLES || self.env.iter().any(|pair| !valid_variable(pair)) {
            return Err(Invalid::Variables);
        }
        if self.command.as_deref().is_some_and(|c| {
            c.trim().is_empty() || c.len() > MAX_COMMAND || c.contains(['\0', '\n', '\r'])
        }) {
            return Err(Invalid::Command);
        }
        if let Network::Allow { domains } = &self.network
            && (domains.is_empty()
                || domains.len() > MAX_DOMAINS
                || domains
                    .iter()
                    .any(|d| !proxy::valid_domain(d.trim_start_matches("*."))))
        {
            return Err(Invalid::Domains);
        }
        Ok(())
    }
}

/// Why a spec is refused.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Invalid {
    Name,
    Image,
    Cpus,
    Memory,
    Disk,
    Ports,
    Domains,
    Variables,
    Command,
}

/// `NAME=value`: a name of letters, digits and `_`, not a digit first, not one the engine
/// sets; a value of `MAX_VALUE` bytes at most, without a NUL or a line break.
pub fn valid_variable(pair: &str) -> bool {
    let Some((name, value)) = pair.split_once('=') else {
        return false;
    };
    name.as_bytes()
        .first()
        .is_some_and(|b| b.is_ascii_alphabetic() || *b == b'_')
        && name.bytes().all(|b| b.is_ascii_alphanumeric() || b == b'_')
        && !RESERVED.contains(&name)
        && value.len() <= MAX_VALUE
        && !value.contains(['\0', '\n', '\r'])
}

/// 1 to `MAX_NAME` lowercase letters, digits and `-`, a letter first, no `-` last: a host name
/// and a part of Podman's names.
pub fn valid_name(name: &str) -> bool {
    name.len() <= MAX_NAME
        && name.as_bytes().first().is_some_and(u8::is_ascii_lowercase)
        && !name.ends_with('-')
        && name
            .bytes()
            .all(|b| b.is_ascii_lowercase() || b.is_ascii_digit() || b == b'-')
}

/// An image's reference as a registry names it: letters, digits and `._-/:@`, never an option.
pub fn valid_image(image: &str) -> bool {
    !image.is_empty()
        && image.len() <= 255
        && !image.starts_with(['-', '/', '.', ':', '@'])
        && image
            .bytes()
            .all(|b| b.is_ascii_alphanumeric() || b"._-/:@".contains(&b))
}

/// An image named as Docker names it, completed for Podman, which is told no registry to guess
/// (lot L-31): `postgres:16` is `docker.io/library/postgres:16`, `bitnami/redis` is
/// `docker.io/bitnami/redis`; a name whose first part is a host (a dot, a port, `localhost`)
/// is kept.
pub fn full_image(image: &str) -> String {
    let image = image.trim();
    let Some((first, _)) = image.split_once('/') else {
        return format!("docker.io/library/{image}");
    };
    if first.contains(['.', ':']) || first == "localhost" {
        image.to_owned()
    } else {
        format!("docker.io/{image}")
    }
}

/// A ready-made sandbox: what « Nouveau bac à sable » offers in one click.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Preset {
    pub id: &'static str,
    pub image: &'static str,
    pub network: PresetNetwork,
    pub cpus: u8,
    pub memory_mib: u32,
    pub throwaway: bool,
    /// It asks for a folder (the user's project); writable when so.
    pub folder: Option<bool>,
    pub ports: &'static [u16],
    pub run_image_command: bool,
    /// A file is copied in, never shared (« Tester un fichier suspect »).
    pub takes_file: bool,
    /// Commands offered once it runs, each `(id, command)`: the AI agents' installs.
    pub installs: &'static [(&'static str, &'static str)],
    /// Its image is prepared (pulled) ahead, in the background, as the Lab opens: the small
    /// ones (lot L-21). The others are prepared when asked, or at their first sandbox.
    pub light: bool,
    /// Raised when its image changes: the image is prepared again once.
    pub version: u16,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PresetNetwork {
    Cut,
    Open,
    Allow(&'static [&'static str]),
}

/// The registries of each language, and the AI agents' services.
const PYTHON: &[&str] = &["pypi.org", "pythonhosted.org"];
const NODE: &[&str] = &["registry.npmjs.org", "github.com", "githubusercontent.com"];
const RUST: &[&str] = &[
    "crates.io",
    "static.rust-lang.org",
    "github.com",
    "githubusercontent.com",
];
const GO: &[&str] = &[
    "proxy.golang.org",
    "sum.golang.org",
    "storage.googleapis.com",
    "go.dev",
    "github.com",
    "githubusercontent.com",
];
const AGENT: &[&str] = &[
    "anthropic.com",
    "claude.ai",
    "claude.com",
    "openai.com",
    "chatgpt.com",
    "registry.npmjs.org",
    "pypi.org",
    "pythonhosted.org",
    "github.com",
    "githubusercontent.com",
];

/// The image the disposable browser runs: Firefox drawn in a web page (noVNC), port 5800.
pub const BROWSER_IMAGE: &str = "docker.io/jlesage/firefox:latest";

pub const PRESETS: [Preset; 8] = [
    Preset {
        id: "linux",
        image: "docker.io/library/debian:stable-slim",
        network: PresetNetwork::Cut,
        cpus: 2,
        memory_mib: 2048,
        throwaway: true,
        folder: None,
        ports: &[],
        run_image_command: false,
        takes_file: false,
        installs: &[],
        light: true,
        version: 1,
    },
    Preset {
        id: "python",
        image: "docker.io/library/python:3-slim",
        network: PresetNetwork::Allow(PYTHON),
        cpus: 2,
        memory_mib: 2048,
        throwaway: false,
        folder: Some(true),
        ports: &[],
        run_image_command: false,
        takes_file: false,
        installs: &[],
        light: true,
        version: 1,
    },
    Preset {
        id: "node",
        image: "docker.io/library/node:22-slim",
        network: PresetNetwork::Allow(NODE),
        cpus: 2,
        memory_mib: 2048,
        throwaway: false,
        folder: Some(true),
        ports: &[3000],
        run_image_command: false,
        takes_file: false,
        installs: &[],
        light: true,
        version: 1,
    },
    Preset {
        id: "rust",
        image: "docker.io/library/rust:1-slim",
        network: PresetNetwork::Allow(RUST),
        cpus: 4,
        memory_mib: 4096,
        throwaway: false,
        folder: Some(true),
        ports: &[],
        run_image_command: false,
        takes_file: false,
        installs: &[],
        light: false,
        version: 1,
    },
    // Go (lot L-26): its module proxy and checksums, GitHub for the modules not proxied.
    Preset {
        id: "go",
        image: "docker.io/library/golang:1",
        network: PresetNetwork::Allow(GO),
        cpus: 4,
        memory_mib: 4096,
        throwaway: false,
        folder: Some(true),
        ports: &[8080],
        run_image_command: false,
        takes_file: false,
        installs: &[],
        light: false,
        version: 1,
    },
    Preset {
        id: "agent",
        image: "docker.io/library/node:22",
        network: PresetNetwork::Allow(AGENT),
        cpus: 4,
        memory_mib: 4096,
        throwaway: false,
        folder: Some(true),
        ports: &[],
        run_image_command: false,
        takes_file: false,
        installs: &[
            ("claude-code", "npm install -g @anthropic-ai/claude-code"),
            ("codex", "npm install -g @openai/codex"),
        ],
        light: false,
        version: 1,
    },
    Preset {
        id: "browser",
        image: BROWSER_IMAGE,
        network: PresetNetwork::Open,
        cpus: 2,
        memory_mib: 2048,
        throwaway: true,
        folder: None,
        ports: &[5800],
        run_image_command: true,
        takes_file: false,
        installs: &[],
        light: false,
        version: 1,
    },
    Preset {
        id: "suspect",
        image: "docker.io/library/debian:stable-slim",
        network: PresetNetwork::Cut,
        cpus: 1,
        memory_mib: 1024,
        throwaway: true,
        folder: None,
        ports: &[],
        run_image_command: false,
        takes_file: true,
        installs: &[],
        light: true,
        version: 1,
    },
];

/// Where a suspect file is copied in the sandbox.
pub const SUSPECT_INSIDE: &str = "/suspect";

pub fn preset(id: &str) -> Option<&'static Preset> {
    PRESETS.iter().find(|p| p.id == id)
}

impl Preset {
    /// The spec it gives a sandbox of that name, its folder given apart.
    pub fn spec(&self, name: &str) -> Spec {
        Spec {
            preset: Some(self.id.to_owned()),
            cpus: self.cpus,
            memory_mib: self.memory_mib,
            network: match self.network {
                PresetNetwork::Cut => Network::Cut,
                PresetNetwork::Open => Network::Open,
                PresetNetwork::Allow(domains) => Network::Allow {
                    domains: domains.iter().map(|d| (*d).to_owned()).collect(),
                },
            },
            ports: self.ports.to_vec(),
            throwaway: self.throwaway,
            run_image_command: self.run_image_command,
            ..Spec::new(name, self.image)
        }
    }
}

#[cfg(test)]
mod tests {
    #[test]
    fn an_image_named_as_docker_does_is_completed_for_podman() {
        use super::full_image;
        assert_eq!(full_image(" postgres:16 "), "docker.io/library/postgres:16");
        assert_eq!(full_image("bitnami/redis"), "docker.io/bitnami/redis");
        assert_eq!(full_image("ghcr.io/owner/tool:1"), "ghcr.io/owner/tool:1");
        assert_eq!(full_image("localhost:5000/tool"), "localhost:5000/tool");
        assert_eq!(
            full_image("localhost/sherlockos-model/api:1"),
            "localhost/sherlockos-model/api:1"
        );
        assert!(super::valid_image(&full_image("nginx@sha256:0a1b")));
    }

    use super::*;

    #[test]
    fn a_spec_is_checked_before_podman_hears_of_it() {
        let spec = Spec::new("essai-1", "docker.io/library/debian:stable-slim");
        assert_eq!(spec.check(), Ok(()));
        let with = |f: &dyn Fn(&mut Spec)| {
            let mut s = spec.clone();
            f(&mut s);
            s.check()
        };
        for name in [
            "",
            "1abc",
            "Abc",
            "a_b",
            "a-",
            "-a",
            &"a".repeat(33),
            "a b",
            "a/b",
        ] {
            assert_eq!(
                with(&|s| s.name = name.into()),
                Err(Invalid::Name),
                "{name}"
            );
        }
        for image in ["", "--privileged", "a b", "/etc", "img;rm", "a\nb"] {
            assert_eq!(
                with(&|s| s.image = image.into()),
                Err(Invalid::Image),
                "{image}"
            );
        }
        assert_eq!(with(&|s| s.base = Some("-x".into())), Err(Invalid::Image));
        assert_eq!(with(&|s| s.cpus = 0), Err(Invalid::Cpus));
        assert_eq!(with(&|s| s.cpus = 17), Err(Invalid::Cpus));
        assert_eq!(with(&|s| s.memory_mib = 100), Err(Invalid::Memory));
        assert_eq!(with(&|s| s.disk_gib = 0), Err(Invalid::Disk));
        assert_eq!(with(&|s| s.ports = vec![80, 80]), Err(Invalid::Ports));
        assert_eq!(with(&|s| s.ports = vec![wire::PORT]), Err(Invalid::Ports));
        assert_eq!(with(&|s| s.ports = vec![0]), Err(Invalid::Ports));
        assert_eq!(with(&|s| s.ports = vec![3000, 8080]), Ok(()));
        for pair in [
            "NAME",
            "=x",
            "1A=x",
            "A-B=x",
            "A B=x",
            "HTTP_PROXY=http://x",
            "SHERLOCKOS_SANDBOX_KEY=k",
            "A=x\ny",
        ] {
            assert_eq!(
                with(&|s| s.env = vec![pair.into()]),
                Err(Invalid::Variables),
                "{pair}"
            );
        }
        assert_eq!(
            with(&|s| s.env = vec!["DATABASE_URL=postgres://db/app?x=1".into(), "_A=".into()]),
            Ok(())
        );
        assert_eq!(
            with(&|s| s.env = vec!["A=1".into(); MAX_VARIABLES + 1]),
            Err(Invalid::Variables)
        );
        for command in ["", "  ", "a\nb"] {
            assert_eq!(
                with(&|s| s.command = Some(command.into())),
                Err(Invalid::Command),
                "{command:?}"
            );
        }
        assert_eq!(
            with(&|s| s.command = Some("python3 -m http.server 8000".into())),
            Ok(())
        );
        let allow = |d: &[&str]| Network::Allow {
            domains: d.iter().map(|d| (*d).to_owned()).collect(),
        };
        assert_eq!(with(&|s| s.network = allow(&[])), Err(Invalid::Domains));
        assert_eq!(
            with(&|s| s.network = allow(&["a b"])),
            Err(Invalid::Domains)
        );
        assert_eq!(
            with(&|s| s.network = allow(&["*.github.com", "pypi.org"])),
            Ok(())
        );
    }

    #[test]
    fn a_spec_goes_through_its_label_whole() {
        let mut spec = preset("agent").unwrap().spec("agent-ia");
        spec.folder = Some(Folder {
            host: "/home/ana/Projets/site".into(),
            writable: true,
            git_read_only: false,
        });
        spec.owner = Owner::Lab;
        let label = serde_json::to_string(&spec).unwrap();
        assert!(
            label.contains(r#""network":{"mode":"allow","domains":["#),
            "{label}"
        );
        assert_eq!(serde_json::from_str::<Spec>(&label).unwrap(), spec);
        // An older label without the optional fields still reads.
        let old: Spec = serde_json::from_str(
            r#"{"name":"a","image":"alpine:3","cpus":1,"memory_mib":512,"disk_gib":1,"network":{"mode":"cut"},"throwaway":true}"#,
        )
        .unwrap();
        assert_eq!(old.owner, Owner::Cli);
        assert_eq!(old.runs(), "alpine:3");
    }

    #[test]
    fn every_preset_makes_a_valid_sandbox() {
        let mut ids: Vec<_> = PRESETS.iter().map(|p| p.id).collect();
        ids.dedup();
        assert_eq!(ids.len(), PRESETS.len());
        for preset in &PRESETS {
            let spec = preset.spec("essai");
            assert_eq!(spec.check(), Ok(()), "{}", preset.id);
            assert!(
                preset.image.starts_with("docker.io/"),
                "a full reference: {}",
                preset.id
            );
        }
        let suspect = preset("suspect").unwrap();
        assert!(suspect.takes_file && suspect.throwaway && suspect.folder.is_none());
        assert_eq!(suspect.network, PresetNetwork::Cut);
        assert_eq!(preset("linux").unwrap().spec("a").network, Network::Cut);
        assert!(
            preset("agent")
                .unwrap()
                .installs
                .iter()
                .any(|(id, _)| *id == "claude-code")
        );
        assert_eq!(preset("nope"), None);
    }
}
