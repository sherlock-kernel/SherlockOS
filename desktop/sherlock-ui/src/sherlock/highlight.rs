//! Colours in Sherlock's code blocks (lot SH-04): a small highlighter of our own for the
//! languages he writes most (shell, Rust, Python, JavaScript and TypeScript, C, JSON, TOML, INI,
//! YAML, diffs), so that no grammar engine (syntect) is pulled in. Keywords, strings, comments,
//! numbers and a diff's lines; anything else plain. It never fails: an unknown language is
//! plain text.

use std::ops::Range;

/// What a piece of code is.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Role {
    Plain,
    Keyword,
    Text,
    Comment,
    Number,
    /// A diff's line added, removed, or its hunk's header.
    Added,
    Removed,
    Hunk,
}

/// Whether a block of `language` is a shell's: the ones Inquiry may offer to run (lot SH-09).
/// A console's transcript (`console`, `shellsession`) is not, its lines start with a prompt.
pub fn is_shell(language: Option<&str>) -> bool {
    language.is_some_and(|l| {
        matches!(
            l.trim().to_ascii_lowercase().as_str(),
            "sh" | "bash" | "zsh" | "fish" | "shell"
        )
    })
}

/// The languages told apart.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Language {
    Shell,
    Rust,
    Python,
    Script,
    C,
    Json,
    Toml,
    Yaml,
    Diff,
    Plain,
}

impl Language {
    fn of(name: &str) -> Self {
        match name.trim().to_ascii_lowercase().as_str() {
            "sh" | "bash" | "zsh" | "fish" | "shell" | "console" | "shellsession" => Self::Shell,
            "rust" | "rs" => Self::Rust,
            "python" | "py" | "python3" => Self::Python,
            "js" | "javascript" | "ts" | "typescript" | "jsx" | "tsx" | "mjs" => Self::Script,
            "c" | "h" | "cpp" | "c++" | "cc" | "hpp" => Self::C,
            "json" | "jsonc" | "json5" => Self::Json,
            "toml" | "ini" | "conf" | "cfg" | "desktop" | "service" => Self::Toml,
            "yaml" | "yml" => Self::Yaml,
            "diff" | "patch" => Self::Diff,
            _ => Self::Plain,
        }
    }

    fn keywords(self) -> &'static [&'static str] {
        match self {
            Self::Shell => &[
                "if", "then", "else", "elif", "fi", "for", "while", "until", "do", "done", "case",
                "esac", "in", "function", "return", "export", "local", "sudo", "cd", "echo",
                "exit", "set", "unset", "source",
            ],
            Self::Rust => &[
                "as", "async", "await", "break", "const", "continue", "crate", "else", "enum",
                "fn", "for", "if", "impl", "in", "let", "loop", "match", "mod", "move", "mut",
                "pub", "ref", "return", "self", "Self", "static", "struct", "trait", "type",
                "unsafe", "use", "where", "while", "true", "false", "Some", "None", "Ok", "Err",
            ],
            Self::Python => &[
                "and", "as", "assert", "async", "await", "break", "class", "continue", "def",
                "del", "elif", "else", "except", "finally", "for", "from", "if", "import", "in",
                "is", "lambda", "not", "or", "pass", "raise", "return", "try", "while", "with",
                "yield", "True", "False", "None", "self",
            ],
            Self::Script => &[
                "async",
                "await",
                "break",
                "case",
                "catch",
                "class",
                "const",
                "continue",
                "default",
                "else",
                "export",
                "extends",
                "for",
                "from",
                "function",
                "if",
                "import",
                "in",
                "interface",
                "let",
                "new",
                "of",
                "return",
                "switch",
                "this",
                "throw",
                "try",
                "type",
                "typeof",
                "var",
                "while",
                "true",
                "false",
                "null",
                "undefined",
            ],
            Self::C => &[
                "break",
                "case",
                "char",
                "const",
                "continue",
                "default",
                "do",
                "double",
                "else",
                "enum",
                "float",
                "for",
                "if",
                "int",
                "long",
                "return",
                "short",
                "signed",
                "sizeof",
                "static",
                "struct",
                "switch",
                "typedef",
                "unsigned",
                "void",
                "while",
                "include",
                "define",
                "class",
                "namespace",
                "public",
                "private",
                "auto",
            ],
            Self::Json | Self::Toml | Self::Yaml => &["true", "false", "null", "yes", "no"],
            Self::Diff | Self::Plain => &[],
        }
    }

    /// What starts a comment to the end of the line.
    fn comment(self) -> Option<&'static str> {
        match self {
            Self::Shell | Self::Python | Self::Toml | Self::Yaml => Some("#"),
            Self::Rust | Self::Script | Self::C => Some("//"),
            Self::Json | Self::Diff | Self::Plain => None,
        }
    }
}

