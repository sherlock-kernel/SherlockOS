#!/usr/bin/env python3
"""Writes `emoji.tsv`, the launcher's emoji (lot A-55), from Unicode's data.

Inputs, downloaded by hand into a folder of their own and passed as arguments:

- `emoji-test.txt` (https://unicode.org/Public/emoji/latest/emoji-test.txt): the emoji in
  their order, fully qualified, with the version that added each;
- CLDR's French annotations, `annotations.json` and `annotationsDerived` of `cldr-json`
  (https://github.com/unicode-org/cldr-json): their names and keywords.

Kept: the fully qualified emoji up to `MAX_VERSION`, the one fonts of the base draw, without
the skin tones (`component` and the toned variants): one line each, `emoji<TAB>name<TAB>
keywords separated by |`. Unicode License v3 (`THIRD_PARTY.md`).

    python3 -I make-emoji.py emoji-test.txt annotations.json derived.json > emoji.tsv
"""

import json
import re
import sys

MAX_VERSION = 16.0
TONES = re.compile("[\U0001F3FB-\U0001F3FF]")


def annotations(path):
    data = json.load(open(path, encoding="utf-8"))
    root = data.get("annotations") or data.get("annotationsDerived")
    return root["annotations"]


def main():
    test, base, derived = sys.argv[1:4]
    names = annotations(base)
    names.update(annotations(derived))
    line = re.compile(r"^([0-9A-F ]+);\s*fully-qualified\s*#\s*(\S+)\s+E(\d+\.\d+)")
    out = []
    for raw in open(test, encoding="utf-8"):
        found = line.match(raw)
        if not found:
            continue
        emoji, version = found.group(2), float(found.group(3))
        if version > MAX_VERSION or TONES.search(emoji):
            continue
        entry = names.get(emoji) or names.get(emoji.replace("️", ""))
        if not entry or not entry.get("tts"):
            continue
        name = entry["tts"][0]
        keywords = [k for k in entry.get("default", []) if k != name]
        clean = lambda s: s.replace("\t", " ").replace("|", " ").strip()
        out.append(f"{emoji}\t{clean(name)}\t{'|'.join(clean(k) for k in keywords)}")
    sys.stdout.write("\n".join(out) + "\n")


main()
