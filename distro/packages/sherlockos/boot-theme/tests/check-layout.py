#!/usr/bin/env python3
"""Checks the layout of the rendered GRUB theme (lot S-42, docs/boot-theme.md).

    check-layout.py <folder written by render.sh>

For each screen of SCREENS, the theme GRUB takes there (2x, 1x or compact, as entries.cfg tries
them with their probe fonts), in English and in French, laid out as GRUB lays it out: positions in
percent and pixels, as whole numbers, then each component made as large as GRUB's
get_minimal_size asks (a progress_bar is 28 px high at least, a label as high as its font and as
wide as its text). Then:

- every component is on the screen, and no two overlap: the countdown's bar has a band of its
  own, and its pill keeps clear of every text;
- the countdown's text is in one place, the `__timeout__` label, never on the bar;
- the menu shows SherlockOS, its rescue start, the snapshots, another system and the firmware's
  settings without scrolling;
- the nine-piece pictures exist, are sized as GRUB pairs them, and the bar's fill has the shape
  of its track.

Reads the fonts (PF2) and the pictures (PNG) itself: Python's standard library only. Run by the
recipe's build() after render.sh, so that a theme that fails is never packaged.
"""

import pathlib
import re
import struct
import sys
import zlib

# Screens of laptops and desktops, 4:3, 16:9 and 16:10, from the smallest GRUB may get.
SCREENS = [
    (640, 480), (800, 600), (1024, 600), (1024, 768), (1280, 720), (1280, 800), (1366, 768),
    (1440, 900), (1536, 864), (1600, 900), (1920, 1080), (1920, 1200), (2560, 1440),
    (2560, 1600), (2880, 1800), (3200, 2000), (3840, 2160), (3840, 2400),
]
LANGUAGES = {"en": "theme.txt", "fr": "theme.fr.txt"}
# The countdown's largest value: 3 s on an installed system, 5 s on the install key.
TIMEOUT = 99
# The entries of a full menu: SherlockOS, the rescue start, the snapshots, one other system and
# the firmware's settings.
ENTRIES = 5
# Clearance between the bar's pill and any text, in pixels.
CLEARANCE = 4
# gfxterm's border around its window, and its least number of columns and rows.
BORDER, COLUMNS, ROWS = 10, 40, 12
FIXED_1 = 0x10000

failures = []


def fail(message):
    failures.append(message)


# --- Fonts -----------------------------------------------------------------------------------

class Font:
    """A PF2 font: its name, metrics and the glyphs' advance widths."""

    def __init__(self, path):
        data = path.read_bytes()
        sections, pos = {}, 0
        while pos + 8 <= len(data):
            tag = data[pos:pos + 4].decode("ascii")
            length = int.from_bytes(data[pos + 4:pos + 8], "big")
            pos += 8
            if tag == "DATA":
                break
            sections[tag] = data[pos:pos + length]
            pos += length
        self.name = sections["NAME"].rstrip(b"\0").decode()
        self.max_height = int.from_bytes(sections["MAXH"], "big")
        self.ascent = int.from_bytes(sections["ASCE"], "big")
        self.descent = int.from_bytes(sections["DESC"], "big")
        self.widths = {}
        index = sections["CHIX"]
        for i in range(0, len(index), 9):
            code = int.from_bytes(index[i:i + 4], "big")
            offset = int.from_bytes(index[i + 5:i + 9], "big")
            self.widths[code] = struct.unpack(">h", data[offset + 8:offset + 10])[0]

    def width(self, text):
        missing = [c for c in text if ord(c) not in self.widths]
        if missing:
            fail(f"{self.name}: no glyph for {''.join(sorted(set(missing)))!r} in {text!r}")
        return sum(self.widths.get(ord(c), 0) for c in text)

    def height(self):
        return self.ascent + self.descent

    def normal_width(self):
        """gfxterm's column: the widest printable ASCII character."""
        return max(self.widths.get(c, 0) for c in range(32, 127)) or 8


# --- Pictures --------------------------------------------------------------------------------

