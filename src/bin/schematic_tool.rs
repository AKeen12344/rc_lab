//! Live editor, checker and SVG exporter for the schematic layouts.
//!
//! It calls the same assembler the program uses (`rc_filter_lab::schematic`), so what you see
//! here is exactly what the program draws.
//!
//!     cargo run --bin schematic_tool                       # live editor in your browser
//!     cargo run --bin schematic_tool -- serve rc_lowpass.json
//!     cargo run --bin schematic_tool -- check              # validate every layout
//!     cargo run --bin schematic_tool -- render rc_lowpass.json --theme Dark -o out.svg
//!
//! Options before the command: `--schematics DIR`, `--components DIR` (default: the
//! `assets/` folders of the source tree; `RC_LAB_SCHEMATICS` / `RC_LAB_COMPONENTS` also work).
use iced::Theme;
use rc_filter_lab::schematic::{theme_colors, Assets, Report, Schematic};
use serde_json::{json, Value};
use std::{
    io::{Read, Write},
    net::{TcpListener, TcpStream},
    path::PathBuf,
    process::ExitCode,
    thread,
};

const EDITOR_PAGE: &str = include_str!("schematic_editor.html");

/// Sample values so the preview has something to show. Preview data only: which names the
/// program really supplies is checked by the application's tests against its field tables.
const SAMPLES: &[(&str, &str)] = &[
    // In the form the program supplies them: engineering notation.
    ("frequency", "1k"),
    ("voltage", "1"),
    ("voltage_kind", "RMS"),
    ("resistance", "100"),
    ("capacitance", "100n"),
    ("inductance", "10m"),
    ("winding", "5"),
    ("vdc", "10"),
    ("r1", "50"),
    ("r2", "119"),
    ("r3", "324"),
    ("r4", "465"),
    ("r5", "274"),
    ("c1", "4.7µ"),
    ("c2", "22.6n"),
    ("c3", "1µ"),
    ("l1", "1m"),
    ("l2", "2.2m"),
    ("l3", "4.7m"),
    ("ratio", "2"),
    ("load", "8"),
];

fn theme_named(name: &str) -> Option<Theme> {
    Theme::ALL.iter().find(|t| t.to_string() == name).cloned()
}

fn default_theme() -> Theme {
    Theme::Dark
}

fn process(assets: &Assets, text: &str) -> (Option<Schematic>, Report) {
    Schematic::diagnose(text, |n| assets.component(n))
}

fn main() -> ExitCode {
    match run(std::env::args().skip(1).collect()) {
        Ok(code) => code,
        Err(e) => {
            eprintln!("{e}");
            ExitCode::from(2)
        }
    }
}

fn run(mut args: Vec<String>) -> Result<ExitCode, String> {
    let (mut schematics, mut components) = (None, None);
    while let Some(first) = args.first() {
        let slot = match first.as_str() {
            "--schematics" => &mut schematics,
            "--components" => &mut components,
            _ => break,
        };
        if args.len() < 2 {
            return Err(format!("{first} needs a folder"));
        }
        *slot = Some(PathBuf::from(args.remove(1)));
        args.remove(0);
    }
    let assets = Assets::source_tree().with_dirs(schematics, components);

    let cmd = if args.is_empty() {
        "serve".to_string()
    } else {
        args.remove(0)
    };
    match cmd.as_str() {
        "serve" => serve(&assets, args),
        "check" => Ok(check(&assets, args)),
        "render" => render(&assets, args),
        "-h" | "--help" | "help" => {
            println!("{}", HELP);
            Ok(ExitCode::SUCCESS)
        }
        other => Err(format!("unknown command '{other}'\n\n{HELP}")),
    }
}

const HELP: &str = "usage: schematic_tool [--schematics DIR] [--components DIR] [COMMAND]

  serve [FILE] [--port N] [--no-browser]   live editor and preview (the default)
  check [FILE...]                          validate layouts; exit code 1 on errors
  render FILE [--theme NAME] [--value NAME=VALUE]... [--overlay] [-o OUT]";

// ---------------------------------------------------------------------------
// check / render
// ---------------------------------------------------------------------------

