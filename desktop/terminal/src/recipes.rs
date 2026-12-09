//! The project's recipes (justfile, Makefile, `package.json` scripts run by the project's own
//! package manager, `deno.json(c)` tasks, `composer.json` scripts, a `pyproject.toml`'s scripts and
//! tasks, else Cargo's commands): what the sidebar lists and what a click runs.

use std::path::{Path, PathBuf};

use serde_json::{Map, Value};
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
    /// The `tasks` of a `deno.json` or a `deno.jsonc`.
    Deno,
    /// The `scripts` of a `composer.json`.
    Composer,
    /// A command of a `pyproject.toml` (`[project.scripts]`, `[tool.poetry.scripts]`,
    /// `[tool.pdm.scripts]`), run through the project's tool.
    Python(PyTool),
    /// A script of Hatch's default environment (`[tool.hatch.envs.default.scripts]`).
    Hatch,
    /// A task of Poe the Poet (`[tool.poe.tasks]`), run through the project's tool.
    Poe(PyTool),
    /// Cargo's own commands for a `Cargo.toml`, and the aliases of `.cargo/config.toml`.
    Cargo,
}

/// The tool a Python project runs its commands with: the lockfile beside its `pyproject.toml` or
/// above it, else Poetry for a `[tool.poetry]` project, else none (the command as installed).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PyTool {
    /// No tool: the command is run as it is.
    Plain,
    /// `uv run` (`uv.lock`).
    Uv,
    /// `poetry run` (`poetry.lock` or `[tool.poetry]`).
    Poetry,
    /// `pdm run` (`pdm.lock`).
    Pdm,
}

impl PyTool {
    /// What goes before the command.
    fn prefix(self) -> &'static str {
        match self {
            PyTool::Plain => "",
            PyTool::Uv => "uv run ",
            PyTool::Poetry => "poetry run ",
            PyTool::Pdm => "pdm run ",
        }
    }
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
            Source::Composer => format!("composer run-script {}", self.name),
            Source::Python(tool) => format!("{}{}", tool.prefix(), self.name),
            Source::Hatch => format!("hatch run {}", self.name),
            Source::Poe(tool) => format!("{}poe {}", tool.prefix(), self.name),
            Source::Cargo => format!("cargo {}", self.name),
        }
    }
}

/// The recipes found for a folder, and the file that holds them.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Found {
    /// The file the recipes were read from.
    pub file: PathBuf,
    /// The tool of that file (of its first recipe, for a `pyproject.toml`).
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

/// A JSON text with comments (`//`, `/* */`) and trailing commas, as `deno.jsonc` allows, made
/// JSON: the comments become spaces (so lines and columns stay), the trailing commas go. Strings
/// are kept as they are, `//` in a URL included.
pub fn strip_jsonc(text: &str) -> String {
    let mut plain = String::with_capacity(text.len());
    let mut chars = text.chars().peekable();
    let mut in_string = false;
    while let Some(c) = chars.next() {
        if in_string {
            plain.push(c);
            match c {
                '\\' => plain.extend(chars.next()),
                '"' => in_string = false,
                _ => {}
            }
            continue;
        }
        match (c, chars.peek()) {
            ('"', _) => {
                in_string = true;
                plain.push(c);
            }
            ('/', Some('/')) => while chars.next_if(|&n| n != '\n').is_some() {},
            ('/', Some('*')) => {
                chars.next();
                let mut last = ' ';
                for n in chars.by_ref() {
                    if n == '\n' {
                        plain.push('\n');
                    }
                    if last == '*' && n == '/' {
                        break;
                    }
                    last = n;
                }
                plain.push(' ');
            }
            _ => plain.push(c),
        }
    }
    // Then the commas before a `}` or a `]`, outside strings.
    let mut out = String::with_capacity(plain.len());
    let mut in_string = false;
    let mut escaped = false;
    for (i, c) in plain.char_indices() {
        if in_string {
            in_string = escaped || c != '"';
            escaped = !escaped && c == '\\';
        } else if c == '"' {
            in_string = true;
        } else if c == ',' && plain[i + 1..].trim_start().starts_with(['}', ']']) {
            continue;
        }
        out.push(c);
    }
    out
}

/// A walk over a valid JSON text, for what `serde_json` does not keep: the order of the keys
/// (without its `preserve_order` feature, which would change every map of the workspace).
struct JsonScan<'a> {
    bytes: &'a [u8],
    at: usize,
}

