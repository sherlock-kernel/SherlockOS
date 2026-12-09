#!/usr/bin/env python3
"""Writes the boards of the game mode (docs/design/game-mode-ux.md).

Each screen is described once, on the colour roles of THEME-CLAIR.md, and written:
- as a board at the reference size (1440 x 900, scale 1), dark in `planches/` and light in
  `planches-clair/`, in the format of the other boards (inline styles, read as a specification);
- with `--previews DIR`, as plain HTML pages at 1920 x 1080 (scale 1.2) and 1280 x 720 (scale 1),
  dark and light, to be rendered to PNG by a headless browser.

Usage: boards.py [--previews DIR]
"""

import re
import sys
from pathlib import Path

HERE = Path(__file__).resolve().parent
DESIGN = HERE.parent

DARK = dict(
    name="dark", bg="#080F1C", panel="#101B2E", card="#152238", text="#EEF2F7", text2="#C5CEDB",
    text3="#A9B4C6", green="#85C595", amber="#F0C48A", salmon="#F6B5A6", ring="#85C595",
    veil="rgba(8,15,28,0.55)", scrim="8,15,28", tint="255,255,255", tint_max=1.0,
    shadow="rgba(3,8,18,0.5)", glass="rgba(16,26,44,0.96)",
)
LIGHT = dict(
    name="light", bg="#E7EDF4", panel="#FFFFFF", card="#F3F6FA", text="#14233B", text2="#46566F",
    text3="#5C6B82", green="#2E7D4F", amber="#9A6412", salmon="#B23A2A", ring="#2E7D4F",
    veil="rgba(255,255,255,0.72)", scrim="231,237,244", tint="20,35,59", tint_max=0.16,
    shadow="rgba(20,35,59,0.17)", glass="rgba(255,255,255,0.97)",
)
# The same in both themes (THEME-CLAIR.md, "Ce qui ne change pas").
GREEN = "#85C595"
ON_GREEN = "#0B1220"
CREAM = "#F4EBE3"
NAVY = "#14233B"
TITLE = "font-family: 'Space Grotesk', Inter, sans-serif"

ICONS = {
    "back": '<path d="M14 6l-6 6 6 6"></path>',
    "next": '<path d="M10 6l6 6-6 6"></path>',
    "search": '<circle cx="11" cy="11" r="6.5"></circle><path d="M16 16l4.5 4.5"></path>',
    "wifi": '<path d="M3 9.5a13 13 0 0 1 18 0M6.2 13a8.5 8.5 0 0 1 11.6 0M9.4 16.4a4 4 0 0 1 5.2 0"></path><circle cx="12" cy="19.5" r="0.6"></circle>',
    "pad": '<path d="M7 8h10a4.5 4.5 0 0 1 4.4 5.4l-.7 3.4a2.4 2.4 0 0 1-4.2 1L15 16H9l-1.5 1.8a2.4 2.4 0 0 1-4.2-1l-.7-3.4A4.5 4.5 0 0 1 7 8z"></path><path d="M7.5 11.5v2.6M6.2 12.8h2.6"></path><circle cx="16.2" cy="12.8" r="0.7"></circle>',
    "sound": '<path d="M4 10v4h3l4 3.5v-11L7 10zM15 9.5a3.5 3.5 0 0 1 0 5M17.5 7a7 7 0 0 1 0 10"></path>',
    "sun": '<circle cx="12" cy="12" r="3.5"></circle><path d="M12 3.5v2M12 18.5v2M3.5 12h2M18.5 12h2M6 6l1.4 1.4M16.6 16.6L18 18M6 18l1.4-1.4M16.6 7.4L18 6"></path>',
    "bluetooth": '<path d="M7.5 8l9 8-4.5 4V4l4.5 4-9 8"></path>',
    "gauge": '<path d="M4.5 17a8.5 8.5 0 1 1 15 0"></path><path d="M12 14l3.5-4.5"></path>',
    "power": '<path d="M12 4v7M7.2 6.8a7 7 0 1 0 9.6 0"></path>',
    "image": '<rect x="4" y="5" width="16" height="14" rx="2.5"></rect><path d="M4.5 16l4.5-4.5 3.5 3.5 2.5-2.5 4.5 4.5"></path>',
    "chat": '<path d="M5 6.5h14a1.5 1.5 0 0 1 1.5 1.5v7a1.5 1.5 0 0 1-1.5 1.5h-6.5L8 20v-3.5H5A1.5 1.5 0 0 1 3.5 15V8A1.5 1.5 0 0 1 5 6.5z"></path>',
    "desktop": '<rect x="3.5" y="5" width="17" height="11.5" rx="2"></rect><path d="M9 20h6M12 16.5V20"></path>',
    "star": '<path d="M12 4.5l2.3 4.8 5.2.7-3.8 3.6.9 5.2-4.6-2.5-4.6 2.5.9-5.2L4.5 10l5.2-.7z"></path>',
    "down": '<path d="M12 4.5v10M7.5 10.5L12 15l4.5-4.5M5.5 19h13"></path>',
    "warn": '<path d="M12 4.5l8.5 14.5h-17z"></path><path d="M12 10v4.2"></path><circle cx="12" cy="16.6" r="0.5"></circle>',
    "user": '<circle cx="12" cy="9" r="3.5"></circle><path d="M5.5 19.5a6.5 6.5 0 0 1 13 0"></path>',
    "card": '<rect x="3.5" y="7" width="15" height="9.5" rx="1.8"></rect><circle cx="9" cy="11.8" r="2.3"></circle><path d="M18.5 9.5h2M18.5 14h2M6 16.5v2.5M10 16.5v2.5"></path>',
    "moon": '<path d="M19 14.5A7.5 7.5 0 0 1 9.5 5a7.5 7.5 0 1 0 9.5 9.5z"></path>',
    "check": '<path d="M5.5 12.5l4.2 4.2 8.8-9.2"></path>',
    "pause": '<path d="M9 6v12M15 6v12"></path>',
    "close": '<path d="M6.5 6.5l11 11M17.5 6.5l-11 11"></path>',
    "window": '<rect x="4" y="5" width="16" height="14" rx="2"></rect><path d="M4 9.5h16"></path>',
}


def icon(name, size=18, color="currentColor", width=1.8):
    return (f'<svg aria-hidden="true" viewBox="0 0 24 24" style="flex: none; width: {size}px; '
            f'height: {size}px; fill: none; stroke: {color}; stroke-width: {width}; '
            f'stroke-linecap: round; stroke-linejoin: round">{ICONS[name]}</svg>')


def tint(t, a):
    return f"rgba({t['tint']},{min(a, t['tint_max']):g})"


def glyph(t, label, first=False, key=False):
    """A controller's button (a disc) or a key of the keyboard (a cap)."""
    wide = len(label) > 1
    bg = CREAM if first else tint(t, 0.14)
    fg = NAVY if first else t["text"]
    radius = "7px" if key else ("12px" if wide else "50%")
    pad = "0 7px" if (wide or key) else "0"
    return (f'<span aria-hidden="true" style="display: inline-flex; align-items: center; '
            f'justify-content: center; min-width: 24px; height: 24px; box-sizing: border-box; '
            f'padding: {pad}; border-radius: {radius}; background: {bg}; color: {fg}; '
            f'font-weight: 600; font-size: {15 if label in "≡⧉◉" else 12}px; line-height: 1; '
            f'white-space: nowrap">{label}</span>')


def hints(t, items, keys=False, left=48, bottom=24, right=None):
    """The hint bar: what each button does on the focused part, in the marks of the last input."""
    parts = []
    for i, (mark, label) in enumerate(items):
        parts.append(f'<span style="display: flex; align-items: center; gap: 8px">'
                     f'{glyph(t, mark, first=(i == 0), key=keys)}{label}</span>')
    place = f"left: {left}px" if right is None else f"right: {right}px"
    return (f'<footer style="position: absolute; {place}; bottom: {bottom}px; height: 24px; '
            f'display: flex; align-items: center; gap: 22px; color: {t["text2"]}; '
            f'font-size: 13px">{"".join(parts)}</footer>')


