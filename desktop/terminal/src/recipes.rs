//! The project's recipes (justfile, Makefile, `package.json` scripts run by the project's own
//! package manager, `deno.json` tasks, else Cargo's commands): what the sidebar lists and what a
//! click runs.

use std::path::{Path, PathBuf};

use serde_json::Value;
use sherlock_ui::terminal::{self as look, text as t};

use crate::project::{read_text, search_dirs};

/// The tool a recipe belongs to.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Source {
    /// A `justfile`.
    Just,
    /// A `Makefile`.
    Make,
    /// The `scripts` of a `package.json`, run with npm.
    Npm,
    /// The same, in a project of pnpm (its `packageManager` field or its lockfile).
    Pnpm,
    /// The same, in a project of Yarn.
    Yarn,
    /// The same, in a project of Bun.
    Bun,
    /// The `tasks` of a `deno.json`.
    Deno,
    /// Cargo's own commands for a `Cargo.toml`, and the aliases of `.cargo/config.toml`.
    Cargo,
}

/// One runnable recipe.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Recipe {
    /// The file it comes from.
    pub source: Source,
    /// Its name, as passed to the tool.
    pub name: String,
    /// What the file says about it, if anything.
    pub description: Option<String>,
}

impl Recipe {
    /// The command line that runs the recipe.
    pub fn command(&self) -> String {
        match self.source {
            Source::Just => format!("just {}", self.name),
            Source::Make => format!("make {}", self.name),
            Source::Npm => format!("npm run {}", self.name),
            Source::Pnpm => format!("pnpm run {}", self.name),
            Source::Yarn => format!("yarn run {}", self.name),
            Source::Bun => format!("bun run {}", self.name),
            Source::Deno => format!("deno task {}", self.name),
            Source::Cargo => format!("cargo {}", self.name),
        }
    }
}

/// The recipes found for a folder, and the file that holds them.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Found {
    /// The file the recipes were read from.
    pub file: PathBuf,
    /// The tool of that file.
    pub source: Source,
    /// The recipes, in file order.
    pub recipes: Vec<Recipe>,
}

/// The comment lines directly above a definition, and the attributes between them.
#[derive(Default)]
struct Pending {
    comments: Vec<String>,
    doc: Option<String>,
    private: bool,
}

impl Pending {
    fn description(&mut self) -> Option<String> {
        let joined = self
            .comments
            .iter()
            .filter(|c| !c.is_empty())
            .cloned()
            .collect::<Vec<_>>();
        let text = self.doc.take().unwrap_or_else(|| joined.join(" "));
        (!text.is_empty()).then_some(text)
    }
}

/// The text of a `# comment` line, without the marks.
fn comment_text(line: &str) -> String {
    line.trim_start_matches('#').trim().to_owned()
}

/// The recipes of a justfile that are not private, in file order.
pub fn parse_justfile(text: &str) -> Vec<Recipe> {
    let mut recipes = Vec::new();
    let mut pending = Pending::default();
    for line in text.lines() {
        let line = line.trim_end();
        if line.is_empty() || line.starts_with([' ', '\t']) {
            pending = Pending::default();
        } else if line.starts_with('#') {
            pending.comments.push(comment_text(line));
        } else if let Some(attrs) = line.strip_prefix('[') {
            just_attributes(attrs.trim_end_matches(']'), &mut pending);
        } else {
            if let Some(name) = just_recipe_name(line)
                && !pending.private
                && !name.starts_with('_')
            {
                let description = pending.description();
                recipes.push(Recipe {
                    source: Source::Just,
                    name,
                    description,
                });
            }
            pending = Pending::default();
        }
    }
    recipes
}

