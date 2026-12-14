//! What a Flatpak's sandbox lets it reach (lot ST-05, ADR 0065 « What a sheet shows »), read from
//! its metadata: the installed application's file (`<installation>/app/<id>/current/active/
//! metadata`), else Flathub's (`flatpak remote-info --system --show-metadata flathub <ref>`, which
//! needs the network). Only the `[Context]` group counts: the network (`shared`), the files
//! (`filesystems`), the devices (`devices`), the sound (`sockets`).

use std::io::Read;
use std::path::Path;
use std::time::Duration;

use crate::system::{self, Paths};

/// Most bytes of metadata read: Flathub's are a few hundred.
const MOST_BYTES: u64 = 64 * 1024;
/// Most folders named, of those it may reach.
const MOST_FOLDERS: usize = 8;
/// Longest folder named.
const LONGEST_FOLDER: usize = 120;
/// How long Flathub is waited for.
const TIMEOUT: Duration = Duration::from_secs(30);

/// Which files it may reach.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Files {
    /// Only those the user opens with it (the portal).
    None,
    /// Some folders, as the metadata names them (`xdg-download`, `~/Games`).
    Folders(Vec<String>),
    /// The whole home folder.
    Home,
    /// Every file of the system (`host`, `host-os`, `host-etc`).
    Host,
}

/// What the sandbox lets it reach.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Sandbox {
    pub network: bool,
    pub files: Files,
    /// Every device: webcams, game controllers, USB keys (`devices=all`).
    pub devices: bool,
    /// The sound and the microphone (`sockets=pulseaudio`).
    pub sound: bool,
}

/// The values of a `key=a;b;c;` line, those negated (`!home`) left out.
fn values(line: &str) -> impl Iterator<Item = &str> {
    line.split(';')
        .map(str::trim)
        .filter(|v| !v.is_empty() && !v.starts_with('!'))
}

/// A folder as the metadata names it, without its access (`:ro`, `:create`).
fn folder(value: &str) -> &str {
    value.split(':').next().unwrap_or_default()
}

/// Reads the `[Context]` group of a metadata file.
pub fn parse(metadata: &str) -> Sandbox {
    let mut sandbox = Sandbox {
        network: false,
        files: Files::None,
        devices: false,
        sound: false,
    };
    let mut folders: Vec<String> = Vec::new();
    let (mut home, mut host) = (false, false);
    let mut context = false;
    for line in metadata.lines().map(str::trim) {
        if line.starts_with('[') {
            context = line == "[Context]";
            continue;
        }
        let Some((key, value)) = line.split_once('=').filter(|_| context) else {
            continue;
        };
        match key.trim() {
            "shared" => sandbox.network |= values(value).any(|v| v == "network"),
            "devices" => sandbox.devices |= values(value).any(|v| v == "all"),
            "sockets" => sandbox.sound |= values(value).any(|v| v == "pulseaudio"),
            "filesystems" => {
                for value in values(value).map(folder) {
                    match value {
                        "host" | "host-os" | "host-etc" => host = true,
                        "home" | "~" => home = true,
                        // What the application keeps for itself is no one else's.
                        "" | "xdg-run" => {}
                        _ if value.starts_with("xdg-run/") => {}
                        _ if folders.len() < MOST_FOLDERS => {
                            let named: String = value.chars().take(LONGEST_FOLDER).collect();
                            if !folders.contains(&named) {
                                folders.push(named);
                            }
                        }
                        _ => {}
                    }
                }
            }
            _ => {}
        }
    }
    sandbox.files = match (host, home, folders.is_empty()) {
        (true, ..) => Files::Host,
        (_, true, _) => Files::Home,
        (.., false) => Files::Folders(folders),
        _ => Files::None,
    };
    sandbox
}