fn check(assets: &Assets, files: Vec<String>) -> ExitCode {
    let names = if files.is_empty() {
        assets.layout_names()
    } else {
        files
    };
    if names.is_empty() {
        println!("No layouts found in {}", assets.locations().0);
        return ExitCode::FAILURE;
    }
    let mut bad = 0;
    for name in &names {
        let report = match assets.layout(name) {
            Ok(text) => process(assets, &text).1,
            Err(e) => Report {
                errors: vec![e],
                warnings: vec![],
            },
        };
        let failed = !report.errors.is_empty();
        println!("{} {name}", if failed { "✗" } else { "✓" });
        for e in &report.errors {
            println!("    error:   {e}");
        }
        for w in &report.warnings {
            println!("    warning: {w}");
        }
        bad += usize::from(failed);
    }
    println!("\n{} of {} layouts OK", names.len() - bad, names.len());
    if bad > 0 {
        ExitCode::FAILURE
    } else {
        ExitCode::SUCCESS
    }
}

fn render(assets: &Assets, mut args: Vec<String>) -> Result<ExitCode, String> {
    if args.is_empty() {
        return Err("render needs a layout file name".into());
    }
    let file = args.remove(0);
    let mut theme = default_theme();
    let mut overlay = false;
    let mut output = None;
    let mut values: Vec<(String, String)> = SAMPLES
        .iter()
        .map(|(k, v)| (k.to_string(), v.to_string()))
        .collect();
    let mut it = args.into_iter();
    while let Some(a) = it.next() {
        match a.as_str() {
            "--overlay" => overlay = true,
            "--theme" => {
                let n = it.next().ok_or("--theme needs a name")?;
                theme = theme_named(&n).ok_or_else(|| format!("unknown theme '{n}'"))?;
            }
            "--value" => {
                let kv = it.next().ok_or("--value needs name=value")?;
                let (k, v) = kv
                    .split_once('=')
                    .ok_or_else(|| format!("--value expects name=value, got '{kv}'"))?;
                values.push((k.to_string(), v.to_string()));
            }
            "-o" | "--output" => output = Some(it.next().ok_or("-o needs a path")?),
            other => return Err(format!("unknown option '{other}'")),
        }
    }
    let text = assets.layout(&file)?;
    let (schematic, report) = process(assets, &text);
    for w in &report.warnings {
        eprintln!("warning: {w}");
    }
    let Some(schematic) = schematic else {
        for e in &report.errors {
            eprintln!("error: {e}");
        }
        return Ok(ExitCode::FAILURE);
    };
    values.reverse(); // the assembler uses the first match, so overrides go first
    let pairs = value_pairs(&values);
    let svg = schematic.render_with(&theme, &pairs, overlay);
    match output {
        Some(path) => {
            std::fs::write(&path, svg).map_err(|e| format!("cannot write {path}: {e}"))?;
            println!("wrote {path}");
        }
        None => println!("{svg}"),
    }
    Ok(ExitCode::SUCCESS)
}

fn value_pairs(values: &[(String, String)]) -> Vec<(&str, &str)> {
    values
        .iter()
        .map(|(k, v)| (k.as_str(), v.as_str()))
        .collect()
}

// ---------------------------------------------------------------------------
// Live editor: a tiny single-purpose HTTP server on localhost
// ---------------------------------------------------------------------------

fn serve(assets: &Assets, mut args: Vec<String>) -> Result<ExitCode, String> {
    let (mut port, mut open_browser, mut file) = (8765u16, true, None);
    while !args.is_empty() {
        let a = args.remove(0);
        match a.as_str() {
            "--port" => {
                port = args
                    .first()
                    .and_then(|p| p.parse().ok())
                    .ok_or("--port needs a number")?;
                args.remove(0);
            }
            "--no-browser" => open_browser = false,
            _ if !a.starts_with('-') => file = Some(a),
            other => return Err(format!("unknown option '{other}'")),
        }
    }
    let listener = (port..port.saturating_add(20))
        .find_map(|p| TcpListener::bind(("127.0.0.1", p)).ok())
        .ok_or("No free port found.")?;
    let port = listener.local_addr().map_err(|e| e.to_string())?.port();
    let url = format!(
        "http://127.0.0.1:{port}/{}",
        file.map(|f| format!("#{f}")).unwrap_or_default()
    );
    let (s, c) = assets.locations();
    println!("Schematics: {s}\nComponents: {c}\nOpen {url}  (Ctrl+C to stop)");
    if open_browser {
        let _ = open::that(&url);
    }
    for stream in listener.incoming().flatten() {
        let assets = assets.clone();
        thread::spawn(move || {
            let _ = handle(stream, &assets);
        });
    }
    Ok(ExitCode::SUCCESS)
}

