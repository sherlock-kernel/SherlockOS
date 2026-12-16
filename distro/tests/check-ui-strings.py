#!/usr/bin/env python3
"""Reports French hard-coded in the Rust code of the interface (issue #946).

The interface text lives in `desktop/sherlock-ui/locales/<lang>/*.ftl` (ADR 0047), never in a Rust
string literal: a literal with a French accent in `desktop/**/src/**/*.rs` is a text the user
would read in French when the system is in English. `check-language.py` does not read literals
(ADR 0017), so this script does.

Not read: `tests/` and `examples/` folders, test files and modules (`#[cfg(test)]`), comments.
A literal that must stay French (a title or a message of a foreign program to recognize, a name
shown in French on purpose) is announced by the line above it: `check-language: allow-next-line`
(same marker as check-language.py), with the reason in the same comment.

It also reports a percent built by hand with a plain space, `format!("{value} %")` (lot UX-15b):
the space breaks at the end of a line and English writes none. `sherlock_ui::strings::percent`
or a text of the catalogue gives each language its form.

And a glyph of the font used as an icon (lot UX-24a): a literal that is only « › », « ⌄ »,
« ● », « × », « ✓ »… or a word ending with a chevron (`"Détails ›"`). Its size, weight and
place in the line change from one font to the next; the kit's icons (`sherlock_ui::icon`) and
`component::dot` are drawn. The arrows stay allowed: they name the keys of a shortcut.

Usage: check-ui-strings.py [--self-test] [FILE]…
Without FILE, reads every tracked `desktop/**/*.rs`. Exit code 1 when something is reported.
"""

import re
import subprocess
import sys
from pathlib import Path

ALLOW = "check-language: allow-next-line"
ACCENTS = re.compile(r"[àâäçéèêëîïôöùûüÿœæÀÂÄÇÉÈÊËÎÏÔÖÙÛÜŸŒÆ]")
LITERAL = re.compile(r'"((?:[^"\\]|\\.)*)"')
# A value, a plain space, the sign; not Steam's `{ours} %command%`.
PERCENT = re.compile(r"\} %(?![A-Za-z])")
# One glyph alone, or a chevron after a word; « › » between two words is a separator, text.
GLYPH = re.compile(r"^[›‹⌄⌃●○✓✔✕×▾▸▴◂▶◀☰⋯⚙]$|\S\s[›⌄▾▸]$")
CFG_TEST = re.compile(r"\s*#\[cfg\(test\)\]")
TEST_MOD = re.compile(r"\s*(?:pub(?:\([a-z]+\))?\s+)?mod\s+(\w+)\s*;")


def test_modules(files):
    """Names of the modules declared `#[cfg(test)] mod name;`: their files are test code."""
    names = {"tests"}
    for path in files:
        pending = False
        for line in Path(path).read_text(encoding="utf8").splitlines():
            if CFG_TEST.match(line):
                pending = True
            elif pending and line.strip().startswith("#["):
                continue
            elif pending:
                found = TEST_MOD.match(line)
                if found:
                    names.add(found.group(1))
                pending = False
    return names


def is_test_file(path, modules):
    parts = Path(path).with_suffix("").parts
    return "tests" in parts[:-1] or "examples" in parts or any(p in modules for p in parts[2:])


def strip_comment(line):
    """The code of a line without its `//` comment (a `//` inside a literal is kept)."""
    inside = False
    i = 0
    while i < len(line):
        c = line[i]
        if c == "\\" and inside:
            i += 2
            continue
        if c == '"':
            inside = not inside
        elif not inside and line.startswith("//", i):
            return line[:i]
        i += 1
    return line


def findings(source):
    found = []
    allowed = False
    for number, line in enumerate(source.splitlines(), start=1):
        if CFG_TEST.match(line):
            break  # the tests module closes the file
        if allowed:
            allowed = False
            continue
        allowed = ALLOW in line
        for literal in LITERAL.finditer(strip_comment(line)):
            text = literal.group(1)
            if ACCENTS.search(text) or PERCENT.search(text) or GLYPH.search(text):
                found.append((number, line.strip()))
                break
    return found


SELF_TEST = [
    ('let a = "Démarrer";', True),
    ('let a = "Start";', False),
    ('// "Démarrer" in a comment', False),
    ('let a = "Start"; // démarrer', False),
    ('let a = "a // é";', True),
    ('let a = "url//x"; // é', False),
    ("// check-language: allow-next-line\nlet a = \"Démarrer\";", False),
    ("let a = \"Démarrer\";\n// check-language: allow-next-line\nlet b = \"é\";", True),
    ('let a = "Start";\n#[cfg(test)]\nmod tests { fn t() { "é"; } }', False),
    ('let a = format!("{value} %");', True),
    ('let a = format!("{} % left", value);', True),
    ('let a = format!("{value}\\u{a0}%");', False),
    ('let a = format!("{ours} %command% -novid");', False),
    ('text("›")', True),
    ('const DOT: &str = "●";', True),
    ('let a = format!("{} ›", label);', True),
    ('text("Suivant")', False),
    ('"Left" => String::from("←"),', False),
    ('let a = "a › b";', False),
    ('group.replace(\'/\', " › ")', False),
]


def self_test():
    failures = 0
    for source, expected in SELF_TEST:
        if bool(findings(source)) != expected:
            failures += 1
            print(f"self-test: {'missed' if expected else 'wrongly reported'}: {source!r}")
    print(f"self-test: {len(SELF_TEST) - failures}/{len(SELF_TEST)} cases pass", file=sys.stderr)
    return failures == 0


def main(argv):
    if "--self-test" in argv:
        return 0 if self_test() else 1
    files = argv or subprocess.check_output(
        ["git", "ls-files", "desktop/*.rs"], text=True
    ).split()
    modules = test_modules(files)
    bad = 0
    for path in files:
        if is_test_file(path, modules):
            continue
        for number, line in findings(Path(path).read_text(encoding="utf8")):
            print(f"{path}:{number}: French, a percent built by hand or a glyph as an icon, in a Rust literal: move it to an .ftl file, or draw the icon: {line}")
            bad += 1
    print(f"{bad} literal(s) with French, a hand-built percent or a glyph as an icon left", file=sys.stderr)
    return 1 if bad else 0


if __name__ == "__main__":
    sys.exit(main(sys.argv[1:]))