impl JsonScan<'_> {
    fn blank(&mut self) {
        while self.bytes.get(self.at).is_some_and(u8::is_ascii_whitespace) {
            self.at += 1;
        }
    }

    fn eat(&mut self, byte: u8) -> bool {
        self.blank();
        let found = self.bytes.get(self.at) == Some(&byte);
        self.at += usize::from(found);
        found
    }

    fn string(&mut self) -> Option<String> {
        self.blank();
        let start = self.at;
        if self.bytes.get(start) != Some(&b'"') {
            return None;
        }
        self.at += 1;
        loop {
            match self.bytes.get(self.at)? {
                b'\\' => self.at += 2,
                b'"' => break,
                _ => self.at += 1,
            }
        }
        self.at += 1;
        serde_json::from_slice(self.bytes.get(start..self.at)?).ok()
    }

    fn skip_value(&mut self) -> Option<()> {
        self.blank();
        match self.bytes.get(self.at)? {
            b'"' => self.string().map(drop),
            b'{' | b'[' => {
                let mut depth = 0usize;
                loop {
                    match self.bytes.get(self.at)? {
                        b'"' => {
                            self.string()?;
                            continue;
                        }
                        b'{' | b'[' => depth += 1,
                        b'}' | b']' => {
                            depth -= 1;
                            if depth == 0 {
                                self.at += 1;
                                return Some(());
                            }
                        }
                        _ => {}
                    }
                    self.at += 1;
                }
            }
            _ => {
                while self
                    .bytes
                    .get(self.at)
                    .is_some_and(|b| !b",}]".contains(b) && !b.is_ascii_whitespace())
                {
                    self.at += 1;
                }
                Some(())
            }
        }
    }

    /// The keys of the object here, in order, each after its value is passed.
    fn keys(&mut self, mut each: impl FnMut(&str, &mut Self) -> Option<bool>) -> Option<()> {
        if !self.eat(b'{') {
            return None;
        }
        loop {
            if self.eat(b'}') {
                return Some(());
            }
            let key = self.string()?;
            if !self.eat(b':') {
                return None;
            }
            if !each(&key, self)? {
                return Some(());
            }
            self.eat(b',');
        }
    }
}

/// The keys of the object `member` of the top object of a JSON text, in file order.
fn ordered_keys(text: &str, member: &str) -> Vec<String> {
    let mut scan = JsonScan {
        bytes: text.as_bytes(),
        at: 0,
    };
    let mut keys = Vec::new();
    scan.keys(|key, scan| {
        if key != member {
            scan.skip_value()?;
            return Some(true);
        }
        scan.keys(|key, scan| {
            keys.push(key.to_owned());
            scan.skip_value()?;
            Some(true)
        })?;
        Some(false)
    });
    keys
}

/// The object `member` of the top object of a JSON text, its entries in file order; `None` when
/// the text is not JSON.
fn object_in_order(text: &str, member: &str) -> Option<Vec<(String, Value)>> {
    let json = serde_json::from_str::<Value>(text).ok()?;
    let mut object: Map<String, Value> = match json {
        Value::Object(mut top) => match top.remove(member) {
            Some(Value::Object(object)) => object,
            _ => return Some(Vec::new()),
        },
        _ => return Some(Vec::new()),
    };
    let mut entries: Vec<(String, Value)> = ordered_keys(text, member)
        .into_iter()
        .filter_map(|key| object.remove(&key).map(|value| (key, value)))
        .collect();
    // What the walk missed, if anything, in the order of their names.
    entries.extend(object);
    Some(entries)
}

