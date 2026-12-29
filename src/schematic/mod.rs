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
//! drawing on disk keeps QSPICE's own coordinates. The app's viewport instead shows the
//! static schematic: [`Schematic::viewport_render`] hides those input-driven labels, while
//! `roll` still fills them into a file QSpice can open.

pub mod arrange;
pub mod parts;
pub mod records;

use iced::Theme;
use include_dir::{include_dir, Dir};
use qs_viewer::model::{Document, Root, Symbol};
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

    /// The file this drawing was loaded from.
    pub fn name(&self) -> &str {
        &self.name
    }

    /// The `{names}` the drawing's texts ask the page to fill in.
    pub fn placeholders(&self) -> BTreeSet<String> {
        let mut found = BTreeSet::new();
        for text in texts(&self.doc) {
            found.extend(records::placeholder_names(text));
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

    /// The drawing as the app's viewport shows it: the static schematic, with every label
    /// that takes its text from user input hidden. Colors from the theme.
    pub fn viewport_render(&self, theme: &Theme) -> String {
        svg::to_svg(&self.viewport_scene(theme), &Default::default())
    }

    /// The backend-neutral scene for the viewport: the static schematic without the labels
    /// that update themselves from user input, with any remaining overlaps nudged apart.
    pub fn viewport_scene(&self, theme: &Theme) -> Scene {
        let mut doc = self.doc.clone();
        hide_dynamic(&mut doc);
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
    records::text_records(doc)
        .into_iter()
        .map(|(_, text)| &text.text)
        .collect()
}

/// The `{names}` the drawing in `bytes` asks the page to fill in, for files not yet
/// loaded as a [`Schematic`].
pub fn placeholders_in(bytes: &[u8]) -> Result<BTreeSet<String>, String> {
    let doc = qs_viewer::parse::parse(bytes).map_err(|e| e.to_string())?;
    let mut found = BTreeSet::new();
    for text in texts(&doc) {
        found.extend(records::placeholder_names(text));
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

/// Whether a text takes its content from user input: it holds a `{placeholder}`.
fn has_placeholder(text: &str) -> bool {
    !records::placeholder_names(text).is_empty()
}

/// Hides the labels that update themselves from user input, on the cloned document the
/// viewport renders: every `{placeholder}` text and every part's stand-in value. The
/// parsed document and the `.qsch` bytes are not modified, and `roll` still fills them.
fn hide_dynamic(doc: &mut Document) {
    match &mut doc.root {
        Root::Schematic(s) => {
            // Schematic-level texts always render, so drop the dynamic ones outright.
            s.texts.retain(|t| !has_placeholder(&t.text));
            for c in &mut s.components {
                hide_dynamic_symbol(&mut c.symbol);
            }
        }
        Root::Symbol(s) => {
            for t in &mut s.texts {
                if has_placeholder(&t.text) {
                    t.flags |= 2;
                }
            }
        }
    }
}

/// Hides a placed symbol's input-driven labels: its stand-in value (the second text) and
/// any text holding a `{placeholder}`. Symbol texts honor the hidden flag when the scene
/// is built; the name text and plain annotations stay.
fn hide_dynamic_symbol(symbol: &mut Symbol) {
    for (i, t) in symbol.texts.iter_mut().enumerate() {
        if has_placeholder(&t.text) || (i == 1 && parts::is_stand_in(&t.text)) {
            t.flags |= 2;
        }
    }
}

fn fill_placeholders(doc: &mut Document, values: &[(&str, &str)]) {
    let filled: Vec<String> = texts_mut(doc)
        .map(|text| records::replace_placeholders(text, values, display_value))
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
    records::text_records_mut(doc)
        .into_iter()
        .map(|(_, text)| &mut text.text)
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
    use qs_viewer::model::{Component, Links, Symbol, Text};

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

    fn text(value: &str) -> Text {
        Text {
            pos: IPt::new(0, 0),
            size: 1.0,
            align: 0,
            flags: 0,
            color: 0,
            links: Links {
                lookup: -1,
                pin: -1,
            },
            text: value.to_owned(),
        }
    }

    fn component(texts: &[&str]) -> Component {
        Component {
            pos: IPt::new(0, 0),
            rotation: 0,
            stuffing: 0,
            symbol: Symbol {
                texts: texts.iter().map(|t| text(t)).collect(),
                ..Default::default()
            },
        }
    }

    #[test]
    fn native_text_records_address_each_location() {
        let mut doc = Document {
            root: Root::Schematic(ModelSchematic {
                texts: vec![text("root")],
                components: vec![
                    component(&["R1", "<val>"]),
                    component(&["C1", "{capacitance}"]),
                ],
                ..Default::default()
            }),
            had_header: true,
            warnings: Vec::new(),
        };
        let ids: Vec<_> = records::text_records(&doc)
            .into_iter()
            .map(|(id, _)| id)
            .collect();
        assert_eq!(
            ids,
            [
                records::TextRecordId::Schematic(0),
                records::TextRecordId::Component {
                    component: 0,
                    text: 0,
                },
                records::TextRecordId::Component {
                    component: 0,
                    text: 1,
                },
                records::TextRecordId::Component {
                    component: 1,
                    text: 0,
                },
                records::TextRecordId::Component {
                    component: 1,
                    text: 1,
                },
            ]
        );
        for (id, text) in records::text_records_mut(&mut doc) {
            if id == records::TextRecordId::Schematic(0) {
                text.text = "changed".into();
            }
        }
        let Root::Schematic(schematic) = &doc.root else {
            panic!("expected a schematic");
        };
        assert_eq!(schematic.texts[0].text, "changed");
    }

    #[test]
    fn viewport_hides_input_driven_labels() {
        let mut doc = Document {
            root: Root::Schematic(ModelSchematic {
                texts: vec![text("R = {resistance} Ω"), text("Static note")],
                components: vec![
                    component(&["R1", "<val>"]),
                    component(&["V1", "SIN Vdc Vamp Freq"]),
                    component(&["C1", "{capacitance}"]),
                ],
                ..Default::default()
            }),
            had_header: true,
            warnings: Vec::new(),
        };
        hide_dynamic(&mut doc);
        let Root::Schematic(s) = &doc.root else {
            panic!("expected a schematic");
        };
        // The dynamic schematic-level text is gone; the plain annotation stays.
        assert_eq!(s.texts.len(), 1);
        assert_eq!(s.texts[0].text, "Static note");
        // Symbol texts stay in place but the input-driven ones are hidden.
        let hidden = |c: &Component, i: usize| c.symbol.texts[i].is_hidden();
        assert!(!hidden(&s.components[0], 0), "the name R1 stays visible");
        assert!(hidden(&s.components[0], 1), "the <val> stand-in is hidden");
        assert!(hidden(&s.components[1], 1), "the source stand-in is hidden");
        assert!(hidden(&s.components[2], 1), "the placeholder is hidden");
        assert!(!hidden(&s.components[2], 0), "the name C1 stays visible");
    }

    #[test]
    fn every_shipped_drawing_renders_a_static_viewport() {
        let count_text = |scene: &Scene| {
            scene
                .prims
                .iter()
                .filter(|p| matches!(p, qs_viewer::scene::Prim::Text(_)))
                .count()
        };
        let mut any_hidden = false;
        for name in names() {
            let s = Schematic::load(&name).unwrap_or_else(|e| panic!("{name}: {e}"));
            let report = s.viewport_render(&Theme::Light);
            assert!(report.trim_end().ends_with("</svg>"), "{name}");
            let filled = count_text(&s.scene(&Theme::Light, &[]));
            let viewport = count_text(&s.viewport_scene(&Theme::Light));
            assert!(viewport <= filled, "{name}");
            any_hidden |= viewport < filled;
        }
        assert!(any_hidden, "some drawing has input-driven labels to hide");
    }
}
