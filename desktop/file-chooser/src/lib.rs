//! What the portal backend asks Evidence's file picker, and what the picker answers (lot D-75,
//! `docs/portal.md`).
//!
//! `sherlock-portal` serves `org.freedesktop.impl.portal.FileChooser`: for each `OpenFile`,
//! `SaveFile` or `SaveFiles`, it starts `evidence --choose`, writes it the [`Request`] on its
//! standard input and reads the [`Answer`] on its standard output; nothing at all means the user
//! cancelled. Both are lines of fields separated by tabs, the first naming the line; a field
//! keeps any byte, escaped (`\\`, `\t`, `\n`, `\r`, `\xHH`), so that a path that is not UTF-8
//! comes back as it was. Lines not understood are left out; everything is bounded.

use std::ffi::{OsStr, OsString};
use std::os::unix::ffi::{OsStrExt as _, OsStringExt as _};
use std::path::{Path, PathBuf};

/// The longest request read by the picker, and the longest answer read by the portal.
pub const MAX_REQUEST: u64 = 1 << 20;
pub const MAX_ANSWER: u64 = 4 << 20;
/// The longest text kept (a title, a filter's name, a label), in characters.
pub const MAX_TEXT: usize = 512;
/// The longest path or file name kept, in bytes (`PATH_MAX`).
pub const MAX_PATH: usize = 4096;
/// The most filters, rules of a filter, choices, options of a choice, files kept.
pub const MAX_ITEMS: usize = 256;
/// The most files an answer may give.
pub const MAX_URIS: usize = 65_536;

/// Which call of the portal: one or several files (or folders) to open, a file to save, or a
/// folder to save several files in.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum Mode {
    #[default]
    Open,
    Save,
    SaveFiles,
}

impl Mode {
    fn word(self) -> &'static str {
        match self {
            Mode::Open => "open",
            Mode::Save => "save",
            Mode::SaveFiles => "save-files",
        }
    }

    fn from_word(word: &str) -> Option<Self> {
        match word {
            "open" => Some(Mode::Open),
            "save" => Some(Mode::Save),
            "save-files" => Some(Mode::SaveFiles),
            _ => None,
        }
    }
}

/// A rule of a filter, as the portal gives it: a glob on the name (`*.png`), or a MIME type
/// (`image/png`, `image/*`).
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Rule {
    Glob(String),
    Mime(String),
}

/// A named filter: the files it shows match one of its rules.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct Filter {
    pub name: String,
    pub rules: Vec<Rule>,
}

impl Filter {
    /// Whether a file named `name`, whose type and every type it derives from are `types`
    /// (closest first, as `mime_apps::MimeDb::ancestors` gives them), passes. Globs ignore the
    /// case, as the name of a photo is often `IMG_0001.JPG` and a filter's `*.jpg`.
    pub fn accepts(&self, name: &str, types: &[String]) -> bool {
        self.rules.iter().any(|rule| match rule {
            Rule::Glob(pattern) => glob(&pattern.to_lowercase(), &name.to_lowercase()),
            Rule::Mime(wanted) => types.iter().any(|t| mime_matches(wanted, t)),
        })
    }

    /// Whether the filter needs the type of a file, not only its name.
    pub fn needs_types(&self) -> bool {
        self.rules.iter().any(|r| matches!(r, Rule::Mime(_)))
    }
}

/// `wanted` (`image/*`, `text/plain`, `*/*`) against a file's type.
fn mime_matches(wanted: &str, mime: &str) -> bool {
    let wanted = wanted.to_ascii_lowercase();
    let mime = mime.to_ascii_lowercase();
    match wanted.split_once('/') {
        Some(("*", "*")) => true,
        Some((media, "*")) => mime.split_once('/').is_some_and(|(m, _)| m == media),
        _ => wanted == mime,
    }
}

