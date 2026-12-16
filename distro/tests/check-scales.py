#!/usr/bin/env python3
"""Holds the desktop's local measures from growing (lot UX-14a).

The kit has its scales: the text sizes of `typography.rs`, the gaps and radii of `metrics.rs`.
A program that writes its own number beside them (`const CARD_GAP: f32 = 14.0;`) is how a
card's padding came to be 12 in one window and 14 in the next. This check counts the local
constants whose value is a bare number, by kind, in `desktop/**/*.rs`, the two scale files
left out, and refuses a count above its ceiling in `CEILINGS`: a new measure takes a token
of the kit, or is derived from one (`metrics::GAP_ROW + 2.0` is not counted).

A lot that moves local constants to the scales lowers the ceiling of their kind in the same
pull request: the check says so when a count is below its ceiling. The audit's goal
(`docs/design/ux-plan.md`, « Consistency ») is fewer than ten of each.

Usage: check-scales.py [--self-test]. Exit code 1 when a count is above its ceiling.
"""

import re
import subprocess
import sys
from pathlib import Path

# The highest count each kind may reach. Lower them as the constants move to the kit's scales.
CEILINGS = {
    "text and icon sizes": 79,
    "spacings": 193,
    "radii": 77,
    "sidebar widths": 6,
}

# The kit's own scales, where these numbers belong.
SCALES = {
    "desktop/sherlock-ui/src/typography.rs",
    "desktop/sherlock-ui/src/metrics.rs",
}

NUMBER = r":\s*f32\s*=\s*-?[0-9][0-9_.]*\s*;"
KINDS = {
    "text and icon sizes": re.compile(r"\bconst\s+[A-Z0-9_]*_SIZE" + NUMBER),
    "spacings": re.compile(
        r"\bconst\s+[A-Z0-9_]*(?:_GAP|_PADDING|_SPACING|_MARGIN|_SPACE)" + NUMBER
    ),
    "radii": re.compile(r"\bconst\s+[A-Z0-9_]*_RADIUS" + NUMBER),
    "sidebar widths": re.compile(r"\bconst\s+[A-Z0-9_]*SIDEBAR(?:_WIDTH)?" + NUMBER),
}


def count(texts):
    """The number of local constants of each kind in `texts`, (path, text) pairs."""
    counts = {kind: 0 for kind in KINDS}
    for path, text in texts:
        if path in SCALES:
            continue
        for line in text.splitlines():
            code = line.split("//", 1)[0]
            for kind, pattern in KINDS.items():
                if pattern.search(code):
                    counts[kind] += 1
    return counts


def judge(counts, ceilings):
    """The lines to print, and whether a count is above its ceiling."""
    lines, over = [], False
    for kind, found in counts.items():
        ceiling = ceilings[kind]
        if found > ceiling:
            over = True
            lines.append(
                f"{kind}: {found} local constants, {ceiling} at most: take a token of "
                "typography.rs or metrics.rs, or derive the value from one"
            )
        elif found < ceiling:
            lines.append(f"{kind}: {found}, below its ceiling {ceiling}: lower it in check-scales.py")
        else:
            lines.append(f"{kind}: {found}")
    return lines, over


def self_test():
    texts = [
        ("desktop/a/src/x.rs", "pub const CARD_GAP: f32 = 14.0;\nconst ROW_GAP: f32 = metrics::GAP_ROW + 2.0;"),
        ("desktop/a/src/y.rs", "pub(crate) const TITLE_SIZE: f32 = 15.0; // a title\n// const OLD_SIZE: f32 = 3.0;"),
        ("desktop/a/src/z.rs", "const CARD_RADIUS: f32 = 12.0;\nconst SIDEBAR_WIDTH: f32 = 240.0;"),
        ("desktop/sherlock-ui/src/metrics.rs", "pub const GAP_ROW: f32 = 12.0;"),
    ]
    counts = count(texts)
    assert counts == {
        "text and icon sizes": 1,
        "spacings": 1,
        "radii": 1,
        "sidebar widths": 1,
    }, counts
    _, over = judge(counts, {kind: 1 for kind in KINDS})
    assert not over
    lines, over = judge(counts, {**{kind: 1 for kind in KINDS}, "spacings": 0})
    assert over and "spacings: 1 local constants, 0 at most" in lines[1], lines
    print("check-scales: self-test passed")


def main(args):
    if args == ["--self-test"]:
        self_test()
        return 0
    root = Path(__file__).resolve().parents[2]
    files = subprocess.run(
        ["git", "ls-files", "desktop/*.rs"],
        cwd=root,
        check=True,
        capture_output=True,
        text=True,
    ).stdout.split()
    texts = [(path, (root / path).read_text(encoding="utf8")) for path in files]
    lines, over = judge(count(texts), CEILINGS)
    for line in lines:
        print(line)
    return 1 if over else 0


if __name__ == "__main__":
    sys.exit(main(sys.argv[1:]))
