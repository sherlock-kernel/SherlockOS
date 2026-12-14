//! Text gathered from the XML: spaces collapsed, control characters dropped, a byte budget.

/// A field's text while it is read.
#[derive(Debug, Default)]
pub(crate) struct Field {
    pub(crate) text: String,
    /// More text came than the budget allowed.
    pub(crate) over: bool,
    space: bool,
}

impl Field {
    pub(crate) fn clear(&mut self) {
        self.text.clear();
        self.over = false;
        self.space = false;
    }

    /// Adds `s`, within `limit` bytes in all.
    pub(crate) fn push(&mut self, s: &str, limit: usize) {
        let mut budget = limit.saturating_sub(self.text.len());
        self.over |= !push_collapsed(&mut self.text, s, &mut self.space, &mut budget);
    }

    /// The text, `None` when it is empty.
    pub(crate) fn take(&mut self) -> Option<String> {
        let text = std::mem::take(&mut self.text);
        self.clear();
        (!text.is_empty()).then_some(text)
    }
}

/// Appends `s` to `out` with every run of white space as one space and no control characters;
/// no space at the start of `out`, a space waiting in `space` until a character follows. False
/// when `budget` ran out (the rest is dropped).
pub(crate) fn push_collapsed(
    out: &mut String,
    s: &str,
    space: &mut bool,
    budget: &mut usize,
) -> bool {
    for ch in s.chars() {
        if ch.is_whitespace() {
            *space = true;
            continue;
        }
        if ch.is_control() {
            continue;
        }
        let gap = *space && !out.is_empty();
        let need = ch.len_utf8() + usize::from(gap);
        if need > *budget {
            return false;
        }
        if gap {
            out.push(' ');
        }
        out.push(ch);
        *budget -= need;
        *space = false;
    }
    true
}

/// An identifier: printable ASCII, no space, no `/` nor `\`, not `.` nor `..`.
pub(crate) fn is_name(s: &str) -> bool {
    !s.is_empty()
        && s != "."
        && s != ".."
        && s.bytes()
            .all(|b| b.is_ascii_graphic() && b != b'/' && b != b'\\')
}

/// Arch's package names: `[a-z0-9@._+-]`, not starting with `-` or `.`.
pub(crate) fn is_pkgname(s: &str) -> bool {
    !s.starts_with(['-', '.'])
        && !s.is_empty()
        && s.bytes()
            .all(|b| b.is_ascii_lowercase() || b.is_ascii_digit() || b"@._+-".contains(&b))
}

/// A Flatpak application's reference: `app/<id>/<arch>/<branch>`.
pub(crate) fn is_app_ref(s: &str) -> bool {
    let parts: Vec<&str> = s.split('/').collect();
    parts.len() == 4
        && parts[0] == "app"
        && parts[1..].iter().all(|part| {
            is_name(part)
                && part
                    .bytes()
                    .all(|b| b.is_ascii_alphanumeric() || b"._-".contains(&b))
        })
}

/// A URL without spaces, quotes nor control characters, starting with one of `prefixes`.
pub(crate) fn is_url(s: &str, prefixes: &[&str]) -> bool {
    prefixes
        .iter()
        .any(|prefix| s.len() > prefix.len() && s.starts_with(prefix))
        && s.bytes()
            .all(|b| b.is_ascii_graphic() && !b"\"'<>\\`".contains(&b))
}

/// The SPDX expression names a proprietary licence (`LicenseRef-proprietary`, with or
/// without `=<url>`).
pub(crate) fn is_proprietary(license: &str) -> bool {
    license
        .split(|c: char| c.is_whitespace() || c == '(' || c == ')')
        .any(|token| token.starts_with("LicenseRef-proprietary"))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn spaces_collapse_and_controls_go() {
        let mut field = Field::default();
        field.push("  Hello\n\t  wide\u{7}\u{1b}  ", 100);
        field.push(" world ", 100);
        assert_eq!(field.take().as_deref(), Some("Hello wide world"));
    }

    #[test]
    fn the_budget_cuts_on_a_character() {
        let mut field = Field::default();
        field.push("éééé", 5);
        assert_eq!(field.text, "éé");
        assert!(field.over);
    }

    #[test]
    fn names_and_references() {
        assert!(is_pkgname("gimp") && is_pkgname("libreoffice-fresh-fr") && is_pkgname("gtk+"));
        assert!(!is_pkgname("-rf") && !is_pkgname("Gimp") && !is_pkgname("a b") && !is_pkgname(""));
        assert!(is_app_ref("app/org.gimp.GIMP/x86_64/stable"));
        assert!(!is_app_ref("runtime/org.gnome.Platform/x86_64/48"));
        assert!(!is_app_ref("app/../x86_64/stable"));
        assert!(!is_name("../etc") && !is_name("..") && is_name("gimp_gimp.jxl"));
        assert!(is_proprietary(
            "LicenseRef-proprietary=https://example.org/eula"
        ));
        assert!(is_proprietary("MIT AND (LicenseRef-proprietary)"));
        assert!(!is_proprietary("GPL-3.0+ AND LGPL-3.0+"));
        assert!(is_url("https://www.gimp.org/", &["http://", "https://"]));
        assert!(!is_url("javascript:alert(1)", &["http://", "https://"]));
        assert!(!is_url("https://", &["https://"]));
        assert!(!is_url("https://a b", &["https://"]));
    }
}
