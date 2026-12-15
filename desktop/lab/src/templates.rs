//! « Modèles de projet » (lot L-14): a small catalog of project templates shipped with the Lab,
//! their files embedded in the program (`desktop/lab/templates/<id>/`), written into a new
//! folder without the network. A project is a folder of the user's, not Sherlock's projects
//! (ADR 0058) and not a sandbox: the sandboxes see no folder of the machine (ADR 0010).

use std::ffi::OsStr;
use std::io::Write as _;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};

use sherlock_ui::i18n::Tr;
use sherlock_ui::icon::Icon;
use sherlock_ui::lab::text as t;

/// The longest project name, and the tries of a default name once taken (`outil-rust-2`…).
pub const MAX_NAME: usize = 64;
const TRIES: usize = 99;
/// Replaced by the project's name in every file.
const NAME: &str = "{{name}}";

/// A template: its texts, its icon, the image of its dev container, its files.
#[derive(Debug)]
pub struct Template {
    pub id: &'static str,
    pub name: Tr,
    pub line: Tr,
    /// The project's folder by default.
    pub folder: Tr,
    pub icon: Icon,
    /// An official image, written in `.devcontainer/devcontainer.json` for the editors that
    /// open a project in its container; nothing is pulled.
    pub image: Option<&'static str>,
    /// Each file's path in the project and its content. `gitignore` is written `.gitignore`:
    /// kept without its dot here, it would ignore files of this repository; `tool-versions` is
    /// written `.tool-versions` (the versions mise installs, lot L-13), for the same reason.
    pub files: &'static [(&'static str, &'static str)],
}

macro_rules! files {
    ($id:literal: $($path:literal),+ $(,)?) => {
        &[$(($path, include_str!(concat!("../templates/", $id, "/", $path)))),+]
    };
}

/// The catalog, in the order of the section.
pub const TEMPLATES: [Template; 8] = [
    Template {
        id: "rust",
        name: t::TEMPLATE_RUST,
        line: t::TEMPLATE_RUST_LINE,
        folder: t::TEMPLATE_RUST_FOLDER,
        icon: Icon::Keyboard,
        image: Some("rust:1"),
        files: files!("rust": "Cargo.toml", "src/main.rs", "README.md", "gitignore", "rust-toolchain.toml"),
    },
    Template {
        id: "python",
        name: t::TEMPLATE_PYTHON,
        line: t::TEMPLATE_PYTHON_LINE,
        folder: t::TEMPLATE_PYTHON_FOLDER,
        icon: Icon::Document,
        image: Some("python:3-slim"),
        files: files!("python": "main.py", "requirements.txt", "README.md", "gitignore", "tool-versions"),
    },
    Template {
        id: "node",
        name: t::TEMPLATE_NODE,
        line: t::TEMPLATE_NODE_LINE,
        folder: t::TEMPLATE_NODE_FOLDER,
        icon: Icon::Package,
        image: Some("node:22-slim"),
        files: files!("node": "package.json", "tsconfig.json", "src/index.ts", "README.md", "gitignore", "tool-versions"),
    },
    Template {
        id: "go",
        name: t::TEMPLATE_GO,
        line: t::TEMPLATE_GO_LINE,
        folder: t::TEMPLATE_GO_FOLDER,
        icon: Icon::Keyboard,
        image: Some("golang:1"),
        files: files!("go": "go.mod", "main.go", "README.md", "gitignore"),
    },
    Template {
        id: "web",
        name: t::TEMPLATE_WEB,
        line: t::TEMPLATE_WEB_LINE,
        folder: t::TEMPLATE_WEB_FOLDER,
        icon: Icon::Globe,
        image: None,
        files: files!("web": "index.html", "style.css", "script.js", "README.md"),
    },
    Template {
        id: "java",
        name: t::TEMPLATE_JAVA,
        line: t::TEMPLATE_JAVA_LINE,
        folder: t::TEMPLATE_JAVA_FOLDER,
        icon: Icon::Chip,
        image: Some("maven:3-eclipse-temurin-21"),
        files: files!("java": "pom.xml", "src/main/java/app/App.java", "README.md", "gitignore", "tool-versions"),
    },
    // Two services: the app on the machine, PostgreSQL in Docker through `compose.yaml`; the
    // `Makefile` gives Inquiry's recipes (`run`, `test`, `db-up`). Nothing is started here.
    Template {
        id: "spring",
        name: t::TEMPLATE_SPRING,
        line: t::TEMPLATE_SPRING_LINE,
        folder: t::TEMPLATE_SPRING_FOLDER,
        icon: Icon::Columns,
        image: Some("maven:3-eclipse-temurin-21"),
        files: files!("spring": "pom.xml", "src/main/java/app/App.java", "src/main/resources/application.properties", "src/test/java/app/AppTest.java", "compose.yaml", "Makefile", "README.md", "gitignore", "tool-versions"),
    },
    Template {
        id: "node-postgres",
        name: t::TEMPLATE_NODE_POSTGRES,
        line: t::TEMPLATE_NODE_POSTGRES_LINE,
        folder: t::TEMPLATE_NODE_POSTGRES_FOLDER,
        icon: Icon::Rows,
        image: Some("node:22-slim"),
        files: files!("node-postgres": "package.json", "src/index.js", "src/db.js", "test/db.test.js", "compose.yaml", "Makefile", "README.md", "gitignore", "tool-versions"),
    },
];