struct Request {
    method: String,
    path: String,
    query: String,
    body: Vec<u8>,
}

fn read_request(stream: &mut TcpStream) -> Option<Request> {
    let mut buf = Vec::new();
    let mut chunk = [0u8; 4096];
    let head_end = loop {
        if let Some(i) = buf.windows(4).position(|w| w == b"\r\n\r\n") {
            break i;
        }
        let n = stream.read(&mut chunk).ok()?;
        if n == 0 || buf.len() > 1 << 20 {
            return None;
        }
        buf.extend_from_slice(&chunk[..n]);
    };
    let head = String::from_utf8_lossy(&buf[..head_end]).to_string();
    let mut lines = head.lines();
    let mut first = lines.next()?.split_whitespace();
    let method = first.next()?.to_string();
    let target = first.next()?;
    let (path, query) = target.split_once('?').unwrap_or((target, ""));
    let length = lines
        .filter_map(|l| l.split_once(':'))
        .find(|(k, _)| k.eq_ignore_ascii_case("content-length"))
        .and_then(|(_, v)| v.trim().parse::<usize>().ok())
        .unwrap_or(0);
    let mut body = buf[head_end + 4..].to_vec();
    while body.len() < length && body.len() < 8 << 20 {
        let n = stream.read(&mut chunk).ok()?;
        if n == 0 {
            break;
        }
        body.extend_from_slice(&chunk[..n]);
    }
    Some(Request {
        method,
        path: path.to_string(),
        query: query.to_string(),
        body,
    })
}

fn respond(stream: &mut TcpStream, status: u16, ctype: &str, body: &[u8]) -> std::io::Result<()> {
    let reason = match status {
        200 => "OK",
        400 => "Bad Request",
        404 => "Not Found",
        _ => "Error",
    };
    write!(
        stream,
        "HTTP/1.1 {status} {reason}\r\nContent-Type: {ctype}; charset=utf-8\r\nContent-Length: {}\r\nCache-Control: no-store\r\nConnection: close\r\n\r\n",
        body.len()
    )?;
    stream.write_all(body)
}

fn send_json(stream: &mut TcpStream, status: u16, v: Value) -> std::io::Result<()> {
    respond(stream, status, "application/json", v.to_string().as_bytes())
}

/// A layout file name that cannot escape the folder.
fn name_ok(name: &str) -> bool {
    name.ends_with(".json")
        && name.len() > 5
        && name
            .chars()
            .all(|c| c.is_ascii_alphanumeric() || matches!(c, '_' | '.' | '-'))
}

fn mtime_secs(assets: &Assets, name: &str) -> f64 {
    assets
        .layout_mtime(name)
        .and_then(|t| t.duration_since(std::time::UNIX_EPOCH).ok())
        .map_or(0.0, |d| d.as_secs_f64())
}

fn query_param(query: &str, key: &str) -> String {
    query
        .split('&')
        .filter_map(|kv| kv.split_once('='))
        .find(|(k, _)| *k == key)
        .map(|(_, v)| {
            v.replace("%2E", ".")
                .replace("%5F", "_")
                .replace("%2D", "-")
        })
        .unwrap_or_default()
}

