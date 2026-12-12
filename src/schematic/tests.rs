use super::geometry::Placed;
use super::svg::{expand_includes, namespace_decls, parse_component};
use super::*;
use std::{fs, path::PathBuf};

// Throwaway in-memory artwork, only for exercising the assembler.
fn fake(name: &str) -> Result<String, String> {
    match name {
        "part.svg" => Ok(
            r#"<?xml version="1.0"?><svg viewBox="0 0 40 10"><path d="M0 5H40" stroke="currentColor"/></svg>"#
                .into(),
        ),
        "circle.svg" => Ok(
            r#"<svg viewBox="0 0 26 26"><style>circle{fill:none;stroke:#141517;stroke-width:2}</style><circle cx="13" cy="13" r="12"/></svg>"#
                .into(),
        ),
        "symbol.svg" => Ok(
            r#"<svg viewBox="0 0 26 26"><text x="13" y="13">V</text></svg>"#.into()
        ),
        "meter.svg" => Ok(
            r#"<svg viewBox="0 0 96 64"><path d="M8 32H36"/><use href="circle.svg" x="48" y="32"/><use href="symbol.svg" x="48" y="32"/></svg>"#
                .into(),
        ),
        "self-loop.svg" => Ok(r#"<svg viewBox="0 0 10 10"><use href="self-loop.svg"/></svg>"#.into()),
        "loop-a.svg" => Ok(r#"<svg viewBox="0 0 10 10"><use href="loop-b.svg"/></svg>"#.into()),
        "loop-b.svg" => Ok(r#"<svg viewBox="0 0 10 10"><use href="loop-a.svg"/></svg>"#.into()),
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
    let p = Placed {
        cx: 100.0,
        cy: 100.0,
        half_w: 20.0,
        half_h: 5.0,
        rotate_deg: 90.0,
    };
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
fn colors_follow_the_theme() {
    let s = Schematic::from_sources(CONFIG, fake).unwrap();
    let dark = s.render(&Theme::Dark, &[]);
    let light = s.render(&Theme::Light, &[]);
    assert_ne!(dark, light);
    assert!(!dark.contains("currentColor"));
}

#[test]
fn hard_coded_black_is_recolored() {
    let src =
        r##"<path stroke="#000000"/><path style="fill:#000;stroke:black"/><path fill="#0001ff"/>"##;
    let out = recolor(src, "#e0e0e0", "#202020");
    assert!(!out.contains("#000000") && !out.contains("#000;") && !out.contains("black"));
    assert!(out.contains(r##"fill="#0001ff""##)); // other colors are left alone
}

#[test]
fn style_block_ink_is_recolored_and_scoped() {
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
    assert_eq!(
        route(&[(0.0, 0.0), (10.0, 5.0)]),
        "M 0.00 0.00 L 10.00 0.00 L 10.00 5.00"
    );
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
    assert!(parse_component(PLAIN_TERMINAL)
        .unwrap()
        .namespaces
        .is_empty());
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
    // And the drawing itself still comes out recolored and scoped, as before.
    assert!(svg.contains(".c0 path,.c0 rect,.c0 circle{fill:none;stroke:"));
    assert!(!svg.contains("#141517"));
    // Optionally dump both for an external XML check.
    if let Some(dir) = std::env::var_os("RC_DUMP_DIR") {
        let dir = PathBuf::from(dir);
        fs::write(dir.join("inkscape.svg"), &svg).unwrap();
        fs::write(dir.join("plain.svg"), &plain).unwrap();
    }
}

// ----- Includes -----

#[test]
fn an_include_is_inlined_centered_on_its_point() {
    let cfg = r#"{ "width": 200, "height": 100,
        "components": [ { "id": "m", "file": "meter.svg", "at": [100, 50] } ] }"#;
    let s = Schematic::from_sources(cfg, fake).unwrap();
    let svg = s.render(&Theme::Dark, &[]);
    assert!(!svg.contains("<use"));
    // circle.svg's artwork, centered on the use tag's point (48, 32).
    assert!(svg.contains(r#"<g transform="translate(48.00 32.00) translate(-13.00 -13.00)">"#));
    assert!(svg.contains(r#"<circle cx="13" cy="13" r="12"/>"#));
    assert!(svg.contains(">V</text>"));
    // The include's style rules are scoped like the part's own.
    assert!(svg.contains(".c0 circle{fill:none;stroke:"));
}

#[test]
fn an_include_may_include_further_files() {
    let src = r#"<svg viewBox="0 0 96 64"><use href="meter.svg" x="48" y="32"/></svg>"#;
    let expanded = expand_includes(src, "nested.svg", &fake).unwrap();
    assert!(expanded.contains(r#"<circle cx="13" cy="13" r="12"/>"#));
    assert!(!expanded.contains("<use"));
}

#[test]
fn a_circular_include_is_an_error() {
    for src in ["self-loop.svg", "loop-a.svg"] {
        let err = expand_includes(&fake(src).unwrap(), src, &fake).unwrap_err();
        assert!(err.contains("circular include"), "{src}: {err}");
    }
}

#[test]
fn a_missing_include_names_the_file() {
    let src = r#"<svg viewBox="0 0 10 10"><use href="gone.svg"/></svg>"#;
    let err = expand_includes(src, "outer.svg", &fake).unwrap_err();
    assert!(err.contains("gone.svg"), "{err}");
}

#[test]
fn a_fragment_href_is_left_for_svg_to_resolve() {
    let src = r##"<svg viewBox="0 0 10 10"><circle id="dot" r="1"/><use href="#dot" x="5" y="5"/></svg>"##;
    let expanded = expand_includes(src, "outer.svg", &fake).unwrap();
    assert!(expanded.contains(r##"<use href="#dot" x="5" y="5"/>"##));
}

#[test]
fn an_included_inkscape_file_declares_its_prefixes_on_the_root() {
    let src = r#"<svg viewBox="0 0 96 64"><use href="terminal.svg" x="48" y="32"/></svg>"#;
    let expanded = expand_includes(src, "outer.svg", &|name| match name {
        "terminal.svg" => Ok(INKSCAPE_TERMINAL.into()),
        other => Err(format!("missing {other}")),
    })
    .unwrap();
    let root = &expanded[..expanded.find('>').unwrap()];
    assert!(root.contains(r#"xmlns:sodipodi="http://sodipodi.sourceforge.net/DTD/sodipodi-0.dtd""#));
    assert!(expanded.contains("<sodipodi:namedview"));
}

#[test]
fn every_shipped_round_component_loads_and_expands() {
    let assets = Assets::embedded();
    let round = [
        "ac-voltage-source.svg",
        "ammeter.svg",
        "current-source.svg",
        "generator.svg",
        "lamp.svg",
        "motor.svg",
        "ohmmeter.svg",
        "relay-coil.svg",
        "voltmeter.svg",
        "wattmeter.svg",
    ];
    for file in round {
        let cfg = format!(
            r#"{{ "width": 200, "height": 100,
                "components": [ {{ "id": "p", "file": "{file}", "at": [100, 50] }} ] }}"#
        );
        let (schematic, report) = Schematic::diagnose(&cfg, |n| assets.component(n));
        assert!(schematic.is_some(), "{file}: {:?}", report.errors);
        let svg = schematic.unwrap().render(&Theme::Dark, &[]);
        assert!(
            svg.contains(r#"<circle cx="48" cy="32" r="12"/>"#)
                || svg.contains(r#"<circle cx="13" cy="13" r="12"/>"#),
            "{file}: the shared circle did not expand"
        );
        assert!(!svg.contains("<use"), "{file}: <use> was not expanded");
        // The assembled document must stay well-formed XML for the real renderer.
        use resvg::usvg;
        let fontdb = usvg::fontdb::Database::new();
        let font = usvg::FontdbResolver::new(move || fontdb.clone());
        let resolvers = usvg::Resolvers {
            font: &font,
            ..usvg::Resolvers::default()
        };
        usvg::Tree::from_data(svg.as_bytes(), &usvg::Options::default(), &resolvers)
            .unwrap_or_else(|e| panic!("{file}: rendered SVG does not parse: {e}"));
    }
}

#[test]
fn every_shipped_layout_loads_cleanly() {
    let assets = Assets::embedded();
    let names = assets.layout_names();
    assert!(!names.is_empty());
    for name in names {
        let json = assets.layout(&name).unwrap();
        let (schematic, report) = Schematic::diagnose(&json, |n| assets.component(n));
        assert!(schematic.is_some(), "{name}: {:?}", report.errors);
        assert!(report.warnings.is_empty(), "{name}: {:?}", report.warnings);
    }
}

#[test]
fn problems_are_reported_together() {
    let bad = r#"{ "width": 100, "height": 50,
        "components": [
            { "id": "a", "file": "part.svg", "at": [10, 10], "scale": 0 },
            { "id": "a", "file": "part.svg", "at": [20, 10] }
        ],
        "wires": [ { "from": "a.middle", "to": "zzz.left" } ] }"#;
    let (schematic, report) = Schematic::diagnose(bad, fake);
    assert!(schematic.is_none());
    assert!(report.errors.len() >= 4, "{:?}", report.errors);
}

#[test]
fn placeholders_are_listed() {
    let s = Schematic::from_sources(CONFIG, fake).unwrap();
    assert_eq!(
        s.placeholders().into_iter().collect::<Vec<_>>(),
        ["resistance"]
    );
}

/// Proves schematic text actually rasterizes with the fonts iced's SVG renderer
/// will find, and prints what fontdb sees so failures explain themselves.
///
/// Skipped (with guidance) on systems with no fonts at all; fails with the
/// fontdb family list if fonts exist but none matches [`FONT_STACK`].
#[test]
fn schematic_text_rasterizes_with_a_matching_font() {
    use resvg::usvg;

    // Capture usvg's warnings ("No match for 'X' font-family."), which are
    // otherwise invisible: the app never initializes a logger.
    let warnings: std::sync::Arc<std::sync::Mutex<Vec<String>>> = Default::default();
    let _ = log::set_boxed_logger(std::boxed::Box::new(Capture {
        warnings: warnings.clone(),
    }));
    log::set_max_level(log::LevelFilter::Warn);

    // The same font database iced_wgpu builds (iced_wgpu/src/image/vector.rs): every system
    // font, loaded once. usvg 0.51 takes it through a font resolver instead of `Options`.
    let mut fontdb = usvg::fontdb::Database::new();
    fontdb.load_system_fonts();
    let families: Vec<String> = fontdb
        .faces()
        .flat_map(|f| f.families.iter().map(|(n, _)| n.clone()))
        .collect();
    println!(
        "fontdb sees {} families: {}",
        families.len(),
        families.join(", ")
    );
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
        let font = usvg::FontdbResolver::new({
            let fontdb = fontdb.clone();
            move || fontdb
        });
        let resolvers = usvg::Resolvers {
            font: &font,
            ..usvg::Resolvers::default()
        };
        let tree = usvg::Tree::from_data(svg.as_bytes(), &usvg::Options::default(), &resolvers)
            .expect("the app's own SVG must parse");
        let size = tree.size();
        let mut pixmap = tiny_skia::Pixmap::new(size.width() as u32, size.height() as u32).unwrap();
        resvg::render(
            &tree,
            tiny_skia::Transform::identity(),
            &mut pixmap.as_mut(),
        );
        pixmap
            .data()
            .as_chunks::<4>()
            .0
            .iter()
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