/// The sandbox's preset a project of `template` opens in (lot L-26): its language's, Node's
/// for a web page; none for Java's, which no preset runs.
pub fn sandbox_preset(template: &str) -> Option<&'static str> {
    match template {
        "rust" => Some("rust"),
        "python" => Some("python"),
        "go" => Some("go"),
        "node" | "web" | "node-postgres" => Some("node"),
        _ => None,
    }
}

/// The template `id`.
pub fn find(id: &str) -> Option<&'static Template> {
    TEMPLATES.iter().find(|t| t.id == id)
}

/// A project's name, as typed: 1 to `MAX_NAME` lowercase letters, digits, `-` and `_`, a
/// letter first. It is a folder's name and a package's (cargo, npm, Maven), and never a path.
pub fn valid_name(name: &str) -> bool {
    let mut bytes = name.bytes();
    bytes.next().is_some_and(|b| b.is_ascii_lowercase())
        && name.len() <= MAX_NAME
        && bytes.all(|b| b.is_ascii_lowercase() || b.is_ascii_digit() || b == b'-' || b == b'_')
}

/// Why a project was not made. Nothing is left behind: the folder made is removed.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Failure {
    Name,
    /// A file or folder of that name is already there: never replaced.
    Exists,
    /// The parent folder is closed to the user.
    Denied,
    Failed,
}

/// What `git init` did in the new folder.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Git {
    Done,
    /// No `git` on the machine: the project is made without a repository.
    Missing,
    Failed,
}

/// A project made.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Made {
    pub template: &'static str,
    pub name: String,
    pub folder: PathBuf,
    pub git: Git,
}