/// Glob matching with `*`, `?` and `[...]` (with ranges and `!` or `^` to negate), as the
/// globs of the portal's filters use them.
pub fn glob(pattern: &str, name: &str) -> bool {
    let (p, n): (Vec<char>, Vec<char>) = (pattern.chars().collect(), name.chars().collect());
    // Iterative, with the last star to come back to: linear enough for a file name.
    let (mut pi, mut ni) = (0, 0);
    let mut star: Option<(usize, usize)> = None;
    while ni < n.len() {
        match p.get(pi) {
            Some('*') => {
                star = Some((pi, ni));
                pi += 1;
                continue;
            }
            Some('?') => {
                pi += 1;
                ni += 1;
                continue;
            }
            Some('[') => {
                if let Some((matched, end)) = class(&p[pi..], n[ni]) {
                    if matched {
                        pi += end;
                        ni += 1;
                        continue;
                    }
                } else if n[ni] == '[' {
                    pi += 1;
                    ni += 1;
                    continue;
                }
            }
            Some(c) if *c == n[ni] => {
                pi += 1;
                ni += 1;
                continue;
            }
            _ => {}
        }
        match star {
            Some((sp, sn)) => {
                pi = sp + 1;
                ni = sn + 1;
                star = Some((sp, sn + 1));
            }
            None => return false,
        }
    }
    p[pi..].iter().all(|c| *c == '*')
}

/// A `[...]` class at the start of `p` against `c`: whether it matches, and its length. `None`
/// when it is not closed: the `[` is then a plain character.
fn class(p: &[char], c: char) -> Option<(bool, usize)> {
    let mut i = 1;
    let negate = matches!(p.get(i), Some('!' | '^'));
    if negate {
        i += 1;
    }
    let start = i;
    let mut matched = false;
    while let Some(&x) = p.get(i) {
        if x == ']' && i > start {
            return Some((matched != negate, i + 1));
        }
        if p.get(i + 1) == Some(&'-') && p.get(i + 2).is_some_and(|e| *e != ']') {
            let end = p[i + 2];
            if x <= c && c <= end {
                matched = true;
            }
            i += 3;
        } else {
            if x == c {
                matched = true;
            }
            i += 1;
        }
    }
    None
}

/// A combo box or a check box the application adds to the dialog. Without options it is a
/// check box, whose value is `"true"` or `"false"`.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct Choice {
    pub id: String,
    pub label: String,
    /// `(id, label)` of each option.
    pub options: Vec<(String, String)>,
    /// The option chosen at first (its id, or `"true"`/`"false"`).
    pub default: String,
}

impl Choice {
    /// A check box rather than a list.
    pub fn is_check(&self) -> bool {
        self.options.is_empty()
    }

    /// The value at first: the default when it is one of the options, else the first option
    /// (or `"false"` for a check box).
    pub fn initial(&self) -> String {
        if self.is_check() {
            return if self.default == "true" {
                "true"
            } else {
                "false"
            }
            .to_owned();
        }
        match self.options.iter().any(|(id, _)| *id == self.default) {
            true => self.default.clone(),
            false => self
                .options
                .first()
                .map(|(id, _)| id.clone())
                .unwrap_or_default(),
        }
    }
}

/// What the picker is asked.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct Request {
    pub mode: Mode,
    /// The application asking, as the portal knows it (`app.zen_browser.zen`), empty for a
    /// program of the host.
    pub app_id: String,
    /// The dialog's title, as the application gives it.
    pub title: String,
    /// The label of the button that accepts, without its mnemonic's underscore.
    pub accept_label: Option<String>,
    pub multiple: bool,
    /// Folders are chosen, not files.
    pub directory: bool,
    pub modal: bool,
    /// The application's window: `wayland:<handle>` (xdg-foreign) or `x11:<id>`.
    pub parent: Option<String>,
    pub filters: Vec<Filter>,
    /// The filter shown at first, an index of `filters`.
    pub current_filter: Option<usize>,
    pub choices: Vec<Choice>,
    pub current_folder: Option<PathBuf>,
    /// The name proposed when saving.
    pub current_name: Option<String>,
    /// The file being saved again, when it already exists.
    pub current_file: Option<PathBuf>,
    /// The names of the files `SaveFiles` saves.
    pub files: Vec<OsString>,
}