/// The installed metadata of `id`, the system's installation first, then the user's.
fn installed(root: &Path, home: Option<&Path>, id: &str, arch: &str) -> Option<String> {
    let deployed = format!("app/{id}/{arch}/stable/active/metadata");
    let mut places = vec![root.join("var/lib/flatpak").join(&deployed)];
    if let Some(home) = home {
        places.push(home.join(".local/share/flatpak").join(&deployed));
    }
    places.into_iter().find_map(|path| {
        let mut text = String::new();
        std::fs::File::open(path)
            .ok()?
            .take(MOST_BYTES)
            .read_to_string(&mut text)
            .ok()?;
        Some(text)
    })
}

/// What `reference` (`app/<id>/<arch>/stable`) of Flathub may reach; `None` when it cannot be
/// read (Flathub out of reach). Blocking: a task runs it.
pub fn read(paths: &Paths, root: &Path, home: Option<&Path>, reference: &str) -> Option<Sandbox> {
    let mut parts = reference.split('/');
    let (Some("app"), Some(id), Some(arch)) = (parts.next(), parts.next(), parts.next()) else {
        return None;
    };
    if id.contains("..") || arch.contains("..") {
        return None;
    }
    if let Some(text) = installed(root, home, id, arch) {
        return Some(parse(&text));
    }
    let args = [
        "remote-info",
        "--system",
        "--show-metadata",
        "flathub",
        reference,
    ];
    let said = system::run(&paths.flatpak, &args, TIMEOUT, MOST_BYTES)?;
    if !said.success {
        tracing::info!(stderr = %said.stderr.trim(), "the sandbox was not read");
        return None;
    }
    Some(parse(&said.stdout))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_context_says_what_it_reaches() {
        let spotify = "[Application]\nname=com.spotify.Client\n\n[Context]\n\
                       shared=network;ipc;\nsockets=x11;pulseaudio;\ndevices=dri;\n\
                       filesystems=xdg-music:ro;xdg-pictures:ro;xdg-run/pipewire-0;\n";
        assert_eq!(
            parse(spotify),
            Sandbox {
                network: true,
                files: Files::Folders(vec!["xdg-music".into(), "xdg-pictures".into()]),
                devices: false,
                sound: true,
            }
        );
        let gimp = "[Context]\nfilesystems=host;xdg-config/GIMP;\ndevices=all;\n";
        let read = parse(gimp);
        assert_eq!(read.files, Files::Host);
        assert!(read.devices && !read.network && !read.sound);
        let home = parse("[Context]\nfilesystems=home;!host;\n");
        assert_eq!(home.files, Files::Home, "a negation grants nothing");
        // Only the Context group: the same keys elsewhere are not the sandbox's.
        let none = parse("[Session Bus Policy]\nshared=network\n[Context]\nsockets=wayland;\n");
        assert_eq!(none.files, Files::None);
        assert!(!none.network);
        let many = format!("[Context]\nfilesystems={}\n", "~/a;".repeat(50));
        assert_eq!(parse(&many).files, Files::Folders(vec!["~/a".into()]));
    }

    #[test]
    fn the_installed_metadata_before_flathub() {
        let dir = std::env::temp_dir().join(format!("store-sandbox-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        let deployed = dir.join("root/var/lib/flatpak/app/org.a.B/x86_64/stable/active");
        std::fs::create_dir_all(&deployed).unwrap();
        std::fs::write(deployed.join("metadata"), "[Context]\nshared=network;\n").unwrap();
        // flatpak stands in: `false` says nothing and fails.
        let paths = Paths::under(&dir, Path::new("false"), Path::new("false"));
        let root = dir.join("root");
        let read = read(&paths, &root, None, "app/org.a.B/x86_64/stable");
        assert!(read.unwrap().network);
        assert_eq!(
            super::read(&paths, &root, None, "app/org.c.D/x86_64/stable"),
            None,
            "Flathub out of reach"
        );
        assert_eq!(super::read(&paths, &root, None, "runtime/x"), None);
        let _ = std::fs::remove_dir_all(&dir);
    }
}
