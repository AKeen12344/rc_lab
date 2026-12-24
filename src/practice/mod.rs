//! Practice problems. Pure logic: no Iced, no plotting.
//!
//! A generator (`rc_problem`, `rl_problem`, `lcr_problem`, `coupled_problem`, `xc_problem`,
//! `xl_problem`) rolls a random circuit and turns it into a
//! [`Worksheet`]: the givens, a drawing, and an ordered list of [`Question`]s grouped into
//! sections. Every right answer comes from the same model the calculators use, so practice can
//! never disagree with them. The worksheet page (`pages/worksheet_page.rs`) draws and grades any
//! worksheet, so a new circuit only needs a new generator.
pub mod bjt_problem;
pub mod caps_problem;
pub mod charge_problem;
pub mod color_problem;
pub mod coupled_problem;
pub mod csv;
pub mod inds_problem;
pub mod lcr_problem;
pub mod problem_set;
pub mod quiz;
pub mod rc_problem;
pub mod rl_problem;
pub mod supply_problem;
pub mod transformer_problem;
pub mod xc_problem;
pub mod xl_problem;

use crate::model::units::{engineering_parts, format_prefixed, parse_si};
use std::f64::consts::PI;
use std::ops::RangeInclusive;
use std::time::{SystemTime, UNIX_EPOCH};

// ---------------------------------------------------------------------------
// Tiny random number generator (splitmix64), so practice needs no extra dependency.
// The helpers are private: only the generators below this module use them.
// ---------------------------------------------------------------------------

pub struct Rng(u64);

impl Rng {
    pub fn from_clock() -> Self {
        let nanos = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .map(|d| d.as_nanos() as u64)
            .unwrap_or(0x9E37_79B9_7F4A_7C15);
        Self(nanos)
    }

    #[cfg(test)]
    pub fn from_seed(seed: u64) -> Self {
        Self(seed)
    }

    fn next_u64(&mut self) -> u64 {
        self.0 = self.0.wrapping_add(0x9E37_79B9_7F4A_7C15);
        let mut z = self.0;
        z = (z ^ (z >> 30)).wrapping_mul(0xBF58_476D_1CE4_E5B9);
        z = (z ^ (z >> 27)).wrapping_mul(0x94D0_49BB_1331_11EB);
        z ^ (z >> 31)
    }

    /// Uniform in [0, 1).
    fn unit(&mut self) -> f64 {
        (self.next_u64() >> 11) as f64 / (1u64 << 53) as f64
    }

    fn below(&mut self, n: usize) -> usize {
        ((self.unit() * n as f64) as usize).min(n - 1)
    }

    fn pick<T: Copy>(&mut self, items: &[T]) -> T {
        items[self.below(items.len())]
    }

    /// Uniform in log space, so 10..100 is as likely as 100..1000.
    fn log_uniform(&mut self, lo: f64, hi: f64) -> f64 {
        (lo.ln() + self.unit() * (hi.ln() - lo.ln())).exp()
    }

    fn weighted(&mut self, items: &[(f64, u32)]) -> f64 {
        let total: u32 = items.iter().map(|(_, w)| w).sum();
        let mut roll = self.below(total as usize) as u32;
        for &(value, weight) in items {
            if roll < weight {
                return value;
            }
            roll -= weight;
        }
        items[0].0
    }

    /// Like `weighted`, but only among the values `keep` accepts (there must be one).
    fn weighted_where(&mut self, items: &[(f64, u32)], keep: impl Fn(f64) -> bool) -> f64 {
        let kept: Vec<(f64, u32)> = items.iter().copied().filter(|(v, _)| keep(*v)).collect();
        self.weighted(&kept)
    }
}

/// Round to `sig` significant figures (also cleans up float noise like 81999.99999999999).
fn round_sig(x: f64, sig: usize) -> f64 {
    format!("{:.*e}", sig.saturating_sub(1), x)
        .parse()
        .unwrap_or(x)
}

/// Magnitude of a capacitor's reactance, 1 / (2π f C), in ohms.
fn capacitor_reactance(capacitance_f: f64, frequency_hz: f64) -> f64 {
    1.0 / (2.0 * PI * frequency_hz * capacitance_f)
}

/// An inductor's reactance, 2π f L, in ohms.
fn inductor_reactance(inductance_h: f64, frequency_hz: f64) -> f64 {
    2.0 * PI * frequency_hz * inductance_h
}