impl Request {
    pub fn encode(&self) -> String {
        let mut out = String::new();
        let mut line = |fields: &[&[u8]]| {
            let escaped: Vec<String> = fields.iter().map(|f| escape(f)).collect();
            out.push_str(&escaped.join("\t"));
            out.push('\n');
        };
        line(&[b"mode", self.mode.word().as_bytes()]);
        line(&[b"app", self.app_id.as_bytes()]);
        line(&[b"title", self.title.as_bytes()]);
        if let Some(label) = &self.accept_label {
            line(&[b"accept", label.as_bytes()]);
        }
        let flag = |b: bool| if b { &b"1"[..] } else { &b"0"[..] };
        line(&[b"multiple", flag(self.multiple)]);
        line(&[b"directory", flag(self.directory)]);
        line(&[b"modal", flag(self.modal)]);
        if let Some(parent) = &self.parent {
            line(&[b"parent", parent.as_bytes()]);
        }
        for filter in &self.filters {
            let rules: Vec<String> = filter
                .rules
                .iter()
                .map(|r| match r {
                    Rule::Glob(g) => format!("g{g}"),
                    Rule::Mime(m) => format!("m{m}"),
                })
                .collect();
            let mut fields: Vec<&[u8]> = vec![b"filter", filter.name.as_bytes()];
            fields.extend(rules.iter().map(|r| r.as_bytes()));
            line(&fields);
        }
        if let Some(index) = self.current_filter {
            line(&[b"current-filter", index.to_string().as_bytes()]);
        }
        for choice in &self.choices {
            let mut fields: Vec<&[u8]> = vec![
                b"choice",
                choice.id.as_bytes(),
                choice.label.as_bytes(),
                choice.default.as_bytes(),
            ];
            for (id, label) in &choice.options {
                fields.push(id.as_bytes());
                fields.push(label.as_bytes());
            }
            line(&fields);
        }
        if let Some(folder) = &self.current_folder {
            line(&[b"folder", folder.as_os_str().as_bytes()]);
        }
        if let Some(name) = &self.current_name {
            line(&[b"name", name.as_bytes()]);
        }
        if let Some(file) = &self.current_file {
            line(&[b"file", file.as_os_str().as_bytes()]);
        }
        for file in &self.files {
            line(&[b"files", file.as_bytes()]);
        }
        out
    }

    /// Reads a request; lines it does not know, and what passes the bounds, are left out.
    pub fn decode(text: &str) -> Self {
        let mut request = Request::default();
        for raw in text.lines() {
            let fields: Vec<Vec<u8>> = raw.split('\t').map(unescape).collect();
            let Some((key, rest)) = fields.split_first() else {
                continue;
            };
            let one = || rest.first().map(|f| text_of(f));
            let on = || rest.first().is_some_and(|f| f == b"1");
            match key.as_slice() {
                b"mode" => {
                    if let Some(mode) = one().as_deref().and_then(Mode::from_word) {
                        request.mode = mode;
                    }
                }
                b"app" => request.app_id = one().unwrap_or_default(),
                b"title" => request.title = one().unwrap_or_default(),
                b"accept" => request.accept_label = one().filter(|l| !l.is_empty()),
                b"multiple" => request.multiple = on(),
                b"directory" => request.directory = on(),
                b"modal" => request.modal = on(),
                b"parent" => request.parent = one().filter(|p| !p.is_empty()),
                b"filter" if request.filters.len() < MAX_ITEMS => {
                    let Some((name, rules)) = rest.split_first() else {
                        continue;
                    };
                    let rules = rules
                        .iter()
                        .take(MAX_ITEMS)
                        .filter_map(|r| {
                            let r = text_of(r);
                            let mut chars = r.chars();
                            match chars.next() {
                                Some('g') => Some(Rule::Glob(chars.collect())),
                                Some('m') => Some(Rule::Mime(chars.collect())),
                                _ => None,
                            }
                        })
                        .collect();
                    request.filters.push(Filter {
                        name: text_of(name),
                        rules,
                    });
                }
                b"current-filter" => {
                    request.current_filter = one().and_then(|i| i.parse().ok());
                }
                b"choice" if request.choices.len() < MAX_ITEMS => {
                    let [id, label, default, options @ ..] = rest else {
                        continue;
                    };
                    let options = options
                        .as_chunks::<2>()
                        .0
                        .iter()
                        .take(MAX_ITEMS)
                        .map(|[id, label]| (text_of(id), text_of(label)))
                        .collect();
                    request.choices.push(Choice {
                        id: text_of(id),
                        label: text_of(label),
                        default: text_of(default),
                        options,
                    });
                }
                b"folder" => request.current_folder = rest.first().and_then(|f| path_of(f)),
                b"name" => request.current_name = one().filter(|n| !n.is_empty()),
                b"file" => request.current_file = rest.first().and_then(|f| path_of(f)),
                b"files" if request.files.len() < MAX_ITEMS => {
                    if let Some(name) = rest.first().and_then(|f| file_name_of(f)) {
                        request.files.push(name);
                    }
                }
                _ => {}
            }
        }
        // A current filter that is not one of the filters is dropped.
        request.current_filter = request
            .current_filter
            .filter(|i| *i < request.filters.len());
        request
    }
}

