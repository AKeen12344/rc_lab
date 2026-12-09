#!/usr/bin/env python3
"""Live preview and checker for the RC Filter Lab schematic layouts.

Edit a layout JSON in the browser (or in your own editor) and see the drawing update at
once, without building or starting the Rust program. The drawing is assembled by the same
rules as `src/schematic.rs`, with the same theme colours, so what you see here is what the
program draws.

    python schematic_tool.py                 # live editor + preview in your browser
    python schematic_tool.py serve rc_lowpass.json
    python schematic_tool.py check           # validate every layout (exit code 1 on errors)
    python schematic_tool.py render rc_lowpass.json --theme Dark -o out.svg

Needs only Python 3.8 or newer. No packages to install. See README.md in this folder.
"""
from __future__ import annotations

import argparse
import json
import math
import os
import re
import sys
import tempfile
import threading
import webbrowser
from http.server import BaseHTTPRequestHandler, ThreadingHTTPServer
from pathlib import Path
from urllib.parse import parse_qs, urlparse

HERE = Path(__file__).resolve().parent

# Concrete families named in generated <text>, tried in order. Mirrors FONT_STACK in
# src/schematic.rs: a bare "sans-serif" resolves through fontdb to the literal name
# "Arial" on systems without a fontconfig alias, so nothing would be drawn.
FONT_STACK = "DejaVu Sans, Liberation Sans, Noto Sans, Arial, Helvetica, sans-serif"

# ---------------------------------------------------------------------------
# Folders
# ---------------------------------------------------------------------------


def schematics_dir() -> Path:
    return Path(os.environ.get("RC_LAB_SCHEMATICS") or HERE / "schematics")


def components_dir() -> Path:
    return Path(os.environ.get("RC_LAB_COMPONENTS") or HERE / "components")


# ---------------------------------------------------------------------------
# Themes: the exact colours iced gives the program (text, background, accent).
# ---------------------------------------------------------------------------

THEMES = {
    "Light": ("#000000", "#ffffff", "#6b75ff"),
    "Dark": ("#e6e6e6", "#2b2d31", "#6b75ff"),
    "Dracula": ("#f8f8f2", "#282a36", "#9e74d7"),
    "Nord": ("#eceff4", "#2e3440", "#5ea09f"),
    "Solarized Light": ("#3a616e", "#fdf6e3", "#00857c"),
    "Solarized Dark": ("#9db4b7", "#002b36", "#00857c"),
    "Gruvbox Light": ("#282828", "#fbf1c7", "#49a8ac"),
    "Gruvbox Dark": ("#fbf1c7", "#282828", "#49a8ac"),
    "Catppuccin Latte": ("#4c4f69", "#eff1f5", "#0178ff"),
    "Catppuccin Frappé": ("#c6d0f5", "#303446", "#688ad8"),
    "Catppuccin Macchiato": ("#cad3f5", "#24273a", "#668dde"),
    "Catppuccin Mocha": ("#cdd6f4", "#1e1e2e", "#6394e4"),
    "Tokyo Night": ("#9aa5ce", "#1a1b26", "#00a3bd"),
    "Tokyo Night Storm": ("#b6c4fa", "#24283b", "#00a3bd"),
    "Tokyo Night Light": ("#393e5c", "#d5d6db", "#00899e"),
    "Kanagawa Wave": ("#dcd7ba", "#1f1f28", "#4e97b3"),
    "Kanagawa Dragon": ("#c5c9c5", "#181616", "#304c75"),
    "Kanagawa Lotus": ("#545464", "#f2ecbc", "#5d85ce"),
    "Moonfly": ("#bdbdbd", "#080808", "#6381dd"),
    "Nightfly": ("#bdc1c6", "#011627", "#658bdd"),
    "Oxocarbon": ("#d0d0d0", "#232323", "#0094dd"),
    "Ferra": ("#fecdb2", "#2b292d", "#b0afcc"),
}
DEFAULT_THEME = "Dark"

# ---------------------------------------------------------------------------
# What the program fills into {placeholders}, by layout family (the file name's prefix),
# with a sample value each, so the preview has something to show.
# ---------------------------------------------------------------------------

COMMON = {"frequency": "1000", "voltage": "1", "voltage_kind": "RMS"}
FAMILIES = {
    "rc_": {**COMMON, "resistance": "100", "capacitance": "0.1"},
    "rl_": {**COMMON, "resistance": "100", "inductance": "10", "winding": "5"},
    "lcr_": {
        **COMMON,
        "resistance": "10",
        "inductance": "10",
        "winding": "2",
        "capacitance": "10",
    },
    "coupled": {
        **COMMON,
        "vdc": "10",
        "r1": "50",
        "r2": "119",
        "r3": "324",
        "r4": "465",
        "r5": "274",
        "c1": "4.7",
        "c2": "0.0226",
    },
}


def family_keys(filename: str) -> dict:
    """Placeholder names (and sample values) the program supplies for this layout."""
    for prefix, keys in FAMILIES.items():
        if filename.startswith(prefix):
            return keys
    return {}


# ---------------------------------------------------------------------------
# Component files
# ---------------------------------------------------------------------------


class SchematicError(Exception):
    pass


def attr(tag: str, name: str):
    for q in ('"', "'"):
        key = f" {name}={q}"
        i = tag.find(key)
        if i != -1:
            rest = tag[i + len(key):]
            end = rest.find(q)
            if end != -1:
                return rest[:end]
    return None


