//! Assembles a schematic SVG from component SVG files and a JSON layout config.
//!
//! * Component artwork (SVG) lives in `assets/components/` (override with `RC_LAB_COMPONENTS`).
//! * Layout configs (JSON) live in `assets/schematics/` (override with `RC_LAB_SCHEMATICS`).
//!   A component named in a layout is looked up in the components folder first, then, so
//!   older setups keep working, in the schematics folder.
//! * A layout config places components, wires them together by pin name, and adds text.
//! * Text can contain `{placeholders}` that are filled from the page's current inputs.
//! * Colours come from the active iced theme: `currentColor` inside component SVGs is
//!   replaced with the theme's text colour, and text/wires use the theme palette.
//!
//! See `assets/schematics/README.md` for the artwork conventions.
use iced::{Color, Theme};
use serde::Deserialize;
use std::{collections::HashMap, fs, path::PathBuf};

/// Folder that holds the layout configs (JSON).
pub fn schematic_dir() -> PathBuf {
    std::env::var_os("RC_LAB_SCHEMATICS")
        .map(PathBuf::from)
        .unwrap_or_else(|| {
            PathBuf::from(concat!(env!("CARGO_MANIFEST_DIR"), "/assets/schematics"))
        })
}

/// Folder that holds the component artwork (SVG).
pub fn components_dir() -> PathBuf {
    std::env::var_os("RC_LAB_COMPONENTS")
        .map(PathBuf::from)
        .unwrap_or_else(|| {
            PathBuf::from(concat!(env!("CARGO_MANIFEST_DIR"), "/assets/components"))
        })
}

/// Read `name` from the first folder that has it. The error names every folder tried.
fn read_first(name: &str, dirs: &[PathBuf]) -> Result<String, String> {
    for dir in dirs {
        if let Ok(text) = fs::read_to_string(dir.join(name)) {
            return Ok(text);
        }
    }
    let tried: Vec<String> = dirs.iter().map(|d| d.join(name).display().to_string()).collect();
    Err(format!("cannot read component {name}; looked in {}", tried.join(" and ")))
}

// ---------------------------------------------------------------------------
// Config (deserialised from JSON)
// ---------------------------------------------------------------------------

fn one() -> f64 {
    1.0
}
fn default_size() -> f64 {
    14.0
}
fn default_stroke() -> f64 {
    2.0
}

/// A wire endpoint: either `"component.pin"` or an absolute `[x, y]` point.
#[derive(Debug, Deserialize)]
#[serde(untagged)]
enum Anchor {
    Pin(String),
    Point([f64; 2]),
}

#[derive(Debug, Clone, Copy, Default, Deserialize)]
#[serde(rename_all = "lowercase")]
enum TextAnchor {
    Start,
    #[default]
    Middle,
    Center,
    Centre,
    End,
}

impl TextAnchor {
    fn svg(self) -> &'static str {
        match self {
            Self::Start => "start",
            Self::Middle | Self::Center | Self::Centre => "middle",
            Self::End => "end",
        }
    }
}

#[derive(Debug, Clone, Copy, Default, Deserialize)]
#[serde(rename_all = "lowercase")]
enum Role {
    #[default]
    Text,
    Dim,
    Accent,
}

/// `at` is absolute for top-level texts, and an offset from the component centre for
/// texts listed inside a component. `y` is the text baseline. Text is never rotated.
#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
struct TextCfg {
    at: [f64; 2],
    text: String,
    #[serde(default = "default_size")]
    size: f64,
    #[serde(default)]
    anchor: TextAnchor,
    #[serde(default)]
    role: Role,
}

#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
struct ComponentCfg {
    id: String,
    file: String,
    /// Centre of the component on the canvas.
    at: [f64; 2],
    /// Clockwise degrees.
    #[serde(default)]
    rotate: f64,
    #[serde(default = "one")]
    scale: f64,
    /// Overrides the layout's `pin_inset` for this component.
    #[serde(default)]
    pin_inset: Option<f64>,
    #[serde(default)]
    texts: Vec<TextCfg>,
}

#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
struct WireCfg {
    from: Anchor,
    to: Anchor,
    /// Optional intermediate points. Diagonal segments are routed horizontally first.
    #[serde(default)]
    via: Vec<[f64; 2]>,
}

#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
struct Config {
    width: f64,
    height: f64,
    #[serde(default = "default_stroke")]
    stroke: f64,
    /// Distance (in the artwork's own units) between a viewBox edge and the end of the
    /// lead drawn there. Pins sit at the lead ends, so wires meet the artwork with no gap.
    #[serde(default)]
    pin_inset: f64,
    #[serde(default)]
    components: Vec<ComponentCfg>,
    #[serde(default)]
    wires: Vec<WireCfg>,
    /// Filled dots where wires meet.
    #[serde(default)]
    junctions: Vec<Anchor>,
    #[serde(default)]
    texts: Vec<TextCfg>,
}

