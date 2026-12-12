//! Assembles a schematic SVG from component SVG files and a JSON layout config.
//!
//! * Component artwork (SVG) and layout configs (JSON) are compiled into the program; see
//!   [`Assets`] for how to point them at real folders while editing.
//! * A layout config places components, wires them together by pin name, and adds text.
//! * Text can contain `{placeholders}` that are filled from the page's current inputs.
//! * Colors come from the active iced theme: `currentColor` inside component SVGs is
//!   replaced with the theme's text color, and text/wires use the theme palette.
//!
//! This is the only implementation of the assembly rules: the `schematic_tool` binary (live
//! editor, checker, SVG export) calls straight into it. See `assets/components/README.md`
//! for the artwork conventions.
//!
//! * [`assets`]: where files come from
//! * `config`: the JSON layout schema
//! * `svg`: reading and theming component artwork
//! * `geometry`: placement, pins and wire routing
mod assets;
mod config;
mod geometry;
mod svg;

pub use assets::Assets;

use config::{Anchor, Config, Role, TextCfg};
use geometry::{route, Placed};
use iced::Theme;
use std::collections::{BTreeSet, HashMap};
use svg::{
    expand_includes, fill_template, hex, parse_component, recolor, scope_styles, xml_escape,
    Loaded, FONT_STACK,
};

/// Everything wrong (or worth knowing) about a layout, all at once.
#[derive(Debug, Default, Clone, PartialEq, Eq)]
pub struct Report {
    /// Problems that stop the layout loading.
    pub errors: Vec<String>,
    /// Things that load but are probably mistakes.
    pub warnings: Vec<String>,
}

pub struct Schematic {
    cfg: Config,
    files: HashMap<String, Loaded>,
}

/// The four pin names every component has, in its own unrotated frame.
pub const PINS: [&str; 4] = ["left", "right", "top", "bottom"];

impl Schematic {
    /// Load the layout `config_name` and the component SVGs it names, from the program's
    /// assets (see [`Assets::from_env`]).
    pub fn load(config_name: &str) -> Result<Self, String> {
        Self::load_from(&Assets::from_env(), config_name)
    }

    pub fn load_from(assets: &Assets, config_name: &str) -> Result<Self, String> {
        let json = assets.layout(config_name)?;
        Self::from_sources(&json, |name| assets.component(name))
    }

    /// Check layout text without drawing it, collecting every problem rather than the first.
    /// The schematic is returned when there are no errors.
    pub fn diagnose<F>(json: &str, read: F) -> (Option<Self>, Report)
    where
        F: Fn(&str) -> Result<String, String>,
    {
        let mut report = Report::default();
        let cfg: Config = match serde_json::from_str(json) {
            Ok(cfg) => cfg,
            Err(e) => {
                report.errors.push(format!("invalid schematic config: {e}"));
                return (None, report);
            }
        };

        if !(cfg.width > 0.0 && cfg.height > 0.0) {
            report
                .errors
                .push("schematic width and height must be greater than zero".into());
        }

        let mut files = HashMap::new();
        let mut ids = std::collections::HashSet::new();
        let mut files_ok = true;
        for c in &cfg.components {
            if !ids.insert(c.id.as_str()) {
                report
                    .errors
                    .push(format!("duplicate component id '{}'", c.id));
            }
            if !(c.scale.is_finite() && c.scale > 0.0) {
                report.errors.push(format!(
                    "component '{}': scale must be greater than zero",
                    c.id
                ));
            }
            if c.rotate % 90.0 != 0.0 {
                report.warnings.push(format!(
                    "component '{}': rotate is not a multiple of 90",
                    c.id
                ));
            }
            if !files.contains_key(&c.file) {
                match read(&c.file)
                    .and_then(|src| {
                        expand_includes(&src, &c.file, &read)
                            .map_err(|e| format!("{}: {e}", c.file))
                    })
                    .and_then(|src| parse_component(&src).map_err(|e| format!("{}: {e}", c.file)))
                {
                    Ok(loaded) => {
                        files.insert(c.file.clone(), loaded);
                    }
                    Err(e) => {
                        files_ok = false;
                        report.errors.push(e);
                    }
                }
            }
        }

        let schematic = Self { cfg, files };
        // Pins resolve only against components whose artwork loaded.
        if files_ok {
            report.errors.extend(schematic.unresolved_anchors());
        }
        let ok = report.errors.is_empty();
        (ok.then_some(schematic), report)
    }

    pub(crate) fn from_sources<F>(json: &str, read: F) -> Result<Self, String>
    where
        F: Fn(&str) -> Result<String, String>,
    {
        let (schematic, report) = Self::diagnose(json, read);
        schematic.ok_or_else(|| report.errors.join("; "))
    }

