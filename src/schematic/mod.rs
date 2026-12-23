//! Loads the QSpice drawings (`.qsch`) that the calculators, worksheets and quizzes show.
//!
//! A drawing is a QSpice schematic file. [`qs_viewer`] parses the bytes into a
//! [`Document`] and turns it into a [`Scene`], and `svg::to_svg` writes the picture the
//! page shows. The shipped drawings are compiled in from `assets/schematics/`; while
//! editing, `RC_LAB_SCHEMATICS` points the loader at a real folder instead.
//!
//! A part QSPICE has not been given a value for is filled by its name (see [`parts`]).
//! Text in a drawing may also hold `{placeholders}`. [`Schematic::placeholders`] lists what a
//! drawing asks for, and [`Schematic::render`] fills them in from the page's current
//! values before the scene is built, so labels follow the typed numbers. Labels whose
//! boxes would overlap are nudged apart when the scene is built (see [`arrange`]); the
//! drawing on disk keeps QSPICE's own coordinates.

pub mod arrange;
pub mod parts;

use iced::Theme;
use include_dir::{include_dir, Dir};
use qs_viewer::model::{Document, Root, Text};
use qs_viewer::theme::Rgba;
use qs_viewer::{svg, Scene, Theme as QschTheme};
use std::collections::BTreeSet;
use std::{fs, path::PathBuf};

static EMBEDDED: Dir<'static> = include_dir!("$CARGO_MANIFEST_DIR/assets/schematics");

/// A drawing, loaded and parsed.
#[derive(Debug)]
pub struct Schematic {
    name: String,
    doc: Document,
}

impl Schematic {
    /// Loads the drawing `name` from the program's assets (see [`qs_viewer`]).
    pub fn load(name: &str) -> Result<Self, String> {
        let bytes = read(name)?;
        let doc = qs_viewer::parse::parse(&bytes).map_err(|e| format!("{name}: {e}"))?;
        Ok(Schematic {
            name: name.to_owned(),
            doc,
        })
    }

    /// The `{names}` the drawing's texts ask the page to fill in.
    pub fn placeholders(&self) -> BTreeSet<String> {
        let mut found = BTreeSet::new();
        for text in texts(&self.doc) {
            scan_placeholders(text, &mut found);
        }
        found
    }

    /// The drawing as SVG text: values filled in, colors from the theme.
    pub fn render(&self, theme: &Theme, values: &[(&str, &str)]) -> String {
        svg::to_svg(&self.scene(theme, values), &Default::default())
    }

    /// The backend-neutral scene for the current theme and values: what `render` writes
    /// out, before it becomes SVG.
    pub fn scene(&self, theme: &Theme, values: &[(&str, &str)]) -> Scene {
        let mut doc = self.doc.clone();
        fill_placeholders(&mut doc, values);
        parts::fill(&mut doc, values, display_value);
        for w in &doc.warnings {
            eprintln!("{}: {w}", self.name);
        }
        let mut scene = Scene::build(&doc, &qsch_theme(theme));
        arrange::arrange_labels(&mut scene);
        scene
    }
}

/// Every drawing file shipped with the program, sorted.
pub fn names() -> Vec<String> {
    match std::env::var_os("RC_LAB_SCHEMATICS") {
        Some(dir) => Folder::Disk(PathBuf::from(dir)).names(),
        None => Folder::Embedded(&EMBEDDED).names(),
    }
}

enum Folder {
    Embedded(&'static Dir<'static>),
    Disk(PathBuf),
}

impl Folder {
    fn read(&self, name: &str) -> Option<Vec<u8>> {
        match self {
            Self::Embedded(dir) => dir.get_file(name).map(|f| f.contents().to_vec()),
            Self::Disk(dir) => fs::read(dir.join(name)).ok(),
        }
    }

    /// File names ending in `.qsch` or `.qsym`, sorted.
    fn names(&self) -> Vec<String> {
        let raw: Vec<String> = match self {
            Self::Embedded(dir) => dir
                .files()
                .filter_map(|f| f.path().file_name()?.to_str().map(str::to_string))
                .collect(),
            Self::Disk(dir) => fs::read_dir(dir)
                .into_iter()
                .flatten()
                .flatten()
                .filter_map(|e| e.file_name().into_string().ok())
                .collect(),
        };
        let mut names: Vec<String> = raw
            .into_iter()
            .filter(|n| n.ends_with(".qsch") || n.ends_with(".qsym"))
            .collect();
        names.sort();
        names.dedup();
        names
    }
}

fn read(name: &str) -> Result<Vec<u8>, String> {
    let folder = match std::env::var_os("RC_LAB_SCHEMATICS") {
        Some(dir) => Folder::Disk(PathBuf::from(dir)),
        None => Folder::Embedded(&EMBEDDED),
    };
    folder
        .read(name)
        .ok_or_else(|| format!("cannot read the drawing {name}"))
}