/// The lines most highlighted in a block: beyond them, plain, so that a huge block costs little.
pub const MAX_LINES: usize = 400;

/// `code` in `language` as lines of pieces, each with its role: byte ranges into the line.
pub fn lines(language: Option<&str>, code: &str) -> Vec<Vec<(Range<usize>, Role)>> {
    let language = language.map_or(Language::Plain, Language::of);
    let mut in_block = false;
    code.lines()
        .enumerate()
        .map(|(index, line)| match index < MAX_LINES {
            true => self::line(language, line, &mut in_block),
            false => vec![(0..line.len(), Role::Plain)],
        })
        .collect()
}

fn line(language: Language, line: &str, in_block: &mut bool) -> Vec<(Range<usize>, Role)> {
    if language == Language::Plain {
        return vec![(0..line.len(), Role::Plain)];
    }
    if language == Language::Diff {
        let role = if line.starts_with("@@") {
            Role::Hunk
        } else if line.starts_with('+') && !line.starts_with("+++") {
            Role::Added
        } else if line.starts_with('-') && !line.starts_with("---") {
            Role::Removed
        } else {
            Role::Plain
        };
        return vec![(0..line.len(), role)];
    }
    let block = matches!(language, Language::Rust | Language::Script | Language::C);
    let bytes = line.as_bytes();
    let mut pieces: Vec<(Range<usize>, Role)> = Vec::new();
    let mut push = |range: Range<usize>, role: Role| {
        if range.is_empty() {
            return;
        }
        match pieces.last_mut() {
            Some((last, last_role)) if *last_role == role && last.end == range.start => {
                last.end = range.end;
            }
            _ => pieces.push((range, role)),
        }
    };
    let mut at = 0;
    while at < bytes.len() {
        let rest = &line[at..];
        if *in_block {
            let end = rest.find("*/").map_or(line.len(), |i| at + i + 2);
            if end <= line.len() && rest.contains("*/") {
                *in_block = false;
            }
            push(at..end, Role::Comment);
            at = end;
            continue;
        }
        if block && rest.starts_with("/*") {
            *in_block = true;
            push(at..at + 2, Role::Comment);
            at += 2;
            continue;
        }
        if let Some(mark) = language.comment()
            && rest.starts_with(mark)
            // `#` inside a shell word (`a#b`) or a Rust attribute is no comment.
            && !(mark == "#"
                && at > 0
                && !bytes[at - 1].is_ascii_whitespace()
                && language == Language::Shell)
        {
            push(at..line.len(), Role::Comment);
            break;
        }
        let c = bytes[at];
        if c == b'"' || c == b'\'' || (c == b'`' && language == Language::Script) {
            // A Rust lifetime (`'a`) is not a string.
            if c == b'\'' && language == Language::Rust {
                let lifetime = rest[1..]
                    .bytes()
                    .take_while(|b| b.is_ascii_alphanumeric() || *b == b'_')
                    .count();
                if lifetime > 0 && rest.as_bytes().get(1 + lifetime) != Some(&b'\'') {
                    push(at..at + 1 + lifetime, Role::Plain);
                    at += 1 + lifetime;
                    continue;
                }
            }
            let mut end = at + 1;
            while end < bytes.len() && bytes[end] != c {
                end += if bytes[end] == b'\\' { 2 } else { 1 };
            }
            let end = (end + 1).min(bytes.len());
            push(at..end, Role::Text);
            at = end;
            continue;
        }
        if c.is_ascii_digit() && (at == 0 || !is_word(bytes[at - 1])) {
            let end = at
                + rest
                    .bytes()
                    .take_while(|b| b.is_ascii_alphanumeric() || *b == b'.' || *b == b'_')
                    .count();
            push(at..end, Role::Number);
            at = end;
            continue;
        }
        if is_word(c) {
            let end = at + rest.bytes().take_while(|b| is_word(*b)).count();
            let word = &line[at..end];
            let role = match language.keywords().contains(&word) {
                true => Role::Keyword,
                false => Role::Plain,
            };
            push(at..end, role);
            at = end;
            continue;
        }
        // One character of anything else, whole (never half of a UTF-8 sequence).
        let width = rest.chars().next().map_or(1, char::len_utf8);
        push(at..at + width, Role::Plain);
        at += width;
    }
    // A key of TOML, INI or YAML before its `=` or `:` reads as a keyword.
    if matches!(language, Language::Toml | Language::Yaml)
        && let Some(split) = line.find(['=', ':'])
        && !line.trim_start().starts_with(['#', '['])
        && line[..split]
            .trim()
            .chars()
            .all(|c| c.is_alphanumeric() || "_-. ".contains(c))
        && !line[..split].trim().is_empty()
    {
        let start = line.len() - line.trim_start().len();
        let key = start..start + line[start..split].trim_end().len();
        let mut keyed = vec![(key.clone(), Role::Keyword)];
        for (range, role) in pieces {
            if range.end <= key.end {
                continue;
            }
            keyed.push((range.start.max(key.end)..range.end, role));
        }
        if key.start > 0 {
            keyed.insert(0, (0..key.start, Role::Plain));
        }
        return keyed;
    }
    // A section of TOML or INI (`[server]`).
    if language == Language::Toml && line.trim_start().starts_with('[') {
        return vec![(0..line.len(), Role::Keyword)];
    }
    pieces
}

