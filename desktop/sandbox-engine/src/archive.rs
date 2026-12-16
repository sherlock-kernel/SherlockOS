//! A sandbox exported to a file and imported back (lot L-29), as OrbStack's machines: its disk
//! committed with its spec in a label, then `podman save`d; `podman load` on another account or
//! machine, its spec read back from the label, the sandbox made again from that image. Its
//! folder is kept only when it is one of this account's.

use std::path::Path;

use serde_json::Value;

use crate::engine::{Engine, SNAPSHOTS, Sandbox, State, container};
use crate::podman::{COMMIT, Failure, QUICK};
use crate::spec::{Spec, valid_name};

/// The label of an exported image: its spec, in hexadecimal (a label's value goes through
/// `--change`, where quotes and spaces would need escaping).
pub const LABEL_EXPORT: &str = "org.sherlockos.sandbox.export";
/// The end of an export's file name.
pub const EXTENSION: &str = ".sandbox.tar";

/// `bytes` in lowercase hexadecimal.
pub fn hex(bytes: &[u8]) -> String {
    bytes.iter().map(|b| format!("{b:02x}")).collect()
}

/// The bytes of `text` in hexadecimal; `None` when it is not.
pub fn unhex(text: &str) -> Option<Vec<u8>> {
    if !text.len().is_multiple_of(2) {
        return None;
    }
    (0..text.len())
        .step_by(2)
        .map(|at| u8::from_str_radix(text.get(at..at + 2)?, 16).ok())
        .collect()
}

/// The image `podman load` says it loaded: `Loaded image: <reference>`, or its plural.
pub fn loaded(answer: &str) -> Option<&str> {
    answer.lines().rev().find_map(|line| {
        let (head, reference) = line.split_once(':')?;
        head.trim_start()
            .starts_with("Loaded image")
            .then(|| reference.trim())
            .filter(|r| !r.is_empty())
    })
}

/// `name`, else `name-2`, `-3`…: the first that is no sandbox's of `taken`.
pub fn free_name(name: &str, taken: &[String]) -> String {
    let mut free = name.to_owned();
    let mut n = 2;
    while taken.contains(&free) {
        let stem: String = name.chars().take(crate::spec::MAX_NAME - 4).collect();
        free = format!("{stem}-{n}");
        n += 1;
    }
    free
}

impl Engine {
    /// The sandbox `name` written to `file`: its disk as it is (paused while it is copied
    /// when it runs) and its spec. The image made for it is removed after.
    pub fn export(&self, name: &str, file: &Path) -> Result<(), Failure> {
        let sandbox = self.get(name)?;
        let spec = serde_json::to_vec(&sandbox.spec).map_err(|e| Failure::Io(e.to_string()))?;
        let reference = format!("{SNAPSHOTS}/{name}:export");
        let change = format!("LABEL {LABEL_EXPORT}={}", hex(&spec));
        let pause = match sandbox.state {
            State::Running if self.limits => "--pause=true",
            _ => "--pause=false",
        };
        self.podman.run(
            &[
                "commit",
                "-q",
                pause,
                "--change",
                &change,
                &container(name),
                &reference,
            ],
            COMMIT,
        )?;
        let _ = std::fs::remove_file(file);
        let saved = self.podman.run(
            &["save", "-q", "-o", &file.to_string_lossy(), &reference],
            COMMIT,
        );
        let _ = self.podman.run(&["rmi", &reference], QUICK);
        if saved.is_err() {
            let _ = std::fs::remove_file(file);
        }
        saved.map(|_| ())
    }

    /// The sandbox of the export `file`, made again under its name (or the first free one
    /// after it), stopped. Its folder is dropped when it is not one of this account's.
    pub fn import(&self, file: &Path) -> Result<Sandbox, Failure> {
        let answer = self
            .podman
            .run(&["load", "-i", &file.to_string_lossy()], COMMIT)?;
        let image = loaded(&answer)
            .ok_or_else(|| Failure::Refused(answer.trim().to_owned()))?
            .to_owned();
        let format = format!("{{{{index .Labels \"{LABEL_EXPORT}\"}}}}");
        let spec = self
            .podman
            .run(&["image", "inspect", "--format", &format, &image], QUICK)
            .and_then(|label| spec_of(&label).ok_or(Failure::NotExport));
        let mut spec = match spec {
            Ok(spec) if valid_name(&spec.name) => spec,
            Ok(_) | Err(Failure::NotExport) => {
                // Some other image: not kept.
                let _ = self.podman.run(&["rmi", &image], QUICK);
                return Err(Failure::NotExport);
            }
            Err(failure) => return Err(failure),
        };
        let taken: Vec<String> = self.list(false)?.into_iter().map(|s| s.spec.name).collect();
        spec.name = free_name(&spec.name, &taken);
        if let Some(folder) = &spec.folder
            && crate::places::check(&folder.host, &self.home).is_err()
        {
            spec.folder = None;
        }
        let origin = format!("{SNAPSHOTS}/{}:origin", spec.name);
        self.podman.run(&["tag", &image, &origin], QUICK)?;
        if image != origin {
            let _ = self.podman.run(&["rmi", &image], QUICK);
        }
        spec.base = Some(origin);
        self.create(&spec, &mut |_| {})
    }
}

/// The spec of an export's label.
pub fn spec_of(label: &str) -> Option<Spec> {
    let json: Value = serde_json::from_slice(&unhex(label.trim())?).ok()?;
    serde_json::from_value(json).ok()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn an_export_s_label_and_podman_s_answers_are_read() {
        assert_eq!(hex(b"{\"a\"}"), "7b2261227d");
        assert_eq!(unhex("7b2261227d").as_deref(), Some(&b"{\"a\"}"[..]));
        assert_eq!(unhex("7b2"), None);
        assert_eq!(unhex("zz"), None);
        assert_eq!(
            loaded(
                "Getting image source signatures\nLoaded image: localhost/sherlockos-sandbox/site:export\n"
            ),
            Some("localhost/sherlockos-sandbox/site:export")
        );
        assert_eq!(
            loaded("Loaded image(s): localhost/x:export"),
            Some("localhost/x:export")
        );
        assert_eq!(loaded("nothing"), None);
        let taken = vec!["site".to_owned(), "site-2".to_owned()];
        assert_eq!(free_name("site", &taken), "site-3");
        assert_eq!(free_name("api", &taken), "api");
        let spec = Spec::new("site", "docker.io/library/node:22-slim");
        let label = hex(&serde_json::to_vec(&spec).unwrap());
        assert_eq!(spec_of(&label), Some(spec));
        assert_eq!(spec_of("00"), None);
    }
}