/// The text of every record a drawing shows: the schematic's own texts and each placed
/// symbol's attribute texts.
fn texts(doc: &Document) -> Vec<&String> {
    let mut out = Vec::new();
    match &doc.root {
        Root::Schematic(s) => {
            out.extend(s.texts.iter().map(|t| &t.text));
            for c in &s.components {
                out.extend(c.symbol.texts.iter().map(|t| &t.text));
            }
        }
        Root::Symbol(s) => out.extend(s.texts.iter().map(|t| &t.text)),
    }
    out
}

/// The `{names}` the drawing in `bytes` asks the page to fill in, for files not yet
/// loaded as a [`Schematic`].
pub fn placeholders_in(bytes: &[u8]) -> Result<BTreeSet<String>, String> {
    let doc = qs_viewer::parse::parse(bytes).map_err(|e| e.to_string())?;
    let mut found = BTreeSet::new();
    for text in texts(&doc) {
        scan_placeholders(text, &mut found);
    }
    Ok(found)
}

/// The drawing `name` with its `{placeholders}` replaced by `values`: a file QSpice can
/// open, rolled from what the page holds. The substitution happens on the raw bytes, so
/// every record survives exactly as QSpice wrote it, and values go in as given — no
/// shortening, and an empty value removes its placeholder. The result is re-parsed, so a
/// roll either produces a file the app can read again or names the problem.
pub fn roll(name: &str, values: &[(&str, &str)]) -> Result<Vec<u8>, String> {
    let bytes = read(name)?;
    roll_bytes(&bytes, values).map_err(|e| format!("{name}: {e}"))
}

fn roll_bytes(bytes: &[u8], values: &[(&str, &str)]) -> Result<Vec<u8>, String> {
    let mut out = bytes.to_vec();
    for (key, value) in values {
        out = replace_all(&out, format!("{{{key}}}").as_bytes(), value.as_bytes());
    }
    out = parts::fill_bytes(&out, values);
    qs_viewer::parse::parse(&out)
        .map(|_| out)
        .map_err(|e| e.to_string())
}

/// Every `from` in `bytes` becomes `to`, scanning forward so replacements never rescan.
fn replace_all(bytes: &[u8], from: &[u8], to: &[u8]) -> Vec<u8> {
    let mut out = Vec::with_capacity(bytes.len());
    let mut rest = bytes;
    while let Some(i) = rest.windows(from.len()).position(|w| w == from) {
        out.extend_from_slice(&rest[..i]);
        out.extend_from_slice(to);
        rest = &rest[i + from.len()..];
    }
    out.extend_from_slice(rest);
    out
}

