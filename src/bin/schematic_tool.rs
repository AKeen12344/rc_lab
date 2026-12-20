//! Checker and exporter for the QSpice drawings.
//!
//! It calls the same loader the program uses (`rc_filter_lab::schematic`), so what this
//! reports is exactly what the program draws.
//!
//!     cargo run --bin schematic_tool -- check               # load every drawing
//!     cargo run --bin schematic_tool -- check rc_lowpass.qsch
//!     cargo run --bin schematic_tool -- render rc_lowpass.qsch --theme Dark -o out.svg
//!     cargo run --bin schematic_tool -- render rc_lowpass.qsch -o out.png --dpi 300
//!     cargo run --bin schematic_tool -- reapply             # re-inject {placeholders}
//!
//! `--theme NAME` picks any of the app's 22 themes (default Dark). `--value name=value`
//! fills one `{name}` placeholder (repeatable). `RC_LAB_SCHEMATICS` points the loader at a
//! real folder instead of the compiled-in drawings.
use iced::Theme;
use rc_filter_lab::qsch::{raster, svg, ExportOptions};
use rc_filter_lab::schematic::{names, placeholders_in, Schematic};
use std::path::PathBuf;
use std::process::ExitCode;

const USAGE: &str = "\
schematic_tool - check and export the QSpice drawings

USAGE:
    schematic_tool check [FILE]...
    schematic_tool render FILE [-o OUT] [--theme NAME] [--value NAME=VALUE]... [--dpi N]
                               [--transparent] [--margin UNITS]
    schematic_tool reapply [FILE]...

With no FILE, `check` loads every drawing shipped in assets/schematics. `render` writes an
SVG or PNG (by the extension of OUT, default out.svg). `reapply` re-injects the
{placeholders} a QSpice re-export wiped: it follows placeholders.txt in the drawings folder
(RC_LAB_SCHEMATICS, else assets/schematics), where each drawing lists rules of the form

    <record locator> | <text>

The record whose line contains the locator gets its quoted text replaced. Locators must
match exactly one record and hold no quote, so position-based locators like
`text (-670,100) 1 75` keep working after the text they replaced has changed.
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
        "reapply" => reapply(it.collect()),
        "-h" | "--help" | "help" => {
            print!("{USAGE}");
            Ok(())
        }
        other => Err(format!(
            "unknown command '{other}' (try check, render or reapply)"
        )),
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

/// One `placeholders.txt` rule: the record whose line holds `locator` gets its quoted
/// text replaced by `text`.
#[derive(Debug)]
struct Rule {
    file: String,
    locator: String,
    text: String,
}

/// The folder the drawings are edited in: `RC_LAB_SCHEMATICS`, else the repo's own.
fn drawings_folder() -> PathBuf {
    std::env::var_os("RC_LAB_SCHEMATICS")
        .map(PathBuf::from)
        .unwrap_or_else(|| PathBuf::from("assets/schematics"))
}

/// Re-injects the `{placeholders}` a QSpice re-export wiped, following the
/// `placeholders.txt` manifest next to the drawings.
fn reapply(files: Vec<String>) -> Result<(), String> {
    let folder = drawings_folder();
    let manifest_path = folder.join("placeholders.txt");
    let manifest = std::fs::read_to_string(&manifest_path)
        .map_err(|e| format!("{}: {e}", manifest_path.display()))?;
    let rules = parse_manifest(&manifest)?;
    let wanted: Vec<&Rule> = if files.is_empty() {
        rules.iter().collect()
    } else {
        for f in &files {
            if !rules.iter().any(|r| &r.file == f) {
                return Err(format!("placeholders.txt has no rules for {f}"));
            }
        }
        rules
            .iter()
            .filter(|r| files.iter().any(|f| f == &r.file))
            .collect()
    };
    let mut order: Vec<String> = Vec::new();
    for r in &wanted {
        if !order.contains(&r.file) {
            order.push(r.file.clone());
        }
    }
    let mut failed = 0;
    for file in &order {
        let rules: Vec<&Rule> = wanted.iter().filter(|r| &r.file == file).copied().collect();
        if let Err(e) = apply_rules(&folder, file, &rules) {
            failed += 1;
            println!("✗ {e}");
        }
    }
    if failed > 0 {
        Err(format!("{failed} drawing(s) failed to reapply"))
    } else {
        Ok(())
    }
}

