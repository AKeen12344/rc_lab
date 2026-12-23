//! QSPICE's own stand-ins for a part nobody has given a value: `<val>`, and
//! `SIN Vdc Vamp Freq` on a source. Each is filled by the part's name, so a drawing works as
//! QSPICE saves it, with nothing to type into it and no list kept per file.
//!
//! A part called `C2` takes, first match wins: a value given as `C2`; `source` if it is `V1`;
//! a value given as `c2`; and, for the first of its kind (`C1`, `L1`, `R1`), `capacitance`,
//! `inductance` or `resistance`. A circuit whose names say something else gives the value
//! under the part's name.

use crate::qsch::model::{Document, Root};

const SOURCE: &str = "SIN Vdc Vamp Freq";

/// Is this value text one of QSPICE's stand-ins?
pub fn is_stand_in(value: &str) -> bool {
    let value = value.trim();
    (value.starts_with('<') && value.ends_with('>')) || value == SOURCE
}

/// What the part called `name` should show, if `values` has something for it.
pub fn value_for<'a>(name: &str, values: &[(&str, &'a str)]) -> Option<&'a str> {
    let given = |key: &str| values.iter().find(|(k, _)| *k == key).map(|(_, v)| *v);
    let by_kind = || match name {
        "C1" => given("capacitance"),
        "L1" => given("inductance"),
        "R1" => given("resistance"),
        _ => None,
    };
    given(name)
        .or_else(|| (name == "V1").then(|| given("source")).flatten())
        .or_else(|| given(&name.to_ascii_lowercase()))
        .or_else(by_kind)
        .filter(|v| !v.trim().is_empty())
}

/// The name and value text of every placed part. QSPICE writes them as the symbol's first two
/// texts.
pub fn of(doc: &Document) -> Vec<(&str, &str)> {
    let Root::Schematic(s) = &doc.root else {
        return Vec::new();
    };
    s.components
        .iter()
        .filter_map(|c| match c.symbol.texts.as_slice() {
            [name, value, ..] => Some((name.text.as_str(), value.text.as_str())),
            _ => None,
        })
        .collect()
}

/// Fills the stand-ins of a parsed drawing, for showing it. `shown` shapes each value.
pub fn fill(doc: &mut Document, values: &[(&str, &str)], shown: impl Fn(&str) -> String) {
    let Root::Schematic(s) = &mut doc.root else {
        return;
    };
    for c in &mut s.components {
        let [name, value, ..] = c.symbol.texts.as_mut_slice() else {
            continue;
        };
        if is_stand_in(&value.text) {
            if let Some(v) = value_for(&name.text, values) {
                if value.text.trim() == SOURCE {
                    // QSPICE placed this for its own long text; anything shorter would be
                    // left stranded, so end it beside the source.
                    value.pos.x = name.pos.x + 160;
                    value.pos.y = name.pos.y - 250;
                    value.align = (value.align & !0b1100) | 0b1000;
                }
                value.text = shown(v);
            }
        }
    }
}

/// Fills the stand-ins in the bytes of a file, leaving every other byte as QSPICE wrote it.
pub fn fill_bytes(bytes: &[u8], values: &[(&str, &str)]) -> Vec<u8> {
    let mut out = Vec::with_capacity(bytes.len());
    // How deep in blocks the line is, the depth of the part being read, and its name.
    let mut depth = 0usize;
    let mut part: Option<usize> = None;
    let mut name: Option<String> = None;
    let mut filled = false;
    for line in bytes.split_inclusive(|b| *b == b'\n') {
        let body = line.trim_ascii();
        if body.starts_with(b"\xABcomponent") {
            (part, name, filled) = (Some(depth), None, false);
        }
        let mut replaced = None;
        if part.is_some() && !filled && body.starts_with(b"\xABtext") {
            if let Some((from, to)) = quoted(line) {
                let text = crate::qsch::parse::decode_text(&line[from..to]);
                match &name {
                    None => name = Some(text),
                    Some(n) => {
                        filled = true;
                        replaced = value_for(n, values)
                            .filter(|_| is_stand_in(&text))
                            .map(|v| [&line[..from], v.as_bytes(), &line[to..]].concat());
                    }
                }
            }
        }
        match replaced {
            Some(new) => out.extend(new),
            None => out.extend_from_slice(line),
        }
        if body.starts_with(b"\xAB") && !body.ends_with(b"\xBB") {
            depth += 1;
        } else if body == b"\xBB" {
            depth = depth.saturating_sub(1);
            if part == Some(depth) {
                part = None;
            }
        }
    }
    out
}

/// Where the text between a record's first and last quote sits.
fn quoted(line: &[u8]) -> Option<(usize, usize)> {
    let from = line.iter().position(|b| *b == b'"')? + 1;
    let to = line.iter().rposition(|b| *b == b'"')?;
    (from <= to).then_some((from, to))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn file(parts: &[(&str, &str)]) -> Vec<u8> {
        let mut out = b"\xFF\xD8\xFF\xDB\xABschematic\r\n".to_vec();
        for (name, value) in parts {
            out.extend_from_slice(b"  \xABcomponent (0,0) 0 0\r\n    \xABsymbol X\r\n");
            out.extend_from_slice(b"      \xABtype: R\xBB\r\n");
            for text in [name, value] {
                let line = format!("\" 1 7 0 0x1000000 -1 -1 \"{text}\"");
                out.extend_from_slice(b"      \xABtext (0,0) ");
                out.extend_from_slice(&line.as_bytes()[2..]);
                out.extend_from_slice(b"\xBB\r\n");
            }
            out.extend_from_slice(b"    \xBB\r\n  \xBB\r\n");
        }
        out.extend_from_slice(b"\xBB\r\n");
        out
    }

    #[test]
    fn stand_ins_are_filled_by_part_name_and_real_values_are_kept() {
        let drawn = file(&[
            ("V1", "SIN Vdc Vamp Freq"),
            ("R1", "<val>"),
            ("C2", "<val>"),
            ("R9", "<val>"),
            ("C3", "47n"),
        ]);
        let values = [
            ("source", "SIN 0 1 1k"),
            ("resistance", "4.7k"),
            ("c2", "1u"),
            ("c3", "2u"),
        ];
        let doc = crate::qsch::parse::parse(&fill_bytes(&drawn, &values)).unwrap();
        assert_eq!(
            of(&doc),
            [
                ("V1", "SIN 0 1 1k"),
                ("R1", "4.7k"),
                ("C2", "1u"),
                ("R9", "<val>"),
                ("C3", "47n"),
            ]
        );
        assert_eq!(fill_bytes(&drawn, &[]), drawn);
    }

    #[test]
    fn a_value_under_the_parts_name_wins() {
        let values = [("resistance", "1k"), ("R1", "5")];
        assert_eq!(value_for("R1", &values), Some("5"));
        assert_eq!(value_for("R2", &values), None);
    }
}