fn is_word(b: u8) -> bool {
    b.is_ascii_alphanumeric() || b == b'_'
}

#[cfg(test)]
mod tests {
    use super::*;

    fn roles(language: &str, code: &str) -> Vec<(String, Role)> {
        lines(Some(language), code)
            .into_iter()
            .zip(code.lines())
            .flat_map(|(pieces, line)| {
                pieces
                    .into_iter()
                    .filter(|(_, role)| *role != Role::Plain)
                    .map(move |(range, role)| (line[range].to_owned(), role))
            })
            .collect()
    }

    #[test]
    fn keywords_strings_comments_and_numbers_are_told_apart() {
        assert_eq!(
            roles("sh", "if [ -f a ]; then echo \"oui\" # là\nfi"),
            [
                ("if".into(), Role::Keyword),
                ("then".into(), Role::Keyword),
                ("echo".into(), Role::Keyword),
                ("\"oui\"".into(), Role::Text),
                ("# là".into(), Role::Comment),
                ("fi".into(), Role::Keyword),
            ]
        );
        assert_eq!(
            roles("rust", "fn f<'a>(x: &'a str) -> u8 { 42 } // fin"),
            [
                ("fn".into(), Role::Keyword),
                ("42".into(), Role::Number),
                ("// fin".into(), Role::Comment),
            ]
        );
        assert_eq!(
            roles("c", "int a; /* un\ndeux */ return 0;"),
            [
                ("int".into(), Role::Keyword),
                ("/* un".into(), Role::Comment),
                ("deux */".into(), Role::Comment),
                ("return".into(), Role::Keyword),
                ("0".into(), Role::Number),
            ]
        );
        assert_eq!(
            roles("toml", "[serveur]\nport = 8080"),
            [
                ("[serveur]".into(), Role::Keyword),
                ("port".into(), Role::Keyword),
                ("8080".into(), Role::Number),
            ]
        );
        assert_eq!(
            roles("diff", "@@ -1 +1 @@\n-a\n+b\n c"),
            [
                ("@@ -1 +1 @@".into(), Role::Hunk),
                ("-a".into(), Role::Removed),
                ("+b".into(), Role::Added),
            ]
        );
    }

    #[test]
    fn anything_else_is_plain_and_never_cut_in_a_character() {
        assert_eq!(roles("brainfuck", "if 1"), []);
        assert_eq!(roles("sh", "a#b é \"é"), [("\"é".into(), Role::Text)]);
        let pieces = lines(Some("python"), "ça = 'été'  # é");
        let line = "ça = 'été'  # é";
        let joined: String = pieces[0].iter().map(|(r, _)| &line[r.clone()]).collect();
        assert_eq!(joined, line, "every byte once, in order");
    }
}