/// The scripts of a `package.json`, in file order, described by their command, run with
/// `runner`. Invalid JSON gives none.
pub fn parse_package_json(text: &str, runner: Source) -> Vec<Recipe> {
    object_in_order(text, "scripts")
        .unwrap_or_default()
        .into_iter()
        .map(|(name, command)| Recipe {
            source: runner,
            name,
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

/// The tasks of a `deno.json` or a `deno.jsonc` (comments and trailing commas allowed), in file
/// order: a command, or (Deno 2) an object with its command and its description. Invalid JSON
/// gives none.
pub fn parse_deno_json(text: &str) -> Vec<Recipe> {
    let text = strip_jsonc(text);
    object_in_order(&text, "tasks")
        .unwrap_or_default()
        .into_iter()
        .map(|(name, task)| {
            let description = match &task {
                Value::Object(task) => non_empty(task.get("description").and_then(Value::as_str))
                    .or_else(|| non_empty(task.get("command").and_then(Value::as_str))),
                _ => non_empty(task.as_str()),
            };
            Recipe {
                source: Source::Deno,
                name,
                description,
            }
        })
        .collect()
}

/// Composer's own events (`post-install-cmd`…): scripts it runs itself, not recipes.
const COMPOSER_EVENTS: [&str; 22] = [
    "pre-install-cmd",
    "post-install-cmd",
    "pre-update-cmd",
    "post-update-cmd",
    "pre-status-cmd",
    "post-status-cmd",
    "pre-archive-cmd",
    "post-archive-cmd",
    "pre-autoload-dump",
    "post-autoload-dump",
    "post-root-package-install",
    "post-create-project-cmd",
    "pre-operations-exec",
    "pre-package-install",
    "post-package-install",
    "pre-package-update",
    "post-package-update",
    "pre-package-uninstall",
    "post-package-uninstall",
    "pre-file-download",
    "pre-command-run",
    "pre-pool-create",
];

/// The scripts of a `composer.json`, in file order, Composer's events left out: described by
/// their `scripts-descriptions`, else their command (a list joined by `&&`, as Composer runs it,
/// stopping at the first failure). Invalid JSON gives none.
pub fn parse_composer_json(text: &str) -> Vec<Recipe> {
    let descriptions = serde_json::from_str::<Value>(text)
        .ok()
        .and_then(|json| json.get("scripts-descriptions").cloned());
    object_in_order(text, "scripts")
        .unwrap_or_default()
        .into_iter()
        .filter(|(name, _)| !COMPOSER_EVENTS.contains(&name.as_str()))
        .map(|(name, command)| {
            let command = match command {
                Value::Array(steps) => non_empty(Some(
                    &steps
                        .iter()
                        .filter_map(Value::as_str)
                        .collect::<Vec<_>>()
                        .join(" && "),
                )),
                other => non_empty(other.as_str()),
            };
            let description = descriptions
                .as_ref()
                .and_then(|d| non_empty(d.get(&name)?.as_str()))
                .or(command);
            Recipe {
                source: Source::Composer,
                name,
                description,
            }
        })
        .collect()
}

/// The most binaries offered one by one (`cargo run --bin …`), and the most workspace members
/// offered (`cargo run -p …`, `cargo test -p …`).
const MAX_BINS: usize = 8;

/// A TOML value or line without its comment: what follows a `#` outside quotes.
fn toml_uncomment(value: &str) -> &str {
    let mut quote = None;
    for (i, c) in value.char_indices() {
        match (c, quote) {
            ('"' | '\'', None) => quote = Some(c),
            (q, Some(open)) if q == open => quote = None,
            ('#', None) => return value[..i].trim_end(),
            _ => {}
        }
    }
    value
}

/// How many arrays and inline tables a TOML value leaves open.
fn toml_depth(value: &str) -> isize {
    let mut quote = None;
    let mut depth = 0;
    for c in value.chars() {
        match (c, quote) {
            ('"' | '\'', None) => quote = Some(c),
            (q, Some(open)) if q == open => quote = None,
            ('[' | '{', None) => depth += 1,
            (']' | '}', None) => depth -= 1,
            _ => {}
        }
    }
    depth
}

/// The sections of a TOML text, and the `key = value` lines of each, comments left out. Enough
/// for the few keys read here: an array or an inline table over several lines is joined on one,
/// a multi-line string (`"""…"""`) is kept whole so none of its lines reads as a key.
fn toml_lines(text: &str) -> Vec<(String, String, String)> {
    let mut section = String::new();
    let mut lines = Vec::new();
    let mut rest = text.lines();
    while let Some(line) = rest.next() {
        let line = line.trim();
        if line.starts_with('#') {
            continue;
        }
        if line.starts_with('[') {
            section = toml_uncomment(line)
                .trim_matches(['[', ']'])
                .split('.')
                .map(|part| part.trim().trim_matches(['"', '\'']))
                .collect::<Vec<_>>()
                .join(".");
            continue;
        }
        let Some((key, value)) = line.split_once('=') else {
            continue;
        };
        let mut value = value.trim().to_owned();
        if let Some(quotes) = ["\"\"\"", "'''"]
            .into_iter()
            .find(|q| value.starts_with(q) && !value[3..].contains(q))
        {
            for next in rest.by_ref() {
                value.push('\n');
                value.push_str(next);
                if next.contains(quotes) {
                    break;
                }
            }
        } else {
            value = toml_uncomment(&value).to_owned();
            while toml_depth(&value) > 0
                && let Some(next) = rest.next()
            {
                value.push(' ');
                value.push_str(toml_uncomment(next.trim()));
            }
        }
        let key = key.trim().trim_matches(['"', '\'']).to_owned();
        lines.push((section.clone(), key, value));
    }
    lines
}

/// A TOML string value: `"x"`, `'x'` or a multi-line `"""x"""`, a comment after it left out.
fn toml_string(value: &str) -> Option<String> {
    for quotes in ["\"\"\"", "'''"] {
        if let Some(rest) = value.strip_prefix(quotes) {
            let end = rest.find(quotes)?;
            return Some(rest[..end].trim().to_owned());
        }
    }
    let quote = value.chars().next().filter(|c| *c == '"' || *c == '\'')?;
    let rest = &value[1..];
    let end = rest.find(quote)?;
    Some(rest[..end].to_owned())
}

/// The strings of a TOML array (`["a", 'b']`), in order.
fn toml_strings(value: &str) -> Vec<String> {
    let mut strings = Vec::new();
    let mut rest = value;
    while let Some(start) = rest.find(['"', '\'']) {
        let Some(text) = toml_string(&rest[start..]) else {
            break;
        };
        let quote = &rest[start..start + 1];
        let after = &rest[start + 1..];
        rest = after.find(quote).map_or("", |end| &after[end + 1..]);
        strings.push(text);
    }
    strings
}

/// The `key = value` pairs of a TOML inline table (`{ cmd = "x", help = "y" }`).
fn toml_inline_table(value: &str) -> Vec<(String, String)> {
    let Some(inner) = value
        .trim()
        .strip_prefix('{')
        .and_then(|v| v.strip_suffix('}'))
    else {
        return Vec::new();
    };
    let mut pairs = Vec::new();
    let (mut quote, mut depth, mut start) = (None, 0, 0);
    let mut push = |item: &str| {
        if let Some((key, value)) = item.split_once('=') {
            let key = key.trim().trim_matches(['"', '\'']).to_owned();
            pairs.push((key, value.trim().to_owned()));
        }
    };
    for (i, c) in inner.char_indices() {
        match (c, quote) {
            ('"' | '\'', None) => quote = Some(c),
            (q, Some(open)) if q == open => quote = None,
            ('[' | '{', None) => depth += 1,
            (']' | '}', None) => depth -= 1,
            (',', None) if depth == 0 => {
                push(&inner[start..i]);
                start = i + 1;
            }
            _ => {}
        }
    }
    push(&inner[start..]);
    pairs
}

/// What a TOML command value runs: a string, or a list of them joined by `&&`.
fn toml_command(value: &str) -> Option<String> {
    let text = match toml_string(value) {
        Some(text) => text,
        None if value.starts_with('[') => toml_strings(value).join(" && "),
        None => return None,
    };
    non_empty(Some(&text))
}

/// The value of `key` in the `section` of TOML lines.
fn toml_get<'a>(
    lines: &'a [(String, String, String)],
    section: &str,
    key: &str,
) -> Option<&'a str> {
    lines
        .iter()
        .find(|(s, k, _)| s == section && k == key)
        .map(|(_, _, value)| value.as_str())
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
    let package = toml_get(lines, "package", "name").and_then(toml_string);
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

/// Whether a file name matches a glob component of a workspace's `members` (`*`, `?`).
fn glob_match(pattern: &str, name: &str) -> bool {
    let (p, n): (Vec<char>, Vec<char>) = (pattern.chars().collect(), name.chars().collect());
    let (mut pi, mut ni, mut star, mut back) = (0, 0, None, 0);
    while ni < n.len() {
        if pi < p.len() && (p[pi] == '?' || p[pi] == n[ni]) {
            pi += 1;
            ni += 1;
        } else if pi < p.len() && p[pi] == '*' {
            star = Some(pi);
            back = ni;
            pi += 1;
        } else if let Some(s) = star {
            pi = s + 1;
            back += 1;
            ni = back;
        } else {
            return false;
        }
    }
    p[pi..].iter().all(|c| *c == '*')
}

/// The folders of the members of the workspace of `dir`'s `Cargo.toml`, in the order of its
/// `members` (a glob's matches in the order of their names), its `exclude` and the root's own
/// package left out, each with a `Cargo.toml`.
fn workspace_members(dir: &Path, lines: &[(String, String, String)]) -> Vec<PathBuf> {
    let Some(members) = toml_get(lines, "workspace", "members") else {
        return Vec::new();
    };
    let excluded: Vec<PathBuf> = toml_get(lines, "workspace", "exclude")
        .map(toml_strings)
        .unwrap_or_default()
        .iter()
        .map(|path| dir.join(path.trim_end_matches('/')))
        .collect();
    let mut found: Vec<PathBuf> = Vec::new();
    for pattern in toml_strings(members) {
        let mut folders = vec![dir.to_path_buf()];
        for part in pattern.split('/').filter(|p| !p.is_empty() && *p != ".") {
            if !part.contains(['*', '?']) {
                folders.iter_mut().for_each(|f| f.push(part));
                continue;
            }
            folders = folders
                .iter()
                .flat_map(|folder| {
                    let mut matches: Vec<PathBuf> = std::fs::read_dir(folder)
                        .into_iter()
                        .flatten()
                        .flatten()
                        .filter(|e| glob_match(part, &e.file_name().to_string_lossy()))
                        .map(|e| e.path())
                        .filter(|p| p.is_dir())
                        .collect();
                    matches.sort();
                    matches
                })
                .collect();
        }
        for folder in folders {
            if folder != dir
                && folder.join("Cargo.toml").is_file()
                && !excluded.contains(&folder)
                && !found.contains(&folder)
            {
                found.push(folder);
            }
        }
    }
    found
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
            // `"run --package xtask --"`, or `["run", "--package", "xtask", "--"]`.
            let expansion = toml_string(&value).unwrap_or_else(|| toml_strings(&value).join(" "));
            Recipe {
                source: Source::Cargo,
                name,
                description: non_empty(Some(&expansion)),
            }
        })
        .collect()
}

