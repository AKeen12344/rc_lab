//! Component artwork and SVG text: reading a part's SVG, theming it, and escaping text.
use iced::Color;

pub(super) struct Loaded {
    /// Everything between the root `<svg>` tags.
    pub(super) inner: String,
    /// viewBox as (x, y, width, height).
    pub(super) view_box: (f64, f64, f64, f64),
    /// `xmlns:prefix="uri"` declarations from the root `<svg>`, as (prefix, uri). The root tag
    /// is dropped, but the artwork inside may still use the prefixes (Inkscape leaves
    /// `sodipodi:` and `inkscape:` attributes and elements behind), so the assembled
    /// document has to declare them again or it is not well-formed XML and draws nothing.
    pub(super) namespaces: Vec<(String, String)>,
}

pub(super) fn attr<'a>(tag: &'a str, name: &str) -> Option<&'a str> {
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

pub(super) fn num_attr(tag: &str, name: &str) -> Option<f64> {
    attr(tag, name)?.trim().trim_end_matches("px").parse().ok()
}

/// Every `xmlns:prefix="uri"` on a tag. The default `xmlns` is not included: the assembled
/// document declares that itself.
pub(super) fn namespace_decls(tag: &str) -> Vec<(String, String)> {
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

pub(super) fn parse_component(src: &str) -> Result<Loaded, String> {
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
        .or_else(|| {
            Some((
                0.0,
                0.0,
                num_attr(&tag, "width")?,
                num_attr(&tag, "height")?,
            ))
        })
        .ok_or("needs a viewBox (or width and height) on the root <svg>")?;

    if !(view_box.2 > 0.0 && view_box.3 > 0.0) {
        return Err("viewBox width and height must be greater than zero".into());
    }
    Ok(Loaded {
        inner,
        view_box,
        namespaces: namespace_decls(&tag),
    })
}

/// Expand `<use href="file.svg" x="…" y="…"/>` tags in a component's source: the named
/// component file's artwork is inlined, centered on the tag's point. This is how parts
/// share artwork (one circle file stamps every round meter and source) while every file
/// stays a plain SVG otherwise. `href="#id"` references to the same document are left
/// alone, as SVG itself resolves them. `name` seeds the cycle check with the top-level
/// file, so a file including itself is an error.
pub(super) fn expand_includes(
    src: &str,
    name: &str,
    read: &dyn Fn(&str) -> Result<String, String>,
) -> Result<String, String> {
    let (expanded, namespaces) = expand_use_tags(src, &mut vec![name.to_string()], read)?;
    Ok(inject_namespaces(&expanded, &namespaces))
}

/// The tag text of the next `<use` element, and where its `>` sits: not `<user` and friends.
fn find_use_tag(s: &str) -> Option<usize> {
    let mut from = 0;
    while let Some(i) = s[from..].find("<use") {
        let i = from + i;
        let next = s[i + 4..].chars().next();
        if !next.is_some_and(|c| c.is_alphanumeric() || c == ':') {
            return Some(i);
        }
        from = i + 4;
    }
    None
}

/// Returns the source with every include expanded, plus the namespace declarations of the
/// included files: their prefixes may be used by the artwork they contributed.
fn expand_use_tags(
    src: &str,
    stack: &mut Vec<String>,
    read: &dyn Fn(&str) -> Result<String, String>,
) -> Result<(String, Vec<(String, String)>), String> {
    let mut out = String::with_capacity(src.len());
    let mut namespaces: Vec<(String, String)> = Vec::new();
    let mut rest = src;
    while let Some(i) = find_use_tag(rest) {
        out.push_str(&rest[..i]);
        let after = &rest[i..];
        let tag_end = after.find('>').ok_or("unterminated <use> tag")?;
        let tag = after[..tag_end].replace(['\n', '\r', '\t'], " ");
        let self_closing = tag.trim_end().ends_with('/');

        let href = attr(&tag, "href").or_else(|| attr(&tag, "xlink:href"));
        let name = href.map(str::trim).filter(|h| !h.starts_with('#'));
        let Some(name) = name else {
            out.push_str(&after[..=tag_end]);
            rest = &after[tag_end + 1..];
            continue;
        };

        if stack.iter().any(|s| s == name) {
            return Err(format!("circular include of '{name}'"));
        }
        let included = read(name).map_err(|e| format!("include '{name}': {e}"))?;
        stack.push(name.to_string());
        let expanded = expand_use_tags(&included, stack, read);
        stack.pop();
        let (expanded, more) = expanded?;
        namespaces.extend(more);
        let loaded = parse_component(&expanded).map_err(|e| format!("include '{name}': {e}"))?;
        namespaces.extend(loaded.namespaces);

        let x = num_attr(&tag, "x").unwrap_or(0.0);
        let y = num_attr(&tag, "y").unwrap_or(0.0);
        let (ox, oy, w, h) = loaded.view_box;
        out.push_str(&format!(
            r#"<g transform="translate({x:.2} {y:.2}) translate({:.2} {:.2})">{}</g>"#,
            -(ox + w / 2.0),
            -(oy + h / 2.0),
            loaded.inner
        ));

        rest = match self_closing {
            true => &after[tag_end + 1..],
            false => {
                let close = after.find("</use>").ok_or("unterminated <use> tag")?;
                &after[close + "</use>".len()..]
            }
        };
    }
    out.push_str(rest);
    Ok((out, namespaces))
}

/// Add the namespace declarations the included artwork needs to the root `<svg>` tag, so the
/// assembled document stays well-formed XML. Prefixes the file already declares stay as they are.
fn inject_namespaces(src: &str, extra: &[(String, String)]) -> String {
    let Some(start) = src.find("<svg") else {
        return src.to_string();
    };
    let Some(rel) = src[start..].find('>') else {
        return src.to_string();
    };
    let tag = &src[start..start + rel];
    let insert_at = if tag.trim_end().ends_with('/') {
        start + rel - 1
    } else {
        start + rel
    };
    let declared = namespace_decls(tag);
    let mut insert = String::new();
    let mut inserted: Vec<&str> = Vec::new();
    for (prefix, uri) in extra {
        if prefix == "xml" || prefix == "xmlns" {
            continue;
        }
        if declared.iter().any(|(p, _)| p == prefix) || inserted.iter().any(|p| p == prefix) {
            continue;
        }
        inserted.push(prefix);
        insert.push_str(&format!(" xmlns:{prefix}=\"{}\"", xml_escape(uri)));
    }
    if insert.is_empty() {
        return src.to_string();
    }
    let mut out = String::with_capacity(src.len() + insert.len());
    out.push_str(&src[..insert_at]);
    out.push_str(&insert);
    out.push_str(&src[insert_at..]);
    out
}

pub(super) fn xml_escape(s: &str) -> String {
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
pub(super) fn display_value(raw: &str) -> String {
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

pub(super) fn fill_template(template: &str, values: &[(&str, &str)]) -> String {
    let mut out = template.to_string();
    for (key, value) in values {
        out = out.replace(&format!("{{{key}}}"), &display_value(value));
    }
    out
}

/// Replace a color keyword used as an attribute value or inside a `style`.
pub(super) fn replace_color_word(s: String, word: &str, to: &str) -> String {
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
/// * `currentColor`, black and any near-black gray (e.g. `#141517`) become `main`
///   (the theme's text color).
/// * white and near-white become `bg` (the theme's background), so knock-out fills work.
/// * other colors are left alone.
pub(super) fn recolor(src: &str, main: &str, bg: &str) -> String {
    let mut s = src.replace("currentColor", main);
    for word in ["rgb(0,0,0)", "rgb(0, 0, 0)", "black"] {
        s = replace_color_word(s, word, main);
    }
    s = replace_color_word(s, "white", bg);

    // Hex colors: #rgb or #rrggbb.
    let mut out = String::with_capacity(s.len());
    let mut i = 0;
    while i < s.len() {
        let rest = &s[i..];
        if let Some(digits) = rest.strip_prefix('#') {
            let n = digits.bytes().take_while(|b| b.is_ascii_hexdigit()).count();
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
pub(super) fn scope_css(css: &str, class: &str) -> String {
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

pub(super) fn scope_styles(inner: &str, class: &str) -> String {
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

pub(super) fn hex(c: Color) -> String {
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
pub(super) const FONT_STACK: &str =
    "DejaVu Sans, Liberation Sans, Noto Sans, Arial, Helvetica, sans-serif";