    /// Width and height of a component's artwork, for listing parts.
    pub fn component_size(src: &str) -> Result<(f64, f64), String> {
        let l = parse_component(src)?;
        Ok((l.view_box.2, l.view_box.3))
    }

    /// The `{names}` the layout's texts ask the page to fill in.
    pub fn placeholders(&self) -> BTreeSet<String> {
        let texts = self
            .cfg
            .components
            .iter()
            .flat_map(|c| &c.texts)
            .chain(&self.cfg.texts);
        let mut found = BTreeSet::new();
        for t in texts {
            let mut rest = t.text.as_str();
            while let Some(open) = rest.find('{') {
                let after = &rest[open + 1..];
                let Some(close) = after.find('}') else { break };
                let name = &after[..close];
                if !name.is_empty() && !name.contains(|c: char| c.is_whitespace() || c == '{') {
                    found.insert(name.to_string());
                }
                rest = &after[close + 1..];
            }
        }
        found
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
                comp.pin(pin)
                    .ok_or_else(|| format!("'{s}': pin must be left, right, top or bottom"))
            }
        }
    }

    /// Every wire end or junction that names something missing. Failing at load time, not at
    /// draw time, is the point.
    fn unresolved_anchors(&self) -> Vec<String> {
        let placed = self.placed();
        let wire_ends = self.cfg.wires.iter().enumerate().flat_map(|(i, w)| {
            [
                (format!("wires[{i}].from"), &w.from),
                (format!("wires[{i}].to"), &w.to),
            ]
        });
        let junctions = self
            .cfg
            .junctions
            .iter()
            .enumerate()
            .map(|(i, j)| (format!("junctions[{i}]"), j));
        wire_ends
            .chain(junctions)
            .filter_map(|(where_, anchor)| {
                Self::resolve(anchor, &placed)
                    .err()
                    .map(|e| format!("{where_}: {e}"))
            })
            .collect()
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
        self.render_with(theme, values, false)
    }

    /// Like [`render`](Self::render). With `overlay`, adds a 50-unit grid and every pin's name,
    /// as editing aids that are not part of the program's drawing.
    pub fn render_with(&self, theme: &Theme, values: &[(&str, &str)], overlay: bool) -> String {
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

        if overlay {
            out.push_str(&self.overlay_markup(&placed, &main, &accent));
        }
        out.push_str("</svg>");
        out
    }

    fn overlay_markup(&self, placed: &HashMap<&str, Placed>, main: &str, accent: &str) -> String {
        let (w, h) = (self.cfg.width, self.cfg.height);
        let mut out = format!(
            r#"<g id="overlay" font-family="{FONT_STACK}" font-size="9" pointer-events="none">"#
        );
        for x in (0..=w as i64).step_by(50) {
            out.push_str(&format!(
                r#"<line x1="{x}" y1="0" x2="{x}" y2="{h}" stroke="{main}" stroke-opacity="0.15" stroke-width="1"/><text x="{}" y="9" fill="{main}" fill-opacity="0.5">{x}</text>"#,
                x + 2
            ));
        }
        for y in (0..=h as i64).step_by(50) {
            out.push_str(&format!(
                r#"<line x1="0" y1="{y}" x2="{w}" y2="{y}" stroke="{main}" stroke-opacity="0.15" stroke-width="1"/>"#
            ));
            if y > 0 {
                out.push_str(&format!(
                    r#"<text x="2" y="{}" fill="{main}" fill-opacity="0.5">{y}</text>"#,
                    y - 2
                ));
            }
        }
        let mut ids: Vec<&&str> = placed.keys().collect();
        ids.sort();
        for id in ids {
            for pin in PINS {
                if let Some((x, y)) = placed[*id].pin(pin) {
                    out.push_str(&format!(
                        r#"<circle cx="{x:.2}" cy="{y:.2}" r="3" fill="none" stroke="{accent}" stroke-width="1.2"/><text x="{:.2}" y="{:.2}" fill="{accent}">{}.{pin}</text>"#,
                        x + 4.0,
                        y - 4.0,
                        xml_escape(id)
                    ));
                }
            }
        }
        out.push_str("</g>");
        out
    }
}

/// The text and background colors the program uses for a theme, as `#rrggbb`, for previews.
pub fn theme_colors(theme: &Theme) -> (String, String) {
    let palette = theme.extended_palette();
    (
        hex(palette.background.base.text),
        hex(palette.background.base.color),
    )
}

#[cfg(test)]
mod tests;