def header(t, active, downloads=0, search=None, offline=False):
    tabs = []
    for name in ("Accueil", "Bibliothèque", "Téléchargements"):
        badge = ""
        if name == "Téléchargements" and downloads:
            badge = (f'<span style="display: flex; align-items: center; justify-content: center; '
                     f'min-width: 22px; height: 22px; margin-left: 8px; border-radius: 11px; '
                     f'background: {GREEN}; color: {ON_GREEN}; font-size: 12px; font-weight: 600">'
                     f'{downloads}</span>')
        if name == active:
            style = f"background: {CREAM}; color: {NAVY}; font-weight: 600"
            current = ' aria-current="page"'
        else:
            style = f"color: {t['text2']}"
            current = ""
        tabs.append(f'<a href="#"{current} style="display: flex; align-items: center; height: 40px; '
                    f'padding: 0 16px; border-radius: 12px; {style}; text-decoration: none">'
                    f'{name}{badge}</a>')
    field = (f'<span style="display: flex; align-items: center; gap: 2px; color: {t["text"]}">{search}'
             f'<span aria-hidden="true" style="width: 2px; height: 20px; background: {t["ring"]}"></span></span>'
             if search else "Rechercher")
    typing = f" box-shadow: 0 0 0 3px {t['ring']};" if search else ""
    net = (f'<span style="display: flex; align-items: center; gap: 6px; color: {t["amber"]}">'
           f'{icon("wifi", 18)}Hors ligne</span>' if offline else icon("wifi", 18))
    return f'''
<header style="position: absolute; left: 48px; right: 48px; top: 24px; height: 48px; display: flex; align-items: center; justify-content: space-between">
<nav aria-label="Sections" style="display: flex; align-items: center; gap: 4px; height: 48px; padding: 0 8px; border-radius: 16px; background: {tint(t, 0.06)}">
{glyph(t, "LB")}
{"".join(tabs)}
{glyph(t, "RB")}
</nav>
<div style="display: flex; align-items: center; gap: 18px; color: {t["text2"]}">
<button style="display: flex; align-items: center; gap: 10px; height: 44px; min-width: 220px; padding: 0 12px 0 14px; border: 0; border-radius: 12px; background: {tint(t, 0.08)}; color: {t["text3"]};{typing}">{icon("search", 18)}<span style="flex: 1; text-align: left">{field}</span>{"" if search else glyph(t, "Y")}</button>
<span style="display: flex; align-items: center; gap: 6px">{icon("pad", 20)}80 %</span>
{net}
<span style="font-weight: 600; color: {t["text"]}">21:46</span>
<button aria-label="Menu" style="display: flex; align-items: center; gap: 8px; height: 44px; padding: 0 10px 0 6px; border: 0; border-radius: 22px; background: {tint(t, 0.08)}"><span style="display: flex; align-items: center; justify-content: center; width: 32px; height: 32px; border-radius: 50%; background: #326D93; color: #EEF2F7; font-weight: 600">C</span>{glyph(t, "≡")}</button>
</div>
</header>'''


# Made-up games, drawn as discs on a colour as in the capture tests: no real game's art.
GAMES = {
    "Les Rives d'Ambre": ("#326D93", "#F0C48A", "#0E1A2E"),
    "Nébuleuse": ("#2F7A52", "#14233B", "#F4EBE3"),
    "Forge du Nord": ("#F4EBE3", "#326D93", "#E8A090"),
    "Cartographe": ("#1B3F63", "#5BA3D0", "#85C595"),
    "Héliotrope": ("#E8A090", "#2B5F88", "#F4EBE3"),
    "Marées Hautes": ("#14233B", "#F0C48A", "#8FC1E8"),
    "Le Dernier Phare": ("#5BA3D0", "#0E1A2E", "#F0C48A"),
    "Sentinelles": ("#2B5F88", "#F0C48A", "#0E1A2E"),
    "Verre Fumé": ("#46566F", "#F4EBE3", "#85C595"),
    "Petit Atlas": ("#85C595", "#14233B", "#F0C48A"),
    "Onze Lunes": ("#16314F", "#F6B5A6", "#5BA3D0"),
    "Quai des Brumes Bleues": ("#8FC1E8", "#1B3F63", "#F4EBE3"),
    "Passe-Montagne": ("#F0C48A", "#14233B", "#2F7A52"),
    "Atelier 9": ("#0E1A2E", "#5BA3D0", "#F4EBE3"),
}


def art(name, w, h, radius=16, extra="", wide=False):
    """A made-up picture of `name`: two discs on its colour."""
    bg, a, b = GAMES[name]
    if wide:
        return (f'<div aria-hidden="true" style="position: relative; flex: none; width: {w}; height: {h}; '
                f'overflow: hidden; border-radius: {radius}px; background: {bg}; {extra}">'
                f'<div style="position: absolute; right: 8%; top: -50%; width: 44%; aspect-ratio: 1; '
                f'border-radius: 50%; background: {a}"></div>'
                f'<div style="position: absolute; left: -10%; bottom: -120%; width: 62%; aspect-ratio: 1; '
                f'border-radius: 50%; background: {b}"></div></div>')
    return (f'<div aria-hidden="true" style="position: relative; flex: none; width: {w}; height: {h}; '
            f'overflow: hidden; border-radius: {radius}px; background: {bg}; {extra}">'
            f'<div style="position: absolute; left: 30%; top: -18%; width: 78%; aspect-ratio: 1; '
            f'border-radius: 50%; background: {a}"></div>'
            f'<div style="position: absolute; left: -22%; bottom: -30%; width: 86%; aspect-ratio: 1; '
            f'border-radius: 50%; background: {b}"></div></div>')


def backdrop(t, name, opacity=0.6, blur=40):
    """Behind a screen: the focused game's picture, blurred, under a scrim of the page's colour."""
    bg, a, b = GAMES[name]
    return f'''
<div aria-hidden="true" style="position: absolute; inset: -80px; opacity: {opacity}; filter: blur({blur}px); background: {bg}">
<div style="position: absolute; right: 4%; top: -10%; width: 42%; aspect-ratio: 1; border-radius: 50%; background: {a}"></div>
<div style="position: absolute; left: 6%; bottom: -30%; width: 46%; aspect-ratio: 1; border-radius: 50%; background: {b}"></div>
</div>
<div aria-hidden="true" style="position: absolute; inset: 0; background: linear-gradient(180deg, rgba({t["scrim"]},0.45) 0%, rgba({t["scrim"]},0.9) 55%, {t["bg"]} 100%)"></div>'''


def big_art(t, name, height):
    """A game's sharp picture across the top of a page, melting into the page."""
    bg, a, b = GAMES[name]
    return f'''
<div aria-hidden="true" style="position: absolute; left: 0; right: 0; top: 0; height: {height}; overflow: hidden; background: {bg}">
<div style="position: absolute; right: 6%; top: -34%; width: 34%; aspect-ratio: 1; border-radius: 50%; background: {a}"></div>
<div style="position: absolute; left: 4%; top: 30%; width: 44%; aspect-ratio: 1; border-radius: 50%; background: {b}; opacity: 0.85"></div>
<div style="position: absolute; inset: 0; background: linear-gradient(180deg, rgba({t["scrim"]},0) 0%, rgba({t["scrim"]},0.55) 55%, {t["bg"]} 100%)"></div>
</div>'''


def button(t, label, kind="plain", focused=False, ic=None, height=52, size=15, mark=None):
    if kind == "primary":
        look = f"background: {GREEN}; color: {ON_GREEN}; font-weight: 600; font-size: {size + 2}px"
    elif kind == "danger":
        look = f"background: {tint(t, 0.08)}; color: {t['salmon']}; font-size: {size}px"
    elif kind == "veil":
        look = f"background: {t['veil']}; color: {t['text']}; font-size: {size}px"
    else:
        look = f"background: {tint(t, 0.08)}; color: {t['text']}; font-size: {size}px"
    ring = f"box-shadow: 0 0 0 3px {CREAM if kind == 'primary' else t['ring']};" if focused else ""
    inner = (icon(ic, 18) if ic else "") + (glyph(t, mark) if mark else "") + label
    return (f'<button style="display: flex; align-items: center; gap: 10px; height: {height}px; '
            f'padding: 0 24px; border: 0; border-radius: 14px; white-space: nowrap; {look}; {ring}">'
            f'{inner}</button>')