def num_attr(tag: str, name: str):
    v = attr(tag, name)
    if v is None:
        return None
    try:
        return float(re.sub(r"px$", "", v.strip()))
    except ValueError:
        return None


def namespace_decls(tag: str):
    """Every xmlns:prefix="uri" on a tag (the default xmlns is not included)."""
    out = []
    for m in re.finditer(r"""\sxmlns:([^\s=]+)\s*=\s*(?:"([^"]*)"|'([^']*)')""", tag):
        out.append((m.group(1), m.group(2) if m.group(2) is not None else m.group(3)))
    return out


def parse_component(src: str) -> dict:
    start = src.find("<svg")
    if start == -1:
        raise SchematicError("no <svg> element found")
    rest = src[start:]
    tag_end = rest.find(">")
    if tag_end == -1:
        raise SchematicError("unterminated <svg> tag")
    tag = re.sub(r"[\n\r\t]", " ", rest[:tag_end])
    if tag.endswith("/"):
        inner = ""
    else:
        body = rest[tag_end + 1:]
        close = body.rfind("</svg>")
        if close == -1:
            raise SchematicError("missing </svg>")
        inner = body[:close]

    view_box = None
    vb = attr(tag, "viewBox")
    if vb is not None:
        nums = []
        for part in re.split(r"[\s,]+", vb):
            if part:
                try:
                    nums.append(float(part))
                except ValueError:
                    pass
        if len(nums) == 4:
            view_box = tuple(nums)
    if view_box is None:
        w, h = num_attr(tag, "width"), num_attr(tag, "height")
        if w is None or h is None:
            raise SchematicError("needs a viewBox (or width and height) on the root <svg>")
        view_box = (0.0, 0.0, w, h)
    if not (view_box[2] > 0 and view_box[3] > 0):
        raise SchematicError("viewBox width and height must be greater than zero")
    return {"inner": inner, "view_box": view_box, "namespaces": namespace_decls(tag)}


# ---------------------------------------------------------------------------
# Text and colour helpers (ports of the Rust functions of the same names)
# ---------------------------------------------------------------------------


def num(x) -> str:
    """A number the way Rust prints an f64 with {}: 200 not 200.0."""
    x = float(x)
    if math.isfinite(x) and x == int(x) and abs(x) < 1e16:
        return str(int(x))
    return repr(x)


def xml_escape(s: str) -> str:
    return (
        s.replace("&", "&amp;")
        .replace("<", "&lt;")
        .replace(">", "&gt;")
        .replace('"', "&quot;")
        .replace("'", "&apos;")
    )


def display_value(raw: str) -> str:
    t = raw.strip()
    if not t:
        return "?"
    return t if len(t) <= 14 else t[:14] + "…"


def fill_template(template: str, values: dict) -> str:
    out = template
    for key, value in values.items():
        out = out.replace("{" + key + "}", display_value(str(value)))
    return out


def replace_color_word(s: str, word: str, to: str) -> str:
    for q in ('"', "'"):
        s = s.replace(f"={q}{word}{q}", f"={q}{to}{q}")
    for end in (";", '"', "'", " ", "}"):
        s = s.replace(f":{word}{end}", f":{to}{end}")
        s = s.replace(f": {word}{end}", f": {to}{end}")
    return s


def recolor(src: str, main: str, bg: str) -> str:
    """currentColor, black and near-black become `main`; white and near-white become `bg`."""
    s = src.replace("currentColor", main)
    for word in ("rgb(0,0,0)", "rgb(0, 0, 0)", "black"):
        s = replace_color_word(s, word, main)
    s = replace_color_word(s, "white", bg)

    def hexfix(m):
        h = m.group(0)[1:]
        if len(h) not in (3, 6):
            return m.group(0)
        if len(h) == 3:
            r, g, b = (int(c, 16) * 17 for c in h)
        else:
            r, g, b = (int(h[i:i + 2], 16) for i in (0, 2, 4))
        if r <= 0x50 and g <= 0x50 and b <= 0x50:
            return main
        if r >= 0xF0 and g >= 0xF0 and b >= 0xF0:
            return bg
        return m.group(0)

    return re.sub(r"#[0-9a-fA-F]+", hexfix, s)


def scope_css(css: str, cls: str) -> str:
    out = []
    for rule in css.split("}"):
        if "{" not in rule:
            out.append(rule)
            continue
        sel, body = rule.split("{", 1)
        scoped = ",".join(f".{cls} {s.strip()}" for s in sel.split(","))
        out.append(f"{scoped}{{{body}}}")
    return "".join(out)


def scope_styles(inner: str, cls: str) -> str:
    out = []
    rest = inner
    while True:
        start = rest.find("<style")
        if start == -1:
            break
        out.append(rest[:start])
        after = rest[start:]
        open_end, close = after.find(">"), after.find("</style>")
        if open_end == -1 or close == -1:
            out.append(after)
            return "".join(out)
        out.append(after[: open_end + 1])
        out.append(scope_css(after[open_end + 1: close], cls))
        out.append("</style>")
        rest = after[close + len("</style>"):]
    out.append(rest)
    return "".join(out)


# ---------------------------------------------------------------------------
# Layout config: validation (stricter and friendlier than serde, same accepted set)
# ---------------------------------------------------------------------------

TOP_KEYS = {"width", "height", "stroke", "pin_inset", "components", "wires", "junctions", "texts"}
COMPONENT_KEYS = {"id", "file", "at", "rotate", "scale", "pin_inset", "texts"}
TEXT_KEYS = {"at", "text", "size", "anchor", "role"}
WIRE_KEYS = {"from", "to", "via"}
ANCHORS = {"start", "middle", "end"}
ROLES = {"text", "dim", "accent"}
PINS = ("left", "right", "top", "bottom")


