//! Models from a Dockerfile (lot L-36): `podman build` of the user's Dockerfile, its folder the
//! context, into an image of the models' (`models::IMAGES`), kept as a model beside those saved
//! from a sandbox. Each step is said as it starts (« Étape 2 sur 5 : RUN apt-get install… »), and
//! a failure in plain words (`BuildError`, said by `text::build`): which line of the file, which
//! step and its last lines, the image of `FROM` not found, no network, a file to copy missing,
//! the disk full.
//!
//! The steps run with the sandboxes' runtime: in microVMs (`krun`) where the engine makes them,
//! so that a `RUN` of a Dockerfile found somewhere runs no more on the machine than a sandbox.

use std::path::{Path, PathBuf};
use std::time::Duration;

use crate::engine::Engine;
use crate::models::{IMAGES, MAX_MODEL_NAME, MAX_MODELS, Model, model_id};
use crate::podman::{Failure, QUICK};
use crate::spec::{self, Owner};

/// How long a build may take: a toolchain's image and its packages.
pub const BUILD: Duration = Duration::from_secs(60 * 60);
/// Lines of a failed step kept to say what it printed last.
const LAST_LINES: usize = 4;
/// Most bytes of a Dockerfile: a file that size is no Dockerfile.
const MAX_DOCKERFILE: u64 = 1 << 20;

/// Where a build is, as it goes: the step that starts, of how many, and its instruction.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct BuildStep {
    pub step: u32,
    pub total: u32,
    pub instruction: String,
}

/// Why a build failed, as the user can act on it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum BuildError {
    /// The file is not there, not a file, or too big to be a Dockerfile.
    NoDockerfile,
    /// A line of the file Podman cannot read: its number and what is wrong.
    Parse { line: u32, what: String },
    /// The image of `FROM` is not found, or its registry asks a login.
    BaseImage(String),
    /// No network to fetch the image or the packages.
    Network,
    /// A `COPY` or `ADD` names a file that is not in the Dockerfile's folder.
    CopyMissing(String),
    /// A step's command failed: its number, its instruction, its code, its last lines.
    Step {
        step: u32,
        instruction: String,
        code: Option<i32>,
        last: Vec<String>,
    },
    /// The disk is full.
    Disk,
    /// Something else: Podman's own words.
    Other(String),
}

/// The step a line of `podman build` starts: `STEP 2/5: RUN apt-get install -y curl`.
pub fn step_of(line: &str) -> Option<BuildStep> {
    let rest = line.strip_prefix("STEP ")?;
    let (count, instruction) = rest.split_once(": ")?;
    let (step, total) = count.split_once('/')?;
    Some(BuildStep {
        step: step.parse().ok()?,
        total: total.parse().ok()?,
        instruction: instruction.trim().to_owned(),
    })
}