// ---------------------------------------------------------------------------
// Component files
// ---------------------------------------------------------------------------

struct Loaded {
    /// Everything between the root `<svg>` tags.
    inner: String,
    /// viewBox as (x, y, width, height).
    view_box: (f64, f64, f64, f64),
    /// `xmlns:prefix="uri"` declarations from the root `<svg>`, as (prefix, uri). The root tag
    /// is dropped, but the artwork inside may still use the prefixes (Inkscape leaves
    /// `sodipodi:` and `inkscape:` attributes and elements behind), so the assembled
    /// document has to declare them again or it is not well-formed XML and draws nothing.
    namespaces: Vec<(String, String)>,
}

fn attr<'a>(tag: &'a str, name: &str) -> Option<&'a str> {
    for q in ['"', '\''] {
        let key = format!(" {name}={q}");
        if let Some(i) = tag.find(&key) {
            let rest = &tag[i + key.len()..];
            if let Some(end) = rest.find(q) {
                return Some(&rest[..end]);
            }
        }
    }
    None
}

fn num_attr(tag: &str, name: &str) -> Option<f64> {
    attr(tag, name)?.trim().trim_end_matches("px").parse().ok()
}

/// Every `xmlns:prefix="uri"` on a tag. The default `xmlns` is not included: the assembled
/// document declares that itself.
fn namespace_decls(tag: &str) -> Vec<(String, String)> {
    const KEY: &str = " xmlns:";
    let mut out = Vec::new();
    let mut rest = tag;
    while let Some(i) = rest.find(KEY) {
        rest = &rest[i + KEY.len()..];
        let Some(eq) = rest.find('=') else { break };
        let prefix = rest[..eq].trim();
        let after = rest[eq + 1..].trim_start();
        let Some(q) = after.chars().next().filter(|c| *c == '"' || *c == '\'') else {
            continue;
        };
        let Some(end) = after[1..].find(q) else { break };
        if !prefix.is_empty() {
            out.push((prefix.to_string(), after[1..1 + end].to_string()));
        }
        rest = &after[1 + end + 1..];
    }
    out
}

fn parse_component(src: &str) -> Result<Loaded, String> {
    let start = src.find("<svg").ok_or("no <svg> element found")?;
    let rest = &src[start..];
    let tag_end = rest.find('>').ok_or("unterminated <svg> tag")?;
    let tag = rest[..tag_end].replace(['\n', '\r', '\t'], " ");

    let inner = if tag.ends_with('/') {
        String::new()
    } else {
        let body = &rest[tag_end + 1..];
        let close = body.rfind("</svg>").ok_or("missing </svg>")?;
        body[..close].to_string()
    };

    let from_view_box = attr(&tag, "viewBox").and_then(|v| {
        let n: Vec<f64> = v
            .split(|c: char| c.is_whitespace() || c == ',')
            .filter(|s| !s.is_empty())
            .filter_map(|s| s.parse().ok())
            .collect();
        (n.len() == 4).then(|| (n[0], n[1], n[2], n[3]))
    });
    let view_box = from_view_box
        .or_else(|| Some((0.0, 0.0, num_attr(&tag, "width")?, num_attr(&tag, "height")?)))
        .ok_or("needs a viewBox (or width and height) on the root <svg>")?;

    if !(view_box.2 > 0.0 && view_box.3 > 0.0) {
        return Err("viewBox width and height must be greater than zero".into());
    }
    Ok(Loaded { inner, view_box, namespaces: namespace_decls(&tag) })
}

// ---------------------------------------------------------------------------
// Geometry
// ---------------------------------------------------------------------------

struct Placed {
    cx: f64,
    cy: f64,
    half_w: f64,
    half_h: f64,
    rotate_deg: f64,
}

impl Placed {
    /// Pin position on the canvas. Pins are named in the component's own, unrotated frame:
    /// left/right are the middle of the left/right viewBox edges, top/bottom likewise.
    fn pin(&self, name: &str) -> Option<(f64, f64)> {
        let (x, y) = match name {
            "left" => (-self.half_w, 0.0),
            "right" => (self.half_w, 0.0),
            "top" => (0.0, -self.half_h),
            "bottom" => (0.0, self.half_h),
            _ => return None,
        };
        let (s, c) = self.rotate_deg.to_radians().sin_cos();
        Some((self.cx + x * c - y * s, self.cy + x * s + y * c))
    }
}

fn route(points: &[(f64, f64)]) -> String {
    let mut d = format!("M {:.2} {:.2}", points[0].0, points[0].1);
    let mut prev = points[0];
    for &p in &points[1..] {
        if (p.0 - prev.0).abs() > 0.01 && (p.1 - prev.1).abs() > 0.01 {
            d.push_str(&format!(" L {:.2} {:.2}", p.0, prev.1));
        }
        d.push_str(&format!(" L {:.2} {:.2}", p.0, p.1));
        prev = p;
    }
    d
}