/// Applies `rules` to one drawing on disk and reports the placeholders it now shows.
fn apply_rules(folder: &std::path::Path, file: &str, rules: &[&Rule]) -> Result<(), String> {
    let path = folder.join(file);
    let bytes = std::fs::read(&path).map_err(|e| format!("{}: {e}", path.display()))?;
    let mut lines: Vec<Vec<u8>> = bytes
        .split_inclusive(|&b| b == b'\n')
        .map(<[u8]>::to_vec)
        .collect();
    for rule in rules {
        let loc = rule.locator.as_bytes();
        let hits: Vec<usize> = lines
            .iter()
            .enumerate()
            .filter(|(_, l)| l.windows(loc.len()).any(|w| w == loc))
            .map(|(i, _)| i)
            .collect();
        let i = match hits[..] {
            [i] => i,
            [] => return Err(format!("{file}: no record matches '{}'", rule.locator)),
            _ => {
                return Err(format!(
                    "{file}: '{}' matches {} records, it must match one",
                    rule.locator,
                    hits.len()
                ))
            }
        };
        let line = &mut lines[i];
        let open = line.iter().position(|&b| b == b'"').ok_or_else(|| {
            format!(
                "{file}: the record matching '{}' has no quoted text",
                rule.locator
            )
        })?;
        let close = line
            .iter()
            .rposition(|&b| b == b'"')
            .filter(|&c| c > open)
            .ok_or_else(|| {
                format!(
                    "{file}: the record matching '{}' has no quoted text",
                    rule.locator
                )
            })?;
        let mut next = line[..=open].to_vec();
        next.extend_from_slice(rule.text.as_bytes());
        next.extend_from_slice(&line[close..]);
        *line = next;
    }
    let out: Vec<u8> = lines.concat();
    if out != bytes {
        std::fs::write(&path, &out).map_err(|e| format!("{}: {e}", path.display()))?;
        println!("✓ {file}: {} placeholder(s) written", rules.len());
    } else {
        println!("✓ {file}: already up to date");
    }
    for p in placeholders_in(&out)? {
        println!("  placeholder {{{p}}}");
    }
    Ok(())
}