def is_num(v) -> bool:
    return isinstance(v, (int, float)) and not isinstance(v, bool) and math.isfinite(v)


def is_point(v) -> bool:
    return isinstance(v, list) and len(v) == 2 and all(is_num(x) for x in v)


def check_keys(obj, allowed, where, errors) -> bool:
    if not isinstance(obj, dict):
        errors.append(f"{where}: expected an object {{ ... }}")
        return False
    for k in obj:
        if k not in allowed:
            errors.append(f"{where}: unknown key '{k}' (allowed: {', '.join(sorted(allowed))})")
    return True


def validate_text(t, where, errors):
    if not check_keys(t, TEXT_KEYS, where, errors):
        return
    if not is_point(t.get("at")):
        errors.append(f"{where}: 'at' must be [x, y]")
    if not isinstance(t.get("text"), str):
        errors.append(f"{where}: 'text' must be a string")
    if "size" in t and not is_num(t["size"]):
        errors.append(f"{where}: 'size' must be a number")
    if "anchor" in t and t["anchor"] not in ANCHORS:
        errors.append(f"{where}: 'anchor' must be one of {', '.join(sorted(ANCHORS))}")
    if "role" in t and t["role"] not in ROLES:
        errors.append(f"{where}: 'role' must be one of {', '.join(sorted(ROLES))}")


def validate_anchor(a, where, errors):
    if is_point(a):
        return
    if isinstance(a, str):
        if "." not in a:
            errors.append(f"{where}: '{a}' should look like component.pin")
        return
    errors.append(f"{where}: expected \"component.pin\" or [x, y]")


def validate_config(cfg, read_component, filename="") -> tuple:
    """Returns (errors, warnings, loaded_components). `read_component(name)` returns text."""
    errors, warnings, loaded = [], [], {}
    if not check_keys(cfg, TOP_KEYS, "layout", errors):
        return errors, warnings, loaded
    for key in ("width", "height"):
        if not is_num(cfg.get(key)):
            errors.append(f"layout: '{key}' is required and must be a number")
        elif cfg[key] <= 0:
            errors.append(f"layout: '{key}' must be greater than zero")
    for key in ("stroke", "pin_inset"):
        if key in cfg and not is_num(cfg[key]):
            errors.append(f"layout: '{key}' must be a number")

    comps = cfg.get("components", [])
    if not isinstance(comps, list):
        errors.append("layout: 'components' must be a list")
        comps = []
    ids = set()
    for i, c in enumerate(comps):
        where = f"components[{i}]"
        if not check_keys(c, COMPONENT_KEYS, where, errors):
            continue
        cid = c.get("id")
        if not isinstance(cid, str):
            errors.append(f"{where}: 'id' is required and must be a string")
        elif cid in ids:
            errors.append(f"{where}: duplicate component id '{cid}'")
        else:
            ids.add(cid)
            where = f"components[{i}] ('{cid}')"
        if not isinstance(c.get("file"), str):
            errors.append(f"{where}: 'file' is required and must be a string")
        if not is_point(c.get("at")):
            errors.append(f"{where}: 'at' must be [x, y]")
        for key in ("rotate", "pin_inset"):
            if key in c and not is_num(c[key]):
                errors.append(f"{where}: '{key}' must be a number")
        if "scale" in c and not (is_num(c["scale"]) and c["scale"] > 0):
            errors.append(f"{where}: 'scale' must be a number greater than zero")
        texts = c.get("texts", [])
        if not isinstance(texts, list):
            errors.append(f"{where}: 'texts' must be a list")
            texts = []
        for j, t in enumerate(texts):
            validate_text(t, f"{where}.texts[{j}]", errors)
        f = c.get("file")
        if isinstance(f, str) and f not in loaded:
            try:
                loaded[f] = parse_component(read_component(f))
            except (SchematicError, OSError) as e:
                errors.append(f"{where}: {f}: {e}")

    wires = cfg.get("wires", [])
    if not isinstance(wires, list):
        errors.append("layout: 'wires' must be a list")
        wires = []
    for i, w in enumerate(wires):
        where = f"wires[{i}]"
        if not check_keys(w, WIRE_KEYS, where, errors):
            continue
        for end in ("from", "to"):
            if end not in w:
                errors.append(f"{where}: '{end}' is required")
            else:
                validate_anchor(w[end], f"{where}.{end}", errors)
        via = w.get("via", [])
        if not (isinstance(via, list) and all(is_point(p) for p in via)):
            errors.append(f"{where}: 'via' must be a list of [x, y] points")

    junctions = cfg.get("junctions", [])
    if not isinstance(junctions, list):
        errors.append("layout: 'junctions' must be a list")
        junctions = []
    for i, j in enumerate(junctions):
        validate_anchor(j, f"junctions[{i}]", errors)

    texts = cfg.get("texts", [])
    if not isinstance(texts, list):
        errors.append("layout: 'texts' must be a list")
        texts = []
    for i, t in enumerate(texts):
        validate_text(t, f"texts[{i}]", errors)

    if errors:
        return errors, warnings, loaded

    # Pins and anchors must resolve (the program refuses to load otherwise).
    placed = place_components(cfg, loaded)
    for where, a in anchors_of(cfg):
        if isinstance(a, str):
            cid, _, pin = a.partition(".")
            if cid not in placed:
                errors.append(f"{where}: '{a}': no component with id '{cid}'")
            elif pin not in PINS:
                errors.append(f"{where}: '{a}': pin must be left, right, top or bottom")

    # Warnings: things that load but are probably mistakes.
    known = family_keys(filename)
    for name in sorted(placeholders_in(cfg)):
        if known and name not in known:
            warnings.append(
                f"placeholder {{{name}}} is not supplied by the program for {filename or 'this layout'};"
                f" it would show as literal text. Supplied: {', '.join(sorted(known))}"
            )
    for i, c in enumerate(comps):
        if float(c.get("rotate", 0)) % 90 != 0:
            warnings.append(f"components[{i}] ('{c['id']}'): rotate is not a multiple of 90")
    return errors, warnings, loaded