fn scan_placeholders(text: &str, found: &mut BTreeSet<String>) {
    let mut rest = text;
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

fn fill_placeholders(doc: &mut Document, values: &[(&str, &str)]) {
    let filled: Vec<String> = texts_mut(doc)
        .map(|text| {
            let mut out = text.clone();
            for (key, value) in values {
                out = out.replace(&format!("{{{key}}}"), &display_value(value));
            }
            out
        })
        .collect();
    for (text, done) in texts_mut(doc).zip(filled) {
        *text = done;
    }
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

/// Mutable form of [`texts`]: the schematic's texts and each placed symbol's.
fn texts_mut(doc: &mut Document) -> impl Iterator<Item = &mut String> {
    match &mut doc.root {
        Root::Schematic(s) => {
            let own = s.texts.iter_mut().map(|t: &mut Text| &mut t.text);
            let attrs = s
                .components
                .iter_mut()
                .flat_map(|c| c.symbol.texts.iter_mut())
                .map(|t: &mut Text| &mut t.text);
            own.chain(attrs).collect::<Vec<_>>().into_iter()
        }
        Root::Symbol(s) => s
            .texts
            .iter_mut()
            .map(|t: &mut Text| &mut t.text)
            .collect::<Vec<_>>()
            .into_iter(),
    }
}

/// The drawing colors, from the page's theme: everything that draws ink gets the theme's
/// text color (comments at the dim opacity the pages used), the paper gets the background.
/// Colors with a fixed meaning (errors, block fills) keep QSpice's factory defaults.
fn qsch_theme(theme: &Theme) -> QschTheme {
    let palette = theme.extended_palette();
    let ink = rgba(palette.background.base.text);
    let paper = rgba(palette.background.base.color);
    let mut t = QschTheme::light();
    t.background = paper;
    t.symbol = ink;
    t.wire = ink;
    t.bus = ink;
    t.junction = ink;
    t.ground = ink;
    t.net_label = ink;
    t.port = ink;
    t.attribute_text = ink;
    t.pin_text = ink;
    t.directive_text = ink;
    t.comment_text = ink.with_alpha(166);
    t
}

fn rgba(c: iced::Color) -> Rgba {
    let b = |v: f32| (v.clamp(0.0, 1.0) * 255.0).round() as u8;
    Rgba::rgba(b(c.r), b(c.g), b(c.b), b(c.a))
}

#[cfg(test)]
mod tests {
    use super::*;
    use qs_viewer::geom::IPt;
    use qs_viewer::model::Schematic as ModelSchematic;
    use qs_viewer::model::{Component, Links, Symbol};

    /// A one-text drawing as it sits on disk, braces and all.
    fn one_text_file(text: &[u8]) -> Vec<u8> {
        let mut out = vec![0xFF, 0xD8, 0xFF, 0xDB];
        out.extend_from_slice(b"\xABschematic\n");
        out.extend_from_slice(b"  \xABtext (0,0) 1 7 0 0x1000000 -1 -1 \"");
        out.extend_from_slice(text);
        out.extend_from_slice(b"\"\xBB\n\xBB\n");
        out
    }

    #[test]
    fn roll_fills_placeholders_and_stays_readable() {
        let file = one_text_file(b"R = {r}, kind {voltage_kind}");
        let rolled = roll_bytes(&file, &[("r", "1.5k"), ("voltage_kind", "")]).unwrap();
        assert!(rolled.windows(9).any(|w| w == b"R = 1.5k,"));
        assert!(rolled.windows(4).any(|w| w == b"kind"));
        assert!(placeholders_in(&rolled).unwrap().is_empty());
    }

    #[test]
    fn replace_all_replaces_every_copy_and_keeps_the_rest() {
        assert_eq!(replace_all(b"a{r}b{r}c", b"{r}", b"x"), b"axbxc");
        assert_eq!(replace_all(b"no braces", b"{r}", b"x"), b"no braces");
        assert_eq!(replace_all(b"{r}{r}", b"{r}", b""), b"");
        assert_eq!(replace_all(b"\xAB{r}\xBB", b"{r}", b"1k"), b"\xAB1k\xBB");
    }

    fn doc_with_texts(labels: &[&str]) -> Document {
        let symbol_texts = labels.iter().map(|&t| Text {
            pos: IPt::new(0, 0),
            size: 1.0,
            align: 0,
            flags: 0,
            color: 0,
            links: Links {
                lookup: -1,
                pin: -1,
            },
            text: t.to_owned(),
        });
        Document {
            root: Root::Schematic(ModelSchematic {
                components: vec![Component {
                    pos: IPt::new(0, 0),
                    rotation: 0,
                    stuffing: 0,
                    symbol: Symbol {
                        texts: symbol_texts.collect(),
                        ..Symbol::default()
                    },
                }],
                ..ModelSchematic::default()
            }),
            had_header: true,
            warnings: Vec::new(),
        }
    }

    #[test]
    fn placeholders_are_listed() {
        let doc = doc_with_texts(&["R = {resistance} Ω", "plain", "{missing_brace"]);
        let s = Schematic {
            name: "t.qsch".into(),
            doc,
        };
        assert_eq!(
            s.placeholders().into_iter().collect::<Vec<_>>(),
            ["resistance"]
        );
    }

    #[test]
    fn values_are_filled_shortened_and_emptied_to_a_question_mark() {
        let doc = doc_with_texts(&["C = {capacitance} µF", "R = {resistance}"]);
        let mut s = Schematic {
            name: "t.qsch".into(),
            doc,
        };
        let values = [("capacitance", " 0.10000000001 "), ("resistance", "")];
        fill_placeholders(&mut s.doc, &values);
        let shown: Vec<String> = texts(&s.doc).into_iter().cloned().collect();
        assert_eq!(shown, ["C = 0.10000000001 µF", "R = ?"]);
        let long = doc_with_texts(&["{resistance}"]);
        let mut s = Schematic {
            name: "t.qsch".into(),
            doc: long,
        };
        fill_placeholders(&mut s.doc, &[("resistance", "1234567890123456789")]);
        assert_eq!(texts(&s.doc)[0], "12345678901234…");
    }

    #[test]
    fn rendering_follows_the_theme_and_the_values() {
        let doc = doc_with_texts(&["{resistance} Ω"]);
        let s = Schematic {
            name: "t.qsch".into(),
            doc,
        };
        let svg = s.render(&Theme::Light, &[("resistance", "10k")]);
        assert!(svg.starts_with("<?xml"));
        assert!(svg.trim_end().ends_with("</svg>"));
        assert_ne!(
            s.render(&Theme::Light, &[]),
            s.render(&Theme::Light, &[("resistance", "22k")])
        );
        assert_ne!(s.render(&Theme::Light, &[]), s.render(&Theme::Dark, &[]));
    }

    #[test]
    fn a_missing_drawing_is_an_error_naming_the_file() {
        let err = Schematic::load("gone.qsch").unwrap_err();
        assert!(err.contains("gone.qsch"), "{err}");
    }

    #[test]
    fn every_shipped_drawing_loads_cleanly() {
        for name in names() {
            let s = Schematic::load(&name).unwrap_or_else(|e| panic!("{name}: {e}"));
            let report = s.render(&Theme::Light, &[]);
            assert!(report.trim_end().ends_with("</svg>"), "{name}");
        }
    }
}