/// What `podman build`'s lines say of its failure.
pub fn build_error(lines: &[String]) -> BuildError {
    let error = lines
        .iter()
        .rev()
        .find(|l| l.starts_with("Error:") || l.starts_with("error"))
        .cloned()
        .unwrap_or_else(|| lines.last().cloned().unwrap_or_default());
    let lower = error.to_lowercase();
    if lower.contains("no space left on device") {
        return BuildError::Disk;
    }
    if let Some(at) = lower.find("parse error on line ") {
        let rest = &error[at + "parse error on line ".len()..];
        let (number, what) = rest.split_once(':').unwrap_or((rest, ""));
        if let Ok(line) = number.trim().parse() {
            return BuildError::Parse {
                line,
                what: what.trim().to_owned(),
            };
        }
    }
    let network = [
        "no such host",
        "temporary failure in name resolution",
        "network is unreachable",
        "connection refused",
        "i/o timeout",
        "tls handshake timeout",
    ];
    if network.iter().any(|n| lower.contains(n)) {
        return BuildError::Network;
    }
    let missing_image = [
        "manifest unknown",
        "requested access to the resource is denied",
        "name unknown",
        "repository does not exist",
        "unauthorized",
        "reading manifest",
    ];
    if missing_image.iter().any(|n| lower.contains(n)) {
        let image = lines
            .iter()
            .filter_map(|l| step_of(l))
            .find_map(|s| {
                s.instruction
                    .strip_prefix("FROM ")
                    .map(|i| i.split_whitespace().next().unwrap_or(i).to_owned())
            })
            .unwrap_or_default();
        return BuildError::BaseImage(image);
    }
    if lower.contains("checking on sources") || lower.contains("copier: stat") {
        let file = error
            .rsplit('"')
            .nth(1)
            .map(|f| f.trim_start_matches('/').to_owned())
            .unwrap_or_default();
        return BuildError::CopyMissing(file);
    }
    if let Some(at) = error.find("building at STEP \"") {
        let rest = &error[at + "building at STEP \"".len()..];
        let instruction = rest.split('"').next().unwrap_or("").to_owned();
        let code = lower
            .rsplit("exit status ")
            .next()
            .filter(|_| lower.contains("exit status "))
            .and_then(|c| c.trim().parse().ok());
        let started = lines.iter().rposition(|l| step_of(l).is_some());
        let step = started
            .and_then(|i| step_of(&lines[i]))
            .map_or(0, |s| s.step);
        let end = lines
            .iter()
            .rposition(|l| *l == error)
            .unwrap_or(lines.len());
        let from = started.map_or(0, |i| i + 1).min(end);
        let printed: Vec<String> = lines[from..end]
            .iter()
            .filter(|l| !l.is_empty() && !l.starts_with("time=") && !l.starts_with("error running"))
            .cloned()
            .collect();
        let last = printed[printed.len().saturating_sub(LAST_LINES)..].to_vec();
        return BuildError::Step {
            step,
            instruction,
            code,
            last,
        };
    }
    BuildError::Other(
        error
            .trim_start_matches("Error:")
            .trim()
            .chars()
            .take(300)
            .collect(),
    )
}

/// The name a model built from `dockerfile` gets: its folder's.
pub fn model_name(dockerfile: &Path) -> String {
    dockerfile
        .parent()
        .and_then(Path::file_name)
        .and_then(|n| n.to_str())
        .unwrap_or("Dockerfile")
        .chars()
        .take(MAX_MODEL_NAME)
        .collect()
}

