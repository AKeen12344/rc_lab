//! Checker and exporter for the QSpice drawings.
//!
//! It calls the same loader the program uses (`rc_filter_lab::schematic`), so what this
//! reports is exactly what the program draws.
//!
//!     cargo run --bin schematic_tool -- check               # load every drawing
//!     cargo run --bin schematic_tool -- check rc_lowpass.qsch
//!     cargo run --bin schematic_tool -- render rc_lowpass.qsch --theme Dark -o out.svg
//!     cargo run --bin schematic_tool -- render rc_lowpass.qsch -o out.png --dpi 300
//!
//! `--theme NAME` picks any of the app's 22 themes (default Dark). `--value name=value`
//! fills one `{name}` placeholder (repeatable). `RC_LAB_SCHEMATICS` points the loader at a
//! real folder instead of the compiled-in drawings.
use iced::Theme;
use rc_filter_lab::qsch::{raster, svg, ExportOptions};
use rc_filter_lab::schematic::{names, Schematic};
use std::process::ExitCode;

const USAGE: &str = "\
schematic_tool - check and export the QSpice drawings

USAGE:
    schematic_tool check [FILE]...
    schematic_tool render FILE [-o OUT] [--theme NAME] [--value NAME=VALUE]... [--dpi N]
                               [--transparent] [--margin UNITS]

With no FILE, `check` loads every drawing shipped in assets/schematics. `render` writes an
SVG or PNG (by the extension of OUT, default out.svg).
";

fn theme_named(name: &str) -> Option<Theme> {
    Theme::ALL.iter().find(|t| t.to_string() == name).cloned()
}

fn main() -> ExitCode {
    match run() {
        Ok(()) => ExitCode::SUCCESS,
        Err(e) => {
            eprintln!("error: {e}");
            ExitCode::FAILURE
        }
    }
}

fn run() -> Result<(), String> {
    let mut it = std::env::args().skip(1);
    let Some(command) = it.next() else {
        print!("{USAGE}");
        return Ok(());
    };
    match command.as_str() {
        "check" => check(it.collect()),
        "render" => render(it.collect()),
        "-h" | "--help" | "help" => {
            print!("{USAGE}");
            Ok(())
        }
        other => Err(format!("unknown command '{other}' (try check or render)")),
    }
}

/// Loads each drawing the way the program does. The exit code is 1 if any drawing cannot
/// be loaded; warnings and placeholders are reported for the ones that do.
fn check(files: Vec<String>) -> Result<(), String> {
    let targets = if files.is_empty() { names() } else { files };
    if targets.is_empty() {
        println!("no drawings found in assets/schematics");
        return Ok(());
    }
    let mut failed = 0;
    for name in &targets {
        match Schematic::load(name) {
            Ok(s) => {
                println!("✓ {name}");
                for p in s.placeholders() {
                    println!("  placeholder {{{p}}}");
                }
            }
            Err(e) => {
                failed += 1;
                println!("✗ {e}");
            }
        }
    }
    println!(
        "{} of {} drawings OK",
        targets.len() - failed,
        targets.len()
    );
    if failed > 0 {
        Err(format!("{failed} drawing(s) failed to load"))
    } else {
        Ok(())
    }
}

fn render(args: Vec<String>) -> Result<(), String> {
    let mut it = args.into_iter();
    let file = it.next().ok_or("render needs a drawing file")?;
    let mut out = "out.svg".to_owned();
    let mut theme = Theme::Dark;
    let mut values: Vec<(String, String)> = Vec::new();
    let mut opts = ExportOptions::default();
    while let Some(arg) = it.next() {
        match arg.as_str() {
            "-o" | "--out" => out = it.next().ok_or("-o needs a file name")?,
            "--theme" => {
                let n = it.next().ok_or("--theme needs a name")?;
                theme = theme_named(&n).ok_or_else(|| format!("unknown theme '{n}'"))?;
            }
            "--value" => {
                let kv = it.next().ok_or("--value needs name=value")?;
                let (k, v) = kv.split_once('=').ok_or("--value needs name=value")?;
                values.push((k.to_owned(), v.to_owned()));
            }
            "--dpi" => {
                let v: f64 = it
                    .next()
                    .ok_or("--dpi needs a number")?
                    .parse()
                    .map_err(|_| "--dpi needs a number")?;
                if !(v > 0.0 && v.is_finite()) {
                    return Err("--dpi must be a positive number".into());
                }
                opts.dpi = v;
            }
            "--margin" => {
                let v: f64 = it
                    .next()
                    .ok_or("--margin needs a number")?
                    .parse()
                    .map_err(|_| "--margin needs a number")?;
                if !(v >= 0.0 && v.is_finite()) {
                    return Err("--margin must not be negative".into());
                }
                opts.margin = v;
            }
            "--transparent" => opts.transparent = true,
            s => return Err(format!("unknown option {s}")),
        }
    }

    let schematic = Schematic::load(&file)?;
    let values: Vec<(&str, &str)> = values
        .iter()
        .map(|(k, v)| (k.as_str(), v.as_str()))
        .collect();
    let scene = schematic.scene(&theme, &values);
    let data: Vec<u8> = match out.rsplit('.').next().unwrap_or_default() {
        "png" => raster::to_png(&scene, &opts).map_err(|e| e.to_string())?,
        "svg" => svg::to_svg(&scene, &opts).into_bytes(),
        _ => return Err("the output file must end in .svg or .png".into()),
    };
    std::fs::write(&out, &data).map_err(|e| format!("{out}: {e}"))?;
    println!("wrote {out}");
    Ok(())
}