/// Makes the project `name` from `template` in `parent` (made when missing), then runs
/// `git init` there. Without a name, the template's own, then `-2`… up to `-99`, the first
/// free one. The folder is made alone first: one already there, even empty, is never used.
pub fn create(
    template: &'static Template,
    parent: &Path,
    name: Option<&str>,
    git: &OsStr,
) -> Result<Made, Failure> {
    // A file in the parent's place is no project of that name.
    std::fs::create_dir_all(parent).map_err(|e| match failure(e) {
        Failure::Exists => Failure::Failed,
        other => other,
    })?;
    let names: Vec<String> = match name {
        Some(name) => vec![name.to_owned()],
        None => {
            let base = template.folder.get();
            std::iter::once(base.to_owned())
                .chain((2..=TRIES).map(|n| format!("{base}-{n}")))
                .collect()
        }
    };
    let mut made = None;
    for name in names {
        if !valid_name(&name) {
            return Err(Failure::Name);
        }
        let folder = parent.join(&name);
        match std::fs::create_dir(&folder) {
            Ok(()) => {
                made = Some((name, folder));
                break;
            }
            Err(e) if e.kind() == std::io::ErrorKind::AlreadyExists => {}
            Err(e) => return Err(failure(e)),
        }
    }
    let (name, folder) = made.ok_or(Failure::Exists)?;
    if let Err(error) = write(template, &folder, &name) {
        tracing::warn!(%error, "the template was not written");
        let _ = std::fs::remove_dir_all(&folder);
        return Err(failure(error));
    }
    let git = init(git, &folder);
    Ok(Made {
        template: template.id,
        name,
        folder,
        git,
    })
}

fn failure(error: std::io::Error) -> Failure {
    match error.kind() {
        std::io::ErrorKind::AlreadyExists => Failure::Exists,
        std::io::ErrorKind::PermissionDenied | std::io::ErrorKind::ReadOnlyFilesystem => {
            Failure::Denied
        }
        _ => Failure::Failed,
    }
}

/// The template's files in `folder`, its name in them, and its dev container.
fn write(template: &Template, folder: &Path, name: &str) -> std::io::Result<()> {
    let devcontainer = template.image.map(|image| {
        (
            ".devcontainer/devcontainer.json",
            format!("{{\n  \"name\": \"{NAME}\",\n  \"image\": \"{image}\"\n}}\n"),
        )
    });
    let files = template
        .files
        .iter()
        .map(|(path, content)| (*path, (*content).to_owned()))
        .chain(devcontainer);
    for (path, content) in files {
        let path = match path {
            "gitignore" => ".gitignore",
            "tool-versions" => ".tool-versions",
            _ => path,
        };
        let file = folder.join(path);
        if let Some(dir) = file.parent() {
            std::fs::create_dir_all(dir)?;
        }
        std::fs::OpenOptions::new()
            .write(true)
            .create_new(true)
            .open(&file)?
            .write_all(content.replace(NAME, name).as_bytes())?;
    }
    Ok(())
}

/// `git init -q` in `folder`, when git is there.
fn init(git: &OsStr, folder: &Path) -> Git {
    let ran = Command::new(git)
        .args(["init", "-q"])
        .current_dir(folder)
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .status();
    match ran {
        Ok(status) if status.success() => Git::Done,
        Ok(_) => Git::Failed,
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => Git::Missing,
        Err(error) => {
            tracing::warn!(%error, "git did not start");
            Git::Failed
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_name_is_a_folder_and_a_package_never_a_path() {
        for good in ["a", "outil-rust", "mon_api2", &"a".repeat(MAX_NAME)] {
            assert!(valid_name(good), "{good}");
        }
        let long = "a".repeat(MAX_NAME + 1);
        for bad in [
            "", "2fast", "-x", "_x", "Rust", "a b", "a/b", "..", ".a", "a.b", "été", &long,
        ] {
            assert!(!valid_name(bad), "{bad}");
        }
    }

    #[test]
    fn every_template_holds_relative_files_with_its_name() {
        for template in &TEMPLATES {
            assert!(find(template.id).is_some());
            for (path, content) in template.files {
                let path = Path::new(path);
                assert!(
                    path.is_relative()
                        && path
                            .components()
                            .all(|c| matches!(c, std::path::Component::Normal(_))),
                    "{}: {path:?}",
                    template.id
                );
                assert!(content.len() < 4096, "small files only");
            }
            assert!(
                template.files.iter().any(|(_, c)| c.contains(NAME)),
                "{}: its name somewhere",
                template.id
            );
        }
    }
}