fn handle(mut stream: TcpStream, assets: &Assets) -> std::io::Result<()> {
    let Some(req) = read_request(&mut stream) else {
        return Ok(());
    };
    match (req.method.as_str(), req.path.as_str()) {
        ("GET", "/") => respond(&mut stream, 200, "text/html", EDITOR_PAGE.as_bytes()),
        ("GET", "/api/info") => {
            let themes: serde_json::Map<String, Value> = Theme::ALL
                .iter()
                .map(|t| {
                    let (text, bg) = theme_colors(t);
                    (t.to_string(), json!({ "text": text, "bg": bg }))
                })
                .collect();
            let components: Vec<Value> = assets
                .component_names()
                .into_iter()
                .map(|(name, folder)| {
                    match assets
                        .component(&name)
                        .and_then(|src| Schematic::component_size(&src))
                    {
                        Ok((w, h)) => {
                            json!({ "name": name, "folder": folder, "size": format!("{w} × {h}") })
                        }
                        Err(e) => json!({ "name": name, "folder": folder, "error": e }),
                    }
                })
                .collect();
            let (s, c) = assets.locations();
            let samples: serde_json::Map<String, Value> = SAMPLES
                .iter()
                .map(|(k, v)| (k.to_string(), json!(v)))
                .collect();
            send_json(
                &mut stream,
                200,
                json!({
                    "layouts": assets.layout_names(),
                    "components": components,
                    "themes": themes,
                    "defaultTheme": default_theme().to_string(),
                    "schematicsDir": s,
                    "componentsDir": c,
                    "families": { "": samples },
                    "stamp": assets.stamp(),
                }),
            )
        }
        ("GET", "/api/file") => {
            let name = query_param(&req.query, "name");
            match name_ok(&name).then(|| assets.layout(&name)) {
                Some(Ok(text)) => send_json(
                    &mut stream,
                    200,
                    json!({ "text": text, "mtime": mtime_secs(assets, &name) }),
                ),
                _ => send_json(&mut stream, 404, json!({ "error": "no such layout" })),
            }
        }
        ("GET", "/api/stamp") => send_json(&mut stream, 200, json!({ "stamp": assets.stamp() })),
        ("POST", "/api/render") => {
            let Ok(data) = serde_json::from_slice::<Value>(&req.body) else {
                return send_json(&mut stream, 400, json!({ "error": "bad request" }));
            };
            let text = data["text"].as_str().unwrap_or("");
            let theme = data["theme"]
                .as_str()
                .and_then(theme_named)
                .unwrap_or_else(default_theme);
            let (schematic, report) = process(assets, text);
            let mut result = json!({
                "errors": report.errors,
                "warnings": report.warnings,
                "svg": null,
                "placeholders": [],
            });
            if let Some(s) = schematic {
                let mut values: Vec<(String, String)> = SAMPLES
                    .iter()
                    .map(|(k, v)| (k.to_string(), v.to_string()))
                    .collect();
                if let Some(map) = data["values"].as_object() {
                    for (k, v) in map {
                        let v = v
                            .as_str()
                            .map(str::to_string)
                            .unwrap_or_else(|| v.to_string());
                        values.push((k.clone(), v));
                    }
                }
                // The assembler uses the first match, so overrides go first.
                values.reverse();
                result["placeholders"] = json!(s.placeholders());
                result["svg"] = json!(s.render_with(
                    &theme,
                    &value_pairs(&values),
                    data["overlay"].as_bool().unwrap_or(false)
                ));
            }
            send_json(&mut stream, 200, result)
        }
        ("POST", "/api/save") => {
            let Ok(data) = serde_json::from_slice::<Value>(&req.body) else {
                return send_json(&mut stream, 400, json!({ "error": "bad request" }));
            };
            let name = data["name"].as_str().unwrap_or("");
            let text = data["text"].as_str().unwrap_or("");
            if !name_ok(name) {
                return send_json(&mut stream, 400, json!({ "error": "bad file name" }));
            }
            if let Err(e) = serde_json::from_str::<Value>(text) {
                return send_json(
                    &mut stream,
                    400,
                    json!({ "error": format!("not saved: invalid JSON ({e})") }),
                );
            }
            match assets.save_layout(name, text) {
                Ok(()) => send_json(
                    &mut stream,
                    200,
                    json!({ "ok": true, "mtime": mtime_secs(assets, name) }),
                ),
                Err(e) => send_json(&mut stream, 400, json!({ "error": e })),
            }
        }
        _ => respond(&mut stream, 404, "text/plain", b"not found"),
    }
}