// ---------------------------------------------------------------------------
// Text and colour helpers
// ---------------------------------------------------------------------------

fn xml_escape(s: &str) -> String {
    let mut out = String::with_capacity(s.len());
    for ch in s.chars() {
        match ch {
            '&' => out.push_str("&amp;"),
            '<' => out.push_str("&lt;"),
            '>' => out.push_str("&gt;"),
            '"' => out.push_str("&quot;"),
            '\'' => out.push_str("&apos;"),
            _ => out.push(ch),
        }
    }
    out
}

/// Value as typed by the user, shortened so it cannot blow out the drawing.
fn display_value(raw: &str) -> String {
    let t = raw.trim();
    if t.is_empty() {
        return "?".into();
    }
    let mut chars = t.chars();
    let head: String = chars.by_ref().take(14).collect();
    if chars.next().is_some() {
        format!("{head}…")
    } else {
        head
    }
}

fn fill_template(template: &str, values: &[(&str, &str)]) -> String {
    let mut out = template.to_string();
    for (key, value) in values {
        out = out.replace(&format!("{{{key}}}"), &display_value(value));
    }
    out
}

/// Replace a colour keyword used as an attribute value or inside a `style`.
fn replace_color_word(s: String, word: &str, to: &str) -> String {
    let mut s = s;
    for q in ['"', '\''] {
        s = s.replace(&format!("={q}{word}{q}"), &format!("={q}{to}{q}"));
    }
    for end in [';', '"', '\'', ' ', '}'] {
        s = s.replace(&format!(":{word}{end}"), &format!(":{to}{end}"));
        s = s.replace(&format!(": {word}{end}"), &format!(": {to}{end}"));
    }
    s
}

/// Make component artwork follow the theme.
/// * `currentColor`, black and any near-black grey (e.g. `#141517`) become `main`
///   (the theme's text colour).
/// * white and near-white become `bg` (the theme's background), so knock-out fills work.
/// * other colours are left alone.
fn recolor(src: &str, main: &str, bg: &str) -> String {
    let mut s = src.replace("currentColor", main);
    for word in ["rgb(0,0,0)", "rgb(0, 0, 0)", "black"] {
        s = replace_color_word(s, word, main);
    }
    for word in ["white"] {
        s = replace_color_word(s, word, bg);
    }

    // Hex colours: #rgb or #rrggbb.
    let mut out = String::with_capacity(s.len());
    let mut i = 0;
    while i < s.len() {
        let rest = &s[i..];
        if rest.starts_with('#') {
            let n = rest[1..].bytes().take_while(|b| b.is_ascii_hexdigit()).count();
            if n == 3 || n == 6 {
                let h = &rest[1..1 + n];
                let ch = |k: usize| -> u8 {
                    if n == 3 {
                        u8::from_str_radix(&h[k..k + 1], 16).unwrap_or(0) * 17
                    } else {
                        u8::from_str_radix(&h[2 * k..2 * k + 2], 16).unwrap_or(0)
                    }
                };
                let (r, g, b) = (ch(0), ch(1), ch(2));
                if r <= 0x50 && g <= 0x50 && b <= 0x50 {
                    out.push_str(main);
                } else if r >= 0xf0 && g >= 0xf0 && b >= 0xf0 {
                    out.push_str(bg);
                } else {
                    out.push_str(&rest[..1 + n]);
                }
                i += 1 + n;
                continue;
            }
        }
        let c = rest.chars().next().unwrap_or(' ');
        out.push(c);
        i += c.len_utf8();
    }
    out
}

/// Prefix every selector in a component's `<style>` blocks with `.class`, so one part's
/// CSS (e.g. `circle{fill:none}`) cannot leak onto wires, junctions or other parts.
fn scope_css(css: &str, class: &str) -> String {
    let mut out = String::new();
    for rule in css.split('}') {
        let Some((sel, body)) = rule.split_once('{') else {
            out.push_str(rule);
            continue;
        };
        let scoped: Vec<String> = sel
            .split(',')
            .map(|s| format!(".{class} {}", s.trim()))
            .collect();
        out.push_str(&scoped.join(","));
        out.push('{');
        out.push_str(body);
        out.push('}');
    }
    out
}

fn scope_styles(inner: &str, class: &str) -> String {
    let mut out = String::new();
    let mut rest = inner;
    while let Some(start) = rest.find("<style") {
        out.push_str(&rest[..start]);
        let after = &rest[start..];
        let (Some(open_end), Some(close)) = (after.find('>'), after.find("</style>")) else {
            out.push_str(after);
            return out;
        };
        out.push_str(&after[..open_end + 1]);
        out.push_str(&scope_css(&after[open_end + 1..close], class));
        out.push_str("</style>");
        rest = &after[close + "</style>".len()..];
    }
    out.push_str(rest);
    out
}