/// A text field, cut at `MAX_TEXT` characters; what is not UTF-8 is replaced.
fn text_of(bytes: &[u8]) -> String {
    String::from_utf8_lossy(bytes)
        .chars()
        .take(MAX_TEXT)
        .collect()
}

/// An absolute path, as long as a path may be.
fn path_of(bytes: &[u8]) -> Option<PathBuf> {
    let path = PathBuf::from(OsStr::from_bytes(bytes));
    (path.is_absolute() && bytes.len() <= MAX_PATH).then_some(path)
}

/// A file's name alone: not empty, not `.` or `..`, without `/` nor a null byte.
pub fn file_name_of(bytes: &[u8]) -> Option<OsString> {
    let fine = !bytes.is_empty()
        && bytes != b"."
        && bytes != b".."
        && !bytes.contains(&b'/')
        && !bytes.contains(&0)
        && bytes.len() <= 255;
    fine.then(|| OsString::from_vec(bytes.to_vec()))
}

/// What the picker answers: the files chosen, the value of each choice, the filter shown last,
/// and whether the application may write to them (« Ouvrir en lecture seule » unticked).
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct Answer {
    pub uris: Vec<String>,
    pub choices: Vec<(String, String)>,
    pub filter: Option<usize>,
    pub writable: bool,
}

impl Answer {
    pub fn encode(&self) -> String {
        let mut out = String::new();
        for uri in &self.uris {
            out.push_str(&format!("uri\t{}\n", escape(uri.as_bytes())));
        }
        for (id, value) in &self.choices {
            out.push_str(&format!(
                "choice\t{}\t{}\n",
                escape(id.as_bytes()),
                escape(value.as_bytes())
            ));
        }
        if let Some(filter) = self.filter {
            out.push_str(&format!("filter\t{filter}\n"));
        }
        out.push_str(&format!("writable\t{}\n", u8::from(self.writable)));
        out
    }

    /// Reads an answer. `None`: cancelled, nothing chosen.
    pub fn decode(text: &str) -> Option<Self> {
        let mut answer = Answer::default();
        for raw in text.lines() {
            let fields: Vec<String> = raw
                .split('\t')
                .map(|f| String::from_utf8_lossy(&unescape(f)).into_owned())
                .collect();
            match fields.as_slice() {
                [key, uri] if key == "uri" && answer.uris.len() < MAX_URIS => {
                    if uri.starts_with("file:///") {
                        answer.uris.push(uri.clone());
                    }
                }
                [key, id, value] if key == "choice" && answer.choices.len() < MAX_ITEMS => {
                    answer.choices.push((id.clone(), value.clone()));
                }
                [key, index] if key == "filter" => answer.filter = index.parse().ok(),
                [key, flag] if key == "writable" => answer.writable = flag == "1",
                _ => {}
            }
        }
        (!answer.uris.is_empty()).then_some(answer)
    }
}

/// The line the picker writes once its window is shown, before any answer. A picker that
/// fails after it was shown was seen (and most likely closed) by the user: the caller takes
/// it as cancelled rather than opening another dialog.
pub const SHOWN: &str = "shown\n";

/// Whether the picker's output says its window was shown.
pub fn was_shown(text: &str) -> bool {
    text.lines().any(|line| line == SHOWN.trim_end())
}

/// Escapes a field: `\`, tab, line ends, other control bytes and bytes that are not UTF-8.
pub fn escape(bytes: &[u8]) -> String {
    let mut out = String::with_capacity(bytes.len());
    for chunk in bytes.utf8_chunks() {
        for c in chunk.valid().chars() {
            match c {
                '\\' => out.push_str("\\\\"),
                '\t' => out.push_str("\\t"),
                '\n' => out.push_str("\\n"),
                '\r' => out.push_str("\\r"),
                c if c.is_control() && c.is_ascii() => {
                    out.push_str(&format!("\\x{:02x}", c as u8));
                }
                c => out.push(c),
            }
        }
        for b in chunk.invalid() {
            out.push_str(&format!("\\x{b:02x}"));
        }
    }
    out
}