def cover(t, name, w, focused=False, state=None, dim=False, progress=None, dot=False):
    """A cover of the library, 2 by 3, its name under it and its state when it has one to say."""
    ring = (f"box-shadow: 0 0 0 3px {t['ring']}, 0 14px 36px rgba(133,197,149,0.28); "
            f"transform: scale(1.07);") if focused else ""
    extra = ring + (" opacity: 0.45;" if dim else "")
    bar = ""
    if progress is not None:
        bar = (f'<div style="position: absolute; left: 10px; right: 10px; top: calc({w}px * 1.5 - 18px); '
               f'height: 8px; border-radius: 4px; background: rgba(8,15,28,0.6)"><div style="width: '
               f'{progress}%; height: 100%; border-radius: 4px; background: {GREEN}"></div></div>')
    line = ""
    if state:
        mark = (f'<span aria-hidden="true" style="width: 8px; height: 8px; border-radius: 50%; '
                f'background: {GREEN}"></span>' if dot else "")
        color = t["green"] if dot else t["text3"]
        line = (f'<span style="display: flex; align-items: center; gap: 6px; font-size: 12.5px; '
                f'color: {color}">{mark}{state}</span>')
    return (f'<a href="#" style="position: relative; display: flex; flex-direction: column; gap: 14px; '
            f'width: {w}px; flex: none; color: {t["text"]}; text-decoration: none">'
            f'{art(name, f"{w}px", f"{w * 1.5:g}px", 16, extra)}{bar}'
            f'<span style="font-weight: 600; white-space: nowrap; overflow: hidden; '
            f'text-overflow: ellipsis">{name}</span>{line}</a>')


def tile(t, name, w=248, h=116, note=None, focused=False):
    """A wide tile of a home shelf: the game's header picture, its name under it."""
    ring = f"box-shadow: 0 0 0 3px {t['ring']};" if focused else ""
    sub = (f'<span style="font-size: 12.5px; color: {t["text3"]}">{note}</span>' if note else "")
    return (f'<a href="#" style="display: flex; flex-direction: column; gap: 6px; width: {w}px; '
            f'flex: none; color: {t["text"]}; text-decoration: none">'
            f'{art(name, f"{w}px", f"{h}px", 14, ring, wide=True)}'
            f'<span style="font-weight: 600; white-space: nowrap; overflow: hidden; '
            f'text-overflow: ellipsis">{name}</span>{sub}</a>')


def shelf(t, title, tiles, note=None):
    side = (f'<span style="color: {t["text3"]}; font-size: 13px">{note}</span>' if note else "")
    return (f'<section aria-label="{title}" style="display: flex; flex-direction: column; gap: 12px">'
            f'<div style="display: flex; align-items: baseline; justify-content: space-between">'
            f'<h2 style="margin: 0; {TITLE}; font-size: 20px; font-weight: 600">{title}</h2>{side}</div>'
            f'<div style="display: flex; gap: 16px">{"".join(tiles)}</div></section>')


def row(t, label, value=None, focused=False, ic=None, color=None, sub=None, chevron=False,
        toggle=None, height=52):
    """A row of a panel: a label, and its value, its switch or the way into its choices."""
    ring = f"box-shadow: 0 0 0 3px {t['ring']};" if focused else ""
    fg = color or t["text"]
    right = ""
    if value is not None:
        right += f'<span style="color: {t["text3"]}; white-space: nowrap">{value}</span>'
    if toggle is not None:
        knob = "left: 20px" if toggle else "left: 2px"
        track = GREEN if toggle else tint(t, 0.16)
        right += (f'<span role="switch" aria-checked="{str(toggle).lower()}" style="position: relative; '
                  f'flex: none; width: 44px; height: 26px; border-radius: 13px; background: {track}">'
                  f'<span style="position: absolute; top: 2px; {knob}; width: 22px; height: 22px; '
                  f'border-radius: 50%; background: #FFFFFF"></span></span>')
    if chevron:
        right += icon("next", 16, t["text3"])
    words = f'<span style="white-space: nowrap">{label}</span>'
    if sub:
        words = (f'<span style="display: flex; flex-direction: column; gap: 2px"><span>{label}</span>'
                 f'<span style="font-size: 12.5px; color: {t["text3"]}">{sub}</span></span>')
        height = max(height, 64)
    return (f'<div style="display: flex; align-items: center; gap: 12px; min-height: {height}px; '
            f'box-sizing: border-box; padding: 6px 14px; border-radius: 14px; '
            f'background: {tint(t, 0.06)}; color: {fg}; {ring}">'
            f'{icon(ic, 20) if ic else ""}{words}<span style="flex: 1"></span>'
            f'<span style="display: flex; align-items: center; gap: 10px">{right}</span></div>')


def slider(t, label, value, ic, focused=False):
    ring = f"box-shadow: 0 0 0 3px {t['ring']};" if focused else ""
    return (f'<div style="display: flex; flex-direction: column; gap: 10px; padding: 12px 14px 14px; '
            f'border-radius: 14px; background: {tint(t, 0.06)}; {ring}">'
            f'<div style="display: flex; align-items: center; gap: 12px">{icon(ic, 20)}<span>{label}</span>'
            f'<span style="flex: 1"></span><span style="color: {t["text3"]}">{value} %</span></div>'
            f'<div style="height: 6px; border-radius: 3px; background: {tint(t, 0.12)}"><div style="width: '
            f'{value}%; height: 100%; border-radius: 3px; background: {GREEN}"></div></div></div>')


def group(t, title):
    return (f'<span style="margin: 8px 2px 0; font-size: 12px; font-weight: 600; letter-spacing: 0.08em; '
            f'text-transform: uppercase; color: {t["text3"]}">{title}</span>')


def side_panel(t, title, body, sub=None, right="", foot=None, width=440):
    """The panel every menu uses: it slides in from the right over the dimmed screen."""
    under = (f'<span style="color: {t["text3"]}; font-size: 13px">{sub}</span>' if sub else "")
    return f'''
<div aria-hidden="true" style="position: absolute; inset: 0; background: {t["veil"]}"></div>
<aside aria-label="{title}" style="position: absolute; right: 24px; top: 24px; bottom: 24px; width: {width}px; box-sizing: border-box; display: flex; flex-direction: column; gap: 8px; padding: 22px 20px 16px; border-radius: 24px; background: {t["panel"]}; border: 1px solid {tint(t, 0.09)}; box-shadow: 0 28px 70px {t["shadow"]}">
<div style="display: flex; align-items: center; justify-content: space-between; margin-bottom: 6px">
<div style="display: flex; flex-direction: column; gap: 2px"><h2 style="margin: 0; {TITLE}; font-size: 20px; font-weight: 600">{title}</h2>{under}</div>
<div style="display: flex; align-items: center; gap: 12px; color: {t["text2"]}">{right}</div>
</div>
{body}
<span style="flex: 1"></span>
{foot or ""}
</aside>'''


def panel_hints(t, items):
    parts = "".join(f'<span style="display: flex; align-items: center; gap: 8px">'
                    f'{glyph(t, m, first=(i == 0))}{l}</span>' for i, (m, l) in enumerate(items))
    return (f'<div style="display: flex; align-items: center; gap: 20px; height: 28px; '
            f'color: {t["text2"]}; font-size: 13px">{parts}</div>')


def crumb(t, where):
    """Where B leads, named: the back button of a second level."""
    return (f'<a href="#" style="position: absolute; left: 48px; top: 24px; display: flex; '
            f'align-items: center; gap: 8px; height: 44px; padding: 0 16px 0 10px; border-radius: 12px; '
            f'background: {t["veil"]}; color: {t["text"]}; text-decoration: none">'
            f'{icon("back", 18)}{where}</a>')