/// Reads the items of one `[a, b('x')]` attribute line.
fn just_attributes(inner: &str, pending: &mut Pending) {
    let mut items = Vec::new();
    let (mut depth, mut quote, mut start) = (0usize, None, 0);
    for (i, c) in inner.char_indices() {
        match (c, quote) {
            ('\'' | '"', None) => quote = Some(c),
            (q, Some(open)) if q == open => quote = None,
            ('(', None) => depth += 1,
            (')', None) => depth = depth.saturating_sub(1),
            (',', None) if depth == 0 => {
                items.push(&inner[start..i]);
                start = i + 1;
            }
            _ => {}
        }
    }
    items.push(&inner[start..]);
    for item in items.into_iter().map(str::trim) {
        if item == "private" {
            pending.private = true;
        } else if let Some(arg) = item.strip_prefix("doc")
            && let Some(arg) = arg.trim().strip_prefix(['(', ':'])
        {
            let text = arg
                .trim()
                .trim_end_matches(')')
                .trim()
                .trim_matches(['"', '\'']);
            pending.doc = Some(text.to_owned());
        }
    }
}

/// The name of the recipe a justfile line at column 0 defines, if it defines one.
fn just_recipe_name(line: &str) -> Option<String> {
    let line = line.strip_prefix('@').unwrap_or(line);
    let end = line.find(|c: char| !(c.is_ascii_alphanumeric() || c == '_' || c == '-'))?;
    let (name, rest) = line.split_at(end);
    if name.is_empty() || name.starts_with(|c: char| c.is_ascii_digit() || c == '-') {
        return None;
    }
    if !rest.starts_with(|c: char| c == ':' || c.is_whitespace()) {
        return None;
    }
    if rest.starts_with(char::is_whitespace)
        && matches!(
            name,
            "set" | "alias" | "import" | "mod" | "export" | "unexport"
        )
    {
        return None;
    }
    // The first colon outside quotes ends the signature; `:=` makes it an assignment.
    let mut quote = None;
    for (i, c) in rest.char_indices() {
        match (c, quote) {
            ('\'' | '"' | '`', None) => quote = Some(c),
            (q, Some(open)) if q == open => quote = None,
            (':', None) => return (!rest[i + 1..].starts_with('=')).then(|| name.to_owned()),
            _ => {}
        }
    }
    None
}

/// The targets of a Makefile, in file order, first definition wins.
pub fn parse_makefile(text: &str) -> Vec<Recipe> {
    let mut recipes: Vec<Recipe> = Vec::new();
    let mut pending = Pending::default();
    let mut in_define = false;
    for line in text.lines() {
        let line = line.trim_end();
        let word = line.split_whitespace().next();
        if in_define {
            in_define = word != Some("endef");
        } else if word == Some("define") {
            in_define = true;
        } else if line.starts_with('\t') || line.is_empty() {
            pending = Pending::default();
        } else if line.starts_with('#') {
            pending.comments.push(comment_text(line));
        } else {
            for (name, doc) in make_targets(line) {
                if recipes.iter().all(|r| r.name != name) {
                    let description = doc.or_else(|| pending.description());
                    recipes.push(Recipe {
                        source: Source::Make,
                        name,
                        description,
                    });
                }
            }
            pending = Pending::default();
        }
    }
    recipes
}

/// The targets a Makefile line at column 0 defines, each with its trailing `## doc`.
fn make_targets(line: &str) -> Vec<(String, Option<String>)> {
    let Some((before, after)) = line.split_once(':') else {
        return Vec::new();
    };
    // `X = a:b`, `X ?= …`, `X := …`, `X ::= …`: variable assignments.
    if before.contains('=') || after.starts_with('=') || after.starts_with(":=") {
        return Vec::new();
    }
    let valid = |t: &str| {
        t.chars()
            .all(|c| c.is_ascii_alphanumeric() || "_.-/".contains(c))
    };
    let names: Vec<&str> = before.split_whitespace().collect();
    if names.is_empty() || !names.iter().all(|t| valid(t)) {
        return Vec::new();
    }
    let doc = after
        .split_once("##")
        .map(|(_, d)| d.trim())
        .filter(|d| !d.is_empty());
    names
        .into_iter()
        .filter(|t| !t.starts_with('.'))
        .map(|t| (t.to_owned(), doc.map(str::to_owned)))
        .collect()
}

