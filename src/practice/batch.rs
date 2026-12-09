//! Problem sets: a batch of problems, solved or not, as a CSV file people can read and edit.
//!
//! A problem is saved as its *givens* (R, C, frequency, ...), never its answers: the program
//! works the questions out again, so a file can be written by hand and the answers can never
//! disagree with the calculators. Pure logic: no Iced, no file dialogs.
//!
//! ```text
//! Problem,Circuit,Section,Item,Given,Your answer,Unit,Result,Answer key
//! 1,RC,Given,Filter,Low-pass,,,,
//! 1,RC,Given,R,4.7,,kΩ,,
//! 1,RC,Given,C,100,,nF,,
//! 1,RC,CUTOFF,Cutoff fc,,338,Hz,correct,338.63
//! ```
//!
//! Rows with the section `Given` set the problem up; every other row is a question, and the
//! `Your answer` cell is what was typed. On reading, only the givens and the answers matter:
//! `Result` and `Answer key` are for people. Rows starting with `#` are comments, a blank
//! `Problem` or `Circuit` cell means "same as the row above", and column names are matched
//! loosely, so a hand-written file needs only `Problem`, `Circuit`, `Item` and `Given`.
use super::csv;
use super::Worksheet;
use super::{
    color_problem, coupled_problem, lcr_problem, rc_problem, rl_problem, round_sig, si, Body,
    Question, Rng, Span, Verdict,
};
use crate::model::colorcode::{encode, BandColor, Bands};
use crate::model::coupled::CoupledInput;
use crate::model::lcr::{LcrInput, LcrOutput};
use crate::model::rc::{FilterInput, RcOutput};
use crate::model::rl::{RlInput, RlOutput};
use crate::model::units::parse_si;
use std::fmt;

/// The most problems one file may hold, so a mistake cannot freeze the app.
pub const MAX_PROBLEMS: usize = 200;

// ---------------------------------------------------------------------------
// Problems
// ---------------------------------------------------------------------------

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Circuit {
    Rc,
    Rl,
    Lcr,
    Coupled,
    Color,
}

impl Circuit {
    pub const ALL: [Circuit; 5] = [Self::Rc, Self::Rl, Self::Lcr, Self::Coupled, Self::Color];

    pub fn name(self) -> &'static str {
        match self {
            Self::Rc => "RC",
            Self::Rl => "RL",
            Self::Lcr => "LCR",
            Self::Coupled => "AC+DC",
            Self::Color => "Color code",
        }
    }

    fn parse(text: &str) -> Option<Self> {
        Some(match norm(text).as_str() {
            "rc" => Self::Rc,
            "rl" => Self::Rl,
            "lcr" | "rlc" => Self::Lcr,
            "acdc" | "coupled" | "acdcbias" => Self::Coupled,
            "colorcode" | "colourcode" | "color" | "colour" | "bands" | "resistorcolorcode"
            | "resistorcolourcode" => Self::Color,
            _ => return None,
        })
    }
}

#[derive(Debug, Clone, Copy)]
pub enum Problem {
    Rc(rc_problem::Setup),
    Rl(rl_problem::Setup),
    Lcr(lcr_problem::Setup),
    Coupled(coupled_problem::Setup),
    Color(color_problem::Problem),
}

impl Problem {
    pub fn random(circuit: Circuit, rng: &mut Rng) -> Self {
        match circuit {
            Circuit::Rc => Self::Rc(rc_problem::setup(rng)),
            Circuit::Rl => Self::Rl(rl_problem::setup(rng)),
            Circuit::Lcr => Self::Lcr(lcr_problem::setup(rng)),
            Circuit::Coupled => Self::Coupled(coupled_problem::setup(rng)),
            Circuit::Color => Self::Color(color_problem::generate(rng)),
        }
    }

    pub fn circuit(&self) -> Circuit {
        match self {
            Self::Rc(_) => Circuit::Rc,
            Self::Rl(_) => Circuit::Rl,
            Self::Lcr(_) => Circuit::Lcr,
            Self::Coupled(_) => Circuit::Coupled,
            Self::Color(_) => Circuit::Color,
        }
    }

    /// The worksheet to work through. Colour-code problems are not worksheets (they pick
    /// colours), so they have none.
    pub fn worksheet(&self) -> Option<Worksheet> {
        match self {
            Self::Rc(s) => Some(rc_problem::sheet(s)),
            Self::Rl(s) => Some(rl_problem::sheet(s)),
            Self::Lcr(s) => Some(lcr_problem::sheet(s)),
            Self::Coupled(s) => Some(coupled_problem::sheet(s)),
            Self::Color(_) => None,
        }
    }

    /// Every question, in asking order.
    pub fn lines(&self) -> Vec<Line> {
        if let Self::Color(p) = self {
            return color_lines(p);
        }
        let ws = self
            .worksheet()
            .expect("every other problem is a worksheet");
        let mut lines = Vec::new();
        for section in &ws.sections {
            let mut add = |item: String, q: Question| {
                lines.push(Line {
                    section: section.title.clone(),
                    item,
                    kind: Kind::Number(q),
                });
            };
            match &section.body {
                Body::Rows(rows) => rows.iter().for_each(|&i| {
                    add(ws.questions[i].label.to_owned(), ws.questions[i]);
                }),
                Body::Grid(rows) => {
                    for r in rows {
                        for &i in &r.cells {
                            let q = ws.questions[i];
                            add(format!("{} / {}", r.label, q.label), q);
                        }
                    }
                }
            }
        }
        lines
    }