def anchors_of(cfg):
    for i, w in enumerate(cfg.get("wires", [])):
        yield f"wires[{i}].from", w.get("from")
        yield f"wires[{i}].to", w.get("to")
    for i, j in enumerate(cfg.get("junctions", [])):
        yield f"junctions[{i}]", j


def all_texts(cfg):
    for c in cfg.get("components", []):
        yield from c.get("texts", [])
    yield from cfg.get("texts", [])


def placeholders_in(cfg) -> set:
    found = set()
    for t in all_texts(cfg):
        found.update(re.findall(r"\{([^{}\s]+)\}", t.get("text", "")))
    return found


# ---------------------------------------------------------------------------
# Geometry and rendering
# ---------------------------------------------------------------------------


def place_components(cfg, loaded) -> dict:
    placed = {}
    for c in cfg.get("components", []):
        f = loaded.get(c["file"])
        if f is None:
            continue
        inset = max(float(c["pin_inset"] if c.get("pin_inset") is not None else cfg.get("pin_inset", 0)), 0.0)
        scale = float(c.get("scale", 1))
        vb = f["view_box"]
        placed[c["id"]] = {
            "cx": float(c["at"][0]),
            "cy": float(c["at"][1]),
            "half_w": max(vb[2] / 2 - inset, 0.0) * scale,
            "half_h": max(vb[3] / 2 - inset, 0.0) * scale,
            "rotate": float(c.get("rotate", 0)),
        }
    return placed


def pin_position(p, name):
    offsets = {
        "left": (-p["half_w"], 0.0),
        "right": (p["half_w"], 0.0),
        "top": (0.0, -p["half_h"]),
        "bottom": (0.0, p["half_h"]),
    }
    if name not in offsets:
        return None
    x, y = offsets[name]
    s, c = math.sin(math.radians(p["rotate"])), math.cos(math.radians(p["rotate"]))
    return (p["cx"] + x * c - y * s, p["cy"] + x * s + y * c)


def resolve(anchor, placed):
    if isinstance(anchor, list):
        return (float(anchor[0]), float(anchor[1]))
    cid, _, pin = anchor.partition(".")
    return pin_position(placed[cid], pin)


def route(points) -> str:
    d = f"M {points[0][0]:.2f} {points[0][1]:.2f}"
    prev = points[0]
    for p in points[1:]:
        if abs(p[0] - prev[0]) > 0.01 and abs(p[1] - prev[1]) > 0.01:
            d += f" L {p[0]:.2f} {prev[1]:.2f}"
        d += f" L {p[0]:.2f} {p[1]:.2f}"
        prev = p
    return d


def render(cfg, loaded, theme=DEFAULT_THEME, values=None, overlay=False) -> str:
    """The SVG document the program would draw. `overlay` adds a grid and pin markers."""
    values = values or {}
    main, bg, accent = THEMES[theme]
    roles = {"text": (main, 1.0), "dim": (main, 0.65), "accent": (accent, 1.0)}
    placed = place_components(cfg, loaded)
    comps = cfg.get("components", [])
    stroke = cfg.get("stroke", 2)

    prefixes = {}
    for c in comps:
        for prefix, uri in loaded[c["file"]]["namespaces"]:
            if prefix not in ("xml", "xmlns"):
                prefixes.setdefault(prefix, uri)
    ns = "".join(f' xmlns:{p}="{xml_escape(u)}"' for p, u in sorted(prefixes.items()))

    w, h = cfg["width"], cfg["height"]
    out = [f'<svg xmlns="http://www.w3.org/2000/svg"{ns} viewBox="0 0 {num(w)} {num(h)}" width="{num(w)}" height="{num(h)}">']
    out.append(
        f'<g fill="none" stroke="{main}" stroke-width="{num(stroke)}" stroke-linecap="round" stroke-linejoin="round">'
    )
    for wire in cfg.get("wires", []):
        pts = [resolve(wire["from"], placed)]
        pts += [(float(p[0]), float(p[1])) for p in wire.get("via", [])]
        pts.append(resolve(wire["to"], placed))
        out.append(f'<path d="{route(pts)}"/>')
    out.append("</g>")

    for j in cfg.get("junctions", []):
        x, y = resolve(j, placed)
        out.append(f'<circle cx="{x:.2f}" cy="{y:.2f}" r="{stroke * 1.9:.2f}" fill="{main}"/>')

    for i, c in enumerate(comps):
        f = loaded[c["file"]]
        vb = f["view_box"]
        ox, oy = vb[0] + vb[2] / 2, vb[1] + vb[3] / 2
        out.append(
            f'<g class="c{i}" transform="translate({float(c["at"][0]):.2f} {float(c["at"][1]):.2f}) '
            f'rotate({float(c.get("rotate", 0)):.2f}) scale({float(c.get("scale", 1)):.4f}) '
            f'translate({-ox:.4f} {-oy:.4f})" fill="{main}" color="{main}">'
        )
        out.append(recolor(scope_styles(f["inner"], f"c{i}"), main, bg))
        out.append("</g>")

    def emit_text(x, y, t):
        color, opacity = roles[t.get("role", "text")]
        body = xml_escape(fill_template(t["text"], values))
        out.append(
            f'<text x="{x:.2f}" y="{y:.2f}" font-size="{num(t.get("size", 14))}" font-family="{FONT_STACK}" '
            f'text-anchor="{t.get("anchor", "middle")}" fill="{color}" fill-opacity="{num(opacity)}">{body}</text>'
        )

    for c in comps:
        for t in c.get("texts", []):
            emit_text(c["at"][0] + t["at"][0], c["at"][1] + t["at"][1], t)
    for t in cfg.get("texts", []):
        emit_text(t["at"][0], t["at"][1], t)

    if overlay:
        out.append(overlay_markup(cfg, placed, w, h, accent, main))
    out.append("</svg>")
    return "".join(out)