// ---------------------------------------------------------------------------
// Component values
// ---------------------------------------------------------------------------

/// E12 resistor series, one decade.
const E12: [f64; 12] = [1.0, 1.2, 1.5, 1.8, 2.2, 2.7, 3.3, 3.9, 4.7, 5.6, 6.8, 8.2];

/// Capacitors people actually own, as (farads, weight). 100 nF, 1 µF and 10 µF dominate.
pub const COMMON_CAPS: [(f64, u32); 13] = [
    (1.0e-9, 2),
    (10.0e-9, 5),
    (22.0e-9, 3),
    (47.0e-9, 3),
    (100.0e-9, 8),
    (220.0e-9, 3),
    (470.0e-9, 3),
    (1.0e-6, 8),
    (2.2e-6, 3),
    (4.7e-6, 3),
    (10.0e-6, 6),
    (47.0e-6, 2),
    (100.0e-6, 4),
];

/// Inductors from a typical parts drawer, as (henries, weight). 1 mH, 10 mH and 100 mH dominate.
pub const COMMON_INDUCTORS: [(f64, u32); 13] = [
    (100.0e-6, 2),
    (220.0e-6, 2),
    (470.0e-6, 2),
    (1.0e-3, 6),
    (2.2e-3, 3),
    (4.7e-3, 3),
    (10.0e-3, 8),
    (22.0e-3, 3),
    (47.0e-3, 3),
    (100.0e-3, 6),
    (220.0e-3, 2),
    (470.0e-3, 1),
    (1.0, 2),
];

/// Source amplitudes, volts RMS.
const VOLTAGES: [f64; 5] = [1.0, 2.0, 3.0, 5.0, 10.0];

/// An E12 resistor between 10^`decades.start` and 10^`decades.end` ohms (times 1.0 to 8.2).
fn resistor(rng: &mut Rng, decades: RangeInclusive<i32>) -> f64 {
    let (lo, hi) = (*decades.start(), *decades.end());
    let decade = lo + rng.below((hi - lo + 1) as usize) as i32;
    round_sig(rng.pick(&E12) * 10f64.powi(decade), 3)
}

fn capacitor(rng: &mut Rng) -> f64 {
    rng.weighted(&COMMON_CAPS)
}

fn inductor(rng: &mut Rng) -> f64 {
    rng.weighted(&COMMON_INDUCTORS)
}

/// A plausible winding (DC) resistance for an inductor of this size: about 5 Ω at 10 mH, growing
/// with the square root of L (more turns of finer wire), with a spread so no two coils match.
fn winding_resistance(rng: &mut Rng, inductance_h: f64) -> f64 {
    let typical = 5.0 * (inductance_h / 10.0e-3).sqrt();
    round_sig(typical * rng.log_uniform(0.5, 1.5), 2)
}

fn source_voltage(rng: &mut Rng) -> f64 {
    rng.pick(&VOLTAGES)
}

// ---------------------------------------------------------------------------
// Spans and the grid
// ---------------------------------------------------------------------------

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Span {
    Octaves,
    Decades,
}

impl Span {
    pub fn label(self) -> &'static str {
        match self {
            Self::Octaves => "octaves",
            Self::Decades => "decades",
        }
    }

    pub fn singular(self) -> &'static str {
        match self {
            Self::Octaves => "octave",
            Self::Decades => "decade",
        }
    }

    /// Frequency ratio for one step: 2 for an octave, 10 for a decade.
    pub fn base(self) -> f64 {
        match self {
            Self::Octaves => 2.0,
            Self::Decades => 10.0,
        }
    }
}

/// A frequency like 1.2 kHz or 470 Hz: an E12 value times a power of ten, 1 Hz to 8.2 kHz.
fn nice_frequency(rng: &mut Rng) -> f64 {
    round_sig(rng.pick(&E12) * 10f64.powi(rng.below(4) as i32), 3)
}

/// Where a circuit's reference frequency (fc, f0 or fMid) may sit, by grid span. The grid
/// reaches 8× either way for octaves and 1000× for decades, so decade problems need a
/// reference where 1000× below is still ≥ 1 Hz and 1000× above is still ≤ 10 MHz.
fn reference_range(span: Span) -> RangeInclusive<f64> {
    match span {
        Span::Octaves => 20.0..=20_000.0,
        Span::Decades => 1_000.0..=9_000.0,
    }
}