/// Reads the manifest: non-indented lines name drawings, indented lines are
/// `locator | text` rules for the drawing named above them; `#` starts a comment.
fn parse_manifest(text: &str) -> Result<Vec<Rule>, String> {
    let mut rules: Vec<Rule> = Vec::new();
    let mut seen: Vec<String> = Vec::new();
    for (n, raw) in text.lines().enumerate() {
        let line = raw.trim_end();
        let err = |m: &str| format!("placeholders.txt line {}: {m}", n + 1);
        if line.trim().is_empty() || line.trim_start().starts_with('#') {
            continue;
        }
        if line.starts_with(char::is_whitespace) {
            let file = seen
                .last()
                .ok_or_else(|| err("an indented rule must follow a drawing name"))?;
            let (locator, text) = line
                .trim()
                .split_once('|')
                .ok_or_else(|| err("a rule needs `locator | text`"))?;
            let locator = locator.trim();
            let text = text.trim();
            if locator.is_empty() {
                return Err(err("the locator is empty"));
            }
            if locator.contains('"') {
                return Err(err("the locator must not contain a quote"));
            }
            if text.is_empty() {
                return Err(err("the text is empty"));
            }
            rules.push(Rule {
                file: file.clone(),
                locator: locator.to_owned(),
                text: text.to_owned(),
            });
        } else {
            let name = line.trim();
            if !(name.ends_with(".qsch") || name.ends_with(".qsym")) {
                return Err(err("a drawing name must end in .qsch or .qsym"));
            }
            if seen.iter().any(|f| f == name) {
                return Err(err("the drawing is listed twice"));
            }
            seen.push(name.to_owned());
        }
    }
    if rules.is_empty() {
        return Err("placeholders.txt has no rules".into());
    }
    Ok(rules)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn record(locator: &str, text: &str) -> Vec<u8> {
        let mut line = vec![0xAB];
        line.extend_from_slice(locator.as_bytes());
        line.extend_from_slice(format!(" \"{text}\"").as_bytes());
        line.push(0xBB);
        line.push(b'\n');
        line
    }

    #[test]
    fn manifest_rules_follow_their_drawing() {
        let rules = parse_manifest(
            "# a comment\n\
             a.qsch\n  text (1,2) 1 7 | {r}\n\
             b.qsym\n  # another comment\n  text (3,4) 1 7 | V{n}\n",
        )
        .unwrap();
        assert_eq!(rules.len(), 2);
        assert_eq!(
            (rules[0].file.as_str(), rules[0].text.as_str()),
            ("a.qsch", "{r}")
        );
        assert_eq!(rules[1].file.as_str(), "b.qsym");
    }

    #[test]
    fn manifest_problems_are_line_numbered() {
        assert!(parse_manifest("  text (1,2) | {r}\n")
            .unwrap_err()
            .contains("line 1"));
        assert!(parse_manifest("a.qsch\n  no pipe here\n")
            .unwrap_err()
            .contains("line 2"));
        assert!(parse_manifest("a.qsch\n  text \"x\" | {r}\n")
            .unwrap_err()
            .contains("quote"));
        assert!(parse_manifest("a.txt\n").unwrap_err().contains(".qsch"));
        assert!(parse_manifest("a.qsch\na.qsch\n")
            .unwrap_err()
            .contains("twice"));
        assert!(parse_manifest("").unwrap_err().contains("no rules"));
    }

    #[test]
    fn reapply_replaces_the_quoted_text_and_repeats_safely() {
        let dir = std::env::temp_dir().join(format!("reapply-write-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let bytes = [
            record("text (1,2) 1 7", "<val>"),
            record("text (3,4) 1 7", "V1"),
        ]
        .concat();
        std::fs::write(dir.join("d.qsch"), &bytes).unwrap();
        let rule = Rule {
            file: "d.qsch".into(),
            locator: "text (1,2) 1 7".into(),
            text: "{r}".into(),
        };
        apply_rules(&dir, "d.qsch", &[&rule]).unwrap();
        let once = std::fs::read(dir.join("d.qsch")).unwrap();
        assert!(once.windows(5).any(|w| w == b"\"{r}\""));
        apply_rules(&dir, "d.qsch", &[&rule]).unwrap();
        let twice = std::fs::read(dir.join("d.qsch")).unwrap();
        assert_eq!(once, twice);
        std::fs::remove_dir_all(&dir).unwrap();
    }

    #[test]
    fn reapply_rejects_ambiguous_and_missing_locators() {
        let dir = std::env::temp_dir().join(format!("reapply-reject-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let bytes = [
            record("text (1,2) 1 7", "<val>"),
            record("text (3,4) 1 7", "V1"),
        ]
        .concat();
        std::fs::write(dir.join("d.qsch"), bytes).unwrap();
        let broad = Rule {
            file: "d.qsch".into(),
            locator: "text".into(),
            text: "{r}".into(),
        };
        assert!(apply_rules(&dir, "d.qsch", &[&broad])
            .unwrap_err()
            .contains("matches 2 records, it must match one"));
        let missing = Rule {
            file: "d.qsch".into(),
            locator: "text (9,9)".into(),
            text: "{r}".into(),
        };
        assert!(apply_rules(&dir, "d.qsch", &[&missing])
            .unwrap_err()
            .contains("no record matches"));
        std::fs::remove_dir_all(&dir).unwrap();
    }
}