/// The scripts of a `package.json`, by name, described by their command, run with `runner`. Invalid JSON
/// gives none.
pub fn parse_package_json(text: &str, runner: Source) -> Vec<Recipe> {
    let Ok(json) = serde_json::from_str::<Value>(text) else {
        return Vec::new();
    };
    let Some(scripts) = json.get("scripts").and_then(Value::as_object) else {
        return Vec::new();
    };
    scripts
        .iter()
        .map(|(name, command)| Recipe {
            source: runner,
            name: name.clone(),
            description: non_empty(command.as_str()),
        })
        .collect()
}

fn non_empty(text: Option<&str>) -> Option<String> {
    text.map(str::trim)
        .filter(|t| !t.is_empty())
        .map(str::to_owned)
}

/// The package manager of the `package.json` in `dir`: its `packageManager` field
/// (`pnpm@9.1.0`), else the lockfile beside it or above it up to the project's root, else npm.
pub fn package_manager(text: &str, dir: &Path) -> Source {
    let field = serde_json::from_str::<Value>(text)
        .ok()
        .and_then(|json| json.get("packageManager")?.as_str().map(str::to_owned));
    if let Some(field) = field {
        match field.split('@').next().map(str::trim) {
            Some("pnpm") => return Source::Pnpm,
            Some("yarn") => return Source::Yarn,
            Some("bun") => return Source::Bun,
            Some("npm") => return Source::Npm,
            _ => {}
        }
    }
    const LOCKS: [(&str, Source); 5] = [
        ("pnpm-lock.yaml", Source::Pnpm),
        ("yarn.lock", Source::Yarn),
        ("bun.lock", Source::Bun),
        ("bun.lockb", Source::Bun),
        ("package-lock.json", Source::Npm),
    ];
    search_dirs(dir)
        .iter()
        .find_map(|folder| {
            LOCKS
                .iter()
                .find(|(name, _)| folder.join(name).is_file())
                .map(|(_, source)| *source)
        })
        .unwrap_or(Source::Npm)
}

/// The tasks of a `deno.json`, by name: a command, or (Deno 2) an object with its command and its
/// description. Invalid JSON gives none.
pub fn parse_deno_json(text: &str) -> Vec<Recipe> {
    let Ok(json) = serde_json::from_str::<Value>(text) else {
        return Vec::new();
    };
    let Some(tasks) = json.get("tasks").and_then(Value::as_object) else {
        return Vec::new();
    };
    tasks
        .iter()
        .map(|(name, task)| {
            let description = match task {
                Value::Object(task) => non_empty(task.get("description").and_then(Value::as_str))
                    .or_else(|| non_empty(task.get("command").and_then(Value::as_str))),
                _ => non_empty(task.as_str()),
            };
            Recipe {
                source: Source::Deno,
                name: name.clone(),
                description,
            }
        })
        .collect()
}

/// The most binaries offered one by one (`cargo run --bin …`).
const MAX_BINS: usize = 8;

/// The sections of a TOML text, and the `key = value` lines of each, comments left out. Enough
/// for the few keys read here; a value spread over several lines keeps its first one.
fn toml_lines(text: &str) -> Vec<(String, String, String)> {
    let mut section = String::new();
    let mut lines = Vec::new();
    for line in text.lines() {
        let line = line.trim();
        if line.starts_with('[') {
            section = line
                .split('#')
                .next()
                .unwrap_or_default()
                .trim()
                .trim_matches(['[', ']'])
                .trim()
                .to_owned();
        } else if let Some((key, value)) = line.split_once('=')
            && !line.starts_with('#')
        {
            let key = key.trim().trim_matches(['"', '\'']).to_owned();
            lines.push((section.clone(), key, value.trim().to_owned()));
        }
    }
    lines
}

