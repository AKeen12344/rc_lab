//! Reading a file: group rows into problems, collect issues, build entries.
use super::matching::{norm, unguard};
use super::parse::{FieldRow, Fields};
use super::Problem;
use super::{Circuit, Entry, MAX_PROBLEMS};
use crate::practice::csv;
use std::fmt;

/// Something wrong (or worth knowing) in a file.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Issue {
    /// Row in the file, counting from 1; 0 when no particular row is to blame.
    pub line: usize,
    pub message: String,
}

impl fmt::Display for Issue {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        if self.line == 0 {
            f.write_str(&self.message)
        } else {
            write!(f, "Row {}: {}", self.line, self.message)
        }
    }
}

#[derive(Debug)]
pub struct Imported {
    pub entries: Vec<Entry>,
    /// Things that were skipped, such as an unrecognized item. The set still loads.
    pub warnings: Vec<Issue>,
}

pub(super) struct RawRow {
    line: usize,
    section: String,
    item: String,
    given: String,
    answer: String,
    unit: String,
}

pub(super) struct Group {
    label: String,
    circuit: String,
    line: usize,
    rows: Vec<RawRow>,
}

pub(super) struct Columns {
    problem: usize,
    circuit: usize,
    section: Option<usize>,
    item: usize,
    given: Option<usize>,
    answer: Option<usize>,
    unit: Option<usize>,
}

impl Columns {
    pub(super) fn find(header: &[String]) -> Result<Self, String> {
        let names: Vec<String> = header.iter().map(|h| norm(h)).collect();
        let any = |options: &[&str]| names.iter().position(|n| options.contains(&n.as_str()));
        let missing = |what: &str| {
            format!(
                "The first row must name the columns, and none is called {what}. \
                 At least Problem, Circuit, Item and Given are needed."
            )
        };
        Ok(Self {
            problem: any(&["problem", "no", "number", "id"]).ok_or_else(|| missing("Problem"))?,
            circuit: any(&["circuit", "type", "kind"]).ok_or_else(|| missing("Circuit"))?,
            section: any(&["section", "part"]),
            item: any(&["item", "name", "label"]).ok_or_else(|| missing("Item"))?,
            given: any(&["given", "value"]),
            answer: any(&["youranswer", "answer", "answers", "myanswer"]),
            unit: any(&["unit", "units"]),
        })
    }
}

pub fn import(text: &str) -> Result<Imported, Vec<Issue>> {
    let issue = |line: usize, message: String| Issue { line, message };
    let mut records = csv::parse(text).map_err(|e| vec![issue(0, e)])?;
    records.retain(|r| !r.cells[0].starts_with('#'));
    let Some((header, body)) = records.split_first() else {
        return Err(vec![issue(0, "The file is empty.".into())]);
    };
    let cols = Columns::find(&header.cells).map_err(|e| vec![issue(header.line, e)])?;

    // Group rows by problem, in the order problems first appear.
    let mut groups: Vec<Group> = Vec::new();
    let (mut label, mut circuit) = (String::new(), String::new());
    for rec in body {
        let cell = |i: Option<usize>| {
            i.and_then(|i| rec.cells.get(i))
                .cloned()
                .unwrap_or_default()
        };
        if rec.cells[0].starts_with('#') {
            continue;
        }
        let (p, c) = (cell(Some(cols.problem)), cell(Some(cols.circuit)));
        if !p.is_empty() && p != label {
            label = p;
            circuit.clear(); // a new problem names its own circuit
        }
        if !c.is_empty() {
            circuit = c;
        }
        if label.is_empty() {
            label = "1".into();
        }
        let row = RawRow {
            line: rec.line,
            section: cell(cols.section),
            item: cell(Some(cols.item)),
            given: cell(cols.given),
            answer: cell(cols.answer),
            unit: cell(cols.unit),
        };
        match groups.iter_mut().find(|g| g.label == label) {
            Some(g) => g.rows.push(row),
            None => groups.push(Group {
                label: label.clone(),
                circuit: circuit.clone(),
                line: rec.line,
                rows: vec![row],
            }),
        }
    }
    if groups.is_empty() {
        return Err(vec![issue(
            0,
            "The file has a header but no problems.".into(),
        )]);
    }
    if groups.len() > MAX_PROBLEMS {
        return Err(vec![issue(
            0,
            format!(
                "The file has {} problems; the most allowed is {MAX_PROBLEMS}.",
                groups.len()
            ),
        )]);
    }

    let (mut entries, mut errors, mut warnings) = (Vec::new(), Vec::new(), Vec::new());
    for g in &groups {
        let tag = |m: String| format!("Problem {}: {m}", g.label);
        let Some(kind) = Circuit::parse(&g.circuit) else {
            errors.push(issue(
                g.line,
                tag(format!(
                    "the circuit {:?} is not one of {}.",
                    g.circuit,
                    Circuit::name_list()
                )),
            ));
            continue;
        };
        let is_given = |r: &&RawRow| {
            let s = norm(&r.section);
            s == "given" || s == "givens" || (s.is_empty() && !r.given.is_empty())
        };
        let mut fields = Fields::new(g.line);
        for r in g.rows.iter().filter(is_given) {
            fields.rows.push(FieldRow {
                line: r.line,
                item: norm(&r.item),
                shown: r.item.clone(),
                value: r.given.clone(),
                unit: r.unit.clone(),
                used: false,
            });
        }
        let parsed = Problem::parse(kind, &mut fields);
        errors.extend(fields.errors.iter().map(|(l, m)| issue(*l, tag(m.clone()))));
        warnings.extend(
            fields
                .warnings
                .iter()
                .map(|(l, m)| issue(*l, tag(m.clone()))),
        );
        for r in fields.rows.iter().filter(|r| !r.used) {
            warnings.push(issue(
                r.line,
                tag(format!(
                    "{:?} is not a given of this circuit, so it was ignored.",
                    r.shown
                )),
            ));
        }
        let Some(problem) = parsed.filter(|_| fields.errors.is_empty()) else {
            continue;
        };

        let lines = problem.lines();
        let mut entry = Entry::new(problem);
        for r in g.rows.iter().filter(|r| !is_given(r)) {
            if r.answer.is_empty() {
                continue;
            }
            let at = lines.iter().enumerate().position(|(i, l)| {
                norm(&l.item) == norm(&r.item)
                    && (r.section.is_empty() || norm(&l.section) == norm(&r.section))
                    && (r.section.is_empty() && entry.answers[i].is_empty()
                        || !r.section.is_empty())
            });
            match at {
                Some(i) => entry.answers[i] = unguard(&r.answer),
                None => warnings.push(issue(
                    r.line,
                    tag(format!(
                        "{:?} is not a question of this problem, so its answer was ignored.",
                        r.item
                    )),
                )),
            }
        }
        entries.push(entry);
    }
    if errors.is_empty() {
        Ok(Imported { entries, warnings })
    } else {
        Err(errors)
    }
}