/// Cargo's commands for the `Cargo.toml` of `dir`: build, run (each binary when there are
/// several, none in a workspace without a package of its own), run for each member of a
/// workspace that has a program, test, test for each member, clippy; then the aliases. The
/// first eight members only.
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
    let mut member_runs = Vec::new();
    let mut member_tests = Vec::new();
    for folder in workspace_members(dir, &lines) {
        if member_tests.len() == MAX_BINS {
            break;
        }
        let Some(member) = read_text(&folder.join("Cargo.toml")).map(|text| toml_lines(&text))
        else {
            continue;
        };
        let Some(name) = toml_get(&member, "package", "name").and_then(toml_string) else {
            continue;
        };
        let bins = cargo_bins(&folder, &member);
        if bins.len() == 1
            || (!bins.is_empty() && toml_get(&member, "package", "default-run").is_some())
        {
            member_runs.push(recipe(format!("run -p {name}"), look::cargo_run_bin(&name)));
        } else {
            member_runs.extend(bins.iter().map(|bin| {
                recipe(
                    format!("run -p {name} --bin {bin}"),
                    look::cargo_run_bin(bin),
                )
            }));
        }
        member_tests.push(recipe(
            format!("test -p {name}"),
            look::cargo_test_member(&name),
        ));
    }
    member_runs.truncate(MAX_BINS);
    recipes.extend(member_runs);
    recipes.push(recipe("test".into(), t::CARGO_TEST.get().into()));
    recipes.extend(member_tests);
    recipes.push(recipe("clippy".into(), t::CARGO_CLIPPY.get().into()));
    for alias in cargo_aliases(dir) {
        if recipes.iter().all(|r| r.name != alias.name) {
            recipes.push(alias);
        }
    }
    recipes
}