/// A TOML string value: `"x"` or `'x'`, a comment after it left out.
fn toml_string(value: &str) -> Option<String> {
    let quote = value.chars().next().filter(|c| *c == '"' || *c == '\'')?;
    let rest = &value[1..];
    let end = rest.find(quote)?;
    Some(rest[..end].to_owned())
}

/// The binaries of the package of `dir`'s `Cargo.toml`: its `[[bin]]`, its `src/main.rs` (named
/// after the package) and the files of `src/bin`, at most eight.
fn cargo_bins(dir: &Path, lines: &[(String, String, String)]) -> Vec<String> {
    let mut bins: Vec<String> = Vec::new();
    let mut add = |name: String| {
        if !name.is_empty() && !bins.contains(&name) {
            bins.push(name);
        }
    };
    for (section, key, value) in lines {
        if section == "bin" && key == "name" {
            add(toml_string(value).unwrap_or_default());
        }
    }
    let package = lines
        .iter()
        .find(|(section, key, _)| section == "package" && key == "name")
        .and_then(|(_, _, value)| toml_string(value));
    if let Some(package) = package
        && dir.join("src/main.rs").is_file()
    {
        add(package);
    }
    let mut in_bin: Vec<String> = std::fs::read_dir(dir.join("src/bin"))
        .into_iter()
        .flatten()
        .flatten()
        .filter_map(|entry| {
            let path = entry.path();
            if path.extension().is_some_and(|e| e == "rs") && path.is_file() {
                path.file_stem().map(|s| s.to_string_lossy().into_owned())
            } else if path.join("main.rs").is_file() {
                path.file_name().map(|s| s.to_string_lossy().into_owned())
            } else {
                None
            }
        })
        .collect();
    in_bin.sort();
    in_bin.into_iter().for_each(add);
    bins.truncate(MAX_BINS);
    bins
}

/// The aliases of the `.cargo/config.toml` nearest to `dir`, described by what they run.
fn cargo_aliases(dir: &Path) -> Vec<Recipe> {
    let Some(text) = search_dirs(dir).iter().find_map(|folder| {
        read_text(&folder.join(".cargo/config.toml"))
            .or_else(|| read_text(&folder.join(".cargo/config")))
    }) else {
        return Vec::new();
    };
    toml_lines(&text)
        .into_iter()
        .filter(|(section, _, _)| section == "alias")
        .map(|(_, name, value)| {
            let expansion = match toml_string(&value) {
                Some(text) => text,
                // `["run", "--package", "xtask", "--"]`, written on one line.
                None => value
                    .trim_matches(['[', ']'])
                    .split(',')
                    .filter_map(|word| toml_string(word.trim()))
                    .collect::<Vec<_>>()
                    .join(" "),
            };
            Recipe {
                source: Source::Cargo,
                name,
                description: non_empty(Some(&expansion)),
            }
        })
        .collect()
}

/// Cargo's commands for the `Cargo.toml` of `dir`: build, run (each binary when there are
/// several, none in a workspace without a package of its own), test, clippy; then the aliases.
pub fn cargo_recipes(dir: &Path, text: &str) -> Vec<Recipe> {
    let lines = toml_lines(text);
    let recipe = |name: String, description: String| Recipe {
        source: Source::Cargo,
        name,
        description: Some(description),
    };
    let mut recipes = vec![recipe("build".into(), t::CARGO_BUILD.get().into())];
    match cargo_bins(dir, &lines).as_slice() {
        [] => {}
        [_] => recipes.push(recipe("run".into(), t::CARGO_RUN.get().into())),
        bins => recipes.extend(
            bins.iter()
                .map(|bin| recipe(format!("run --bin {bin}"), look::cargo_run_bin(bin))),
        ),
    }
    recipes.push(recipe("test".into(), t::CARGO_TEST.get().into()));
    recipes.push(recipe("clippy".into(), t::CARGO_CLIPPY.get().into()));
    for alias in cargo_aliases(dir) {
        if recipes.iter().all(|r| r.name != alias.name) {
            recipes.push(alias);
        }
    }
    recipes
}