def png(path):
    """Width, height and the alpha of each pixel (rows of lists) of an 8-bit PNG."""
    data = path.read_bytes()
    if data[:8] != b"\x89PNG\r\n\x1a\n":
        raise ValueError(f"{path}: not a PNG")
    pos, idat, width = 8, b"", 0
    while pos < len(data):
        length = int.from_bytes(data[pos:pos + 4], "big")
        tag = data[pos + 4:pos + 8]
        body = data[pos + 8:pos + 8 + length]
        pos += 12 + length
        if tag == b"IHDR":
            width, height, depth, kind, _, _, interlace = struct.unpack(">IIBBBBB", body)
        elif tag == b"IDAT":
            idat += body
    channels = {0: 1, 2: 3, 4: 2, 6: 4}.get(kind)
    if depth != 8 or channels is None or interlace:
        raise ValueError(f"{path}: an 8-bit, non-interlaced, non-palette PNG is expected")
    raw = zlib.decompress(idat)
    stride = width * channels
    rows, previous = [], bytearray(stride)
    for y in range(height):
        start = y * (stride + 1)
        kind_filter, line = raw[start], bytearray(raw[start + 1:start + 1 + stride])
        for x in range(stride):
            a = line[x - channels] if x >= channels else 0
            b = previous[x]
            c = previous[x - channels] if x >= channels else 0
            if kind_filter == 1:
                line[x] = (line[x] + a) & 0xFF
            elif kind_filter == 2:
                line[x] = (line[x] + b) & 0xFF
            elif kind_filter == 3:
                line[x] = (line[x] + (a + b) // 2) & 0xFF
            elif kind_filter == 4:
                p = a + b - c
                pa, pb, pc = abs(p - a), abs(p - b), abs(p - c)
                line[x] = (line[x] + (a if pa <= pb and pa <= pc else b if pb <= pc else c)) & 0xFF
        alpha = [line[x * channels + channels - 1] if channels in (2, 4) else 255
                 for x in range(width)]
        rows.append(alpha)
        previous = line
    return width, height, rows


# GRUB's names of the pieces. check-language: allow-next-line
PIECES = ["nw", "n", "ne", "w", "c", "e", "sw", "s", "se"]


class Box:
    """GRUB's nine-piece box of a pattern such as "item_*.png": its pieces and its pads."""

    def __init__(self, folder, pattern):
        self.pattern = pattern
        self.pieces = {}
        for piece in PIECES:
            path = folder / pattern.replace("*", piece)
            if path.exists():
                self.pieces[piece] = png(path)

    def size(self, piece):
        width, height, _ = self.pieces.get(piece, (0, 0, None))
        return width, height

    def pad(self, pieces, axis):
        return max(self.size(piece)[axis] for piece in pieces)

    def top(self):
        return self.pad(["n", "nw", "ne"], 1)

    def bottom(self):
        return self.pad(["s", "sw", "se"], 1)

    def left(self):
        return self.pad(["w", "nw", "sw"], 0)

    def right(self):
        # GRUB's names of the pieces. check-language: allow-next-line
        return self.pad(["e", "ne", "se"], 0)

    def check(self, where, expected):
        missing = [p for p in expected if p not in self.pieces]
        extra = [p for p in self.pieces if p not in expected]
        if missing:
            fail(f"{where}: {self.pattern} lacks {', '.join(missing)}")
        if extra:
            fail(f"{where}: {self.pattern} has {', '.join(extra)}, not expected")
        # GRUB stretches the sides along the content and keeps the corners: a corner has the
        # height of its row and the width of its column.
        # GRUB's names of the pieces. check-language: allow-next-line
        for row in (["nw", "n", "ne"], ["w", "c", "e"], ["sw", "s", "se"]):
            heights = {self.size(p)[1] for p in row if p in self.pieces}
            if len(heights) > 1:
                fail(f"{where}: {self.pattern} row {'/'.join(row)} of heights {sorted(heights)}")
        # GRUB's names of the pieces. check-language: allow-next-line
        for column in (["nw", "w", "sw"], ["n", "c", "s"], ["ne", "e", "se"]):
            widths = {self.size(p)[0] for p in column if p in self.pieces}
            if len(widths) > 1:
                fail(f"{where}: {self.pattern} column {'/'.join(column)} of widths {sorted(widths)}")

    def ink_rows(self):
        """The rows, from the box's top, where its top pieces draw anything."""
        rows = set()
        for piece in ("nw", "n", "ne"):
            if piece in self.pieces:
                rows |= {y for y, alpha in enumerate(self.pieces[piece][2]) if any(alpha)}
        return rows


# --- The theme -------------------------------------------------------------------------------

def parse_theme(path):
    """The components of a theme file: (type, {property: value}), in order."""
    components, current = [], None
    for line in path.read_text().splitlines():
        line = line.strip()
        if not line or line.startswith("#"):
            continue
        match = re.match(r"^\+\s*(\w+)\s*\{$", line)
        if match:
            current = (match.group(1), {})
            components.append(current)
        elif line == "}":
            current = None
        elif current is not None:
            match = re.match(r'^(\w+)\s*=\s*"?(.*?)"?$', line)
            if not match:
                fail(f"{path}: unreadable line {line!r}")
                continue
            current[1][match.group(1)] = match.group(2)
    return components


def proportional(value, where):
    """GRUB's parse_proportional_spec: (pixels, fraction in 1/65536) or None when it refuses."""
    pixels, fraction, pos = 0, 0, 0
    while pos < len(value):
        negative = False
        while pos < len(value) and value[pos] in "+-":
            negative ^= value[pos] == "-"
            pos += 1
        match = re.match(r"\d+", value[pos:])
        if not match:
            fail(f"{where}: GRUB refuses {value!r} (whole numbers only), and with it the theme")
            return None
        number = int(match.group()) * (-1 if negative else 1)
        pos += match.end()
        if pos < len(value) and value[pos] == "%":
            a, b = number * FIXED_1, 100
            fraction += (-1 if a < 0 else 1) * ((abs(a) + b // 2) // b)
            pos += 1
        else:
            pixels += number
    return pixels, fraction


def scaled(size, fraction):
    product = size * fraction
    return -((-product) // FIXED_1) if product < 0 else product // FIXED_1


class Theme:
    def __init__(self, folder, filename):
        self.folder = folder
        self.where = f"{folder.name}/{filename}"
        self.fonts = {}
        for path in sorted((folder / "fonts").glob("*.pf2")):
            font = Font(path)
            self.fonts[font.name] = font
        self.components = parse_theme(folder / filename)
        probe = re.search(r'sherlockos_probe="([^"]+)"', (folder / "fonts/terminal.cfg").read_text())
        self.probe = self.font(probe.group(1))

    def font(self, name):
        if name not in self.fonts:
            fail(f"{self.where}: no font named {name!r} in fonts/")
            return None
        return self.fonts[name]

    def opens(self, width, height):
        """Whether `terminal_output gfxterm` accepts the probe font on this screen."""
        if self.probe is None:
            return False
        columns = (width - 2 * BORDER) // self.probe.normal_width()
        rows = (height - 2 * BORDER) // self.probe.max_height
        return columns >= COLUMNS and rows >= ROWS


def layout(theme, width, height):
    """The components as GRUB places them on a screen: (kind, properties, x, y, w, h, ink)."""
    placed = []
    for kind, props in theme.components:
        where = f"{theme.where} {kind} {props.get('text', props.get('id', ''))!r}"
        specs = [proportional(props.get(key, "0"), where) for key in ("left", "top", "width", "height")]
        if None in specs:
            return []
        (lx, fx), (ly, fy), (lw, fw), (lh, fh) = specs
        x, y = scaled(width, fx) + lx, scaled(height, fy) + ly
        w, h = scaled(width, fw) + lw, scaled(height, fh) + lh
        min_w, min_h, ink, text = 0, 0, None, None
        if kind == "label":
            font = theme.font(props.get("font", ""))
            text = props.get("text", "")
            if props.get("id") == "__timeout__":
                text = text.replace("%d", str(TIMEOUT))
            if font is not None:
                min_w, min_h = font.width(text), font.height()
        elif kind == "image":
            min_w, min_h, _ = png(theme.folder / props["file"])
        elif kind == "progress_bar":
            if "text" in props:
                fail(f"{where}: a text on the bar; the countdown's text is the __timeout__ label's")
            bar = Box(theme.folder, props["bar_style"])
            hl = Box(theme.folder, props["highlight_style"])
            overlay = props.get("highlight_overlay") == "true"
            min_w = max(200, bar.left() + bar.right() + (0 if overlay else hl.left() + hl.right()))
            min_h = max(28, bar.top() + bar.bottom() + (0 if overlay else hl.top() + hl.bottom()))
        w, h = max(w, min_w), max(h, min_h)
        if kind == "label" and font is not None:
            # gui_label.c: the text from the left, the middle or the right, its baseline at the
            # font's ascent from the top.
            text_w = font.width(text)
            align = props.get("align", "left")
            left = {"left": 0, "center": (w - text_w) // 2, "right": w - text_w}[align]
            if left < 0 or left > w:
                left = 0
            ink = (x + left, y, text_w, font.height())
        placed.append((kind, props, x, y, w, h, ink))
    return placed


def overlap(a, b, gap=0):
    ax, ay, aw, ah = a
    bx, by, bw, bh = b
    return ax < bx + bw + gap and bx < ax + aw + gap and ay < by + bh + gap and by < ay + ah + gap


def name(component):
    kind, props = component[0], component[1]
    label = props.get("text") or props.get("file") or props.get("id") or ""
    return f"{kind} {label!r}" if label else kind


def check_screen(theme, width, height):
    where = f"{theme.where} at {width}x{height}"
    placed = layout(theme, width, height)
    for component in placed:
        kind, props, x, y, w, h, ink = component
        if x < 0 or y < 0 or x + w > width or y + h > height:
            fail(f"{where}: {name(component)} at {x},{y} {w}x{h} goes off the screen")
    for i, a in enumerate(placed):
        for b in placed[i + 1:]:
            # Two labels of one row (the countdown, the keys) share a box: their texts must not
            # meet. Any other two components have boxes of their own.
            if a[0] == "label" and b[0] == "label":
                ra, rb = a[6], b[6]
            else:
                ra, rb = a[2:6], b[2:6]
            if ra and rb and overlap(ra, rb):
                fail(f"{where}: {name(a)} {ra} overlaps {name(b)} {rb}")
    bars = [c for c in placed if c[0] == "progress_bar"]
    texts = [c[6] for c in placed if c[0] == "label" and c[6]]
    for kind, props, x, y, w, h, _ in bars:
        bar = Box(theme.folder, props["bar_style"])
        rows = bar.ink_rows()
        if not rows:
            fail(f"{where}: the bar draws nothing")
            continue
        top, bottom = min(rows), max(rows) + 1
        if bottom > h:
            fail(f"{where}: the bar's pill ends at {bottom} px, under its band of {h}")
        pill = (x, y + top, w, bottom - top)
        for text in texts:
            if overlap(pill, text, CLEARANCE):
                fail(f"{where}: the bar's pill {pill} is within {CLEARANCE} px of a text {text}")
    for kind, props, x, y, w, h, _ in placed:
        if kind != "boot_menu":
            continue
        item = Box(theme.folder, props["item_pixmap_style"])
        select = Box(theme.folder, props["selected_item_pixmap_style"])
        spacing, item_height = int(props["item_spacing"]), int(props["item_height"])
        padding = int(props.get("item_padding", "0"))
        # gui_list.c, get_num_shown_items.
        shown = (h + spacing - 2 * padding - max(item.top(), select.top())
                 - max(item.bottom(), select.bottom())) // (item_height + spacing)
        if shown < ENTRIES:
            fail(f"{where}: the menu shows {shown} entries, fewer than {ENTRIES}")
    return placed


def check_theme(theme):
    where = theme.where
    bars = [p for k, p in theme.components if k == "progress_bar"]
    timeouts = [p for k, p in theme.components if k == "label" and p.get("id") == "__timeout__"]
    if len(bars) != 1 or bars[0].get("id") != "__timeout__":
        fail(f"{where}: one progress_bar with the id __timeout__ expected, {len(bars)} found")
    if len(timeouts) != 1:
        fail(f"{where}: the countdown's text in one __timeout__ label, {len(timeouts)} found")
    for kind, props in theme.components:
        if kind == "boot_menu":
            for style in ("item_pixmap_style", "selected_item_pixmap_style"):
                Box(theme.folder, props[style]).check(where, PIECES)
        if kind == "progress_bar":
            bar = Box(theme.folder, props["bar_style"])
            hl = Box(theme.folder, props["highlight_style"])
            for box in (bar, hl):
                box.check(where, ["nw", "n", "ne"])
            if {p: bar.size(p) for p in bar.pieces} != {p: hl.size(p) for p in hl.pieces}:
                fail(f"{where}: the fill's pieces are not the track's, which highlight_overlay needs")
            if bar.ink_rows() != hl.ink_rows():
                fail(f"{where}: the fill's pill is not on the track's rows")


def main():
    if len(sys.argv) != 2:
        sys.exit("usage: check-layout.py <folder written by render.sh>")
    out = pathlib.Path(sys.argv[1])
    themes = {}
    for folder in ("2x", "1x", "compact"):
        for language, filename in LANGUAGES.items():
            theme = Theme(out / folder, filename)
            themes[folder, language] = theme
            check_theme(theme)
    for width, height in SCREENS:
        # sherlockos-boot-theme: scale 2 from 1600 lines. entries.cfg: the largest theme whose
        # terminal opens.
        order = (["2x"] if height >= 1600 else []) + ["1x", "compact"]
        for language in LANGUAGES:
            chosen = next((f for f in order if themes[f, language].opens(width, height)), None)
            if chosen is None:
                fail(f"{width}x{height}: no theme opens, GRUB's text menu stays")
                continue
            placed = check_screen(themes[chosen, language], width, height)
            bar = next((c for c in placed if c[0] == "progress_bar"), None)
            if language == "en" and bar:
                print(f"check-layout: {width}x{height}: {chosen}, the bar's band at "
                      f"{bar[3]}..{bar[3] + bar[5]}")
    for failure in failures:
        print(f"check-layout: {failure}", file=sys.stderr)
    if failures:
        sys.exit(1)
    print(f"check-layout: {out}: {len(SCREENS)} screens, 3 themes, 2 languages, no overlap")


if __name__ == "__main__":
    main()