/// Sanity bounds for every frequency a problem uses (checked by the tests).
#[cfg(test)]
const FREQ_RANGE_HZ: RangeInclusive<f64> = 1.0..=1.0e7;

/// The grid covers these many steps (octaves or decades) either side of the reference.
pub const GRID_STEPS: [i32; 6] = [-3, -2, -1, 1, 2, 3];

/// How a grid row is named on screen: by its distance from the reference frequency, never by
/// the frequency itself, which would hand over the reference (×2 or ×10 from the -1 row).
pub fn grid_label(span: Span, steps: i32, reference: &str) -> String {
    let n = steps.unsigned_abs();
    let word = if n == 1 {
        span.singular()
    } else {
        span.label()
    };
    let side = if steps < 0 { "below" } else { "above" };
    format!("{n} {word} {side} {reference}")
}

// ---------------------------------------------------------------------------
// Questions and grading
// ---------------------------------------------------------------------------

#[derive(Debug, Clone, Copy, PartialEq)]
enum Tolerance {
    /// Fraction of the right answer.
    Relative(f64),
    Absolute(f64),
    /// Degrees, compared around the circle: 179.5° and -179.5° are 1° apart.
    Angle(f64),
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Verdict {
    /// Nothing typed, or not graded yet.
    Blank,
    /// Typed, but not a number.
    Invalid,
    Correct,
    Incorrect,
}

/// One answer box. Every answer is in base units (Hz, Ω, V, A, dB, °), so SI prefixes like
/// `1.2k` or `82M` mean exactly what they say.
#[derive(Debug, Clone, Copy)]
pub struct Question {
    /// Short: it has to fit beside the box, and names the box in the grid's marks.
    pub label: &'static str,
    pub unit: &'static str,
    tolerance: Tolerance,
    pub answer: f64,
}

impl Question {
    /// Loose enough for a hand calculation with rounded intermediate values.
    fn new(label: &'static str, unit: &'static str, tolerance: Tolerance, answer: f64) -> Self {
        Self {
            label,
            unit,
            tolerance,
            answer,
        }
    }

    pub fn hz(label: &'static str, answer: f64) -> Self {
        Self::new(label, "Hz", Tolerance::Relative(0.03), answer)
    }

    pub fn ohms(label: &'static str, answer: f64) -> Self {
        Self::new(label, "Ω", Tolerance::Relative(0.03), answer)
    }

    pub fn volts(label: &'static str, answer: f64) -> Self {
        Self::new(label, "V", Tolerance::Relative(0.03), answer)
    }

    pub fn amps(label: &'static str, answer: f64) -> Self {
        Self::new(label, "A", Tolerance::Relative(0.03), answer)
    }

    pub fn watts(label: &'static str, answer: f64) -> Self {
        Self::new(label, "W", Tolerance::Relative(0.03), answer)
    }

    /// Reactive power, in volt-amperes reactive.
    pub fn var(label: &'static str, answer: f64) -> Self {
        Self::new(label, "var", Tolerance::Relative(0.03), answer)
    }

    pub fn va(label: &'static str, answer: f64) -> Self {
        Self::new(label, "VA", Tolerance::Relative(0.03), answer)
    }

    pub fn farads(label: &'static str, answer: f64) -> Self {
        Self::new(label, "F", Tolerance::Relative(0.03), answer)
    }

    pub fn henries(label: &'static str, answer: f64) -> Self {
        Self::new(label, "H", Tolerance::Relative(0.03), answer)
    }

    /// A value read straight off the resistor, where hand rounding is not an excuse.
    pub fn exact_ohms(label: &'static str, answer: f64) -> Self {
        Self::new(label, "Ω", Tolerance::Relative(0.003), answer)
    }

    pub fn seconds(label: &'static str, answer: f64) -> Self {
        Self::new(label, "s", Tolerance::Relative(0.03), answer)
    }

    pub fn joules(label: &'static str, answer: f64) -> Self {
        Self::new(label, "J", Tolerance::Relative(0.03), answer)
    }

    pub fn percent(label: &'static str, answer: f64) -> Self {
        Self::new(label, "%", Tolerance::Absolute(0.01), answer)
    }

    /// A pure number, like Q.
    pub fn ratio(label: &'static str, answer: f64) -> Self {
        Self::new(label, "", Tolerance::Relative(0.03), answer)
    }