    fn givens(&self) -> Vec<Given> {
        let hz = |f: f64| Given::quantity("Frequency", f, "Hz");
        let grid = |span: Span| Given::text("Grid", span.label());
        match self {
            Self::Rc(s) => vec![
                Given::text(
                    "Filter",
                    if s.input.output == RcOutput::LowPass {
                        "Low-pass"
                    } else {
                        "High-pass"
                    },
                ),
                Given::quantity("R", s.input.resistance_ohm, "Ω"),
                Given::quantity("C", s.input.capacitance_f, "F"),
                Given::quantity("Vin (RMS)", s.input.voltage_rms, "V"),
                hz(s.frequency_hz),
                grid(s.span),
            ],
            Self::Rl(s) => vec![
                Given::text(
                    "Filter",
                    if s.input.output == RlOutput::LowPass {
                        "Low-pass"
                    } else {
                        "High-pass"
                    },
                ),
                Given::quantity("R", s.input.resistance_ohm, "Ω"),
                Given::quantity("L", s.input.inductance_h, "H"),
                Given::quantity("Rw", s.input.winding_ohm, "Ω"),
                Given::quantity("Vin (RMS)", s.input.voltage_rms, "V"),
                hz(s.frequency_hz),
                grid(s.span),
            ],
            Self::Lcr(s) => vec![
                Given::text("Filter", lcr_filter_name(s.input.output)),
                Given::quantity("R", s.input.resistance_ohm, "Ω"),
                Given::quantity("L", s.input.inductance_h, "H"),
                Given::quantity("Rw", s.input.winding_ohm, "Ω"),
                Given::quantity("C", s.input.capacitance_f, "F"),
                Given::quantity("Vin (RMS)", s.input.voltage_rms, "V"),
                hz(s.frequency_hz),
                grid(s.span),
            ],
            Self::Coupled(s) => {
                let i = &s.input;
                vec![
                    Given::quantity("V2 (DC)", i.vdc, "V"),
                    Given::quantity("Vin (RMS)", i.ac_rms, "V"),
                    Given::quantity("R1", i.r1_ohm, "Ω"),
                    Given::quantity("R2", i.r2_ohm, "Ω"),
                    Given::quantity("R3", i.r3_ohm, "Ω"),
                    Given::quantity("R4", i.r4_ohm, "Ω"),
                    Given::quantity("R5", i.r5_ohm, "Ω"),
                    Given::quantity("C1", i.c1_f, "F"),
                    Given::quantity("C2", i.c2_f, "F"),
                    hz(s.frequency_hz),
                    grid(s.span),
                ]
            }
            Self::Color(p) => vec![
                Given::text(
                    "Resistor A bands",
                    &p.read.as_array().map(|c| c.name()).join(" "),
                ),
                Given::quantity("Resistor B value", p.choose.resistance_ohm(), "Ω"),
                Given::quantity("Resistor B tolerance", p.choose.tolerance_percent(), "%"),
            ],
        }
    }
}

fn lcr_filter_name(o: LcrOutput) -> &'static str {
    match o {
        LcrOutput::BandPass => "Band-pass",
        LcrOutput::LowPass => "Low-pass",
        LcrOutput::HighPass => "High-pass",
        LcrOutput::BandStop => "Band-stop",
    }
}

fn color_lines(p: &color_problem::Problem) -> Vec<Line> {
    let mut lines: Vec<Line> = color_problem::read_questions(p.read)
        .into_iter()
        .map(|q| Line {
            section: "READ THE BANDS".into(),
            item: q.label.to_owned(),
            kind: Kind::Number(q),
        })
        .collect();
    let names = ["Band 1", "Band 2", "Band 3 (×)", "Band 4 (tol.)"];
    for (name, colour) in names.iter().zip(p.choose.as_array()) {
        lines.push(Line {
            section: "CHOOSE THE BANDS".into(),
            item: (*name).into(),
            kind: Kind::Band(colour),
        });
    }
    lines
}

// ---------------------------------------------------------------------------
// Questions and answers
// ---------------------------------------------------------------------------

#[derive(Debug, Clone, Copy)]
pub enum Kind {
    Number(Question),
    Band(BandColor),
}

/// One question of a problem: where it sits and what the right answer is.
#[derive(Debug, Clone)]
pub struct Line {
    pub section: String,
    pub item: String,
    pub kind: Kind,
}

impl Line {
    pub fn unit(&self) -> &'static str {
        match self.kind {
            Kind::Number(q) => q.unit,
            Kind::Band(_) => "",
        }
    }

    /// The right answer, as text.
    pub fn key(&self) -> String {
        match self.kind {
            Kind::Number(q) => format!("{}", round_sig(q.answer, 6)),
            Kind::Band(c) => c.name().to_owned(),
        }
    }

    pub fn grade(&self, typed: &str) -> Verdict {
        match self.kind {
            Kind::Number(q) => q.grade(typed),
            Kind::Band(right) => match typed.trim() {
                "" => Verdict::Blank,
                t => match BandColor::from_name(t) {
                    None => Verdict::Invalid,
                    Some(c) if c == right => Verdict::Correct,
                    Some(_) => Verdict::Incorrect,
                },
            },
        }
    }
}

/// A problem and what has been typed so far, one text per [`Problem::lines`] entry.
#[derive(Debug, Clone)]
pub struct Entry {
    pub problem: Problem,
    pub answers: Vec<String>,
}

impl Entry {
    pub fn new(problem: Problem) -> Self {
        let blanks = problem.lines().len();
        Self {
            problem,
            answers: vec![String::new(); blanks],
        }
    }
}

/// `count` fresh problems. One circuit, or `None` for a mix that takes each in turn.
pub fn generate(circuit: Option<Circuit>, count: usize, rng: &mut Rng) -> Vec<Entry> {
    (0..count.min(MAX_PROBLEMS))
        .map(|n| {
            Entry::new(Problem::random(
                circuit.unwrap_or(Circuit::ALL[n % Circuit::ALL.len()]),
                rng,
            ))
        })
        .collect()
}

// ---------------------------------------------------------------------------
// Givens as text
// ---------------------------------------------------------------------------

struct Given {
    item: &'static str,
    value: String,
    unit: String,
}

impl Given {
    fn text(item: &'static str, value: &str) -> Self {
        Self {
            item,
            value: value.to_owned(),
            unit: String::new(),
        }
    }

    /// `4700 Ω` is written as `4.7` and `kΩ`, the way a parts list would say it.
    fn quantity(item: &'static str, value: f64, unit: &str) -> Self {
        if unit == "%" || value == 0.0 {
            return Self {
                item,
                value: format!("{value}"),
                unit: unit.to_owned(),
            };
        }
        const PREFIXES: [(f64, &str); 8] = [
            (1e9, "G"),
            (1e6, "M"),
            (1e3, "k"),
            (1.0, ""),
            (1e-3, "m"),
            (1e-6, "µ"),
            (1e-9, "n"),
            (1e-12, "p"),
        ];
        let (scale, prefix) = PREFIXES
            .iter()
            .copied()
            .find(|(s, _)| value.abs() >= s * 0.9999)
            .unwrap_or((1e-12, "p"));
        Self {
            item,
            value: format!("{}", round_sig(value / scale, 9)),
            unit: format!("{prefix}{unit}"),
        }
    }
}