/// The first file with recipes, looking in `dir` then in its ancestors up to the project root;
/// a project's own recipes (justfile, Makefile, scripts, tasks) before Cargo's commands, which
/// they often wrap: in a crate of a workspace, the workspace's justfile wins over the crate's
/// `Cargo.toml`.
pub fn find(dir: &Path) -> Option<Found> {
    const FILES: [(&str, Source); 8] = [
        ("justfile", Source::Just),
        ("Justfile", Source::Just),
        (".justfile", Source::Just),
        ("Makefile", Source::Make),
        ("makefile", Source::Make),
        ("GNUmakefile", Source::Make),
        ("package.json", Source::Npm),
        ("deno.json", Source::Deno),
    ];
    let folders = search_dirs(dir);
    for folder in &folders {
        for (name, source) in FILES {
            let file = folder.join(name);
            let Some(text) = read_text(&file) else {
                continue;
            };
            let (source, recipes) = match source {
                Source::Just => (source, parse_justfile(&text)),
                Source::Make => (source, parse_makefile(&text)),
                Source::Deno => (source, parse_deno_json(&text)),
                _ => {
                    let runner = package_manager(&text, folder);
                    (runner, parse_package_json(&text, runner))
                }
            };
            if !recipes.is_empty() {
                return Some(Found {
                    file,
                    source,
                    recipes,
                });
            }
        }
    }
    folders.iter().find_map(|folder| {
        let file = folder.join("Cargo.toml");
        let text = read_text(&file)?;
        Some(Found {
            recipes: cargo_recipes(folder, &text),
            file,
            source: Source::Cargo,
        })
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn names(recipes: &[Recipe]) -> Vec<&str> {
        recipes.iter().map(|r| r.name.as_str()).collect()
    }

    #[test]
    fn justfile_recipes_with_docs_attributes_and_params() {
        let text = "\
set shell := [\"bash\", \"-c\"]
version := \"1.0\"
alias b := build
import 'more.just'
export FOO := \"bar\"

# Build the project
# in release mode
build:
    cargo build

# Hidden helper
_helper:
    true

[private]
secret:
    true

# Ignored comment
[doc('Run the tests')]
[group('ci')]
@test +args='a:b': build
    cargo test

deploy env target='prod' *rest:
    true

# Detached comment

lint:
    true
";
        let recipes = parse_justfile(text);
        assert_eq!(names(&recipes), ["build", "test", "deploy", "lint"]);
        assert_eq!(
            recipes[0].description.as_deref(),
            Some("Build the project in release mode")
        );
        assert_eq!(recipes[1].description.as_deref(), Some("Run the tests"));
        assert_eq!(recipes[2].description, None);
        assert_eq!(recipes[3].description, None);
        assert_eq!(recipes[1].command(), "just test");
    }

    #[test]
    fn makefile_targets_skip_variables_patterns_and_phony() {
        let text = "\
CC := gcc
CFLAGS ?= -O2
OBJS = a.o b.o
X::= 1
.PHONY: all test clean

define HELP
help: not a target
endef

# Build everything
all: lib app

test: all ## Run the tests
\t./run-tests

%.o: %.c
\t$(CC) -c $<

clean:
\trm -rf build

all: again
.hidden:
sub/dir-1.x: dep
";
        let recipes = parse_makefile(text);
        assert_eq!(names(&recipes), ["all", "test", "clean", "sub/dir-1.x"]);
        assert_eq!(recipes[0].description.as_deref(), Some("Build everything"));
        assert_eq!(recipes[1].description.as_deref(), Some("Run the tests"));
        assert_eq!(recipes[2].description, None);
        assert_eq!(recipes[1].command(), "make test");
    }

    #[test]
    fn package_json_scripts() {
        let text = r#"{"name":"lea-app","scripts":{"build":"vite build","dev":"vite"}}"#;
        let recipes = parse_package_json(text, Source::Npm);
        assert_eq!(names(&recipes), ["build", "dev"]);
        assert_eq!(recipes[0].description.as_deref(), Some("vite build"));
        assert_eq!(recipes[0].command(), "npm run build");
        assert_eq!(
            parse_package_json(text, Source::Pnpm)[1].command(),
            "pnpm run dev"
        );
        assert!(parse_package_json("{not json", Source::Npm).is_empty());
        assert!(parse_package_json(r#"{"name":"x"}"#, Source::Npm).is_empty());
    }

    #[test]
    fn find_walks_up_to_the_project_root_and_prefers_justfile() {
        let root = std::env::temp_dir().join(format!("inquiry-recipes-{}", std::process::id()));
        let deep = root.join("a/b");
        std::fs::create_dir_all(&deep).unwrap();
        std::fs::create_dir_all(root.join(".git")).unwrap();
        std::fs::write(
            root.join("package.json"),
            r#"{"scripts":{"start":"node ."}}"#,
        )
        .unwrap();
        std::fs::write(root.join("Makefile"), "all:\n\ttrue\n").unwrap();

        let found = find(&deep).unwrap();
        assert_eq!(found.source, Source::Make);
        assert_eq!(found.file, root.join("Makefile"));

        std::fs::write(root.join("justfile"), "# Run it\nrun:\n    true\n").unwrap();
        let found = find(&deep).unwrap();
        assert_eq!(found.source, Source::Just);
        assert_eq!(found.recipes[0].description.as_deref(), Some("Run it"));

        // A file without recipe is skipped for the next one.
        std::fs::write(root.join("justfile"), "set shell := [\"sh\"]\n").unwrap();
        assert_eq!(find(&deep).unwrap().source, Source::Make);

        let _ = std::fs::remove_dir_all(&root);
    }

    /// A folder of its own under the system's temporary one, with a `.git`: a project's root.
    fn scratch(name: &str) -> PathBuf {
        let root =
            std::env::temp_dir().join(format!("inquiry-recipes-{name}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&root);
        std::fs::create_dir_all(root.join(".git")).unwrap();
        root
    }

    fn write(path: PathBuf, text: &str) {
        std::fs::create_dir_all(path.parent().unwrap()).unwrap();
        std::fs::write(path, text).unwrap();
    }

    #[test]
    fn the_package_manager_comes_from_the_field_then_the_lockfile() {
        let root = scratch("pm");
        let app = root.join("apps/web");
        std::fs::create_dir_all(&app).unwrap();
        let plain = r#"{"scripts":{"dev":"vite"}}"#;
        assert_eq!(package_manager(plain, &app), Source::Npm);
        write(root.join("pnpm-lock.yaml"), "lockfileVersion: '9.0'\n");
        assert_eq!(package_manager(plain, &app), Source::Pnpm);
        write(app.join("bun.lock"), "{}");
        assert_eq!(package_manager(plain, &app), Source::Bun);
        let field = r#"{"packageManager":"yarn@4.5.0","scripts":{"dev":"vite"}}"#;
        assert_eq!(package_manager(field, &app), Source::Yarn);
        // An unknown manager falls back to the lockfiles.
        let other = r#"{"packageManager":"other@1"}"#;
        assert_eq!(package_manager(other, &app), Source::Bun);

        write(app.join("package.json"), field);
        let found = find(&app).unwrap();
        assert_eq!(found.source, Source::Yarn);
        assert_eq!(found.recipes[0].command(), "yarn run dev");
        let _ = std::fs::remove_dir_all(&root);
    }

    #[test]
    fn deno_tasks_as_commands_or_objects() {
        let text = r#"{"tasks":{"dev":"deno run -A main.ts","check":{"command":"deno check .","description":"Type-check"},"bare":{"command":"x"}}}"#;
        let recipes = parse_deno_json(text);
        // In the order of their names, as for the scripts (`serde_json` sorts the keys).
        assert_eq!(names(&recipes), ["bare", "check", "dev"]);
        assert_eq!(recipes[2].command(), "deno task dev");
        assert_eq!(
            recipes[2].description.as_deref(),
            Some("deno run -A main.ts")
        );
        assert_eq!(recipes[1].description.as_deref(), Some("Type-check"));
        assert_eq!(recipes[0].description.as_deref(), Some("x"));
        assert!(parse_deno_json("{ // comment").is_empty());
    }

    #[test]
    fn cargo_commands_follow_the_binaries_and_the_aliases() {
        let root = scratch("cargo");
        let manifest = "[package] # the crate\nname = \"lea-tool\"\nversion = \"0.1.0\"\n\n[dependencies]\nname = \"not-a-bin\"\n";
        // A library: no `run`.
        let recipes = cargo_recipes(&root, manifest);
        assert_eq!(names(&recipes), ["build", "test", "clippy"]);
        assert!(recipes.iter().all(|r| r.description.is_some()));
        assert_eq!(recipes[0].command(), "cargo build");

        write(root.join("src/main.rs"), "fn main() {}");
        assert_eq!(
            names(&cargo_recipes(&root, manifest)),
            ["build", "run", "test", "clippy"]
        );

        write(root.join("src/bin/convert.rs"), "fn main() {}");
        write(root.join("src/bin/serve/main.rs"), "fn main() {}");
        write(root.join("src/bin/notes.txt"), "");
        let with_bin = format!("{manifest}\n[[bin]]\nname = 'probe'\npath = \"tools/probe.rs\"\n");
        assert_eq!(
            names(&cargo_recipes(&root, &with_bin)),
            [
                "build",
                "run --bin probe",
                "run --bin lea-tool",
                "run --bin convert",
                "run --bin serve",
                "test",
                "clippy"
            ]
        );

        write(
            root.join(".cargo/config.toml"),
            "[build]\njobs = 4\n\n[alias]\nxtask = \"run --package xtask --\"\nci = [\"clippy\", \"--all-targets\"] # the CI\ntest = \"nextest run\"\n",
        );
        let recipes = cargo_recipes(&root, manifest);
        let alias = recipes.iter().find(|r| r.name == "xtask").unwrap();
        assert_eq!(alias.command(), "cargo xtask");
        assert_eq!(alias.description.as_deref(), Some("run --package xtask --"));
        let ci = recipes.iter().find(|r| r.name == "ci").unwrap();
        assert_eq!(ci.description.as_deref(), Some("clippy --all-targets"));
        // An alias over a command keeps one entry.
        assert_eq!(recipes.iter().filter(|r| r.name == "test").count(), 1);
        assert!(recipes.iter().all(|r| r.name != "jobs"));
        let _ = std::fs::remove_dir_all(&root);
    }

    #[test]
    fn a_virtual_workspace_has_no_run_and_its_justfile_wins_over_a_crate() {
        let root = scratch("workspace");
        write(
            root.join("Cargo.toml"),
            "[workspace]\nmembers = [\"crates/*\"]\n",
        );
        let member = root.join("crates/app");
        write(member.join("Cargo.toml"), "[package]\nname = \"app\"\n");
        write(member.join("src/main.rs"), "fn main() {}");

        // From the crate, its own manifest; from the root, the workspace's.
        let found = find(&member.join("src")).unwrap();
        assert_eq!(found.source, Source::Cargo);
        assert_eq!(found.file, member.join("Cargo.toml"));
        assert!(found.recipes.iter().any(|r| r.name == "run"));
        let found = find(&root).unwrap();
        assert_eq!(names(&found.recipes), ["build", "test", "clippy"]);

        write(root.join("justfile"), "verify:\n    cargo test\n");
        let found = find(&member).unwrap();
        assert_eq!(found.source, Source::Just);
        assert_eq!(found.file, root.join("justfile"));
        let _ = std::fs::remove_dir_all(&root);
    }
}