    pub fn db(label: &'static str, answer: f64) -> Self {
        Self::new(label, "dB", Tolerance::Absolute(0.2), answer)
    }

    pub fn gain_db(answer: f64) -> Self {
        Self::db("Gain", answer)
    }

    pub fn phase_deg(answer: f64) -> Self {
        Self::new("Phase", "°", Tolerance::Angle(1.0), answer)
    }

    /// How far a typed answer may be from the right one and still count.
    pub fn allowed(&self) -> f64 {
        match self.tolerance {
            Tolerance::Relative(p) => (p * self.answer.abs()).max(1e-9),
            Tolerance::Absolute(a) | Tolerance::Angle(a) => a,
        }
    }

    /// The right answer as a person would write it: "4.7 kΩ", "-45 °", "12.3 dB". Units that
    /// have no SI prefix in practice (angles, decibels, percent, plain ratios) are written
    /// plain, so a phase of 0.5° never reads as "500 m°".
    pub fn answer_text(&self) -> String {
        match self.unit {
            "°" | "dB" | "%" | "" => {
                let v = self.answer;
                let magnitude = if v == 0.0 {
                    0
                } else {
                    v.abs().log10().floor() as i32
                };
                let decimals = (3 - magnitude).clamp(0, 9) as usize;
                let mut text = format!("{v:.decimals$}");
                if text.contains('.') {
                    text = text.trim_end_matches('0').trim_end_matches('.').to_string();
                }
                match self.unit {
                    "" => text,
                    // These sit against the number: 45°, 12.5%.
                    "°" | "%" => format!("{text}{}", self.unit),
                    unit => format!("{text} {unit}"),
                }
            }
            unit => si(self.answer, unit),
        }
    }

    /// How close a typed answer has to be, for the feedback line: "±3%".
    pub fn tolerance_text(&self) -> String {
        match self.tolerance {
            Tolerance::Relative(p) => format!("±{}%", round_sig(p * 100.0, 3)),
            Tolerance::Absolute(a) => format!("±{} {}", round_sig(a, 3), self.unit)
                .trim_end()
                .to_string(),
            Tolerance::Angle(a) => format!("±{}°", round_sig(a, 3)),
        }
    }

    pub fn grade(&self, typed: &str) -> Verdict {
        let typed = typed.trim();
        if typed.is_empty() {
            return Verdict::Blank;
        }
        let Some(given) = parse_si(typed).map(|p| p.value) else {
            return Verdict::Invalid;
        };
        let off = match self.tolerance {
            Tolerance::Angle(_) => {
                let d = (given - self.answer).rem_euclid(360.0);
                d.min(360.0 - d)
            }
            _ => (given - self.answer).abs(),
        };
        if off <= self.allowed() {
            Verdict::Correct
        } else {
            Verdict::Incorrect
        }
    }
}

// ---------------------------------------------------------------------------
// Worksheet
// ---------------------------------------------------------------------------

/// The schematic file and the values to draw into it.
#[derive(Debug, Clone)]
pub struct Drawing {
    pub file: &'static str,
    pub values: Vec<(&'static str, String)>,
}

impl Drawing {
    /// Adds the values of the parts whose names do not lead to them by themselves, as the
    /// calculator of the same circuit lists them.
    fn naming(mut self, keys: &[(&'static str, &'static str)]) -> Self {
        for (part, key) in keys {
            if let Some((_, value)) = self.values.iter().find(|(k, _)| k == key) {
                let value = value.clone();
                self.values.push((part, value));
            }
        }
        self
    }