/// The bytes of an escaped field. An escape it does not know is kept as it is.
pub fn unescape(field: &str) -> Vec<u8> {
    let bytes = field.as_bytes();
    let mut out = Vec::with_capacity(bytes.len());
    let mut i = 0;
    while i < bytes.len() {
        if bytes[i] != b'\\' {
            out.push(bytes[i]);
            i += 1;
            continue;
        }
        match bytes.get(i + 1) {
            Some(b'\\') => out.push(b'\\'),
            Some(b't') => out.push(b'\t'),
            Some(b'n') => out.push(b'\n'),
            Some(b'r') => out.push(b'\r'),
            Some(b'x') => {
                let hex = bytes
                    .get(i + 2..i + 4)
                    .and_then(|h| std::str::from_utf8(h).ok());
                match hex.and_then(|h| u8::from_str_radix(h, 16).ok()) {
                    Some(b) => {
                        out.push(b);
                        i += 4;
                        continue;
                    }
                    None => out.extend_from_slice(b"\\x"),
                }
            }
            Some(other) => {
                out.push(b'\\');
                out.push(*other);
            }
            None => out.push(b'\\'),
        }
        i += 2;
    }
    out
}

/// The `file://` URI of an absolute path: every byte but the unreserved ones and `/` escaped,
/// as `g_filename_to_uri` reads them back.
pub fn file_uri(path: &Path) -> String {
    let mut out = String::from("file://");
    for &b in path.as_os_str().as_bytes() {
        if b.is_ascii_alphanumeric() || b"-._~/".contains(&b) {
            out.push(char::from(b));
        } else {
            out.push_str(&format!("%{b:02X}"));
        }
    }
    out
}

/// The path of a `file://` URI, `None` for another scheme or a remote host.
pub fn path_of_uri(uri: &str) -> Option<PathBuf> {
    let rest = uri.strip_prefix("file://")?;
    let rest = rest.strip_prefix("localhost").unwrap_or(rest);
    if !rest.starts_with('/') {
        return None;
    }
    let bytes = rest.as_bytes();
    let mut out = Vec::with_capacity(bytes.len());
    let mut i = 0;
    while i < bytes.len() {
        let hex = (bytes[i] == b'%')
            .then(|| bytes.get(i + 1..i + 3))
            .flatten()
            .and_then(|h| std::str::from_utf8(h).ok())
            .and_then(|h| u8::from_str_radix(h, 16).ok());
        match hex {
            Some(b) => {
                out.push(b);
                i += 3;
            }
            None => {
                out.push(bytes[i]);
                i += 1;
            }
        }
    }
    Some(PathBuf::from(OsString::from_vec(out)))
}

/// Where `name` goes in `dir` without replacing a file there: the name itself when free, else
/// `name (2).ext`, `name (3).ext`… `taken` says whether a path is taken (the disk, or the names
/// already given in the same answer).
pub fn free_name(dir: &Path, name: &OsStr, taken: impl Fn(&Path) -> bool) -> PathBuf {
    let first = dir.join(name);
    if !taken(&first) {
        return first;
    }
    let bytes = name.as_bytes();
    // The extension starts at the last dot, unless the name starts there (`.bashrc`).
    let (stem, ext) = match bytes.iter().rposition(|b| *b == b'.') {
        Some(dot) if dot > 0 => bytes.split_at(dot),
        _ => (bytes, &b""[..]),
    };
    (2..)
        .map(|n| {
            let mut candidate = stem.to_vec();
            candidate.extend_from_slice(format!(" ({n})").as_bytes());
            candidate.extend_from_slice(ext);
            dir.join(OsStr::from_bytes(&candidate))
        })
        .find(|p| !taken(p))
        .unwrap_or(first)
}

/// The label of an accept button without the underscore of its mnemonic (`_Open` → `Open`,
/// `__` kept as one underscore).
pub fn without_mnemonic(label: &str) -> String {
    let mut out = String::with_capacity(label.len());
    let mut chars = label.chars().peekable();
    while let Some(c) = chars.next() {
        if c == '_' {
            if chars.peek() == Some(&'_') {
                out.push('_');
                chars.next();
            }
            continue;
        }
        out.push(c);
    }
    out
}