/// Lower case letters and digits only, so `Vin (RMS)`, `vin_rms` and `VIN RMS` are one name.
fn norm(s: &str) -> String {
    s.chars()
        .filter(|c| c.is_alphanumeric())
        .flat_map(char::to_lowercase)
        .collect()
}

/// `lowpass` as `Low-pass`, for messages.
fn pretty(name: &str) -> String {
    let spaced = name.replace("pass", "-pass").replace("stop", "-stop");
    let mut chars = spaced.chars();
    chars
        .next()
        .map(|c| c.to_uppercase().chain(chars).collect())
        .unwrap_or_default()
}

/// Like `norm`, but stops at a bracket: `Low-pass (across C)` is `lowpass`.
fn norm_choice(s: &str) -> String {
    norm(s.split('(').next().unwrap_or(""))
}

/// Does `unit` (`kΩ`, `nF`, `MHz`) end in the unit `symbol` stands for?
fn unit_matches(unit: &str, symbol: &str) -> bool {
    let u = unit.trim().to_lowercase();
    // A bare prefix ("k", "n") is shorthand for kΩ, nF, ...
    if u.chars().count() == 1 && "pnuµμmk".contains(u.as_str())
        || u == "meg"
        || u == "g"
        || u == "t"
    {
        return true;
    }
    let ends = |tails: &[&str]| tails.iter().any(|t| u.ends_with(t));
    match symbol {
        // Excel's plain CSV turns Ω into `?`.
        "Ω" => ends(&["ω", "ohm", "ohms", "?", "\u{fffd}"]),
        "F" => ends(&["f"]),
        "H" => ends(&["h"]),
        "V" => ends(&["v"]),
        "Hz" => ends(&["hz"]),
        _ => true,
    }
}

/// A given as a number in base units. The value may carry its own prefix and unit (`4.7k`,
/// `100nF`); otherwise the unit cell supplies them.
fn quantity(value: &str, unit: &str, symbol: &str) -> Result<f64, String> {
    let value = value.trim();
    let unit = unit.trim();
    if value.is_empty() {
        return Err("no value given".into());
    }
    let own = parse_si(value).ok_or_else(|| format!("{value:?} is not a number"))?;
    let number = if own.suffixed || unit.is_empty() || symbol == "%" {
        own.value
    } else if unit_matches(unit, symbol) {
        let tidy = unit.replace(['?', '\u{fffd}'], "Ω");
        parse_si(&format!("{value}{tidy}"))
            .ok_or_else(|| format!("{value} {unit} is not a valid {symbol} value"))?
            .value
    } else {
        return Err(format!(
            "the unit {unit:?} does not fit ({symbol} expected)"
        ));
    };
    if !number.is_finite() || number.abs() > 1e15 {
        return Err(format!("{value} {unit} is out of range"));
    }
    Ok(number)
}

// ---------------------------------------------------------------------------
// Reading
// ---------------------------------------------------------------------------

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
    /// Things that were skipped, such as an unrecognised item. The set still loads.
    pub warnings: Vec<Issue>,
}

struct RawRow {
    line: usize,
    section: String,
    item: String,
    given: String,
    answer: String,
    unit: String,
}

struct Group {
    label: String,
    circuit: String,
    line: usize,
    rows: Vec<RawRow>,
}

struct Columns {
    problem: usize,
    circuit: usize,
    section: Option<usize>,
    item: usize,
    given: Option<usize>,
    answer: Option<usize>,
    unit: Option<usize>,
}