    /// A drawing's source shows voltage and frequency together.
    fn with_source(mut self) -> Self {
        let get = |key: &str| self.values.iter().find(|(k, _)| *k == key).map(|(_, v)| v);
        if get("source").is_none() {
            if let (Some(voltage), Some(frequency)) = (get("voltage"), get("frequency")) {
                let source = format!("{voltage}V\n{frequency} Hz");
                self.values.push(("source", source));
            }
        }
        self
    }
}

/// One grid row: its on-screen name and the questions (by index) in its cells, left to right.
#[derive(Debug, Clone)]
pub struct GridRow {
    pub label: String,
    pub cells: Vec<usize>,
}

#[derive(Debug, Clone)]
pub enum Body {
    /// One answer box per line, by question index.
    Rows(Vec<usize>),
    /// Rows of side-by-side boxes.
    Grid(Vec<GridRow>),
}

#[derive(Debug, Clone)]
pub struct Section {
    pub title: String,
    pub hint: Option<String>,
    pub body: Body,
}

#[derive(Debug, Clone)]
pub struct Worksheet {
    pub breadcrumb: &'static str,
    pub subtitle: String,
    /// One line each, shown above the questions.
    pub given: Vec<String>,
    pub drawing: Drawing,
    pub sections: Vec<Section>,
    /// In asking order, which is also the order they appear in `sections`.
    pub questions: Vec<Question>,
}

pub type Generator = fn(&mut Rng) -> Worksheet;

impl Worksheet {
    fn new(
        breadcrumb: &'static str,
        subtitle: impl Into<String>,
        given: Vec<String>,
        drawing: Drawing,
    ) -> Self {
        let drawing = drawing.with_source();
        Self {
            breadcrumb,
            subtitle: subtitle.into(),
            given,
            drawing,
            sections: Vec::new(),
            questions: Vec::new(),
        }
    }

    fn ask(&mut self, q: Question) -> usize {
        self.questions.push(q);
        self.questions.len() - 1
    }

    /// A section with one box per line.
    fn rows(
        &mut self,
        title: impl Into<String>,
        hint: Option<&str>,
        questions: impl IntoIterator<Item = Question>,
    ) {
        let rows = questions.into_iter().map(|q| self.ask(q)).collect();
        self.sections.push(Section {
            title: title.into(),
            hint: hint.map(str::to_owned),
            body: Body::Rows(rows),
        });
    }

    /// A section with a row per grid step. `cells` makes the questions for one frequency; the
    /// frequency itself is never shown.
    fn grid(
        &mut self,
        title: impl Into<String>,
        span: Span,
        (name, reference_hz): (&str, f64),
        extra_hint: Option<&str>,
        mut cells: impl FnMut(f64) -> Vec<Question>,
    ) {
        let rows = GRID_STEPS
            .iter()
            .map(|&steps| {
                let hz = reference_hz * span.base().powi(steps);
                GridRow {
                    label: grid_label(span, steps, name),
                    cells: cells(hz).into_iter().map(|q| self.ask(q)).collect(),
                }
            })
            .collect();
        let mut hint = format!(
            "Each row is that many {} from {name}, so f = {name} × {}^k.",
            span.label(),
            span.base() as u32
        );
        if let Some(extra) = extra_hint {
            hint.push(' ');
            hint.push_str(extra);
        }
        self.sections.push(Section {
            title: title.into(),
            hint: Some(hint),
            body: Body::Grid(rows),
        });
    }

    pub fn grade(&self, index: usize, typed: &str) -> Verdict {
        self.questions[index].grade(typed)
    }

    /// The right answer of the first question with this label (tests).
    #[cfg(test)]
    fn answer_of(&self, label: &str) -> Option<f64> {
        self.questions
            .iter()
            .find(|q| q.label == label)
            .map(|q| q.answer)
    }

    /// The right answers of the grid section, row by row (tests).
    #[cfg(test)]
    fn grid_answers(&self) -> Vec<Vec<f64>> {
        self.sections
            .iter()
            .filter_map(|s| match &s.body {
                Body::Grid(rows) => Some(rows),
                Body::Rows(_) => None,
            })
            .flatten()
            .map(|r| r.cells.iter().map(|&i| self.questions[i].answer).collect())
            .collect()
    }
}

// ---------------------------------------------------------------------------
// Display helpers
// ---------------------------------------------------------------------------

/// Engineering notation with an SI prefix: `si(4700.0, "Ω")` is "4.7 kΩ". Shares the
/// ladder with [`crate::model::units::format_prefixed`], so calculators, schematics and
/// worksheets all write the same number the same way.
pub fn si(value: f64, unit: &str) -> String {
    let (mantissa, prefix) = engineering_parts(value, 3);
    format!("{mantissa} {prefix}{unit}")
}

/// What a worksheet's drawing shows for its source: the RMS voltage with its volt, and
/// the frequency with Hz on a line of its own. The sine shape is the symbol in the
/// middle, so the text leaves the waveform out.
pub fn source_value(voltage_rms: f64, frequency: &str) -> String {
    format!("{}V\n{frequency} Hz", format_prefixed(voltage_rms))
}

#[cfg(test)]
mod tests {
    use super::*;