def banner(t, text, action=None, kind="warn", top=84):
    color = t["salmon"] if kind == "error" else t["amber"]
    act = (f'<button style="height: 36px; padding: 0 16px; border: 0; border-radius: 10px; '
           f'background: {tint(t, 0.10)}; color: {t["text"]}">{action}</button>' if action else "")
    return (f'<div role="status" style="position: absolute; left: 48px; right: 48px; top: {top}px; '
            f'display: flex; align-items: center; gap: 12px; min-height: 52px; box-sizing: border-box; '
            f'padding: 8px 10px 8px 16px; border-radius: 14px; background: {t["panel"]}; '
            f'border: 1px solid {tint(t, 0.09)}; color: {t["text"]}">'
            f'{icon("warn", 20, color)}<span style="flex: 1">{text}</span>{act}</div>')


def figures(t, pairs):
    cells = "".join(
        f'<div style="display: flex; flex-direction: column; gap: 4px"><span style="font-size: 12px; '
        f'font-weight: 600; letter-spacing: 0.08em; text-transform: uppercase; color: {t["text3"]}">'
        f'{k}</span><span style="{TITLE}; font-size: 22px; font-weight: 600">{v}</span></div>'
        for k, v in pairs)
    return f'<div style="display: flex; gap: 36px">{cells}</div>'


# ---------------------------------------------------------------------------------------------
# The screens. Each takes the theme and the logical size (the screen's size over its scale).


def home(t, w, h):
    hero_h = max(260, min(388, round(h * 0.43)))
    recent = ["Nébuleuse", "Forge du Nord", "Cartographe", "Héliotrope", "Marées Hautes",
              "Le Dernier Phare", "Sentinelles"]
    notes = ["Hier", "Il y a 3 jours", "Il y a 5 jours", "Il y a 2 semaines", "Le mois dernier", "", ""]
    favorites = ["Petit Atlas", "Onze Lunes", "Verre Fumé", "Atelier 9", "Passe-Montagne",
                 "Quai des Brumes Bleues"]
    bg, a, b = GAMES["Les Rives d'Ambre"]
    return f'''
{backdrop(t, "Les Rives d'Ambre", 0.5)}
{header(t, "Accueil", downloads=1)}
<main style="position: absolute; left: 48px; right: 48px; top: 96px; bottom: 60px; overflow: hidden; display: flex; flex-direction: column; gap: 22px">
<section aria-label="Reprendre" style="position: relative; flex: none; height: {hero_h}px; overflow: hidden; border-radius: 24px; background: {bg}">
<div aria-hidden="true" style="position: absolute; right: 6%; top: -30%; width: 34%; aspect-ratio: 1; border-radius: 50%; background: {a}"></div>
<div aria-hidden="true" style="position: absolute; right: 30%; bottom: -60%; width: 40%; aspect-ratio: 1; border-radius: 50%; background: {b}"></div>
<div aria-hidden="true" style="position: absolute; inset: 0; background: linear-gradient(90deg, rgba({t["scrim"]},0.82) 0%, rgba({t["scrim"]},0.5) 38%, rgba({t["scrim"]},0) 62%)"></div>
<div style="position: absolute; left: 40px; bottom: 36px; display: flex; flex-direction: column; gap: 12px">
<span style="font-size: 12px; font-weight: 600; letter-spacing: 0.08em; text-transform: uppercase; color: {t["text2"]}">Reprendre</span>
<h1 style="margin: 0; {TITLE}; font-size: 44px; line-height: 1.05; font-weight: 600; letter-spacing: -0.01em">Les Rives d'Ambre</h1>
<span style="color: {t["text2"]}">Dernière partie hier · 35 h de jeu</span>
<div style="display: flex; gap: 10px; margin-top: 8px">
{button(t, "Jouer", "primary", focused=True, ic="play")}
{button(t, "Options", "veil", mark="X")}
</div>
</div>
</section>
{shelf(t, "Récents", [tile(t, n, note=notes[i]) for i, n in enumerate(recent)])}
{shelf(t, "Favoris", [tile(t, n) for n in favorites])}
</main>
{hints(t, [("A", "Jouer"), ("X", "Options"), ("Y", "Rechercher"), ("≡", "Menu")])}'''