/// The last part of an application id, to name it: `app.zen_browser.zen` → `zen`.
pub fn short_app_name(app_id: &str) -> Option<&str> {
    let id = app_id.strip_suffix(".desktop").unwrap_or(app_id);
    id.rsplit('.').next().filter(|s| !s.is_empty())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn request() -> Request {
        Request {
            mode: Mode::Save,
            app_id: "app.zen_browser.zen".into(),
            title: "Enregistrer\tle fichier\nsous".into(),
            accept_label: Some("_Enregistrer".into()),
            multiple: true,
            directory: false,
            modal: true,
            parent: Some("wayland:abc123".into()),
            filters: vec![
                Filter {
                    name: "Images".into(),
                    rules: vec![Rule::Glob("*.png".into()), Rule::Mime("image/*".into())],
                },
                Filter {
                    name: "Tout".into(),
                    rules: vec![Rule::Glob("*".into())],
                },
            ],
            current_filter: Some(1),
            choices: vec![
                Choice {
                    id: "encoding".into(),
                    label: "Encodage".into(),
                    options: vec![
                        ("utf8".into(), "UTF-8".into()),
                        ("latin1".into(), "Latin-1".into()),
                    ],
                    default: "latin1".into(),
                },
                Choice {
                    id: "bom".into(),
                    label: "Avec BOM".into(),
                    options: Vec::new(),
                    default: "true".into(),
                },
            ],
            current_folder: Some(PathBuf::from(OsStr::from_bytes(
                b"/home/e/T\xe9l\xe9chargements",
            ))),
            current_name: Some("rapport.pdf".into()),
            current_file: Some(PathBuf::from("/home/e/rapport\tfinal.pdf")),
            files: vec!["a.txt".into(), OsString::from_vec(b"b\xff.txt".to_vec())],
        }
    }

    #[test]
    fn a_request_reads_back_whole_even_with_tabs_and_paths_that_are_not_utf8() {
        let request = request();
        assert_eq!(Request::decode(&request.encode()), request);
        assert_eq!(request.encode().lines().count(), 18);
    }

    #[test]
    fn what_does_not_hold_is_left_out() {
        let text = "mode\tdelete\nfolder\trelative/path\nfiles\t../escape\nfiles\ta/b\n\
                    files\t.\ncurrent-filter\t3\nchoice\tonly-an-id\nunknown\tline\n";
        let decoded = Request::decode(text);
        assert_eq!(decoded.mode, Mode::Open);
        assert_eq!(decoded.current_folder, None);
        assert!(decoded.files.is_empty());
        assert_eq!(decoded.current_filter, None, "no filter has index 3");
        assert!(decoded.choices.is_empty());
        let long = format!("title\t{}\n", "é".repeat(MAX_TEXT * 2));
        assert_eq!(Request::decode(&long).title.chars().count(), MAX_TEXT);
    }

    #[test]
    fn an_answer_reads_back_and_nothing_chosen_is_a_cancel() {
        let answer = Answer {
            uris: vec![file_uri(Path::new("/home/e/une photo.jpg"))],
            choices: vec![("encoding".into(), "utf8".into())],
            filter: Some(0),
            writable: true,
        };
        assert_eq!(Answer::decode(&answer.encode()), Some(answer));
        assert_eq!(Answer::decode(""), None);
        assert_eq!(Answer::decode("writable\t1\n"), None);
        // Another scheme than file:// is not taken.
        assert_eq!(Answer::decode("uri\thttps://example.org/x\n"), None);
    }

    #[test]
    fn file_uris_escape_what_must_be_and_read_back() {
        let path = Path::new(OsStr::from_bytes(
            b"/home/e/T\xc3\xa9l\xc3\xa9chargements/a b#?%\xff.txt",
        ));
        let uri = file_uri(path);
        assert_eq!(
            uri,
            "file:///home/e/T%C3%A9l%C3%A9chargements/a%20b%23%3F%25%FF.txt"
        );
        assert_eq!(path_of_uri(&uri).as_deref(), Some(path));
        assert_eq!(
            path_of_uri("file://localhost/tmp/x").as_deref(),
            Some(Path::new("/tmp/x"))
        );
        assert_eq!(path_of_uri("file://server/share"), None);
        assert_eq!(path_of_uri("smb://server/share"), None);
    }

    #[test]
    fn filters_take_globs_whatever_the_case_and_types_with_their_parents() {
        let images = Filter {
            name: "Images".into(),
            rules: vec![Rule::Glob("*.jpg".into()), Rule::Mime("image/*".into())],
        };
        assert!(images.accepts("IMG_0001.JPG", &[]));
        assert!(images.accepts("photo.webp", &["image/webp".into()]));
        assert!(!images.accepts("notes.txt", &["text/plain".into()]));
        let text = Filter {
            name: "Texte".into(),
            rules: vec![Rule::Mime("text/plain".into())],
        };
        // A Rust source derives from text/plain.
        assert!(text.accepts("main.rs", &["text/rust".into(), "text/plain".into()]));
        assert!(
            text.needs_types()
                && !Filter {
                    name: String::new(),
                    rules: vec![Rule::Glob("*".into())]
                }
                .needs_types()
        );
        let any = Filter {
            name: "Tout".into(),
            rules: vec![Rule::Mime("*/*".into())],
        };
        assert!(any.accepts("x", &["application/octet-stream".into()]));
    }

    #[test]
    fn globs_know_stars_questions_and_classes() {
        assert!(glob("*.tar.gz", "a.tar.gz"));
        assert!(!glob("*.tar.gz", "a.tar.gz.part"));
        assert!(glob("photo-??.png", "photo-01.png"));
        assert!(glob("*.[ch]", "main.c") && glob("*.[ch]", "x.h") && !glob("*.[ch]", "x.o"));
        assert!(glob("[a-c]*", "bilan") && !glob("[!a-c]*", "bilan"));
        assert!(glob("*", "") && glob("**a*", "xxa"));
        assert!(glob("[unclosed", "[unclosed"));
    }

    #[test]
    fn choices_start_on_their_default_or_their_first_option() {
        let mut choice = request().choices[0].clone();
        assert_eq!(choice.initial(), "latin1");
        choice.default = "gone".into();
        assert_eq!(choice.initial(), "utf8");
        let check = &request().choices[1];
        assert!(check.is_check());
        assert_eq!(check.initial(), "true");
    }

    #[test]
    fn a_name_taken_gets_a_number_before_its_extension() {
        let dir = Path::new("/d");
        let taken = [
            Path::new("/d/a.txt"),
            Path::new("/d/a (2).txt"),
            Path::new("/d/.bashrc"),
        ];
        let is_taken = |p: &Path| taken.contains(&p);
        assert_eq!(
            free_name(dir, OsStr::new("b.txt"), is_taken),
            Path::new("/d/b.txt")
        );
        assert_eq!(
            free_name(dir, OsStr::new("a.txt"), is_taken),
            Path::new("/d/a (3).txt")
        );
        assert_eq!(
            free_name(dir, OsStr::new(".bashrc"), is_taken),
            Path::new("/d/.bashrc (2)")
        );
    }

    #[test]
    fn labels_lose_their_mnemonic_and_applications_their_reverse_domain() {
        assert_eq!(without_mnemonic("_Open"), "Open");
        assert_eq!(without_mnemonic("Save__as"), "Save_as");
        assert_eq!(short_app_name("app.zen_browser.zen"), Some("zen"));
        assert_eq!(
            short_app_name("org.mozilla.firefox.desktop"),
            Some("firefox")
        );
        assert_eq!(short_app_name(""), None);
    }

    #[test]
    fn escapes_read_back_and_unknown_ones_are_kept() {
        for bytes in [
            &b"a\\b\tc\nd\re\x01\x7f"[..],
            b"\xff\xfe",
            "évidence".as_bytes(),
        ] {
            assert_eq!(unescape(&escape(bytes)), bytes);
        }
        assert_eq!(unescape("\\q\\x4"), b"\\q\\x4");
    }

    #[test]
    fn the_shown_line_is_no_answer_but_says_the_window_was_seen() {
        assert!(was_shown(SHOWN));
        assert!(Answer::decode(SHOWN).is_none());
        let answer = Answer {
            uris: vec!["file:///tmp/a".into()],
            ..Answer::default()
        };
        let text = format!("{SHOWN}{}", answer.encode());
        assert!(was_shown(&text));
        assert_eq!(Answer::decode(&text).unwrap().uris, answer.uris);
        assert!(!was_shown("uri\tfile:///tmp/shown\n"));
    }
}