    pub const GENERATORS: [(&str, Generator); 12] = [
        ("rc", rc_problem::generate),
        ("rl", rl_problem::generate),
        ("lcr", lcr_problem::generate),
        ("coupled", coupled_problem::generate),
        ("xc", xc_problem::generate),
        ("xl", xl_problem::generate),
        ("caps", caps_problem::generate),
        ("inds", inds_problem::generate),
        ("xfmr", transformer_problem::generate),
        ("supply", supply_problem::generate),
        ("bjt", bjt_problem::generate),
        ("charge", charge_problem::generate),
    ];

    fn sheets() -> Vec<(&'static str, Worksheet)> {
        let mut rng = Rng::from_seed(2024);
        let mut out = Vec::new();
        for (name, generate) in GENERATORS {
            for _ in 0..150 {
                out.push((name, generate(&mut rng)));
            }
        }
        out
    }

    #[test]
    fn every_drawing_gets_a_value_for_each_placeholder_it_shows() {
        // A placeholder with no value is drawn as its own name, "{esr}", instead of a number.
        for (name, ws) in sheets() {
            let Ok(schematic) = crate::schematic::Schematic::load(ws.drawing.file) else {
                eprintln!(
                    "skipped: {} is not in assets/schematics yet",
                    ws.drawing.file
                );
                continue;
            };
            let given: std::collections::BTreeSet<&str> =
                ws.drawing.values.iter().map(|(k, _)| *k).collect();
            let values: Vec<(&str, &str)> = ws
                .drawing
                .values
                .iter()
                .map(|(k, v)| (*k, v.as_str()))
                .collect();
            let rolled = crate::schematic::roll(ws.drawing.file, &values).unwrap();
            let doc = qs_viewer::parse::parse(&rolled).unwrap();
            for (part, value) in crate::schematic::parts::of(&doc) {
                assert!(
                    !crate::schematic::parts::is_stand_in(value),
                    "{name}: {} leaves {part} as {value}",
                    ws.drawing.file
                );
            }
            for p in schematic.placeholders() {
                assert!(
                    given.contains(p.as_str()),
                    "{name}: {} shows {{{p}}} but the worksheet gives no value for it",
                    ws.drawing.file
                );
            }
        }
    }

    #[test]
    fn questions_appear_in_asking_order_exactly_once() {
        for (name, ws) in sheets() {
            let mut seen = Vec::new();
            for s in &ws.sections {
                match &s.body {
                    Body::Rows(rows) => seen.extend(rows.iter().copied()),
                    Body::Grid(rows) => {
                        assert_eq!(rows.len(), GRID_STEPS.len(), "{name}");
                        for r in rows {
                            assert_eq!(r.cells.len(), rows[0].cells.len(), "{name}");
                            seen.extend(r.cells.iter().copied());
                        }
                    }
                }
            }
            let expect: Vec<usize> = (0..ws.questions.len()).collect();
            assert_eq!(seen, expect, "{name}");
            assert!(!ws.given.is_empty(), "{name}");
        }
    }

    #[test]
    fn every_answer_is_finite_and_labels_fit_beside_the_box() {
        for (name, ws) in sheets() {
            for q in &ws.questions {
                assert!(q.answer.is_finite(), "{name} {}: {}", q.label, q.answer);
                assert!(q.label.chars().count() <= 13, "{name}: {:?}", q.label);
            }
        }
    }

    #[test]
    fn drawings_have_a_frequency_in_range() {
        // The capacitor charge circuit is a DC step: it has no frequency.
        for (name, ws) in sheets().into_iter().filter(|(name, _)| *name != "charge") {
            let f = ws
                .drawing
                .values
                .iter()
                .find(|(k, _)| *k == "frequency")
                .unwrap_or_else(|| panic!("{name}: no frequency"));
            // The drawing's frequency is formatted with an SI prefix ("1k"), so parse it
            // the way the input boxes do.
            let hz = crate::model::units::parse_si(&f.1)
                .unwrap_or_else(|| panic!("{name}: frequency {:?} does not parse", f.1))
                .value;
            assert!(FREQ_RANGE_HZ.contains(&hz), "{name}: {hz}");
            assert!(ws.drawing.file.ends_with(".qsch"));
        }
    }