def overlay_markup(cfg, placed, w, h, accent, main) -> str:
    """Editing aids, not part of the program's drawing: a 50-unit grid and every pin."""
    parts = [f'<g id="overlay" font-family="{FONT_STACK}" font-size="9" pointer-events="none">']
    step = 50
    for x in range(0, int(w) + 1, step):
        parts.append(f'<line x1="{x}" y1="0" x2="{x}" y2="{num(h)}" stroke="{main}" stroke-opacity="0.15" stroke-width="1"/>')
        parts.append(f'<text x="{x + 2}" y="9" fill="{main}" fill-opacity="0.5">{x}</text>')
    for y in range(0, int(h) + 1, step):
        parts.append(f'<line x1="0" y1="{y}" x2="{num(w)}" y2="{y}" stroke="{main}" stroke-opacity="0.15" stroke-width="1"/>')
        if y:
            parts.append(f'<text x="2" y="{y - 2}" fill="{main}" fill-opacity="0.5">{y}</text>')
    for cid, p in placed.items():
        for pin in PINS:
            x, y = pin_position(p, pin)
            parts.append(f'<circle cx="{x:.2f}" cy="{y:.2f}" r="3" fill="none" stroke="{accent}" stroke-width="1.2"/>')
            parts.append(
                f'<text x="{x + 4:.2f}" y="{y - 4:.2f}" fill="{accent}">{xml_escape(cid)}.{pin}</text>'
            )
    parts.append("</g>")
    return "".join(parts)


# ---------------------------------------------------------------------------
# Loading layouts from the folders
# ---------------------------------------------------------------------------


def read_component(name: str) -> str:
    """Components folder first, then the schematics folder (as the program does)."""
    for d in (components_dir(), schematics_dir()):
        p = d / name
        if p.is_file():
            return p.read_text(encoding="utf-8")
    raise OSError(f"cannot read component {name}; looked in {components_dir() / name} and {schematics_dir() / name}")


def process(text: str, filename: str):
    """Parse and validate layout text. Returns (cfg|None, loaded, errors, warnings)."""
    try:
        cfg = json.loads(text)
    except json.JSONDecodeError as e:
        return None, {}, [f"invalid JSON: {e.msg} (line {e.lineno}, column {e.colno})"], []
    errors, warnings, loaded = validate_config(cfg, read_component, filename)
    return (None if errors else cfg), loaded, errors, warnings


def layout_files():
    d = schematics_dir()
    return sorted(p.name for p in d.glob("*.json")) if d.is_dir() else []


def component_files():
    out = []
    for d in (components_dir(), schematics_dir()):
        if not d.is_dir():
            continue
        for p in sorted(d.glob("*.svg")):
            if any(o["name"] == p.name for o in out):
                continue
            entry = {"name": p.name, "folder": d.name}
            try:
                vb = parse_component(p.read_text(encoding="utf-8"))["view_box"]
                entry["size"] = f"{num(vb[2])} × {num(vb[3])}"
            except (SchematicError, OSError) as e:
                entry["error"] = str(e)
            out.append(entry)
    return out


def stamp() -> float:
    newest = 0.0
    for d in (components_dir(), schematics_dir()):
        if d.is_dir():
            for p in d.iterdir():
                if p.suffix in (".json", ".svg"):
                    newest = max(newest, p.stat().st_mtime)
    return newest


# ---------------------------------------------------------------------------
# Command line
# ---------------------------------------------------------------------------


def cmd_check(args) -> int:
    names = args.files or layout_files()
    if not names:
        print(f"No layouts found in {schematics_dir()}")
        return 1
    bad = 0
    for name in names:
        path = schematics_dir() / name
        if not path.is_file():
            print(f"✗ {name}: not found in {schematics_dir()}")
            bad += 1
            continue
        _, _, errors, warnings = process(path.read_text(encoding="utf-8"), name)
        print(f"{'✗' if errors else '✓'} {name}")
        for e in errors:
            print(f"    error:   {e}")
        for w in warnings:
            print(f"    warning: {w}")
        bad += bool(errors)
    print(f"\n{len(names) - bad} of {len(names)} layouts OK")
    return 1 if bad else 0


def parse_values(pairs, filename):
    values = dict(family_keys(filename))
    for p in pairs or []:
        if "=" not in p:
            raise SystemExit(f"--value expects name=value, got '{p}'")
        k, v = p.split("=", 1)
        values[k] = v
    return values