fn hex(c: Color) -> String {
    let b = |v: f32| (v.clamp(0.0, 1.0) * 255.0).round() as u8;
    format!("#{:02x}{:02x}{:02x}", b(c.r), b(c.g), b(c.b))
}

/// Concrete families to name in generated `<text>`, tried in order.
///
/// A bare generic family like `sans-serif` is a poor choice here: resvg resolves it
/// through fontdb, whose built-in mapping is the literal name "Arial" (and "Times
/// New Roman" for serif), unless fontdb's fontconfig parser finds an alias. On a
/// system without those Microsoft fonts the generic name matches nothing and every
/// text node is silently dropped, even with hundreds of fonts installed. Naming
/// common concrete families first means Linux (DejaVu/Liberation/Noto), Windows
/// (Arial) and macOS (Helvetica) all resolve directly; the generic stays as a last
/// resort for systems where fontconfig aliasing works.
const FONT_STACK: &str = "DejaVu Sans, Liberation Sans, Noto Sans, Arial, Helvetica, sans-serif";

// ---------------------------------------------------------------------------
// Schematic
// ---------------------------------------------------------------------------

pub struct Schematic {
    cfg: Config,
    files: HashMap<String, Loaded>,
}

impl Schematic {
    /// Load a layout config from the schematics folder, and the component SVGs it names from
    /// the components folder (falling back to the schematics folder).
    pub fn load(config_name: &str) -> Result<Self, String> {
        let schematics = schematic_dir();
        let path = schematics.join(config_name);
        let json = fs::read_to_string(&path)
            .map_err(|e| format!("cannot read {}: {e}", path.display()))?;
        let dirs = [components_dir(), schematics];
        Self::from_sources(&json, |name| read_first(name, &dirs))
    }

    fn from_sources<F>(json: &str, read: F) -> Result<Self, String>
    where
        F: Fn(&str) -> Result<String, String>,
    {
        let cfg: Config =
            serde_json::from_str(json).map_err(|e| format!("invalid schematic config: {e}"))?;

        if !(cfg.width > 0.0 && cfg.height > 0.0) {
            return Err("schematic width and height must be greater than zero".into());
        }

        let mut files = HashMap::new();
        for c in &cfg.components {
            if !(c.scale.is_finite() && c.scale > 0.0) {
                return Err(format!("component '{}': scale must be greater than zero", c.id));
            }
            if !files.contains_key(&c.file) {
                let src = read(&c.file)?;
                let loaded = parse_component(&src).map_err(|e| format!("{}: {e}", c.file))?;
                files.insert(c.file.clone(), loaded);
            }
        }

        let schematic = Self { cfg, files };
        schematic.check()?;
        Ok(schematic)
    }

    fn placed(&self) -> HashMap<&str, Placed> {
        self.cfg
            .components
            .iter()
            .filter_map(|c| {
                let f = self.files.get(&c.file)?;
                let inset = c.pin_inset.unwrap_or(self.cfg.pin_inset).max(0.0);
                Some((
                    c.id.as_str(),
                    Placed {
                        cx: c.at[0],
                        cy: c.at[1],
                        half_w: (f.view_box.2 / 2.0 - inset).max(0.0) * c.scale,
                        half_h: (f.view_box.3 / 2.0 - inset).max(0.0) * c.scale,
                        rotate_deg: c.rotate,
                    },
                ))
            })
            .collect()
    }

    fn resolve(anchor: &Anchor, placed: &HashMap<&str, Placed>) -> Result<(f64, f64), String> {
        match anchor {
            Anchor::Point(p) => Ok((p[0], p[1])),
            Anchor::Pin(s) => {
                let (id, pin) = s
                    .split_once('.')
                    .ok_or_else(|| format!("'{s}' should look like component.pin"))?;
                let comp = placed
                    .get(id)
                    .ok_or_else(|| format!("'{s}': no component with id '{id}'"))?;
                comp.pin(pin).ok_or_else(|| {
                    format!("'{s}': pin must be left, right, top or bottom")
                })
            }
        }
    }

    /// Fail at load time, not at draw time, if the config refers to something missing.
    fn check(&self) -> Result<(), String> {
        let mut seen = std::collections::HashSet::new();
        for c in &self.cfg.components {
            if !seen.insert(c.id.as_str()) {
                return Err(format!("duplicate component id '{}'", c.id));
            }
        }
        let placed = self.placed();
        for w in &self.cfg.wires {
            Self::resolve(&w.from, &placed)?;
            Self::resolve(&w.to, &placed)?;
        }
        for j in &self.cfg.junctions {
            Self::resolve(j, &placed)?;
        }
        Ok(())
    }