    #[test]
    fn exact_answers_are_correct_and_wrong_ones_are_not() {
        for (name, ws) in sheets() {
            for (i, q) in ws.questions.iter().enumerate() {
                let exact = format!("{}", q.answer);
                assert_eq!(ws.grade(i, &exact), Verdict::Correct, "{name} {}", q.label);
                // Eleven tolerances away is wrong for any field, whatever its size or sign.
                let off = format!("{}", q.answer + 10.0 * q.allowed() + 1.0);
                assert_eq!(ws.grade(i, &off), Verdict::Incorrect, "{name} {}", q.label);
            }
        }
    }

    #[test]
    fn grid_labels_name_the_distance_and_never_a_frequency() {
        assert_eq!(grid_label(Span::Decades, -2, "fc"), "2 decades below fc");
        assert_eq!(grid_label(Span::Octaves, 1, "f0"), "1 octave above f0");
        for (name, ws) in sheets() {
            for s in &ws.sections {
                let Body::Grid(rows) = &s.body else { continue };
                for (row, steps) in rows.iter().zip(GRID_STEPS) {
                    let reference = ["fc", "fp", "f0", "fMid"]
                        .into_iter()
                        .find(|r| row.label.ends_with(r))
                        .unwrap_or_else(|| panic!("{name}: {}", row.label));
                    assert!(!row.label.contains("Hz"), "{}", row.label);
                    // Only the step count appears as a number, so nothing to multiply back from.
                    let digits: String = row
                        .label
                        .trim_end_matches(reference)
                        .chars()
                        .filter(char::is_ascii_digit)
                        .collect();
                    assert_eq!(digits, steps.unsigned_abs().to_string(), "{}", row.label);
                }
            }
        }
    }

    #[test]
    fn reference_ranges_leave_room_for_the_grid() {
        let r = reference_range(Span::Decades);
        assert!(r.start() / 1000.0 >= *FREQ_RANGE_HZ.start());
        assert!(r.end() * 1000.0 <= *FREQ_RANGE_HZ.end());
        let r = reference_range(Span::Octaves);
        assert!(r.start() / 8.0 >= *FREQ_RANGE_HZ.start());
        assert!(r.end() * 8.0 <= *FREQ_RANGE_HZ.end());
    }

    #[test]
    fn answers_may_use_si_prefixes() {
        let hz = Question::hz("", 1591.5);
        assert_eq!(hz.grade("1.59k"), Verdict::Correct);
        assert_eq!(hz.grade("1.59kHz"), Verdict::Correct);
        assert_eq!(hz.grade("1.59x"), Verdict::Invalid);
        let xc = Question::ohms("", 4700.0);
        assert_eq!(xc.grade("4.7k"), Verdict::Correct);
        assert_eq!(xc.grade("4.7kΩ"), Verdict::Correct);
        assert_eq!(xc.grade("4.7"), Verdict::Incorrect); // bare means ohms
        assert_eq!(Question::volts("", 0.5).grade("500m"), Verdict::Correct);
        assert_eq!(Question::farads("", 4.7e-6).grade("4.7u"), Verdict::Correct);
        assert_eq!(Question::henries("", 0.01).grade("10m"), Verdict::Correct);
        assert_eq!(Question::var("", 0.025).grade("25m"), Verdict::Correct);
        assert_eq!(Question::amps("", 0.0025).grade("2.5m"), Verdict::Correct);
        assert_eq!(Question::ohms("", 82.0e6).grade("8.2e7"), Verdict::Correct);
        assert_eq!(Question::gain_db(-3.01).grade("-3dB"), Verdict::Correct);
        assert_eq!(Question::phase_deg(45.0).grade("45°"), Verdict::Correct);
    }

    #[test]
    fn blank_and_junk_are_not_marked_wrong() {
        let q = Question::gain_db(-3.0);
        assert_eq!(q.grade("   "), Verdict::Blank);
        assert_eq!(q.grade("abc"), Verdict::Invalid);
        assert_eq!(q.grade("NaN"), Verdict::Invalid);
    }

    #[test]
    fn tolerances_allow_hand_rounding() {
        let hz = Question::hz("", 1591.5);
        assert_eq!(hz.grade("1600"), Verdict::Correct);
        assert_eq!(hz.grade("1700"), Verdict::Incorrect);
        let ohms = Question::ohms("", 1000.0);
        assert_eq!(ohms.grade("1020"), Verdict::Correct);
        assert_eq!(ohms.grade("1100"), Verdict::Incorrect);
        let gain = Question::gain_db(-3.01);
        assert_eq!(gain.grade("-3"), Verdict::Correct);
        assert_eq!(gain.grade("-3.5"), Verdict::Incorrect);
        let phase = Question::phase_deg(45.0);
        assert_eq!(phase.grade("44.5"), Verdict::Correct);
        assert_eq!(phase.grade("50"), Verdict::Incorrect);
        assert_eq!(Question::phase_deg(0.06).grade("0"), Verdict::Correct);
        assert_eq!(Question::gain_db(-60.0).grade("-59.9"), Verdict::Correct);
    }