/// The tool of the Python project of `dir`: the lockfile beside its `pyproject.toml` or above it
/// up to the project's root (`uv.lock`, `poetry.lock`, `pdm.lock`), else Poetry when the file has
/// a `[tool.poetry]`, else none.
fn python_tool(dir: &Path, lines: &[(String, String, String)]) -> PyTool {
    const LOCKS: [(&str, PyTool); 3] = [
        ("uv.lock", PyTool::Uv),
        ("poetry.lock", PyTool::Poetry),
        ("pdm.lock", PyTool::Pdm),
    ];
    let lock = search_dirs(dir).iter().find_map(|folder| {
        LOCKS
            .iter()
            .find(|(name, _)| folder.join(name).is_file())
            .map(|(_, tool)| *tool)
    });
    lock.unwrap_or_else(|| {
        let poetry = lines
            .iter()
            .any(|(s, _, _)| s == "tool.poetry" || s.starts_with("tool.poetry."));
        if poetry {
            PyTool::Poetry
        } else {
            PyTool::Plain
        }
    })
}

/// The commands of the `pyproject.toml` of `dir`, in this order: Poe the Poet's tasks (not the
/// hidden `_…` ones), Hatch's scripts of its default environment, PDM's scripts, then the
/// entry points of `[project.scripts]` and `[tool.poetry.scripts]`. Each in file order.
pub fn parse_pyproject(text: &str, dir: &Path) -> Vec<Recipe> {
    let lines = toml_lines(text);
    let tool = python_tool(dir, &lines);
    let mut recipes: Vec<Recipe> = Vec::new();
    let mut add = |source: Source, name: &str, description: Option<String>| {
        if !name.is_empty() && !recipes.iter().any(|r| r.source == source && r.name == name) {
            recipes.push(Recipe {
                source,
                name: name.to_owned(),
                description,
            });
        }
    };
    // A task, a script of Hatch or PDM: a command, a list of them, or a table with its help.
    let describe = |value: &str| {
        let table = toml_inline_table(value);
        let field = |keys: &[&str]| {
            keys.iter().find_map(|key| {
                let (_, value) = table.iter().find(|(k, _)| k == key)?;
                toml_command(value)
            })
        };
        if table.is_empty() {
            toml_command(value)
        } else {
            field(&["help"]).or_else(|| {
                field(&[
                    "cmd",
                    "shell",
                    "script",
                    "call",
                    "ref",
                    "composite",
                    "sequence",
                ])
            })
        }
    };
    for (section, key, value) in &lines {
        if section == "tool.poe.tasks" && !key.starts_with('_') {
            add(Source::Poe(tool), key, describe(value));
        } else if let Some(task) = section.strip_prefix("tool.poe.tasks.") {
            // `[tool.poe.tasks.serve]`, with its `cmd` and its `help` below.
            let task = task.split('.').next().unwrap_or_default();
            if task.starts_with('_') {
                continue;
            }
            let table = format!("tool.poe.tasks.{task}");
            let help = ["help", "cmd", "shell", "script", "sequence"]
                .iter()
                .find_map(|k| toml_get(&lines, &table, k).and_then(toml_command));
            add(Source::Poe(tool), task, help);
        }
    }
    for (section, key, value) in &lines {
        if section == "tool.hatch.envs.default.scripts" {
            add(Source::Hatch, key, describe(value));
        }
    }
    for (section, key, value) in &lines {
        // Its settings (`_`) are not scripts.
        if section == "tool.pdm.scripts" && !key.starts_with('_') {
            add(Source::Python(PyTool::Pdm), key, describe(value));
        }
    }
    for (section, key, value) in &lines {
        if section == "project.scripts" || section == "tool.poetry.scripts" {
            // `"lea.cli:main"`, or Poetry's `{ callable = "lea.cli:main" }`.
            let description = toml_string(value).or_else(|| {
                toml_inline_table(value)
                    .into_iter()
                    .find(|(k, _)| k == "callable" || k == "reference")
                    .and_then(|(_, v)| toml_string(&v))
            });
            add(Source::Python(tool), key, description);
        }
    }
    recipes
}