    /// The extra `xmlns:prefix="uri"` declarations the root needs, so every prefix the
    /// components use is bound. The first file to declare a prefix wins; sorted for stable output.
    fn namespace_attrs(&self) -> String {
        let mut by_prefix: std::collections::BTreeMap<&str, &str> = Default::default();
        for c in &self.cfg.components {
            if let Some(f) = self.files.get(&c.file) {
                for (prefix, uri) in &f.namespaces {
                    // `xml` is built in, and `xmlns` is not a prefix to declare.
                    if prefix != "xml" && prefix != "xmlns" {
                        by_prefix.entry(prefix).or_insert(uri);
                    }
                }
            }
        }
        by_prefix
            .into_iter()
            .map(|(p, u)| format!(r#" xmlns:{p}="{}""#, xml_escape(u)))
            .collect()
    }

    /// Build the SVG document for the current theme and page inputs.
    ///
    /// `values` maps placeholder names to the text currently typed on the page.
    pub fn render(&self, theme: &Theme, values: &[(&str, &str)]) -> String {
        let palette = theme.extended_palette();
        let main = hex(palette.background.base.text);
        let accent = hex(palette.primary.strong.color);
        let bg = hex(palette.background.base.color);
        let style = |role: Role| match role {
            Role::Text => (main.clone(), 1.0),
            Role::Dim => (main.clone(), 0.65),
            Role::Accent => (accent.clone(), 1.0),
        };

        let placed = self.placed();
        let cfg = &self.cfg;
        let mut out = String::new();

        out.push_str(&format!(
            r#"<svg xmlns="http://www.w3.org/2000/svg"{ns} viewBox="0 0 {w} {h}" width="{w}" height="{h}">"#,
            ns = self.namespace_attrs(),
            w = cfg.width,
            h = cfg.height
        ));

        // Wires first, so component leads are drawn over them.
        out.push_str(&format!(
            r#"<g fill="none" stroke="{main}" stroke-width="{}" stroke-linecap="round" stroke-linejoin="round">"#,
            cfg.stroke
        ));
        for wire in &cfg.wires {
            let (Ok(a), Ok(b)) = (
                Self::resolve(&wire.from, &placed),
                Self::resolve(&wire.to, &placed),
            ) else {
                continue;
            };
            let mut pts = vec![a];
            pts.extend(wire.via.iter().map(|p| (p[0], p[1])));
            pts.push(b);
            out.push_str(&format!(r#"<path d="{}"/>"#, route(&pts)));
        }
        out.push_str("</g>");

        for j in &cfg.junctions {
            if let Ok((x, y)) = Self::resolve(j, &placed) {
                out.push_str(&format!(
                    r#"<circle cx="{x:.2}" cy="{y:.2}" r="{:.2}" fill="{main}"/>"#,
                    cfg.stroke * 1.9
                ));
            }
        }

        for (i, c) in cfg.components.iter().enumerate() {
            let Some(f) = self.files.get(&c.file) else {
                continue;
            };
            let ox = f.view_box.0 + f.view_box.2 / 2.0;
            let oy = f.view_box.1 + f.view_box.3 / 2.0;
            out.push_str(&format!(
                r#"<g class="c{i}" transform="translate({:.2} {:.2}) rotate({:.2}) scale({:.4}) translate({:.4} {:.4})" fill="{main}" color="{main}">"#,
                c.at[0], c.at[1], c.rotate, c.scale, -ox, -oy
            ));
            let scoped = scope_styles(&f.inner, &format!("c{i}"));
            out.push_str(&recolor(&scoped, &main, &bg));
            out.push_str("</g>");
        }

        let mut push_text = |x: f64, y: f64, t: &TextCfg| {
            let (color, opacity) = style(t.role);
            out.push_str(&format!(
                r#"<text x="{x:.2}" y="{y:.2}" font-size="{}" font-family="{FONT_STACK}" text-anchor="{}" fill="{color}" fill-opacity="{opacity}">{}</text>"#,
                t.size,
                t.anchor.svg(),
                xml_escape(&fill_template(&t.text, values))
            ));
        };
        for c in &cfg.components {
            for t in &c.texts {
                push_text(c.at[0] + t.at[0], c.at[1] + t.at[1], t);
            }
        }
        for t in &cfg.texts {
            push_text(t.at[0], t.at[1], t);
        }

        out.push_str("</svg>");
        out
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    // Throwaway in-memory artwork, only for exercising the assembler.
    fn fake(name: &str) -> Result<String, String> {
        match name {
            "part.svg" => Ok(
                r#"<?xml version="1.0"?><svg viewBox="0 0 40 10"><path d="M0 5H40" stroke="currentColor"/></svg>"#
                    .into(),
            ),
            other => Err(format!("missing {other}")),
        }
    }

    const CONFIG: &str = r#"{
        "width": 200, "height": 100,
        "components": [
            { "id": "a", "file": "part.svg", "at": [50, 50],
              "texts": [ { "at": [0, -10], "text": "R = {resistance}" } ] },
            { "id": "b", "file": "part.svg", "at": [150, 50], "rotate": 90 }
        ],
        "wires": [ { "from": "a.right", "to": "b.left" } ],
        "junctions": [ "a.right" ]
    }"#;

    #[test]
    fn reads_view_box() {
        let l = parse_component(r#"<svg width="20px" height="8">x</svg>"#).unwrap();
        assert_eq!(l.view_box, (0.0, 0.0, 20.0, 8.0));
        assert_eq!(l.inner, "x");
        assert!(l.namespaces.is_empty());
    }

    #[test]
    fn rotated_pins_follow_rotation() {
        let p = Placed { cx: 100.0, cy: 100.0, half_w: 20.0, half_h: 5.0, rotate_deg: 90.0 };
        let (x, y) = p.pin("left").unwrap();
        assert!((x - 100.0).abs() < 1e-9 && (y - 80.0).abs() < 1e-9);
    }

    #[test]
    fn unknown_pin_is_a_load_error() {
        let bad = CONFIG.replace(r#"[ "a.right" ]"#, r#"[ "a.middle" ]"#);
        assert_ne!(bad, CONFIG); // the edit really happened
        assert!(Schematic::from_sources(&bad, fake).is_err());
    }

    #[test]
    fn typed_text_is_escaped_and_inserted() {
        let s = Schematic::from_sources(CONFIG, fake).unwrap();
        let svg = s.render(&Theme::Dark, &[("resistance", "<&>")]);
        assert!(svg.contains("R = &lt;&amp;&gt;"));
    }

    #[test]
    fn colours_follow_the_theme() {
        let s = Schematic::from_sources(CONFIG, fake).unwrap();
        let dark = s.render(&Theme::Dark, &[]);
        let light = s.render(&Theme::Light, &[]);
        assert_ne!(dark, light);
        assert!(!dark.contains("currentColor"));
    }

    #[test]
    fn hard_coded_black_is_recoloured() {
        let src = r##"<path stroke="#000000"/><path style="fill:#000;stroke:black"/><path fill="#0001ff"/>"##;
        let out = recolor(src, "#e0e0e0", "#202020");
        assert!(!out.contains("#000000") && !out.contains("#000;") && !out.contains("black"));
        assert!(out.contains(r##"fill="#0001ff""##)); // other colours are left alone
    }

    #[test]
    fn style_block_ink_is_recoloured_and_scoped() {
        let src = r##"<style>path,rect{stroke:#141517}.w{fill:#fff}</style><path d="M0 0"/>"##;
        let out = recolor(&scope_styles(src, "c0"), "#e0e0e0", "#202020");
        assert!(!out.contains("#141517") && !out.contains("#fff"));
        assert!(out.contains(".c0 path,.c0 rect{stroke:#e0e0e0}"));
        assert!(out.contains(".c0 .w{fill:#202020}"));
    }

    #[test]
    fn pin_inset_moves_pins_to_the_lead_ends() {
        let cfg = CONFIG.replace(
            r#""width": 200, "height": 100,"#,
            r#""width": 200, "height": 100, "pin_inset": 5,"#,
        );
        let s = Schematic::from_sources(&cfg, fake).unwrap();
        let placed = s.placed();
        let (x, _) = placed["a"].pin("right").unwrap();
        assert!((x - 65.0).abs() < 1e-9); // 50 + 20 - 5
    }

    #[test]
    fn diagonal_wires_get_an_elbow() {
        assert_eq!(route(&[(0.0, 0.0), (10.0, 5.0)]), "M 0.00 0.00 L 10.00 0.00 L 10.00 5.00");
    }

    #[test]
    fn components_come_from_their_own_folder_with_a_fallback() {
        let root = std::env::temp_dir().join(format!("rc_lab_dirs_{}", std::process::id()));
        let (components, schematics) = (root.join("components"), root.join("schematics"));
        fs::create_dir_all(&components).unwrap();
        fs::create_dir_all(&schematics).unwrap();
        fs::write(components.join("new.svg"), "NEW").unwrap();
        fs::write(schematics.join("old.svg"), "OLD").unwrap();
        // Same name in both: the components folder wins.
        fs::write(components.join("both.svg"), "FROM COMPONENTS").unwrap();
        fs::write(schematics.join("both.svg"), "FROM SCHEMATICS").unwrap();

        let dirs = [components.clone(), schematics.clone()];
        assert_eq!(read_first("new.svg", &dirs).unwrap(), "NEW");
        assert_eq!(read_first("old.svg", &dirs).unwrap(), "OLD");
        assert_eq!(read_first("both.svg", &dirs).unwrap(), "FROM COMPONENTS");
        let err = read_first("gone.svg", &dirs).unwrap_err();
        assert!(err.contains("gone.svg") && err.contains("components") && err.contains("schematics"));
        fs::remove_dir_all(&root).unwrap();
    }

    #[test]
    fn default_folders_are_siblings_under_assets() {
        let (c, s) = (components_dir(), schematic_dir());
        if std::env::var_os("RC_LAB_COMPONENTS").is_none() && std::env::var_os("RC_LAB_SCHEMATICS").is_none() {
            assert!(c.ends_with("assets/components") && s.ends_with("assets/schematics"));
            assert_eq!(c.parent(), s.parent());
        }
    }

    // ----- Inkscape -----

    /// terminal.svg as Inkscape 1.4 saves it: namespaced metadata in the body, and the
    /// namespace declarations on the root tag.
    const INKSCAPE_TERMINAL: &str = r##"<?xml version="1.0" encoding="UTF-8" standalone="no"?>
<svg
   viewBox="0 0 96 64"
   width="96"
   height="64"
   role="img"
   aria-label="Terminal (ANSI / IEEE 315) symbol"
   version="1.1"
   id="svg2"
   sodipodi:docname="terminal.svg"
   inkscape:version="1.4.4 (dcaf3e7, 2026-05-05)"
   xmlns:inkscape="http://www.inkscape.org/namespaces/inkscape"
   xmlns:sodipodi="http://sodipodi.sourceforge.net/DTD/sodipodi-0.dtd"
   xmlns="http://www.w3.org/2000/svg"
   xmlns:svg="http://www.w3.org/2000/svg">
  <defs
     id="defs2" />
  <sodipodi:namedview
     id="namedview2"
     pagecolor="#ffffff"
     bordercolor="#000000"
     inkscape:current-layer="svg2" />
  <title
     id="title1">Terminal (ANSI / IEEE 315) symbol</title>
  <style
     id="style1">path,rect,circle{fill:none;stroke:#141517;stroke-width:2;stroke-linejoin:round;stroke-linecap:round}.f{fill:#141517}.w{fill:#fff}text{fill:#141517;stroke:none;font-family:DejaVu Sans,Liberation Sans,Noto Sans,Arial,Helvetica,sans-serif;font-weight:500}</style>
  <path
     d="M 8,32 H 44"
     id="path1"
     sodipodi:nodetypes="cc" />
  <path
     d="M 52,32 H 88"
     id="path2"
     sodipodi:nodetypes="cc" />
  <circle
     cx="48"
     cy="32"
     r="4"
     id="circle2" />
</svg>
"##;

    const PLAIN_TERMINAL: &str = r##"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 96 64" width="96" height="64" role="img" aria-label="Terminal (ANSI / IEEE 315) symbol"><title>Terminal (ANSI / IEEE 315) symbol</title><style>path,rect,circle{fill:none;stroke:#141517;stroke-width:2;stroke-linejoin:round;stroke-linecap:round}.f{fill:#141517}.w{fill:#fff}text{fill:#141517;stroke:none;font-family:DejaVu Sans,Liberation Sans,Noto Sans,Arial,Helvetica,sans-serif;font-weight:500}</style><path d="M8 32H44"/><path d="M52 32H88"/><circle cx="48" cy="32" r="4"/></svg>"##;

    const TERMINAL_LAYOUT: &str = r#"{ "width": 200, "height": 100,
        "components": [ { "id": "t", "file": "terminal.svg", "at": [100, 50] } ] }"#;

    fn render_terminal(src: &'static str) -> String {
        let s = Schematic::from_sources(TERMINAL_LAYOUT, |_| Ok(src.to_string())).unwrap();
        s.render(&Theme::Dark, &[])
    }

    #[test]
    fn namespace_declarations_are_read_from_the_root_tag() {
        let l = parse_component(INKSCAPE_TERMINAL).unwrap();
        assert_eq!(l.view_box, (0.0, 0.0, 96.0, 64.0));
        assert!(l.namespaces.contains(&(
            "sodipodi".into(),
            "http://sodipodi.sourceforge.net/DTD/sodipodi-0.dtd".into()
        )));
        assert!(l.namespaces.contains(&(
            "inkscape".into(),
            "http://www.inkscape.org/namespaces/inkscape".into()
        )));
        // A plain file declares none.
        assert!(parse_component(PLAIN_TERMINAL).unwrap().namespaces.is_empty());
        assert!(namespace_decls(r#"<svg xmlns:a='x' xmlns:b="y" xmlns="z""#).len() == 2);
    }

    #[test]
    fn an_inkscape_saved_part_declares_its_prefixes_on_the_root() {
        let svg = render_terminal(INKSCAPE_TERMINAL);
        let root = &svg[..svg.find('>').unwrap()];
        assert!(root.contains(r#"xmlns:sodipodi="http://sodipodi.sourceforge.net/DTD/sodipodi-0.dtd""#));
        assert!(root.contains(r#"xmlns:inkscape="http://www.inkscape.org/namespaces/inkscape""#));
        // The plain file needs nothing extra.
        let plain = render_terminal(PLAIN_TERMINAL);
        assert!(!plain[..plain.find('>').unwrap()].contains("xmlns:"));
        // And the drawing itself still comes out recoloured and scoped, as before.
        assert!(svg.contains(".c0 path,.c0 rect,.c0 circle{fill:none;stroke:"));
        assert!(!svg.contains("#141517"));
        // Optionally dump both for an external XML check.
        if let Some(dir) = std::env::var_os("RC_DUMP_DIR") {
            let dir = PathBuf::from(dir);
            fs::write(dir.join("inkscape.svg"), &svg).unwrap();
            fs::write(dir.join("plain.svg"), &plain).unwrap();
        }
    }

    /// Proves schematic text actually rasterises with the fonts iced's SVG renderer
    /// will find, and prints what fontdb sees so failures explain themselves.
    ///
    /// Skipped (with guidance) on systems with no fonts at all; fails with the
    /// fontdb family list if fonts exist but none matches [`FONT_STACK`].
    #[test]
    fn schematic_text_rasterises_with_a_matching_font() {
        use resvg::usvg;

        // Capture usvg's warnings ("No match for 'X' font-family."), which are
        // otherwise invisible: the app never initialises a logger.
        let warnings: std::sync::Arc<std::sync::Mutex<Vec<String>>> = Default::default();
        let _ = log::set_boxed_logger(std::boxed::Box::new(Capture {
            warnings: warnings.clone(),
        }));
        log::set_max_level(log::LevelFilter::Warn);

        // The exact construction iced_wgpu uses (iced_wgpu/src/image/vector.rs).
        let mut fontdb = usvg::fontdb::Database::new();
        fontdb.load_system_fonts();
        let families: Vec<String> = fontdb
            .faces()
            .flat_map(|f| f.families.iter().map(|(n, _)| n.clone()))
            .collect();
        println!("fontdb sees {} families: {}", families.len(), families.join(", "));
        if families.is_empty() {
            println!("no system fonts found; install one (e.g. media-fonts/dejavu) and rerun");
            return;
        }

        let s = Schematic::load("rc_lowpass.json").unwrap();
        let values = [
            ("frequency", "1k"),
            ("voltage", "1"),
            ("resistance", "10k"),
            ("capacitance", "0.1"),
            ("voltage_kind", "RMS"),
        ];
        let svg = s.render(&Theme::Dark, &values);

        // The same drawing with every <text> removed: shapes only.
        let mut shapes_only = String::with_capacity(svg.len());
        let mut rest = svg.as_str();
        while let Some(start) = rest.find("<text") {
            shapes_only.push_str(&rest[..start]);
            let after = &rest[start..];
            let end = after.find("</text>").expect("render always closes <text>");
            rest = &after[end + "</text>".len()..];
        }
        shapes_only.push_str(rest);
        assert_ne!(shapes_only, svg);

        let painted = |svg: &str| -> usize {
            let tree = usvg::Tree::from_data(svg.as_bytes(), &usvg::Options {
                fontdb: fontdb.clone().into(),
                ..usvg::Options::default()
            })
            .expect("the app's own SVG must parse");
            let size = tree.size();
            let mut pixmap =
                tiny_skia::Pixmap::new(size.width() as u32, size.height() as u32).unwrap();
            resvg::render(&tree, tiny_skia::Transform::identity(), &mut pixmap.as_mut());
            pixmap
                .data()
                .chunks_exact(4)
                .filter(|px| px[3] > 0)
                .count()
        };

        let with_text = painted(&svg);
        let without_text = painted(&shapes_only);
        println!("painted pixels: with text {with_text}, shapes only {without_text}");
        for w in warnings.lock().unwrap().iter() {
            println!("renderer warning: {w}");
        }
        assert!(
            with_text > without_text,
            "no text pixels were drawn; fontdb families: {families:?}"
        );
    }

    struct Capture {
        warnings: std::sync::Arc<std::sync::Mutex<Vec<String>>>,
    }

    impl log::Log for Capture {
        fn enabled(&self, metadata: &log::Metadata) -> bool {
            metadata.level() <= log::Level::Warn
        }
        fn log(&self, record: &log::Record) {
            if self.enabled(record.metadata()) {
                self.warnings
                    .lock()
                    .unwrap()
                    .push(format!("{}: {}", record.level(), record.args()));
            }
        }
        fn flush(&self) {}
    }
}