impl Columns {
    fn find(header: &[String]) -> Result<Self, String> {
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

/// An answer written by a spreadsheet-safe export (`'=1` for `=1`) back to what was typed.
fn unguard(cell: &str) -> String {
    match cell.strip_prefix('\'') {
        Some(rest) if rest.starts_with(['=', '@', '+', '-', '\t']) => rest.to_owned(),
        _ => cell.to_owned(),
    }
}

/// A typed answer that a spreadsheet might take for a formula gets a leading `'`.
fn guard(answer: &str) -> String {
    let risky = answer.starts_with(['=', '@', '\t'])
        || (answer.starts_with(['+', '-']) && parse_si(answer).is_none());
    if risky {
        format!("'{answer}")
    } else {
        answer.to_owned()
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
                    "the circuit {:?} is not one of RC, RL, LCR, AC+DC or Color code.",
                    g.circuit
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
        let parsed = parse_problem(kind, &mut fields);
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

// ---------------------------------------------------------------------------
// Reading one problem's givens
// ---------------------------------------------------------------------------

struct FieldRow {
    line: usize,
    item: String,
    shown: String,
    value: String,
    unit: String,
    used: bool,
}

struct Fields {
    first_line: usize,
    rows: Vec<FieldRow>,
    errors: Vec<(usize, String)>,
    warnings: Vec<(usize, String)>,
}

impl Fields {
    fn new(first_line: usize) -> Self {
        Self {
            first_line,
            rows: Vec::new(),
            errors: Vec::new(),
            warnings: Vec::new(),
        }
    }

    fn error(&mut self, line: usize, m: String) {
        self.errors.push((line, m));
    }

    /// The first unused given called one of `names`, marked as used.
    fn find(&mut self, label: &str, names: &[&str]) -> Option<usize> {
        let found = self
            .rows
            .iter()
            .position(|r| !r.used && names.contains(&r.item.as_str()));
        match found {
            Some(i) => self.rows[i].used = true,
            None => self.error(self.first_line, format!("{label} is missing.")),
        }
        found
    }

    fn number(&mut self, label: &str, names: &[&str], symbol: &str) -> Option<f64> {
        let i = self.find(label, names)?;
        let (line, value, unit) = (
            self.rows[i].line,
            self.rows[i].value.clone(),
            self.rows[i].unit.clone(),
        );
        match quantity(&value, &unit, symbol) {
            Ok(v) => Some(v),
            Err(e) => {
                self.error(line, format!("{label}: {e}."));
                None
            }
        }
    }

    fn choice<T: Copy>(
        &mut self,
        label: &str,
        names: &[&str],
        options: &[(&[&str], T)],
    ) -> Option<T> {
        let i = self.find(label, names)?;
        let (line, value) = (self.rows[i].line, norm_choice(&self.rows[i].value));
        let found = options
            .iter()
            .find(|(n, _)| n.contains(&value.as_str()))
            .map(|(_, v)| *v);
        if found.is_none() {
            let allowed: Vec<String> = options.iter().map(|(n, _)| pretty(n[0])).collect();
            self.error(
                line,
                format!(
                    "{label}: {:?} is not recognised (use {}).",
                    self.rows[i].value,
                    allowed.join(", ")
                ),
            );
        }
        found
    }

    /// Octaves or decades. Optional: a file that leaves it out gets octaves.
    fn span(&mut self) -> Span {
        let names = ["grid", "span", "steps", "gridsteps"];
        if !self
            .rows
            .iter()
            .any(|r| !r.used && names.contains(&r.item.as_str()))
        {
            return Span::Octaves;
        }
        self.choice(
            "Grid",
            &names,
            &[
                (&["octaves", "octave", "oct"], Span::Octaves),
                (&["decades", "decade", "dec"], Span::Decades),
            ],
        )
        .unwrap_or(Span::Octaves)
    }
}

const R: &[&str] = &["r", "resistance", "resistor"];
const L: &[&str] = &["l", "inductance", "inductor"];
const C: &[&str] = &["c", "capacitance", "capacitor"];
const RW: &[&str] = &["rw", "winding", "windingresistance", "rwwinding"];
const VIN: &[&str] = &[
    "vin",
    "vinrms",
    "voltage",
    "vrms",
    "vac",
    "vacrms",
    "ac",
    "acvoltage",
];
const FREQ: &[&str] = &["frequency", "f", "freq"];
const FILTER: &[&str] = &["filter", "type", "output", "response"];

fn parse_problem(kind: Circuit, f: &mut Fields) -> Option<Problem> {
    const LP: (&[&str], bool) = (&["lowpass", "lp", "lpf"], true);
    const HP: (&[&str], bool) = (&["highpass", "hp", "hpf"], false);
    match kind {
        Circuit::Rc => {
            let low = f.choice("Filter", FILTER, &[LP, HP]);
            let (r, c) = (f.number("R", R, "Ω"), f.number("C", C, "F"));
            let (v, hz) = (
                f.number("Vin (RMS)", VIN, "V"),
                f.number("Frequency", FREQ, "Hz"),
            );
            let span = f.span();
            let input = FilterInput {
                voltage_rms: v?,
                resistance_ohm: r?,
                capacitance_f: c?,
                output: if low? {
                    RcOutput::LowPass
                } else {
                    RcOutput::HighPass
                },
            };
            let hz = hz?;
            check(f, input.validate(), hz, || input.cutoff_hz())?;
            Some(Problem::Rc(rc_problem::Setup {
                input,
                frequency_hz: hz,
                span,
            }))
        }
        Circuit::Rl => {
            let low = f.choice("Filter", FILTER, &[LP, HP]);
            let (r, l, rw) = (
                f.number("R", R, "Ω"),
                f.number("L", L, "H"),
                f.number("Rw", RW, "Ω"),
            );
            let (v, hz) = (
                f.number("Vin (RMS)", VIN, "V"),
                f.number("Frequency", FREQ, "Hz"),
            );
            let span = f.span();
            let input = RlInput {
                voltage_rms: v?,
                resistance_ohm: r?,
                inductance_h: l?,
                winding_ohm: rw?,
                output: if low? {
                    RlOutput::LowPass
                } else {
                    RlOutput::HighPass
                },
            };
            let hz = hz?;
            check(f, input.validate(), hz, || input.pole_hz())?;
            if input.dc_gain_db().is_none() {
                let at = f.first_line;
                f.error(at, "Rw must be greater than zero, and not tiny next to R (the questions ask for the DC gain).".into());
                return None;
            }
            Some(Problem::Rl(rl_problem::Setup {
                input,
                frequency_hz: hz,
                span,
            }))
        }
        Circuit::Lcr => {
            let out = f.choice(
                "Filter",
                FILTER,
                &[
                    (&["bandpass", "bp", "bpf"], LcrOutput::BandPass),
                    (&["lowpass", "lp", "lpf"], LcrOutput::LowPass),
                    (&["highpass", "hp", "hpf"], LcrOutput::HighPass),
                    (
                        &["bandstop", "bs", "notch", "bandreject"],
                        LcrOutput::BandStop,
                    ),
                ],
            );
            let (r, l, rw) = (
                f.number("R", R, "Ω"),
                f.number("L", L, "H"),
                f.number("Rw", RW, "Ω"),
            );
            let (c, v) = (f.number("C", C, "F"), f.number("Vin (RMS)", VIN, "V"));
            let hz = f.number("Frequency", FREQ, "Hz");
            let span = f.span();
            let input = LcrInput {
                voltage_rms: v?,
                resistance_ohm: r?,
                inductance_h: l?,
                winding_ohm: rw?,
                capacitance_f: c?,
                output: out?,
            };
            let hz = hz?;
            check(f, input.validate(), hz, || input.resonant_hz())?;
            Some(Problem::Lcr(lcr_problem::Setup {
                input,
                frequency_hz: hz,
                span,
            }))
        }
        Circuit::Coupled => {
            let vdc = f.number(
                "V2 (DC)",
                &["v2dc", "v2", "vdc", "dc", "dcsupply", "supply"],
                "V",
            );
            let ac = f.number("Vin (RMS)", VIN, "V");
            let rs = [
                ("R1", "r1"),
                ("R2", "r2"),
                ("R3", "r3"),
                ("R4", "r4"),
                ("R5", "r5"),
            ]
            .map(|(label, name)| f.number(label, &[name], "Ω"));
            let (c1, c2) = (f.number("C1", &["c1"], "F"), f.number("C2", &["c2"], "F"));
            let hz = f.number("Frequency", FREQ, "Hz");
            let span = f.span();
            let [r1, r2, r3, r4, r5] = rs;
            let input = CoupledInput {
                vdc: vdc?,
                r1_ohm: r1?,
                r2_ohm: r2?,
                r3_ohm: r3?,
                r4_ohm: r4?,
                r5_ohm: r5?,
                c1_f: c1?,
                c2_f: c2?,
                ac_rms: ac?,
            };
            let hz = hz?;
            check(f, input.validate(), hz, || {
                (input.high_pass_hz() * input.low_pass_hz()).sqrt()
            })?;
            Some(Problem::Coupled(coupled_problem::Setup {
                input,
                frequency_hz: hz,
                span,
            }))
        }
        Circuit::Color => parse_color_problem(f),
    }
}

/// The model's own rules, plus a positive frequency, reported against the problem.
/// The reference frequency (cutoff, pole, f0 or fMid) is worked out only once the inputs are
/// valid, and must leave room for the grid: it reaches 1000 times either way.
fn check(
    f: &mut Fields,
    validity: Result<(), String>,
    frequency_hz: f64,
    reference_hz: impl FnOnce() -> f64,
) -> Option<()> {
    let at = f.first_line;
    if let Err(e) = validity {
        f.error(at, e);
        return None;
    }
    if frequency_hz <= 0.0 {
        f.error(at, "Frequency must be greater than zero.".into());
        return None;
    }
    let reference = reference_hz();
    if !(1e-6..=1e12).contains(&reference) || !(1e-6..=1e12).contains(&frequency_hz) {
        f.error(
            at,
            format!(
                "These values put the circuit at {}, too far out to practise on.",
                si(reference, "Hz")
            ),
        );
        return None;
    }
    Some(())
}

fn parse_color_problem(f: &mut Fields) -> Option<Problem> {
    let a = f.find(
        "Resistor A bands",
        &[
            "resistorabands",
            "resistora",
            "bandsa",
            "read",
            "readbands",
            "bands",
        ],
    );
    let value = f.number(
        "Resistor B value",
        &["resistorbvalue", "resistorb", "valueb", "value", "build"],
        "Ω",
    );
    let tol = f.number(
        "Resistor B tolerance",
        &["resistorbtolerance", "toleranceb", "tolerance", "tol"],
        "%",
    );

    let read = a.and_then(|i| {
        let (line, text) = (f.rows[i].line, f.rows[i].value.clone());
        let names: Vec<&str> = text.split(|c: char| !c.is_alphabetic()).filter(|w| !w.is_empty()).collect();
        let colours: Option<Vec<BandColor>> = names.iter().map(|n| BandColor::from_name(n)).collect();
        let bands = match colours.as_deref() {
            Some([a, b, c, d]) => Bands::new(*a, *b, *c, *d),
            _ => None,
        };
        if bands.is_none() {
            f.error(
                line,
                format!("Resistor A bands {text:?} must be four colours, like \"Yellow Violet Red Gold\" (first band not black, last band a tolerance colour)."),
            );
        }
        bands
    });

    let choose = match (value, tol) {
        (Some(ohms), Some(pct)) => {
            let at = f.first_line;
            match BandColor::from_tolerance(pct).and_then(|t| encode(ohms, t)) {
                None => {
                    f.error(
                        at,
                        "Resistor B needs a tolerance of 0.05, 0.1, 0.25, 0.5, 1, 2, 5 or 10 percent and a value from 0.1 Ω to 99 GΩ.".into(),
                    );
                    None
                }
                Some(e) => {
                    if !e.exact {
                        f.warnings.push((
                            at,
                            format!(
                                "Resistor B has more than two digits, so it is shown as {}.",
                                si(e.bands.resistance_ohm(), "Ω")
                            ),
                        ));
                    }
                    Some(e.bands)
                }
            }
        }
        _ => None,
    };
    Some(Problem::Color(color_problem::Problem {
        read: read?,
        choose: choose?,
    }))
}

// ---------------------------------------------------------------------------
// Writing
// ---------------------------------------------------------------------------

/// What a saved file contains besides the givens and the question list.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Export {
    /// Fill in `Your answer`, and mark each one in `Result`.
    pub answers: bool,
    /// Add the right answers in `Answer key`.
    pub key: bool,
}

impl Export {
    /// A set to hand out: the givens and the empty answer cells.
    pub const BLANK: Export = Export {
        answers: false,
        key: false,
    };
    pub const WITH_ANSWERS: Export = Export {
        answers: true,
        key: false,
    };
    pub const KEY: Export = Export {
        answers: false,
        key: true,
    };
}

fn result_word(v: Verdict) -> &'static str {
    match v {
        Verdict::Blank => "",
        Verdict::Correct => "correct",
        Verdict::Incorrect => "wrong",
        Verdict::Invalid => "not a number",
    }
}

pub fn export(entries: &[Entry], opts: Export) -> String {
    let mut header: Vec<&str> = vec![
        "Problem",
        "Circuit",
        "Section",
        "Item",
        "Given",
        "Your answer",
        "Unit",
    ];
    if opts.answers {
        header.push("Result");
    }
    if opts.key {
        header.push("Answer key");
    }
    let mut rows: Vec<Vec<String>> = vec![header.iter().map(|h| h.to_string()).collect()];

    for (n, entry) in entries.iter().enumerate() {
        let (num, circuit) = ((n + 1).to_string(), entry.problem.circuit().name());
        let row = |section: &str,
                   item: &str,
                   given: String,
                   answer: String,
                   unit: String,
                   result: String,
                   key: String| {
            let mut r = vec![
                num.clone(),
                circuit.to_owned(),
                section.to_owned(),
                item.to_owned(),
                given,
                answer,
                unit,
            ];
            if opts.answers {
                r.push(result);
            }
            if opts.key {
                r.push(key);
            }
            r
        };
        rows.push(vec![]);
        for g in entry.problem.givens() {
            rows.push(row(
                "Given",
                g.item,
                g.value,
                String::new(),
                g.unit,
                String::new(),
                String::new(),
            ));
        }
        for (line, typed) in entry.problem.lines().iter().zip(&entry.answers) {
            let shown = if opts.answers { typed.as_str() } else { "" };
            rows.push(row(
                &line.section,
                &line.item,
                String::new(),
                guard(shown),
                line.unit().to_owned(),
                result_word(line.grade(shown)).to_owned(),
                if opts.key { line.key() } else { String::new() },
            ));
        }
    }
    // The blank row before the first problem sits right under the header; drop it.
    rows.remove(1);
    csv::write(&rows)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn set(n: usize, seed: u64) -> Vec<Entry> {
        generate(None, n, &mut Rng::from_seed(seed))
    }

    fn close(a: f64, b: f64) -> bool {
        (a - b).abs() <= 1e-9 * b.abs().max(1e-30)
    }

    /// Two problems are the same if they ask the same questions with the same right answers.
    fn same(a: &Problem, b: &Problem) -> bool {
        a.circuit() == b.circuit()
            && a.lines().len() == b.lines().len()
            && a.lines().iter().zip(b.lines()).all(|(x, y)| {
                x.section == y.section
                    && x.item == y.item
                    && match (x.kind, y.kind) {
                        (Kind::Number(p), Kind::Number(q)) => close(p.answer, q.answer),
                        (Kind::Band(p), Kind::Band(q)) => p == q,
                        _ => false,
                    }
            })
    }

    fn errors(text: &str) -> Vec<String> {
        import(text)
            .expect_err("should be rejected")
            .iter()
            .map(|i| i.to_string())
            .collect()
    }

    #[test]
    fn every_circuit_survives_a_round_trip_in_every_mode() {
        for seed in 1..=20 {
            let entries = set(15, seed);
            for mode in [Export::BLANK, Export::WITH_ANSWERS, Export::KEY] {
                let back = import(&export(&entries, mode)).unwrap_or_else(|e| panic!("{e:?}"));
                assert!(back.warnings.is_empty(), "{:?}", back.warnings);
                assert_eq!(back.entries.len(), entries.len());
                for (a, b) in entries.iter().zip(&back.entries) {
                    assert!(same(&a.problem, &b.problem), "{:?}", a.problem);
                }
            }
        }
    }

    #[test]
    fn answers_come_back_exactly_as_typed_and_graded() {
        let mut entries = set(10, 3);
        for e in &mut entries {
            for (i, (line, slot)) in e.problem.lines().iter().zip(&mut e.answers).enumerate() {
                *slot = match i % 3 {
                    0 => line.key(),        // right
                    1 => "abc".to_string(), // not a number (or not a colour)
                    _ => String::new(),     // left blank
                };
            }
        }
        let text = export(&entries, Export::WITH_ANSWERS);
        let back = import(&text).unwrap();
        for (a, b) in entries.iter().zip(&back.entries) {
            assert_eq!(a.answers, b.answers);
        }
        assert!(text.contains(",correct"));
        assert!(text.contains(",not a number"));
    }

    #[test]
    fn a_blank_set_carries_no_answers_and_no_key() {
        let mut entries = set(5, 4);
        entries[0].answers[0] = "123".into();
        let text = export(&entries, Export::BLANK);
        assert!(!text.contains("123,"));
        assert!(!text.contains("Result"));
        assert!(!text.contains("Answer key"));
        let key = export(&entries, Export::KEY);
        assert!(key.contains("Answer key") && !key.contains("Result"));
        // The key really is the right answer: typing it in scores full marks.
        let lines = entries[1].problem.lines();
        let keyed: Vec<String> = lines.iter().map(Line::key).collect();
        assert!(lines
            .iter()
            .zip(&keyed)
            .all(|(l, k)| l.grade(k) == Verdict::Correct));
    }

    #[test]
    fn the_file_is_readable_in_a_spreadsheet() {
        let text = export(&set(5, 5), Export::BLANK);
        assert!(text.starts_with('\u{feff}'));
        assert!(
            text.lines()
                .next()
                .unwrap()
                .ends_with("Problem,Circuit,Section,Item,Given,Your answer,Unit")
                || text.contains("Problem,Circuit,Section,Item,Given,Your answer,Unit")
        );
        assert!(text.contains("Given,R,4.7,,kΩ") || text.contains(",Given,R,"));
        assert!(
            text.contains("\r\n\r\n"),
            "problems are separated by a blank row"
        );
    }

    #[test]
    fn givens_are_written_with_a_sensible_prefix() {
        let g = |v, u| {
            let g = Given::quantity("x", v, u);
            format!("{} {}", g.value, g.unit)
        };
        assert_eq!(g(4700.0, "Ω"), "4.7 kΩ");
        assert_eq!(g(100e-9, "F"), "100 nF");
        assert_eq!(g(2.2e-6, "F"), "2.2 µF");
        assert_eq!(g(0.0047, "H"), "4.7 mH");
        assert_eq!(g(1591.549, "Hz"), "1.591549 kHz");
        assert_eq!(g(330.0, "Ω"), "330 Ω");
        assert_eq!(g(0.5, "V"), "500 mV");
        assert_eq!(g(5.0, "%"), "5 %");
    }

    const MINIMAL: &str = "Problem,Circuit,Item,Given,Unit\n\
        1,RC,Filter,Low-pass,\n1,RC,R,4.7,kΩ\n1,RC,C,100,nF\n1,RC,Vin (RMS),5,V\n1,RC,Frequency,1.2,kHz\n";

    const FULL: &str = "Problem,Circuit,Section,Item,Given,Your answer,Unit\n\
        1,RC,Given,Filter,Low-pass,,\n1,RC,Given,R,4.7,,kΩ\n1,RC,Given,C,100,,nF\n\
        1,RC,Given,Vin (RMS),5,,V\n1,RC,Given,Frequency,1.2,,kHz\n";

    #[test]
    fn a_hand_written_file_needs_only_the_givens() {
        let got = import(MINIMAL).unwrap();
        assert_eq!(got.entries.len(), 1);
        let Problem::Rc(s) = got.entries[0].problem else {
            panic!()
        };
        assert!(close(s.input.resistance_ohm, 4700.0));
        assert!(close(s.input.capacitance_f, 100e-9));
        assert!(close(s.frequency_hz, 1200.0));
        assert_eq!(s.span, Span::Octaves); // the default when Grid is left out
        assert_eq!(s.input.output, RcOutput::LowPass);
        assert!(got.entries[0].answers.iter().all(String::is_empty));
    }

    #[test]
    fn names_units_and_cases_are_matched_loosely() {
        let text = "problem;circuit;name;value;units\n\
            A;rlc;type;Band stop (across L + C);\nA;;resistance;100;ohm\nA;;inductor;10;mH\nA;;winding;5;ohms\n\
            A;;capacitor;10;uF\nA;;VIN;2;v\nA;;f;500;HZ\nA;;span;Decades;\n";
        let got = import(text).unwrap();
        let Problem::Lcr(s) = got.entries[0].problem else {
            panic!()
        };
        assert_eq!(s.input.output, LcrOutput::BandStop);
        assert!(close(s.input.inductance_h, 0.01));
        assert!(close(s.input.capacitance_f, 10e-6));
        assert_eq!(s.span, Span::Decades);
        assert!(got.warnings.is_empty(), "{:?}", got.warnings);
    }

    #[test]
    fn values_may_carry_their_own_unit_or_leave_it_to_the_unit_column() {
        let a = import(&MINIMAL.replace("4.7,kΩ", "4.7kΩ,")).unwrap();
        let b = import(&MINIMAL.replace("4.7,kΩ", "4700,Ω")).unwrap();
        let c = import(&MINIMAL.replace("4.7,kΩ", "4.7k,Ω")).unwrap();
        for got in [a, b, c] {
            let Problem::Rc(s) = got.entries[0].problem else {
                panic!()
            };
            assert!(close(s.input.resistance_ohm, 4700.0));
        }
    }

    #[test]
    fn excels_plain_csv_turns_omega_into_a_question_mark_and_it_still_reads() {
        let got = import(&MINIMAL.replace("kΩ", "k?")).unwrap();
        let Problem::Rc(s) = got.entries[0].problem else {
            panic!()
        };
        assert!(close(s.input.resistance_ohm, 4700.0));
        // Straight from Windows-1252 bytes: 4.7 k? and 100 nF with a micro sign elsewhere.
        let bytes =
            b"Problem,Circuit,Item,Given,Unit\r\n1,RC,Filter,Low-pass,\r\n1,RC,R,4.7,k?\r\n\
            1,RC,C,0.1,\xB5F\r\n1,RC,Vin (RMS),5,V\r\n1,RC,Frequency,1.2,kHz\r\n";
        let got = import(&csv::decode(bytes)).unwrap();
        let Problem::Rc(s) = got.entries[0].problem else {
            panic!()
        };
        assert!(close(s.input.capacitance_f, 0.1e-6));
    }

    #[test]
    fn semicolon_files_and_comments_and_inherited_cells_work() {
        let text = "# my set\nProblem;Circuit;Item;Given;Unit\n1;RC;Filter;high-pass;\n;;R;1;k\n;;C;1;µF\n\
            ;;Vin;1;V\n# frequency next\n;;Frequency;159;Hz\n";
        let got = import(text).unwrap();
        let Problem::Rc(s) = got.entries[0].problem else {
            panic!()
        };
        assert_eq!(s.input.output, RcOutput::HighPass);
        assert!(close(s.input.resistance_ohm, 1000.0));
    }

    #[test]
    fn every_mistake_is_reported_at_once_with_its_row() {
        let text = "Problem,Circuit,Item,Given,Unit\n\
            1,RC,Filter,Sideways,\n1,RC,R,-5,Ω\n1,RC,C,abc,nF\n1,RC,Vin,5,V\n\
            2,XY,R,1,Ω\n\
            3,RL,Filter,High-pass,\n3,RL,R,1,k\n3,RL,L,10,mH\n3,RL,Rw,0,Ω\n3,RL,Vin,1,V\n3,RL,Frequency,1,k\n";
        let e = errors(text);
        let all = e.join("\n");
        assert!(all.contains("Row 2: Problem 1: Filter: \"Sideways\" is not recognised (use Low-pass, High-pass)"), "{all}");
        assert!(
            all.contains("Problem 1: C: \"abc\" is not a number"),
            "{all}"
        );
        assert!(all.contains("Frequency is missing"), "{all}");
        assert!(all.contains("Problem 2") && all.contains("\"XY\""), "{all}");
        assert!(
            all.contains("Problem 3") && all.contains("Rw must be greater than zero"),
            "{all}"
        );
    }

    #[test]
    fn a_wrong_unit_is_caught() {
        let e = errors(&MINIMAL.replace("100,nF", "100,nH"));
        assert!(e.iter().any(|m| m.contains("does not fit")), "{e:?}");
    }

    #[test]
    fn unknown_items_and_answers_only_warn() {
        let mut text = FULL.to_string();
        text.push_str(
            "1,RC,Given,Colour,Blue,,,\n1,RC,CUTOFF,Cutoff fc,,338,Hz\n1,RC,NOPE,Nothing,,5,Hz\n",
        );
        let got = import(&text).unwrap();
        assert_eq!(got.warnings.len(), 2, "{:?}", got.warnings);
        let i = got.entries[0]
            .problem
            .lines()
            .iter()
            .position(|l| l.item == "Cutoff fc")
            .unwrap();
        assert_eq!(got.entries[0].answers[i], "338");
    }

    #[test]
    fn answers_find_their_question_without_a_section_too() {
        let mut text = FULL.to_string();
        text.push_str("1,RC,,Cutoff fc,,338,Hz\n");
        let got = import(&text).unwrap();
        assert_eq!(got.entries[0].answers[0], "338");
    }

    #[test]
    fn grid_answers_are_told_apart() {
        let mut entries = set(1, 9);
        entries[0] = Entry::new(Problem::random(Circuit::Rc, &mut Rng::from_seed(2)));
        let lines = entries[0].problem.lines();
        for (i, a) in entries[0].answers.iter_mut().enumerate() {
            *a = format!("{}", i + 1);
        }
        let back = import(&export(&entries, Export::WITH_ANSWERS)).unwrap();
        assert_eq!(back.entries[0].answers, entries[0].answers);
        // Gain appears in the "AT f" section and in six grid rows; all are distinct questions.
        assert!(lines.iter().filter(|l| l.item.ends_with("Gain")).count() >= 7);
    }

    #[test]
    fn colour_problems_read_bands_loosely_and_warn_about_rounding() {
        let text = "Problem,Circuit,Item,Given,Unit\n1,colour code,Resistor A bands,\"yellow, violet / red - gray\",\n\
            1,,Resistor B value,4.75,kΩ\n1,,Resistor B tolerance,5,%\n";
        let got = import(text).unwrap();
        let Problem::Color(p) = got.entries[0].problem else {
            panic!()
        };
        assert_eq!(
            p.read.as_array().map(|c| c.name()),
            ["Yellow", "Violet", "Red", "Grey"]
        );
        assert!(
            close(p.choose.resistance_ohm(), 4800.0) || close(p.choose.resistance_ohm(), 4700.0)
        );
        assert_eq!(got.warnings.len(), 1, "{:?}", got.warnings);
        let e = errors(&text.replace("yellow, violet / red - gray", "black red red gold"));
        assert!(e.iter().any(|m| m.contains("four colours")), "{e:?}");
        let e = errors(&text.replace(",5,%", ",3,%"));
        assert!(e.iter().any(|m| m.contains("tolerance")), "{e:?}");
    }

    #[test]
    fn colour_band_answers_are_names_graded_in_any_case() {
        let line = Line {
            section: String::new(),
            item: String::new(),
            kind: Kind::Band(BandColor::Gold),
        };
        assert_eq!(line.grade("gold"), Verdict::Correct);
        assert_eq!(line.grade(" GOLD "), Verdict::Correct);
        assert_eq!(line.grade("silver"), Verdict::Incorrect);
        assert_eq!(line.grade("pink"), Verdict::Invalid);
        assert_eq!(line.grade(""), Verdict::Blank);
    }

    #[test]
    fn formulas_typed_as_answers_are_defused_and_restored() {
        assert_eq!(guard("=1+1"), "'=1+1");
        assert_eq!(guard("@x"), "'@x");
        assert_eq!(guard("-3.01"), "-3.01"); // a real negative number is left alone
        assert_eq!(guard("-cmd"), "'-cmd");
        assert_eq!(guard("338"), "338");
        assert_eq!(unguard("'=1+1"), "=1+1");
        assert_eq!(unguard("'quoted"), "'quoted");
        let mut e = set(1, 1);
        e[0].answers[0] = "=2+2".into();
        let text = export(&e, Export::WITH_ANSWERS);
        assert!(text.contains("'=2+2"));
        assert_eq!(import(&text).unwrap().entries[0].answers[0], "=2+2");
    }

    #[test]
    fn same_problem_label_on_separate_rows_is_one_problem_and_order_is_kept() {
        let a = MINIMAL.replace("1,RC", "B,RC");
        let b = MINIMAL
            .replace("1,RC", "A,RC")
            .lines()
            .skip(1)
            .collect::<Vec<_>>()
            .join("\n");
        let text = format!("{a}{b}\nB,RC,Rw,1,\n");
        let got = import(&text).unwrap();
        assert_eq!(got.entries.len(), 2);
        assert_eq!(got.warnings.len(), 1); // Rw is not an RC item
    }

    #[test]
    fn broken_files_are_explained_not_crashed_on() {
        assert!(errors("").join(" ").contains("empty"));
        assert!(errors("Foo,Bar\n1,2").join(" ").contains("Problem"));
        assert!(errors("Problem,Circuit,Item,Given\n")
            .join(" ")
            .contains("no problems"));
        assert!(errors("Problem,Circuit,Item,Given\n1,RC,\"R,5")
            .join(" ")
            .contains("quote"));
    }

    #[test]
    fn too_many_problems_are_refused() {
        let mut text = String::from("Problem,Circuit,Item,Given\n");
        for n in 0..=MAX_PROBLEMS {
            text.push_str(&format!("{n},RC,R,1\n"));
        }
        assert!(errors(&text).join(" ").contains("most allowed"));
    }

    #[test]
    fn hand_edited_extremes_never_panic() {
        // Wild but parseable values: every outcome must be Ok or a clean error.
        let values = [
            "0", "-1", "1e-15", "1e15", "1e16", "5e-324", "1p", "999T", "0.000001",
        ];
        for circuit in ["RC", "RL", "LCR", "AC+DC"] {
            let items: &[&str] = match circuit {
                "RC" => &["R", "C", "Vin", "Frequency"],
                "RL" => &["R", "L", "Rw", "Vin", "Frequency"],
                "LCR" => &["R", "L", "Rw", "C", "Vin", "Frequency"],
                _ => &[
                    "V2",
                    "Vin",
                    "R1",
                    "R2",
                    "R3",
                    "R4",
                    "R5",
                    "C1",
                    "C2",
                    "Frequency",
                ],
            };
            for v in values {
                for hit in 0..items.len() {
                    let mut text = String::from("Problem,Circuit,Item,Given\n");
                    text.push_str(&format!("1,{circuit},Filter,Low-pass\n"));
                    for (i, item) in items.iter().enumerate() {
                        let value = if i == hit { v } else { "1" };
                        text.push_str(&format!("1,{circuit},{item},{value}\n"));
                    }
                    if let Ok(got) = import(&text) {
                        // Whatever loaded must be workable end to end.
                        for e in got.entries {
                            for l in e.problem.lines() {
                                let _ = (l.key(), l.grade("1"));
                            }
                        }
                    }
                }
            }
        }
    }

    #[test]
    fn generated_sets_cycle_through_the_circuits_or_stick_to_one() {
        let mixed = set(10, 8);
        for (n, e) in mixed.iter().enumerate() {
            assert_eq!(e.problem.circuit(), Circuit::ALL[n % 5]);
        }
        let only = generate(Some(Circuit::Lcr), 7, &mut Rng::from_seed(1));
        assert!(only.len() == 7 && only.iter().all(|e| e.problem.circuit() == Circuit::Lcr));
        assert_eq!(
            generate(None, 10_000, &mut Rng::from_seed(1)).len(),
            MAX_PROBLEMS
        );
    }
}