def cmd_render(args) -> int:
    path = schematics_dir() / args.file
    cfg, loaded, errors, warnings = process(path.read_text(encoding="utf-8"), args.file)
    for w in warnings:
        print(f"warning: {w}", file=sys.stderr)
    if errors:
        for e in errors:
            print(f"error: {e}", file=sys.stderr)
        return 1
    svg = render(cfg, loaded, args.theme, parse_values(args.value, args.file), args.overlay)
    if args.output:
        Path(args.output).write_text(svg, encoding="utf-8")
        print(f"wrote {args.output}")
    else:
        print(svg)
    return 0


# ---------------------------------------------------------------------------
# Live editor server
# ---------------------------------------------------------------------------

NAME_OK = re.compile(r"[A-Za-z0-9_.\-]+\.json")


class Handler(BaseHTTPRequestHandler):
    def log_message(self, *_):  # quiet
        pass

    def send(self, body, ctype="application/json", status=200):
        data = body.encode("utf-8") if isinstance(body, str) else body
        self.send_response(status)
        self.send_header("Content-Type", ctype + "; charset=utf-8")
        self.send_header("Content-Length", str(len(data)))
        self.send_header("Cache-Control", "no-store")
        self.end_headers()
        self.wfile.write(data)

    def json(self, obj, status=200):
        self.send(json.dumps(obj), status=status)

    def body(self):
        n = int(self.headers.get("Content-Length") or 0)
        return json.loads(self.rfile.read(n) or b"{}")

    def do_GET(self):
        url = urlparse(self.path)
        q = parse_qs(url.query)
        if url.path == "/":
            self.send(PAGE, "text/html")
        elif url.path == "/api/info":
            self.json(
                {
                    "layouts": layout_files(),
                    "components": component_files(),
                    "themes": {name: {"text": c[0], "bg": c[1]} for name, c in THEMES.items()},
                    "defaultTheme": DEFAULT_THEME,
                    "schematicsDir": str(schematics_dir()),
                    "componentsDir": str(components_dir()),
                    "families": FAMILIES,
                    "stamp": stamp(),
                }
            )
        elif url.path == "/api/file":
            name = (q.get("name") or [""])[0]
            path = schematics_dir() / name
            if not NAME_OK.fullmatch(name) or not path.is_file():
                return self.json({"error": "no such layout"}, 404)
            self.json({"text": path.read_text(encoding="utf-8"), "mtime": path.stat().st_mtime})
        elif url.path == "/api/stamp":
            self.json({"stamp": stamp()})
        else:
            self.send("not found", "text/plain", 404)

    def do_POST(self):
        url = urlparse(self.path)
        try:
            data = self.body()
        except (ValueError, json.JSONDecodeError):
            return self.json({"error": "bad request"}, 400)
        name = data.get("name", "")
        if url.path == "/api/render":
            cfg, loaded, errors, warnings = process(data.get("text", ""), name)
            theme = data.get("theme") if data.get("theme") in THEMES else DEFAULT_THEME
            result = {"errors": errors, "warnings": warnings, "svg": None, "placeholders": []}
            if cfg is not None:
                result["placeholders"] = sorted(placeholders_in(cfg))
                values = {**family_keys(name), **{k: str(v) for k, v in (data.get("values") or {}).items()}}
                result["svg"] = render(cfg, loaded, theme, values, bool(data.get("overlay")))
            self.json(result)
        elif url.path == "/api/save":
            if not NAME_OK.fullmatch(name):
                return self.json({"error": "bad file name"}, 400)
            text = data.get("text", "")
            try:
                json.loads(text)
            except json.JSONDecodeError as e:
                return self.json({"error": f"not saved: invalid JSON ({e.msg}, line {e.lineno})"}, 400)
            path = schematics_dir() / name
            fd, tmp = tempfile.mkstemp(dir=path.parent, suffix=".tmp")
            with os.fdopen(fd, "w", encoding="utf-8", newline="\n") as f:
                f.write(text)
            os.replace(tmp, path)
            self.json({"ok": True, "mtime": path.stat().st_mtime})
        else:
            self.send("not found", "text/plain", 404)


def cmd_serve(args) -> int:
    if not schematics_dir().is_dir():
        print(f"Schematics folder not found: {schematics_dir()}", file=sys.stderr)
        return 1
    server = None
    for port in range(args.port, args.port + 20):
        try:
            server = ThreadingHTTPServer(("127.0.0.1", port), Handler)
            break
        except OSError:
            continue
    if server is None:
        print("No free port found.", file=sys.stderr)
        return 1
    url = f"http://127.0.0.1:{server.server_address[1]}/" + (f"#{args.file}" if args.file else "")
    print(f"Schematics: {schematics_dir()}\nComponents: {components_dir()}\nOpen {url}  (Ctrl+C to stop)")
    if not args.no_browser:
        threading.Timer(0.4, webbrowser.open, args=(url,)).start()
    try:
        server.serve_forever()
    except KeyboardInterrupt:
        print()
    return 0