/// The first file with recipes, looking in `dir` then in its ancestors up to the project root;
/// a project's own recipes (justfile, Makefile, scripts, tasks, a `pyproject.toml`'s commands)
/// before Cargo's commands, which they often wrap: in a crate of a workspace, the workspace's
/// justfile wins over the crate's `Cargo.toml`.
pub fn find(dir: &Path) -> Option<Found> {
    type Parse = fn(&str, &Path) -> Vec<Recipe>;
    const FILES: [(&str, Parse); 11] = [
        ("justfile", |text, _| parse_justfile(text)),
        ("Justfile", |text, _| parse_justfile(text)),
        (".justfile", |text, _| parse_justfile(text)),
        ("Makefile", |text, _| parse_makefile(text)),
        ("makefile", |text, _| parse_makefile(text)),
        ("GNUmakefile", |text, _| parse_makefile(text)),
        ("package.json", |text, dir| {
            parse_package_json(text, package_manager(text, dir))
        }),
        ("deno.json", |text, _| parse_deno_json(text)),
        ("deno.jsonc", |text, _| parse_deno_json(text)),
        ("composer.json", |text, _| parse_composer_json(text)),
        ("pyproject.toml", parse_pyproject),
    ];
    let folders = search_dirs(dir);
    for folder in &folders {
        for (name, parse) in FILES {
            let file = folder.join(name);
            let Some(text) = read_text(&file) else {
                continue;
            };
            let recipes = parse(&text, folder);
            if let Some(first) = recipes.first() {
                return Some(Found {
                    file,
                    source: first.source,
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
        // In file order, not in the order of their names.
        assert_eq!(names(&recipes), ["dev", "check", "bare"]);
        assert_eq!(recipes[0].command(), "deno task dev");
        assert_eq!(
            recipes[0].description.as_deref(),
            Some("deno run -A main.ts")
        );
        assert_eq!(recipes[1].description.as_deref(), Some("Type-check"));
        assert_eq!(recipes[2].description.as_deref(), Some("x"));
        assert!(parse_deno_json("{ // comment").is_empty());
    }

    #[test]
    fn scripts_keep_their_file_order() {
        let text = r#"{
  "name": "lea-app",
  "config": {"scripts": {"zz": 1}, "list": [1, {"a": "}"}]},
  "scripts": {
    "dev": "vite",
    "build": "vite build --base=\"/a b\"",
    "a\"quoted": "x",
    "lint": "eslint ."
  },
  "after": null
}"#;
        let recipes = parse_package_json(text, Source::Npm);
        assert_eq!(names(&recipes), ["dev", "build", "a\"quoted", "lint"]);
        assert_eq!(
            recipes[1].description.as_deref(),
            Some("vite build --base=\"/a b\"")
        );
        // A repeated key keeps the last value, as `serde_json` reads it, and one entry.
        let twice = r#"{"scripts":{"b":"1","a":"2","b":"3"}}"#;
        let recipes = parse_package_json(twice, Source::Npm);
        assert_eq!(names(&recipes), ["b", "a"]);
        assert_eq!(recipes[0].description.as_deref(), Some("3"));
    }

    #[test]
    fn jsonc_comments_and_trailing_commas() {
        let text = r#"{
  // The tasks of the app.
  "tasks": {
    "dev": "deno run --allow-net=https://lea.example main.ts", // the server
    /* "old": "x", */
    "url": "echo // not a comment, /* nor this */",
    "list": { "command": "deno test", "description": "Tests, \"all\" of them", },
  },
}"#;
        let recipes = parse_deno_json(text);
        assert_eq!(names(&recipes), ["dev", "url", "list"]);
        assert_eq!(
            recipes[0].description.as_deref(),
            Some("deno run --allow-net=https://lea.example main.ts")
        );
        assert_eq!(
            recipes[1].description.as_deref(),
            Some("echo // not a comment, /* nor this */")
        );
        assert_eq!(
            recipes[2].description.as_deref(),
            Some("Tests, \"all\" of them")
        );
        // A comma inside a string stays, before a `}` too.
        assert_eq!(strip_jsonc(r#"{"a": ",}", }"#), r#"{"a": ",}" }"#);
        assert_eq!(strip_jsonc("[1, /* x */\n]"), "[1  \n]");
    }

    #[test]
    fn composer_scripts_without_its_events() {
        let text = r#"{
  "name": "lea/site",
  "scripts": {
    "test": "phpunit",
    "post-install-cmd": "@php artisan key:generate",
    "check": ["@lint", "@test"],
    "lint": "phpcs src"
  },
  "scripts-descriptions": {"check": "Lint then test"}
}"#;
        let recipes = parse_composer_json(text);
        assert_eq!(names(&recipes), ["test", "check", "lint"]);
        assert_eq!(recipes[0].command(), "composer run-script test");
        assert_eq!(recipes[0].description.as_deref(), Some("phpunit"));
        assert_eq!(recipes[1].description.as_deref(), Some("Lint then test"));
        assert!(parse_composer_json("{not json").is_empty());
    }

    #[test]
    fn pyproject_commands_through_the_project_tool() {
        let root = scratch("python");
        let text = r#"[project]
name = "lea-notes"
description = """
A long text.
fake = "not a script"
"""

[project.scripts]
lea-notes = "lea_notes.cli:main"  # the program
lea-sync = 'lea_notes.sync:run'

[tool.poe.tasks]
test = "pytest"
_private = "true"
check = [
  "lint",   # first
  "test",
]
serve = { cmd = "uvicorn app:app", help = "Serve the app" }

[tool.poe.tasks.docs]
help = "Build the docs"
cmd = "mkdocs build"

[tool.hatch.envs.default.scripts]
cov = "pytest --cov"
all = ["cov", "lint"]

[tool.pdm.scripts]
_ = { env_file = ".env" }
start = "flask run"
"#;
        let recipes = parse_pyproject(text, &root);
        assert_eq!(
            names(&recipes),
            [
                "test",
                "check",
                "serve",
                "docs",
                "cov",
                "all",
                "start",
                "lea-notes",
                "lea-sync"
            ]
        );
        let get = |name: &str| recipes.iter().find(|r| r.name == name).unwrap();
        // No lockfile, no `[tool.poetry]`: as installed.
        assert_eq!(get("lea-notes").command(), "lea-notes");
        assert_eq!(get("test").command(), "poe test");
        assert_eq!(get("cov").command(), "hatch run cov");
        assert_eq!(get("start").command(), "pdm run start");
        let description = |name: &str| get(name).description.as_deref();
        assert_eq!(description("lea-notes"), Some("lea_notes.cli:main"));
        assert_eq!(description("lea-sync"), Some("lea_notes.sync:run"));
        assert_eq!(description("check"), Some("lint && test"));
        assert_eq!(description("serve"), Some("Serve the app"));
        assert_eq!(description("docs"), Some("Build the docs"));
        assert_eq!(description("all"), Some("cov && lint"));

        write(root.join("uv.lock"), "version = 1\n");
        let app = root.join("app");
        std::fs::create_dir_all(&app).unwrap();
        let recipes = parse_pyproject(text, &app);
        assert_eq!(recipes[0].command(), "uv run poe test");
        assert_eq!(recipes.last().unwrap().command(), "uv run lea-sync");
        std::fs::remove_file(root.join("uv.lock")).unwrap();

        let poetry = "[tool.poetry]\nname = \"lea\"\n\n[tool.poetry.scripts]\nlea = { callable = \"lea:main\" }\n";
        let recipes = parse_pyproject(poetry, &root);
        assert_eq!(recipes[0].command(), "poetry run lea");
        assert_eq!(recipes[0].description.as_deref(), Some("lea:main"));
        write(root.join("pdm.lock"), "");
        assert_eq!(parse_pyproject(poetry, &root)[0].command(), "pdm run lea");

        // A `pyproject.toml` without commands is passed over.
        write(root.join("pyproject.toml"), "[project]\nname = \"x\"\n");
        assert!(find(&root).is_none());
        write(root.join("pyproject.toml"), text);
        let found = find(&root).unwrap();
        assert_eq!(found.source, Source::Poe(PyTool::Pdm));
        let _ = std::fs::remove_dir_all(&root);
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

        // From the crate, its own manifest; from the root, the workspace's, with its member.
        let found = find(&member.join("src")).unwrap();
        assert_eq!(found.source, Source::Cargo);
        assert_eq!(found.file, member.join("Cargo.toml"));
        assert!(found.recipes.iter().any(|r| r.name == "run"));
        let found = find(&root).unwrap();
        assert_eq!(
            names(&found.recipes),
            ["build", "run -p app", "test", "test -p app", "clippy"]
        );

        write(root.join("justfile"), "verify:\n    cargo test\n");
        let found = find(&member).unwrap();
        assert_eq!(found.source, Source::Just);
        assert_eq!(found.file, root.join("justfile"));
        let _ = std::fs::remove_dir_all(&root);
    }

    #[test]
    fn workspace_members_in_order_globs_excludes_and_at_most_eight() {
        let root = scratch("members");
        let manifest = "[package]\nname = \"root-tool\"\n\n[workspace]\nmembers = [\n    \".\",\n    \"tools/cli\", # the program\n    \"crates/*\",\n    \"lib-?\",\n]\nexclude = [\"crates/old\"]\n\n[workspace.dependencies]\nmembers = \"not these\"\n";
        write(root.join("src/main.rs"), "fn main() {}");
        write(
            root.join("tools/cli/Cargo.toml"),
            "[package]\nname = \"lea-cli\"\n",
        );
        write(root.join("tools/cli/src/main.rs"), "fn main() {}");
        write(
            root.join("crates/zeta/Cargo.toml"),
            "[package]\nname = \"zeta\"\n",
        );
        write(
            root.join("crates/alpha/Cargo.toml"),
            "[package]\nname = \"alpha\"\ndefault-run = \"one\"\n",
        );
        write(root.join("crates/alpha/src/bin/one.rs"), "fn main() {}");
        write(root.join("crates/alpha/src/bin/two.rs"), "fn main() {}");
        write(
            root.join("crates/old/Cargo.toml"),
            "[package]\nname = \"old\"\n",
        );
        std::fs::create_dir_all(root.join("crates/notes")).unwrap();
        write(
            root.join("lib-a/Cargo.toml"),
            "[package]\nname = \"lib-a\"\n",
        );
        write(root.join("lib-a/src/bin/x.rs"), "fn main() {}");
        write(root.join("lib-a/src/bin/y.rs"), "fn main() {}");

        let recipes = cargo_recipes(&root, manifest);
        assert_eq!(
            names(&recipes),
            [
                "build",
                "run",
                "run -p lea-cli",
                "run -p alpha",
                "run -p lib-a --bin x",
                "run -p lib-a --bin y",
                "test",
                "test -p lea-cli",
                "test -p alpha",
                "test -p zeta",
                "test -p lib-a",
                "clippy"
            ]
        );
        let test = recipes.iter().find(|r| r.name == "test -p zeta").unwrap();
        assert_eq!(test.command(), "cargo test -p zeta");
        assert!(test.description.as_deref().unwrap().contains("zeta"));

        // Twenty members: the first eight.
        let many = (0..20)
            .map(|i| format!("\"m/c{i:02}\""))
            .collect::<Vec<_>>()
            .join(", ");
        for i in 0..20 {
            write(
                root.join(format!("m/c{i:02}/Cargo.toml")),
                &format!("[package]\nname = \"c{i:02}\"\n"),
            );
            write(root.join(format!("m/c{i:02}/src/main.rs")), "fn main() {}");
        }
        let recipes = cargo_recipes(&root, &format!("[workspace]\nmembers = [{many}]\n"));
        let count = |prefix: &str| {
            recipes
                .iter()
                .filter(|r| r.name.starts_with(prefix))
                .count()
        };
        assert_eq!((count("run -p"), count("test -p")), (MAX_BINS, MAX_BINS));
        let last = recipes.iter().rfind(|r| r.name.starts_with("test -p"));
        assert_eq!(last.unwrap().name, "test -p c07");
        let _ = std::fs::remove_dir_all(&root);
    }

    #[test]
    fn toml_lines_join_arrays_and_skip_multiline_strings() {
        let lines = toml_lines(
            "[a]\nlist = [\n  \"x\", # one\n  'y#z',\n]\ntext = '''\nkey = \"no\"\n'''\n[ \"b\" . c ]\nk = 1 # c\n",
        );
        let expected: [(&str, &str, &str); 3] = [
            ("a", "list", "[ \"x\", 'y#z', ]"),
            ("a", "text", "'''\nkey = \"no\"\n'''"),
            ("b.c", "k", "1"),
        ];
        assert_eq!(lines.len(), expected.len());
        for ((s, k, v), (es, ek, ev)) in lines.iter().zip(expected) {
            assert_eq!((s.as_str(), k.as_str(), v.as_str()), (es, ek, ev));
        }
        assert_eq!(toml_strings(&lines[0].2), ["x", "y#z"]);
        assert_eq!(toml_string(&lines[1].2).as_deref(), Some("key = \"no\""));
        assert!(glob_match("c*-?", "crate-a"));
        assert!(!glob_match("c*-?", "crate-ab"));
    }
}
