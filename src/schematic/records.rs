use qs_viewer::model::{Document, Root, Text};
use std::collections::BTreeSet;
use std::ops::Range;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum TextRecordId {
    Schematic(usize),
    Symbol(usize),
    Component { component: usize, text: usize },
}

pub fn text_records(doc: &Document) -> Vec<(TextRecordId, &Text)> {
    let mut records = Vec::new();
    match &doc.root {
        Root::Schematic(schematic) => {
            for (index, text) in schematic.texts.iter().enumerate() {
                records.push((TextRecordId::Schematic(index), text));
            }
            for (component, placed) in schematic.components.iter().enumerate() {
                for (index, text) in placed.symbol.texts.iter().enumerate() {
                    records.push((
                        TextRecordId::Component {
                            component,
                            text: index,
                        },
                        text,
                    ));
                }
            }
        }
        Root::Symbol(symbol) => {
            for (index, text) in symbol.texts.iter().enumerate() {
                records.push((TextRecordId::Symbol(index), text));
            }
        }
    }
    records
}

pub fn text_records_mut(doc: &mut Document) -> Vec<(TextRecordId, &mut Text)> {
    let mut records = Vec::new();
    match &mut doc.root {
        Root::Schematic(schematic) => {
            for (index, text) in schematic.texts.iter_mut().enumerate() {
                records.push((TextRecordId::Schematic(index), text));
            }
            for (component, placed) in schematic.components.iter_mut().enumerate() {
                for (index, text) in placed.symbol.texts.iter_mut().enumerate() {
                    records.push((
                        TextRecordId::Component {
                            component,
                            text: index,
                        },
                        text,
                    ));
                }
            }
        }
        Root::Symbol(symbol) => {
            for (index, text) in symbol.texts.iter_mut().enumerate() {
                records.push((TextRecordId::Symbol(index), text));
            }
        }
    }
    records
}

fn placeholder_spans(text: &str) -> Vec<(Range<usize>, &str)> {
    let mut spans = Vec::new();
    let mut rest = text;
    let mut offset = 0;
    while let Some(open) = rest.find('{') {
        let after = &rest[open + 1..];
        let Some(close) = after.find('}') else {
            break;
        };
        let name = &after[..close];
        let start = offset + open;
        let end = start + close + 2;
        if !name.is_empty() && !name.contains(|c: char| c.is_whitespace() || c == '{') {
            spans.push((start..end, name));
        }
        let consumed = open + close + 2;
        offset += consumed;
        rest = &rest[consumed..];
    }
    spans
}

pub fn placeholder_names(text: &str) -> BTreeSet<String> {
    placeholder_spans(text)
        .into_iter()
        .map(|(_, name)| name.to_owned())
        .collect()
}

pub fn replace_placeholders(
    text: &str,
    values: &[(&str, &str)],
    display: impl Fn(&str) -> String,
) -> String {
    let spans = placeholder_spans(text);
    if spans.is_empty() {
        return text.to_owned();
    }
    let mut out = String::with_capacity(text.len());
    let mut copied = 0;
    for (span, name) in spans {
        let start = span.start;
        let end = span.end;
        out.push_str(&text[copied..start]);
        match values.iter().find(|(key, _)| *key == name) {
            Some((_, value)) => out.push_str(&display(value)),
            None => out.push_str(&text[start..end]),
        }
        copied = end;
    }
    out.push_str(&text[copied..]);
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn placeholder_replacement_handles_multiple_and_unknown_names() {
        assert_eq!(
            replace_placeholders(
                "R={r}, C={c}, unknown={other}",
                &[("r", "1k"), ("c", "2u")],
                |value| value.to_owned(),
            ),
            "R=1k, C=2u, unknown={other}"
        );
        assert_eq!(
            replace_placeholders("{r}{r}", &[("r", "1k")], |value| value.to_owned()),
            "1k1k"
        );
        assert_eq!(
            replace_placeholders("{broken", &[("r", "1k")], |value| value.to_owned()),
            "{broken"
        );
    }

    #[test]
    fn placeholder_names_follow_the_existing_syntax() {
        assert_eq!(
            placeholder_names("R = {resistance} Ω, {missing_brace"),
            BTreeSet::from(["resistance".to_owned()])
        );
        assert!(placeholder_names("{a{b}").is_empty());
        assert!(placeholder_names("{}").is_empty());
    }
}