def main(argv=None) -> int:
    ap = argparse.ArgumentParser(description="Live preview and checker for schematic layouts.")
    ap.add_argument("--schematics", help="folder of layout JSON files (default: ./schematics)")
    ap.add_argument("--components", help="folder of component SVG files (default: ./components)")
    sub = ap.add_subparsers(dest="cmd")

    s = sub.add_parser("serve", help="open the live editor (the default)")
    s.add_argument("file", nargs="?", help="layout to open, e.g. rc_lowpass.json")
    s.add_argument("--port", type=int, default=8765)
    s.add_argument("--no-browser", action="store_true")

    c = sub.add_parser("check", help="validate layouts; exit code 1 if any has errors")
    c.add_argument("files", nargs="*", help="layouts to check (default: all)")

    r = sub.add_parser("render", help="write one layout out as an SVG file")
    r.add_argument("file")
    r.add_argument("--theme", default=DEFAULT_THEME, choices=list(THEMES))
    r.add_argument("--value", action="append", metavar="NAME=VALUE", help="override a placeholder")
    r.add_argument("--overlay", action="store_true", help="draw the grid and pin markers")
    r.add_argument("-o", "--output")

    args = ap.parse_args(argv)
    if args.schematics:
        os.environ["RC_LAB_SCHEMATICS"] = args.schematics
    if args.components:
        os.environ["RC_LAB_COMPONENTS"] = args.components
    if args.cmd in (None, "serve"):
        if args.cmd is None:
            args.file, args.port, args.no_browser = None, 8765, False
        return cmd_serve(args)
    return {"check": cmd_check, "render": cmd_render}[args.cmd](args)


# ---------------------------------------------------------------------------
# The editor page
# ---------------------------------------------------------------------------