def library(t, w, h, search=None):
    columns = int((w - 96 + 16) // (176 + 16))
    cw = (w - 96 - 16 * (columns - 1)) / columns
    cw = int(cw)
    names = list(GAMES)
    states = {
        "Nébuleuse": dict(state="En cours", dot=True),
        "Cartographe": dict(state="Mise à jour"),
        "Le Dernier Phare": dict(state="24 %", progress=24),
        "Sentinelles": dict(state="En attente", dim=True),
        "Verre Fumé": dict(state="Non installé", dim=True),
        "Onze Lunes": dict(state="Non installé", dim=True),
        "Atelier 9": dict(state="Non installé", dim=True),
    }
    cells = []
    if search:
        names = ["Nébuleuse", "Onze Lunes"]
    for i, n in enumerate(names):
        if search:
            cells.append(tile(t, n, note=states[n]["state"]))
        else:
            cells.append(cover(t, n, cw, focused=(i == 1), **states.get(n, {})))
    if search:
        bar = f'<span style="color: {t["text2"]}">2 jeux pour « {search} »</span>'
    else:
        seg = "".join(
            f'<button aria-pressed="{str(i == 0).lower()}" style="height: 36px; padding: 0 14px; border: 0; '
            f'border-radius: 9px; background: {CREAM if i == 0 else "none"}; '
            f'color: {NAVY if i == 0 else t["text2"]}; font-weight: {600 if i == 0 else 400}">{s}</button>'
            for i, s in enumerate(["Tous", "Installés", "Favoris"]))
        bar = (f'<div role="group" aria-label="Filtre" style="display: flex; gap: 2px; padding: 4px; '
               f'border-radius: 12px; background: {tint(t, 0.08)}">{seg}</div>'
               f'<button style="display: flex; align-items: center; gap: 8px; height: 44px; padding: 0 14px; '
               f'border: 0; border-radius: 12px; background: {tint(t, 0.08)}; color: {t["text"]}">'
               f'<span style="color: {t["text3"]}">Trier par</span>Dernière partie{glyph(t, "⧉")}</button>'
               f'<span style="flex: 1"></span><span style="color: {t["text3"]}">14 jeux, 8 installés</span>')
    keyboard = ""
    bottom = 60
    marks = [("A", "Ouvrir"), ("X", "Options"), ("Y", "Rechercher"), ("⧉", "Trier et filtrer"),
             ("LT RT", "Page"), ("≡", "Menu")]
    if search:
        keyboard = osk(t, w, search)
        marks = [("A", "Taper"), ("X", "Effacer"), ("Y", "Espace"), ("≡", "Voir les résultats"),
                 ("B", "Annuler")]
    return f'''
{backdrop(t, "Nébuleuse", 0.35)}
{header(t, "Bibliothèque", downloads=1, search=search)}
<div style="position: absolute; left: 48px; right: 48px; top: 96px; height: 44px; display: flex; align-items: center; gap: 12px">{bar}</div>
<main style="position: absolute; left: 36px; right: 36px; top: 152px; bottom: {bottom}px; overflow: hidden; padding: 14px 12px 0">
<div style="display: flex; flex-wrap: {"nowrap" if search else "wrap"}; gap: 26px 16px">{"".join(cells)}</div>
</main>
{keyboard}
{hints(t, marks)}'''


def osk(t, w, text):
    """The on-screen keyboard: only when the controller was used last."""
    rows = ["1234567890", "azertyuiop", "qsdfghjklm", "wxcvbn'éèà"]
    lines = []
    for r, keys in enumerate(rows):
        cells = "".join(
            f'<span style="display: flex; align-items: center; justify-content: center; flex: 1; '
            f'height: 44px; border-radius: 10px; background: {tint(t, 0.08)}; font-size: 17px; '
            f'{"box-shadow: 0 0 0 3px " + t["ring"] + ";" if (r == 1 and k == "e") else ""}">{k}</span>'
            for k in keys)
        lines.append(f'<div style="display: flex; gap: 8px">{cells}</div>')
    last = "".join(
        f'<span style="display: flex; align-items: center; justify-content: center; flex: {f}; height: 44px; '
        f'border-radius: 10px; background: {bg}; color: {fg}; font-size: 15px; font-weight: {wt}">{k}</span>'
        for k, f, bg, fg, wt in [("Maj", 1.5, tint(t, 0.08), t["text"], 400),
                                 ("Espace", 5, tint(t, 0.08), t["text"], 400),
                                 ("Effacer", 1.5, tint(t, 0.08), t["text"], 400),
                                 ("Voir les résultats", 2.6, GREEN, ON_GREEN, 600)])
    lines.append(f'<div style="display: flex; gap: 8px">{last}</div>')
    return f'''
<section aria-label="Clavier" style="position: absolute; left: 50%; bottom: 60px; width: 760px; margin-left: -380px; box-sizing: border-box; display: flex; flex-direction: column; gap: 8px; padding: 16px; border-radius: 24px; background: {t["panel"]}; border: 1px solid {tint(t, 0.09)}; box-shadow: 0 28px 70px {t["shadow"]}">
{"".join(lines)}
</section>'''


def search(t, w, h):
    return library(t, w, h, search="ne")


def page_body(t, name, h, state, primary, others, sub=None, rows=None, progress=None, facts=None):
    info = rows or [("Système", "Windows, avec Proton 9"), ("Carte graphique", "Dédiée NVIDIA"),
                    ("Emplacement", "Disque interne · 212 Go libres"),
                    ("Dernier lancement", "Hier, sans erreur")]
    lines = "".join(
        f'<div style="display: flex; align-items: center; justify-content: space-between; gap: 16px; '
        f'height: 46px; border-top: 1px solid {tint(t, 0.07)}"><span style="color: {t["text2"]}">{k}</span>'
        f'<span style="font-weight: 600; white-space: nowrap">{v}</span></div>' for k, v in info)
    bar = ""
    if progress is not None:
        bar = (f'<div style="width: 520px; height: 8px; border-radius: 4px; background: {tint(t, 0.12)}">'
               f'<div style="width: {progress}%; height: 100%; border-radius: 4px; background: {GREEN}">'
               f'</div></div>')
    under = f'<span style="color: {t["text2"]}">{sub}</span>' if sub else ""
    return f'''
{big_art(t, name, "62%")}
{crumb(t, "Bibliothèque")}
<main style="position: absolute; left: 48px; right: 48px; bottom: 72px; display: flex; align-items: flex-end; justify-content: space-between; gap: 48px">
<div style="display: flex; flex-direction: column; gap: 16px; min-width: 0">
<h1 style="margin: 0; {TITLE}; font-size: 44px; line-height: 1.05; font-weight: 600; letter-spacing: -0.01em">{name}</h1>
<span style="display: flex; align-items: center; gap: 8px; font-weight: 600">{state}</span>
{bar}{under}
<div style="display: flex; gap: 10px; margin-top: 4px">{primary}{"".join(others)}</div>
<div style="margin-top: 12px">{figures(t, facts or [("Temps de jeu", "35 h"), ("Dernière partie", "Hier"), ("Taille", "12,7 Go")])}</div>
</div>
<aside aria-label="Sur cet ordinateur" style="flex: none; width: 400px; box-sizing: border-box; padding: 18px 20px 8px; border-radius: 24px; background: {t["panel"]}; border: 1px solid {tint(t, 0.09)}">
<h2 style="margin: 0 0 12px; {TITLE}; font-size: 20px; font-weight: 600">Sur cet ordinateur</h2>
{lines}
</aside>
</main>'''


def page(t, w, h):
    state = (f'<span aria-hidden="true" style="width: 8px; height: 8px; border-radius: 50%; '
             f'background: {GREEN}"></span><span style="color: {t["green"]}">Installé</span>')
    return page_body(
        t, "Nébuleuse", h, state, button(t, "Jouer", "primary", focused=True, ic="play"),
        [button(t, "Options", mark="X"), button(t, "Ajouter aux favoris", ic="star")],
    ) + hints(t, [("A", "Jouer"), ("X", "Options"), ("B", "Bibliothèque")])


def page_install(t, w, h):
    state = f'<span style="color: {t["text2"]}">Téléchargement · 24 %</span>'
    return page_body(
        t, "Le Dernier Phare", h, state,
        button(t, "Mettre en pause", focused=True, ic="pause"), [button(t, "Annuler", "danger")],
        sub="6,1 Go sur 24,4 Go · 31 Mo/s · encore 9 min", progress=24,
        facts=[("Taille", "24,4 Go")],
        rows=[("Système", "Windows, avec Proton 9"), ("Carte graphique", "Dédiée NVIDIA"),
              ("Emplacement", "Disque interne · 212 Go libres"), ("Dernier lancement", "Jamais lancé")],
    ) + hints(t, [("A", "Mettre en pause"), ("B", "Bibliothèque")])


def options(t, w, h):
    state = (f'<span aria-hidden="true" style="width: 8px; height: 8px; border-radius: 50%; '
             f'background: {GREEN}"></span><span style="color: {t["green"]}">Installé</span>')
    under = page_body(t, "Nébuleuse", h, state, button(t, "Jouer", "primary", ic="play"),
                      [button(t, "Options", mark="X"), button(t, "Ajouter aux favoris", ic="star")])
    body = "".join([
        row(t, "Ajouter aux favoris", ic="star", focused=True),
        group(t, "Lancement"),
        row(t, "Carte graphique", "Automatique", ic="card", chevron=True),
        row(t, "Version de Proton", "Celle de Steam", ic="window", chevron=True),
        row(t, "Compteur de performances", ic="gauge", toggle=False),
        row(t, "Demander à Sherlock", ic="search", chevron=True,
            sub="Il lit le journal du dernier lancement."),
        group(t, "Fichiers"),
        row(t, "Vérifier les fichiers", ic="check"),
        row(t, "Ouvrir dans Steam", ic="window"),
        row(t, "Désinstaller", ic="close", color=t["salmon"]),
    ])
    return under + side_panel(t, "Options", body, sub="Nébuleuse",
                              foot=panel_hints(t, [("A", "Choisir"), ("B", "Fermer")]))


def downloads(t, w, h):
    def item(name, title_right, body, focused=False):
        ring = f"box-shadow: 0 0 0 3px {t['ring']};" if focused else ""
        return (f'<div style="display: flex; align-items: center; gap: 20px; min-height: 112px; '
                f'box-sizing: border-box; padding: 12px 16px 12px 12px; border-radius: 20px; '
                f'background: {t["panel"]}; border: 1px solid {tint(t, 0.09)}; {ring}">'
                f'{art(name, "60px", "88px", 10)}'
                f'<div style="flex: 1; min-width: 0; display: flex; flex-direction: column; gap: 8px">'
                f'<span style="font-weight: 600; font-size: 16px">{name}</span>{body}</div>'
                f'<div style="display: flex; gap: 10px">{title_right}</div></div>')
    active = item(
        "Le Dernier Phare",
        button(t, "Mettre en pause", ic="pause", height=44, size=14) + button(t, "Annuler", "danger", height=44, size=14),
        f'<div style="height: 8px; border-radius: 4px; background: {tint(t, 0.12)}"><div style="width: 24%; '
        f'height: 100%; border-radius: 4px; background: {GREEN}"></div></div>'
        f'<span style="color: {t["text2"]}">24 % · 6,1 Go sur 24,4 Go · 31 Mo/s · encore 9 min</span>',
        focused=True)
    queued = item("Sentinelles", button(t, "Annuler", "danger", height=44, size=14),
                  f'<span style="color: {t["text2"]}">En attente · 8,2 Go</span>')
    update = item("Cartographe", button(t, "Annuler", "danger", height=44, size=14),
                  f'<span style="color: {t["text2"]}">Mise à jour en attente · 1,4 Go</span>')
    done = item("Héliotrope", button(t, "Jouer", "primary", ic="play", height=44, size=13),
                f'<span style="color: {t["green"]}">Installé à 21:12</span>')
    return f'''
{backdrop(t, "Le Dernier Phare", 0.3)}
{header(t, "Téléchargements", downloads=3)}
<main style="position: absolute; left: 40px; right: 40px; top: 92px; bottom: 60px; overflow: hidden; display: flex; flex-direction: column; gap: 12px; padding: 4px 8px">
{group(t, "En cours")}
{active}
{group(t, "À suivre")}
{queued}
{update}
{group(t, "Terminés")}
{done}
</main>
{hints(t, [("A", "Ouvrir le jeu"), ("X", "Options"), ("Y", "Rechercher"), ("≡", "Menu")])}'''


def steam_window(t, w=540, h=250, label="Fenêtre de Steam"):
    """Where a window of Steam shows: drawn by Steam, never by us."""
    return (f'<div style="display: flex; align-items: center; justify-content: center; width: {w}px; '
            f'height: {h}px; box-sizing: border-box; border-radius: 12px; '
            f'border: 2px dashed {tint(t, 0.16)}; background: {t["panel"]}; color: {t["text3"]}">'
            f'{label}</div>')


def launch(t, w, h):
    return f'''
{backdrop(t, "Nébuleuse", 0.75, 24)}
<main style="position: absolute; inset: 0; display: flex; flex-direction: column; align-items: center; justify-content: center; gap: 18px; text-align: center">
<h1 style="margin: 0; {TITLE}; font-size: 44px; font-weight: 600; letter-spacing: -0.01em">Nébuleuse</h1>
<span style="display: flex; align-items: center; gap: 10px; font-size: 16px; font-weight: 600; color: {t["amber"]}">{icon("warn", 20)}Steam attend une réponse</span>
<span style="color: {t["text2"]}; font-size: 16px">Réponds dans la fenêtre de Steam pour lancer le jeu.</span>
{steam_window(t, 540, min(280, h - 470))}
</main>
<footer style="position: absolute; left: 0; right: 0; bottom: 24px; display: flex; justify-content: center; gap: 22px; color: {t["text2"]}; font-size: 13px"><span style="display: flex; align-items: center; gap: 8px">{glyph(t, "B", first=True)}Annuler le lancement</span><span style="display: flex; align-items: center; gap: 8px">{glyph(t, "◉")}Accès rapide</span></footer>'''


def launch_failed(t, w, h):
    return f'''
{backdrop(t, "Nébuleuse", 0.55, 24)}
<main style="position: absolute; inset: 0; display: flex; flex-direction: column; align-items: center; justify-content: center; gap: 16px; text-align: center">
{icon("warn", 44, t["salmon"], 1.6)}
<h1 style="margin: 0; {TITLE}; font-size: 36px; font-weight: 600; letter-spacing: -0.01em">Le lancement de Nébuleuse a échoué</h1>
<span style="max-width: 620px; color: {t["text2"]}; font-size: 16px">Le jeu s'est fermé après 8 secondes. Sherlock peut lire son journal et proposer un correctif.</span>
<div style="display: flex; gap: 10px; margin-top: 14px">
{button(t, "Demander à Sherlock", "primary", focused=True)}
{button(t, "Réessayer")}
{button(t, "Retour")}
</div>
</main>
<footer style="position: absolute; left: 0; right: 0; bottom: 24px; display: flex; justify-content: center; gap: 22px; color: {t["text2"]}; font-size: 13px"><span style="display: flex; align-items: center; gap: 8px">{glyph(t, "A", first=True)}Choisir</span><span style="display: flex; align-items: center; gap: 8px">{glyph(t, "B")}Retour</span></footer>'''


def game_behind(name):
    """A running game behind the Quick Access menu: a made-up frame, no real game."""
    bg, a, b = GAMES[name]
    return f'''
<div aria-hidden="true" style="position: absolute; inset: 0; overflow: hidden; background: {bg}">
<div style="position: absolute; left: -6%; bottom: -55%; width: 62%; aspect-ratio: 1; border-radius: 50%; background: {b}; opacity: 0.8"></div>
<div style="position: absolute; left: 44%; top: -30%; width: 50%; aspect-ratio: 1; border-radius: 50%; background: {a}"></div>
</div>'''


def quick(t, w, h):
    small = h < 800
    strip = (f'<div style="display: flex; align-items: center; gap: 12px; padding: 10px; border-radius: 14px; '
             f'background: {tint(t, 0.06)}">{art("Nébuleuse", "40px", "60px", 8)}'
             f'<div style="flex: 1; display: flex; flex-direction: column; gap: 2px"><span style="font-weight: 600">'
             f'Nébuleuse</span><span style="font-size: 12.5px; color: {t["text3"]}">En cours depuis 42 min</span></div></div>'
             f'<div style="display: flex; gap: 8px">'
             f'<div style="flex: 1; display: flex">{button(t, "Revenir au jeu", "primary", focused=True, height=48, size=13)}</div>'
             f'{button(t, "Quitter le jeu", "danger", height=48, size=14)}</div>')
    two = lambda a, b: f'<div style="display: grid; grid-template-columns: 1fr 1fr; gap: 8px">{a}{b}</div>'
    hh = 46 if small else 52
    body = "".join([
        strip,
        slider(t, "Son", 65, "sound"),
        slider(t, "Luminosité", 80, "sun"),
        two(row(t, "Wi-Fi", toggle=True, ic="wifi", height=hh), row(t, "Bluetooth", toggle=True, ic="bluetooth", height=hh)),
        "" if small else group(t, "Performances"),
        row(t, "Limite d'images", "60 par seconde", ic="gauge", chevron=True, height=hh),
        row(t, "Énergie", "Performance", ic="power", chevron=True, height=hh),
        "" if small else row(t, "Compteur de performances", ic="gauge", toggle=False, height=hh),
        "" if small else group(t, "Outils"),
        two(row(t, "Capture", ic="image", height=hh), row(t, "Discord", ic="chat", height=hh)),
    ])
    foot = (row(t, "Revenir au bureau", ic="desktop", chevron=True, height=hh)
            + f'<div style="height: 4px"></div>'
            + panel_hints(t, [("A", "Choisir"), ("B", "Fermer")]))
    right = f'<span style="display: flex; align-items: center; gap: 6px">{icon("pad", 18)}80 %</span><span style="font-weight: 600; color: {t["text"]}">21:46</span>'
    return game_behind("Nébuleuse") + side_panel(t, "Accès rapide", body, right=right, foot=foot)


def menu(t, w, h):
    small = h < 800
    hh = 46 if small else 52
    who = (f'<div style="display: flex; align-items: center; gap: 14px; padding: 12px 14px; border-radius: 14px; '
           f'background: {tint(t, 0.06)}; box-shadow: 0 0 0 3px {t["ring"]}">'
           f'<span style="display: flex; align-items: center; justify-content: center; width: 44px; height: 44px; '
           f'border-radius: 50%; background: #326D93; color: #EEF2F7; font-weight: 600; font-size: 18px">C</span>'
           f'<div style="flex: 1; display: flex; flex-direction: column; gap: 2px"><span style="font-weight: 600">'
           f'Camille</span><span style="font-size: 12.5px; color: {t["green"]}">Compte Steam · connecté</span></div>'
           f'{icon("next", 16, t["text3"])}</div>')
    body = "".join([
        who,
        group(t, "Mode jeu"),
        row(t, "Manettes", "1 connectée", ic="pad", chevron=True, height=hh),
        row(t, "Carte graphique", "Automatique", ic="card", chevron=True, height=hh),
        row(t, "Discord", "Installé", ic="chat", chevron=True, height=hh),
        row(t, "Ouvrir Steam", ic="window", height=hh),
        group(t, "Ordinateur"),
        row(t, "Revenir au bureau", ic="desktop", height=hh),
        row(t, "Mettre en veille", ic="moon", height=hh),
        row(t, "Éteindre", ic="power", height=hh),
    ])
    return home(t, w, h) + side_panel(
        t, "Menu", body, foot=panel_hints(t, [("A", "Choisir"), ("B", "Fermer")]))


def controllers(t, w, h):
    def pad_card(name, how, charge, focused=False, me=False):
        ring = f"box-shadow: 0 0 0 3px {t['ring']};" if focused else ""
        tag = (f'<span style="padding: 3px 9px; border-radius: 8px; background: rgba(133,197,149,0.16); '
               f'color: {t["green"]}; font-size: 12.5px; font-weight: 600">Utilisée</span>' if me else "")
        return (f'<div style="display: flex; align-items: center; gap: 18px; min-height: 96px; '
                f'box-sizing: border-box; padding: 14px 16px 14px 20px; border-radius: 20px; '
                f'background: {t["panel"]}; border: 1px solid {tint(t, 0.09)}; {ring}">'
                f'<span style="display: flex; align-items: center; justify-content: center; width: 52px; '
                f'height: 52px; border-radius: 14px; background: {tint(t, 0.08)}">{icon("pad", 30)}</span>'
                f'<div style="flex: 1; display: flex; flex-direction: column; gap: 4px">'
                f'<span style="display: flex; align-items: center; gap: 10px; font-weight: 600; font-size: 16px">'
                f'{name}{tag}</span><span style="color: {t["text2"]}">{how} · {charge}</span></div>'
                f'{button(t, "Tester la vibration", height=44, size=14)}</div>')
    marks = "".join(
        f'<div style="display: flex; align-items: center; gap: 12px; height: 40px">{glyph(t, m)}'
        f'<span style="color: {t["text2"]}">{l}</span></div>'
        for m, l in [("A", "Choisir"), ("B", "Retour"), ("X", "Options du jeu"), ("Y", "Rechercher"),
                     ("LB RB", "Changer de section"), ("≡", "Menu"),
                     ("◉", "Accès rapide, même pendant un jeu")])
    return f'''
{backdrop(t, "Cartographe", 0.25)}
{crumb(t, "Retour")}
<main style="position: absolute; left: 48px; right: 48px; top: 96px; bottom: 60px; display: flex; gap: 24px; overflow: hidden">
<div style="flex: 1; display: flex; flex-direction: column; gap: 12px">
<h1 style="margin: 0 0 8px; {TITLE}; font-size: 32px; font-weight: 600">Manettes</h1>
{pad_card("Manette sans fil", "Bluetooth", "Batterie 80 %", focused=True, me=True)}
{pad_card("Manette filaire", "USB", "Sur secteur")}
<div style="display: flex; margin-top: 8px">{button(t, "Appairer une manette Bluetooth", ic="bluetooth")}</div>
</div>
<aside aria-label="Boutons" style="flex: none; width: 400px; box-sizing: border-box; align-self: flex-start; padding: 18px 20px 14px; border-radius: 24px; background: {t["panel"]}; border: 1px solid {tint(t, 0.09)}">
<h2 style="margin: 0 0 8px; {TITLE}; font-size: 20px; font-weight: 600">Boutons</h2>
{marks}
</aside>
</main>
{hints(t, [("A", "Tester la vibration"), ("B", "Retour")])}'''


def discs(t):
    """The desktop's discs behind the screens that stand before the library."""
    c = ["#0F2038", "#11263E", "#14304C"] if t["name"] == "dark" else ["#DDE6F0", "#D4E0EC", "#C8D8E9"]
    return f'''
<div aria-hidden="true" style="position: absolute; left: -12%; top: -40%; width: 46%; aspect-ratio: 1; border-radius: 50%; background: {c[0]}"></div>
<div aria-hidden="true" style="position: absolute; right: 4%; bottom: -22%; width: 30%; aspect-ratio: 1; border-radius: 50%; background: {c[1]}"></div>
<div aria-hidden="true" style="position: absolute; right: 20%; top: 8%; width: 9%; aspect-ratio: 1; border-radius: 50%; background: {c[2]}"></div>'''


def steps(t, at, total=3):
    dots = "".join(
        f'<span style="width: {28 if i == at else 8}px; height: 8px; border-radius: 4px; '
        f'background: {GREEN if i == at else tint(t, 0.16)}"></span>' for i in range(total))
    return (f'<div style="display: flex; align-items: center; gap: 8px; color: {t["text3"]}; '
            f'font-size: 13px">{dots}<span style="margin-left: 8px">Étape {at + 1} sur {total}</span></div>')


def onboarding(t, w, h):
    return f'''
{discs(t)}
<main style="position: absolute; left: 0; right: 0; top: 0; bottom: 60px; display: flex; align-items: center; justify-content: center; gap: 64px; padding: 0 72px">
<div style="flex: 1; max-width: 520px; display: flex; flex-direction: column; gap: 16px">
{steps(t, 0)}
<h1 style="margin: 8px 0 0; {TITLE}; font-size: 40px; line-height: 1.1; font-weight: 600; letter-spacing: -0.01em">Connecte-toi à Steam</h1>
<p style="margin: 0; color: {t["text2"]}; font-size: 16px; line-height: 1.5">Tes jeux viennent de ton compte Steam. Scanne le code QR avec l'application Steam, ou saisis ton mot de passe dans la fenêtre de Steam.</p>
<p style="margin: 0; color: {t["text3"]}">SherlockOS ne voit pas ton mot de passe.</p>
<div style="display: flex; gap: 10px; margin-top: 12px">{button(t, "Plus tard", focused=True)}</div>
</div>
{steam_window(t, 520, min(440, h - 220), "Fenêtre de connexion de Steam")}
</main>
{hints(t, [("A", "Choisir"), ("B", "Annuler la connexion")])}'''


def onboarding_pad(t, w, h):
    marks = "".join(
        f'<div style="display: flex; align-items: center; gap: 14px; min-height: 56px; padding: 0 16px; '
        f'border-radius: 14px; background: {tint(t, 0.06)}">{glyph(t, m, first=(i == 2))}'
        f'<span>{l}</span></div>'
        for i, (m, l) in enumerate([("A", "Choisir"), ("B", "Revenir en arrière"),
                                    ("◉", "Accès rapide : son, Discord, quitter le jeu")]))
    return f'''
{discs(t)}
<main style="position: absolute; left: 0; right: 0; top: 0; bottom: 60px; display: flex; align-items: center; justify-content: center; gap: 64px; padding: 0 72px">
<div style="flex: 1; max-width: 520px; display: flex; flex-direction: column; gap: 16px">
{steps(t, 2)}
<h1 style="margin: 8px 0 0; {TITLE}; font-size: 40px; line-height: 1.1; font-weight: 600; letter-spacing: -0.01em">Trois boutons à connaître</h1>
<p style="margin: 0; color: {t["text2"]}; font-size: 16px; line-height: 1.5">Le bouton central de la manette ouvre l'Accès rapide, même pendant un jeu. Au clavier, c'est Super + G.</p>
<div style="display: flex; gap: 10px; margin-top: 12px">{button(t, "Ouvrir la bibliothèque", "primary", focused=True)}</div>
</div>
<div style="flex: none; width: 440px; display: flex; flex-direction: column; gap: 10px">{marks}</div>
</main>
{hints(t, [("A", "Ouvrir la bibliothèque"), ("B", "Étape précédente")])}'''


def message(t, w, h):
    return f'''
{discs(t)}
<main style="position: absolute; inset: 0; display: flex; flex-direction: column; align-items: center; justify-content: center; gap: 16px; text-align: center">
{icon("warn", 44, t["amber"], 1.6)}
<h1 style="margin: 0; {TITLE}; font-size: 36px; font-weight: 600; letter-spacing: -0.01em">Steam s'est arrêté</h1>
<span style="max-width: 620px; color: {t["text2"]}; font-size: 16px; line-height: 1.5">Steam s'est fermé deux fois juste après son démarrage. Relance Steam, ou reviens au bureau pour consulter son journal.</span>
<div style="display: flex; gap: 10px; margin-top: 14px">
{button(t, "Relancer Steam", "primary", focused=True)}
{button(t, "Plus tard")}
{button(t, "Revenir au bureau")}
</div>
</main>
<footer style="position: absolute; left: 0; right: 0; bottom: 24px; display: flex; justify-content: center; gap: 22px; color: {t["text2"]}; font-size: 13px"><span style="display: flex; align-items: center; gap: 8px">{glyph(t, "A", first=True)}Choisir</span><span style="display: flex; align-items: center; gap: 8px">{glyph(t, "B")}Plus tard</span></footer>'''


def sherlock(t, w, h):
    state = (f'<span aria-hidden="true" style="width: 8px; height: 8px; border-radius: 50%; '
             f'background: {GREEN}"></span><span style="color: {t["green"]}">Installé</span>')
    under = page_body(
        t, "Nébuleuse", h, state, button(t, "Jouer", "primary", ic="play"),
        [button(t, "Options", mark="X")],
        rows=[("Système", "Windows, avec Proton 9"), ("Carte graphique", "Dédiée NVIDIA"),
              ("Emplacement", "Disque interne · 212 Go libres"),
              ("Dernier lancement", "Hier, arrêté après 8 s")])
    small = h < 800

    def fix(label, tag, focused=False, hold=False):
        ring = f"box-shadow: 0 0 0 3px {t['ring']};" if focused else ""
        color = t["salmon"] if hold else t["text"]
        lead = glyph(t, "A") + " " if hold else ""
        return (f'<div style="display: flex; align-items: center; gap: 12px; min-height: 52px; '
                f'padding: 0 16px; border-radius: 14px; background: {tint(t, 0.06)}; color: {color}; {ring}">'
                f'{lead}<span style="flex: 1">{label}</span><span style="font-size: 12.5px; '
                f'color: {t["text3"]}">{tag}</span></div>')
    found = (f'<div style="display: flex; flex-direction: column; gap: 8px">'
             f'<span style="display: flex; align-items: center; gap: 10px; font-weight: 600">'
             f'{icon("warn", 20, t["amber"])}Il manque les bibliothèques Visual C++ de Microsoft.</span>'
             + ("" if small else
                f'<code style="padding: 8px 12px; border-radius: 10px; background: {tint(t, 0.06)}; '
                f"font-family: 'JetBrains Mono', monospace; font-size: 12.5px; color: {t['text2']}; "
                f'white-space: nowrap; overflow: hidden; text-overflow: ellipsis">'
                f'err:module:import_dll Library MSVCP140.dll (needed by Game.exe) not found</code>')
             + '</div>')
    return under + f'''
<div aria-hidden="true" style="position: absolute; inset: 0; background: {t["veil"]}"></div>
<section aria-label="Sherlock" style="position: absolute; left: 50%; top: 50%; width: 680px; transform: translate(-50%, -50%); box-sizing: border-box; display: flex; flex-direction: column; gap: 14px; padding: 28px; border-radius: 24px; background: {t["glass"]}; border: 1px solid {tint(t, 0.09)}; box-shadow: 0 28px 70px {t["shadow"]}">
<div style="display: flex; align-items: center; gap: 14px">
<img src="/_blob/c2a7ff899d17e97f55b53460c95a8516" alt="Sherlock, avec sa loupe" style="flex: none; width: 44px; height: 58px; object-fit: contain">
<div style="display: flex; flex-direction: column; gap: 2px"><h2 style="margin: 0; {TITLE}; font-size: 22px; font-weight: 600">Sherlock a lu le journal de Nébuleuse</h2><span style="color: {t["text3"]}; font-size: 13px">Dernier lancement : hier à 21:40, arrêté après 8 secondes.</span></div>
</div>
{found}
<p style="margin: 0; padding: 12px 16px; border-radius: 14px; background: {CREAM}; color: {NAVY}">Un correctif peut suffire. Rien ne change avant ton accord.</p>
{fix("Installer Visual C++ dans le dossier Windows du jeu", "Non annulable", focused=True)}
{fix("Essayer une autre version de Proton", "Annulable")}
{fix("Maintiens pour recréer le dossier Windows du jeu", "L'ancien est conservé", hold=True)}
<div style="display: flex; justify-content: space-between; align-items: center; margin-top: 4px">{panel_hints(t, [("A", "Appliquer"), ("B", "Fermer")])}<span style="color: {t["text3"]}; font-size: 13px">Voir le journal {glyph(t, "X")}</span></div>
</section>'''


SCREENS = [
    ("JeuAccueil", "Mode jeu : accueil", home),
    ("JeuBibliotheque", "Mode jeu : bibliothèque", library),
    ("JeuRecherche", "Mode jeu : recherche et clavier", search),
    ("JeuFiche", "Mode jeu : fiche d'un jeu", page),
    ("JeuFicheTelechargement", "Mode jeu : fiche d'un jeu en téléchargement", page_install),
    ("JeuOptions", "Mode jeu : options d'un jeu", options),
    ("JeuTelechargements", "Mode jeu : téléchargements", downloads),
    ("JeuLancement", "Mode jeu : lancement, Steam attend une réponse", launch),
    ("JeuLancementEchec", "Mode jeu : lancement échoué", launch_failed),
    ("JeuAccesRapide", "Mode jeu : accès rapide pendant un jeu", quick),
    ("JeuMenu", "Mode jeu : menu et compte", menu),
    ("JeuManettes", "Mode jeu : manettes", controllers),
    ("JeuPremierDemarrage", "Mode jeu : premier démarrage, connexion à Steam", onboarding),
    ("JeuPremierDemarrageManette", "Mode jeu : premier démarrage, la manette", onboarding_pad),
    ("JeuSteamArrete", "Mode jeu : Steam s'est arrêté", message),
    ("JeuSherlock", "Mode jeu : Sherlock et les correctifs", sherlock),
]

FONTS = ('<link href="https://fonts.googleapis.com/css2?family=Inter:wght@400;500;600&amp;'
         'family=Space+Grotesk:wght@500;600&amp;family=JetBrains+Mono:wght@400;500&amp;display=swap" '
         'rel="stylesheet">')
ICONS["play"] = '<path d="M7 4.5v15l13-7.5z" style="fill: currentColor; stroke: none"></path>'


def french(text):
    """French typography: a no-break space inside « » and before : ? ! % in the shown texts."""
    def fix(match):
        s = match.group(0)
        s = s.replace("« ", "« ").replace(" »", " »")
        s = re.sub(r" ([:?!%])", " \\1", s)
        return s
    # Only between tags: never inside a style or an attribute.
    return re.sub(r">[^<>]+<", fix, text)


def root(t, body, w, h, zoom=1.0):
    scale = f" zoom: {zoom:g};" if zoom != 1.0 else ""
    return (f'<div style="position: relative; width: {w}px; height: {h}px; box-sizing: border-box; '
            f'overflow: hidden; background: {t["bg"]}; color: {t["text"]}; '
            f'font-family: Inter, system-ui, sans-serif; font-size: 14px; line-height: 1.4;{scale}">\n'
            f'{french(body)}\n</div>')


def board(title, t, body):
    return f'''<!doctype html>
<html lang="fr">
<head>
<meta charset="utf-8">
<title>{title}</title>
<script src="./support.js"></script>
</head>
<body>
<x-dc>
<helmet>
{FONTS}
<style>
body{{margin:0}}
button{{font:inherit;color:inherit;cursor:pointer}}
</style>
</helmet>
{root(t, body, 1440, 900)}
</x-dc>
<script type="text/x-dc" data-dc-script data-props='{{"$preview":{{"width":1440,"height":900}}}}'>
class Component extends DCLogic {{
renderVals() {{
return {{}};
}}
}}
</script>
</body>
</html>
'''


def preview(title, t, body, w, h, zoom):
    page_ = f'''<!doctype html>
<html lang="fr"><head><meta charset="utf-8"><title>{title}</title>
{FONTS}
<style>body{{margin:0;overflow:hidden}}button{{font:inherit;color:inherit}}</style></head>
<body>{root(t, body, w, h, zoom)}</body></html>
'''
    return page_.replace("/_blob/c2a7ff899d17e97f55b53460c95a8516", "sherlock-loupe.png")


def main():
    for name, title, draw in SCREENS:
        (DESIGN / "planches" / f"{name}.dc.html").write_text(
            board(title, DARK, draw(DARK, 1440, 900)), encoding="utf-8")
        (DESIGN / "planches-clair" / f"{name}Clair.dc.html").write_text(
            board(title, LIGHT, draw(LIGHT, 1440, 900)), encoding="utf-8")
    if "--previews" in sys.argv:
        out = Path(sys.argv[sys.argv.index("--previews") + 1])
        out.mkdir(parents=True, exist_ok=True)
        (out / "sherlock-loupe.png").write_bytes((DESIGN / "images" / "sherlock-loupe.png").read_bytes())
        for name, title, draw in SCREENS:
            for t in (DARK, LIGHT):
                for label, (w, h, zoom) in {"1080p": (1600, 900, 1.2), "720p": (1280, 720, 1.0)}.items():
                    (out / f"{name}-{t['name']}-{label}.html").write_text(
                        preview(title, t, draw(t, w, h), w, h, zoom), encoding="utf-8")


if __name__ == "__main__":
    main()