impl Engine {
    /// A model built from the Dockerfile `dockerfile`, its folder the build's context (a
    /// folder a sandbox could be given, never the home folder nor a place of secrets), named
    /// `name`; `step` told each step as it starts. Its sandboxes start as the « Linux »
    /// preset's, from that image, its own command run.
    pub fn build_model(
        &self,
        dockerfile: &Path,
        name: &str,
        step: &mut dyn FnMut(BuildStep),
    ) -> Result<Model, Failure> {
        let isolation = self.ready()?;
        let name: String = name.trim().chars().take(MAX_MODEL_NAME).collect();
        if name.is_empty() {
            return Err(Failure::Invalid(crate::Invalid::Name));
        }
        let is_file =
            std::fs::metadata(dockerfile).is_ok_and(|m| m.is_file() && m.len() <= MAX_DOCKERFILE);
        if !is_file {
            return Err(Failure::Build(BuildError::NoDockerfile));
        }
        let context: PathBuf = dockerfile
            .parent()
            .ok_or(Failure::Build(BuildError::NoDockerfile))?
            .to_path_buf();
        let context = crate::places::check(&context, &self.home).map_err(Failure::Folder)?;
        let mut models = self.models();
        if models.len() >= MAX_MODELS {
            return Err(Failure::Refused(format!("{MAX_MODELS} models at most")));
        }
        let taken: Vec<String> = models.iter().map(|m| m.id.clone()).collect();
        let id = model_id(&name, &taken);
        let image = format!("{IMAGES}/{id}:1");
        let file = dockerfile.to_string_lossy().into_owned();
        let runtime = format!("--runtime={}", isolation.runtime());
        let args = [
            "build",
            "--pull=missing",
            "--layers",
            &runtime,
            "-f",
            &file,
            "-t",
            &image,
            "--",
            &context.to_string_lossy(),
        ];
        let mut lines: Vec<String> = Vec::new();
        let built = self.podman.stream(&args, BUILD, &mut |line| {
            if let Some(started) = step_of(line) {
                step(started);
            }
            // The last lines, enough to say a failure.
            if lines.len() >= 400 {
                lines.drain(..200);
            }
            lines.push(line.to_owned());
        })?;
        if !built {
            return Err(Failure::Build(build_error(&lines)));
        }
        let mut spec = spec::preset("linux")
            .map(|p| p.spec(&id))
            .unwrap_or_else(|| spec::Spec::new(&id, &image));
        spec.image = image;
        spec.base = None;
        spec.preset = None;
        spec.throwaway = false;
        spec.run_image_command = true;
        spec.owner = Owner::Lab;
        let model = Model {
            id,
            name,
            spec,
            made: crate::engine::now(),
        };
        models.push(model.clone());
        if let Err(failure) = self.write_models(&models) {
            let _ = self.podman.run(&["rmi", &model.spec.image], QUICK);
            return Err(failure);
        }
        Ok(model)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn lines(text: &str) -> Vec<String> {
        text.lines().map(str::to_owned).collect()
    }

    #[test]
    fn a_step_is_read_as_it_starts() {
        assert_eq!(
            step_of("STEP 2/5: RUN apt-get install -y curl"),
            Some(BuildStep {
                step: 2,
                total: 5,
                instruction: "RUN apt-get install -y curl".into(),
            })
        );
        assert_eq!(step_of("--> 5f1e2a"), None);
        assert_eq!(step_of("STEP x/5: RUN"), None);
        assert_eq!(
            model_name(Path::new("/home/ana/Projets/api/Dockerfile")),
            "api"
        );
    }

    #[test]
    fn a_failure_is_said_as_the_user_can_act_on_it() {
        let failed = lines(
            "STEP 1/3: FROM docker.io/library/debian:stable-slim\n\
             STEP 2/3: RUN apt-get install -y nope\n\
             Reading package lists...\n\
             E: Unable to locate package nope\n\
             Error: building at STEP \"RUN apt-get install -y nope\": while running runtime: exit status 100",
        );
        assert_eq!(
            build_error(&failed),
            BuildError::Step {
                step: 2,
                instruction: "RUN apt-get install -y nope".into(),
                code: Some(100),
                last: vec![
                    "Reading package lists...".into(),
                    "E: Unable to locate package nope".into()
                ],
            }
        );
        let parse = lines(
            "Error: parsing containerfile \"/p/Dockerfile\": dockerfile parse error on line 3: unknown instruction: RUNN",
        );
        assert_eq!(
            build_error(&parse),
            BuildError::Parse {
                line: 3,
                what: "unknown instruction: RUNN".into()
            }
        );
        let base = lines(
            "STEP 1/2: FROM docker.io/library/nexistepas:1 AS base\n\
             Trying to pull docker.io/library/nexistepas:1...\n\
             Error: creating build container: initializing source docker://nexistepas:1: reading manifest 1 in docker.io/library/nexistepas: requested access to the resource is denied",
        );
        assert_eq!(
            build_error(&base),
            BuildError::BaseImage("docker.io/library/nexistepas:1".into())
        );
        let offline = lines(
            "Error: creating build container: initializing source docker://debian:stable: pinging container registry registry-1.docker.io: Get \"https://registry-1.docker.io/v2/\": dial tcp: lookup registry-1.docker.io: no such host",
        );
        assert_eq!(build_error(&offline), BuildError::Network);
        let copy = lines(
            "STEP 2/2: COPY app.py /app/\n\
             Error: building at STEP \"COPY app.py /app/\": checking on sources under \"/home/ana/api\": copier: stat: \"/app.py\": no such file or directory",
        );
        assert_eq!(build_error(&copy), BuildError::CopyMissing("app.py".into()));
        let disk = lines("Error: committing container: write /x: no space left on device");
        assert_eq!(build_error(&disk), BuildError::Disk);
        assert_eq!(
            build_error(&lines("Error: something new")),
            BuildError::Other("something new".into())
        );
    }
}