    #[test]
    fn color_code_answers_are_read_exactly() {
        let r = Question::exact_ohms("", 4465.0);
        assert_eq!(r.grade("4.465k"), Verdict::Correct);
        assert_eq!(r.grade("4.47k"), Verdict::Correct); // a rounded reading is fine
        assert_eq!(r.grade("4.5k"), Verdict::Incorrect);
        assert_eq!(r.grade("4700"), Verdict::Incorrect);
        let t = Question::percent("", 0.05);
        assert_eq!(t.grade("0.05"), Verdict::Correct);
        assert_eq!(t.grade("0.1"), Verdict::Incorrect);
        assert_eq!(t.grade("±0.05%"), Verdict::Invalid);
    }

    #[test]
    fn phase_wraps_around_the_circle() {
        let q = Question::phase_deg(-179.8);
        assert_eq!(q.grade("180"), Verdict::Correct);
        assert_eq!(q.grade("-180"), Verdict::Correct);
        assert_eq!(q.grade("179"), Verdict::Incorrect);
        let q = Question::phase_deg(179.9);
        assert_eq!(q.grade("-180"), Verdict::Correct);
        assert_eq!(q.grade("-90"), Verdict::Incorrect);
    }

    #[test]
    fn signed_answers_are_graded_by_size_not_sign_alone() {
        let q = Question::ohms("Xnet", -250.0);
        assert_eq!(q.grade("-250"), Verdict::Correct);
        assert_eq!(q.grade("-255"), Verdict::Correct);
        assert_eq!(q.grade("250"), Verdict::Incorrect);
    }

    #[test]
    fn si_formatting() {
        assert_eq!(si(4700.0, "Ω"), "4.7 kΩ");
        assert_eq!(si(100.0e-9, "F"), "100 nF");
        assert_eq!(si(470.0e-9, "F"), "470 nF");
        assert_eq!(si(2.2e-6, "F"), "2.2 µF");
        assert_eq!(si(1.0e-6, "F"), "1 µF");
        assert_eq!(si(82_000.0, "Ω"), "82 kΩ");
        assert_eq!(si(330.0, "Ω"), "330 Ω");
        assert_eq!(si(12.0, "V"), "12 V");
        assert_eq!(si(1591.549, "Hz"), "1.592 kHz");
        assert_eq!(si(4.7e-3, "H"), "4.7 mH");
        assert_eq!(si(2.2e9, "Ω"), "2.2 GΩ");
        assert_eq!(si(0.123456, "Ω"), "123.456 mΩ");
        assert_eq!(si(0.0, "Ω"), "0 Ω"); // zero has no prefix
    }

    #[test]
    fn same_seed_same_worksheet() {
        for (_, generate) in GENERATORS {
            let a = generate(&mut Rng::from_seed(7));
            let b = generate(&mut Rng::from_seed(7));
            let answers = |w: &Worksheet| w.questions.iter().map(|q| q.answer).collect::<Vec<_>>();
            assert_eq!(answers(&a), answers(&b));
        }
    }

    #[test]
    fn component_helpers_stay_in_their_ranges() {
        let mut rng = Rng::from_seed(5);
        for _ in 0..500 {
            let r = resistor(&mut rng, 1..=3);
            assert!((10.0..=8200.0).contains(&r), "{r}");
            let rw = winding_resistance(&mut rng, 10.0e-3);
            assert!((2.5..=7.5).contains(&rw), "{rw}");
            // Bigger coils have more resistance.
            assert!(winding_resistance(&mut rng, 1.0) > 20.0);
            let c = capacitor(&mut rng);
            assert!(COMMON_CAPS.iter().any(|(v, _)| *v == c));
            let l = inductor(&mut rng);
            assert!(COMMON_INDUCTORS.iter().any(|(v, _)| *v == l));
            assert!(rng.weighted_where(&COMMON_CAPS, |c| c >= 470e-9) >= 470e-9);
        }
    }
}