PAGE = r"""<!doctype html>
<html lang="en"><head><meta charset="utf-8">
<meta name="viewport" content="width=device-width, initial-scale=1">
<title>Schematic editor</title>
<style>
  :root { --bg:#1e1f22; --panel:#2b2d31; --text:#e6e6e6; --dim:#9aa0a6; --line:#3a3c41; --accent:#6b75ff; --bad:#ff6b6b; --warn:#ffb347; --ok:#4ccd6a; }
  * { box-sizing: border-box; }
  body { margin:0; font:14px system-ui, sans-serif; background:var(--bg); color:var(--text); height:100vh; display:flex; flex-direction:column; }
  header { display:flex; gap:10px; align-items:center; padding:8px 12px; background:var(--panel); border-bottom:1px solid var(--line); flex-wrap:wrap; }
  header h1 { font-size:15px; margin:0 10px 0 0; }
  select, button, input[type=text] { background:var(--bg); color:var(--text); border:1px solid var(--line); border-radius:6px; padding:5px 9px; font:inherit; }
  button { cursor:pointer; } button:hover:not(:disabled) { border-color:var(--accent); } button:disabled { opacity:.45; cursor:default; }
  button.primary { background:var(--accent); border-color:var(--accent); color:#fff; }
  label.check { display:flex; gap:5px; align-items:center; color:var(--dim); }
  #status { margin-left:auto; color:var(--dim); }
  main { flex:1; display:flex; min-height:0; }
  #left { width:42%; min-width:300px; display:flex; flex-direction:column; border-right:1px solid var(--line); }
  #editor { flex:1; resize:none; width:100%; background:#17181a; color:var(--text); border:0; padding:12px; font:13px/1.45 ui-monospace, Consolas, monospace; tab-size:2; outline:none; white-space:pre; overflow:auto; }
  #messages { max-height:34%; overflow:auto; border-top:1px solid var(--line); padding:8px 12px; font-size:13px; }
  #messages:empty { display:none; }
  .err { color:var(--bad); margin:2px 0; } .warn { color:var(--warn); margin:2px 0; } .good { color:var(--ok); }
  #right { flex:1; display:flex; flex-direction:column; min-width:0; overflow:auto; }
  #values { display:flex; flex-wrap:wrap; gap:6px 12px; padding:8px 12px; border-bottom:1px solid var(--line); }
  #values label { color:var(--dim); font-size:12px; display:flex; gap:5px; align-items:center; }
  #values input { width:90px; padding:3px 6px; }
  #preview { flex:1; display:flex; align-items:flex-start; justify-content:center; padding:18px; }
  #preview svg { max-width:100%; height:auto; cursor:crosshair; box-shadow:0 0 0 1px var(--line); }
  #parts { border-top:1px solid var(--line); padding:8px 12px; font-size:12px; color:var(--dim); }
  #parts b { color:var(--text); font-weight:600; } #parts span { margin-right:14px; white-space:nowrap; }
</style></head>
<body>
<header>
  <h1>Schematic editor</h1>
  <select id="file" title="Layout file"></select>
  <button id="save" class="primary" title="Ctrl+S">Save</button>
  <button id="revert">Revert</button>
  <select id="theme" title="Theme colours, as in the program"></select>
  <label class="check"><input type="checkbox" id="overlay"> grid + pins</label>
  <span id="status"></span>
</header>
<main>
  <div id="left">
    <textarea id="editor" spellcheck="false"></textarea>
    <div id="messages"></div>
  </div>
  <div id="right">
    <div id="values"></div>
    <div id="preview"></div>
    <div id="parts"></div>
  </div>
</main>
<script>
const $ = id => document.getElementById(id);
const editor = $('editor'), preview = $('preview'), messages = $('messages'), status = $('status');
let info = null, name = '', savedText = '', diskMtime = 0, lastStamp = 0, values = {}, timer = null, seq = 0;

const api = async (path, body) => {
  const r = await fetch(path, body ? {method:'POST', headers:{'Content-Type':'application/json'}, body:JSON.stringify(body)} : {});
  return r.json();
};
const dirty = () => editor.value !== savedText;
const setStatus = (t, cls) => { status.textContent = t; status.style.color = cls === 'bad' ? 'var(--bad)' : cls === 'ok' ? 'var(--ok)' : 'var(--dim)'; };

async function init() {
  info = await api('/api/info');
  lastStamp = info.stamp;
  $('file').innerHTML = info.layouts.map(n => `<option>${n}</option>`).join('');
  $('theme').innerHTML = Object.keys(info.themes).map(t => `<option>${t}</option>`).join('');
  $('theme').value = localStorage.getItem('theme') || info.defaultTheme;
  $('overlay').checked = localStorage.getItem('overlay') === '1';
  const wanted = decodeURIComponent(location.hash.slice(1));
  if (info.layouts.includes(wanted)) $('file').value = wanted;
  if (!info.layouts.length) { messages.innerHTML = `<div class="err">No .json layouts in ${info.schematicsDir}</div>`; return; }
  await openFile($('file').value);
  renderParts();
  setInterval(poll, 1000);
}

function renderParts() {
  $('parts').innerHTML = '<b>Components</b> (size in the part\'s own units) &nbsp; ' + info.components.map(c =>
    `<span title="${c.folder}/">${c.name} ${c.size ? '· ' + c.size : '· <i>' + (c.error || '') + '</i>'}</span>`).join('');
}

async function openFile(n) {
  if (dirty() && !confirm('Discard unsaved changes?')) { $('file').value = name; return; }
  const r = await api('/api/file?name=' + encodeURIComponent(n));
  if (r.error) { setStatus(r.error, 'bad'); return; }
  name = n; location.hash = n;
  editor.value = savedText = r.text; diskMtime = r.mtime;
  const fam = Object.entries(info.families).find(([p]) => n.startsWith(p));
  values = fam ? {...fam[1]} : {};
  buildValues([]);
  setStatus('');
  refresh();
}

function buildValues(placeholders) {
  const names = [...new Set([...placeholders])];
  $('values').style.display = names.length ? '' : 'none';
  $('values').innerHTML = names.map(k =>
    `<label>${k}<input type="text" data-k="${k}" value="${(values[k] ?? '').toString().replace(/"/g, '&quot;')}"></label>`).join('');
  $('values').querySelectorAll('input').forEach(i => i.oninput = () => { values[i.dataset.k] = i.value; schedule(); });
}

function schedule() { clearTimeout(timer); timer = setTimeout(refresh, 150); }

async function refresh() {
  const mine = ++seq;
  const r = await api('/api/render', {name, text: editor.value, theme: $('theme').value, values, overlay: $('overlay').checked});
  if (mine !== seq) return;
  messages.innerHTML = r.errors.map(e => `<div class="err">✗ ${esc(e)}</div>`).join('') + r.warnings.map(w => `<div class="warn">⚠ ${esc(w)}</div>`).join('');
  if (r.svg) {
    preview.innerHTML = r.svg;
    preview.style.background = info.themes[$('theme').value].bg;
    const have = [...$('values').querySelectorAll('input')].map(i => i.dataset.k).join();
    if (have !== r.placeholders.join()) buildValues(r.placeholders);
  }
  setStatus(dirty() ? 'unsaved changes' : 'saved', dirty() ? '' : 'ok');
}

const esc = s => s.replace(/[&<>]/g, c => ({'&':'&amp;','<':'&lt;','>':'&gt;'}[c]));

async function save() {
  const r = await api('/api/save', {name, text: editor.value});
  if (r.error) { setStatus(r.error, 'bad'); return; }
  savedText = editor.value; diskMtime = r.mtime; setStatus('saved', 'ok');
}

async function poll() {
  const s = (await api('/api/stamp')).stamp;
  if (s === lastStamp) return;
  lastStamp = s;
  const fresh = await api('/api/file?name=' + encodeURIComponent(name));
  if (fresh.text !== undefined && fresh.mtime !== diskMtime) {
    diskMtime = fresh.mtime;
    if (!dirty()) { editor.value = savedText = fresh.text; setStatus('reloaded from disk', 'ok'); }
    else setStatus('file changed on disk (you have unsaved edits)', 'bad');
  }
  info = await api('/api/info'); renderParts();
  refresh();
}

editor.addEventListener('input', schedule);
editor.addEventListener('keydown', e => {
  if (e.key === 'Tab') { e.preventDefault(); document.execCommand('insertText', false, '  '); }
  if ((e.ctrlKey || e.metaKey) && e.key.toLowerCase() === 's') { e.preventDefault(); save(); }
});
$('file').onchange = e => openFile(e.target.value);
$('save').onclick = save;
$('revert').onclick = () => { editor.value = savedText; refresh(); };
$('theme').onchange = e => { localStorage.setItem('theme', e.target.value); refresh(); };
$('overlay').onchange = e => { localStorage.setItem('overlay', e.target.checked ? '1' : '0'); refresh(); };
window.addEventListener('beforeunload', e => { if (dirty()) { e.preventDefault(); e.returnValue = ''; } });

// Click the drawing to copy the position as [x, y], for "at" and "via" values.
preview.addEventListener('click', e => {
  const svg = preview.querySelector('svg'); if (!svg) return;
  const box = svg.getBoundingClientRect(), vb = svg.viewBox.baseVal;
  const x = Math.round((e.clientX - box.left) / box.width * vb.width);
  const y = Math.round((e.clientY - box.top) / box.height * vb.height);
  const text = `[${x}, ${y}]`;
  navigator.clipboard?.writeText(text).catch(() => {});
  setStatus(`${text} copied`, 'ok');
});

init();
</script>
</body></html>
"""

if __name__ == "__main__":
    sys.exit(main())
