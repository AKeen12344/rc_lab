//! Reading one problem's givens out of its rows: what every circuit shares.
use super::matching::{norm_choice, pretty, quantity};
use crate::model::units::si;
use crate::practice::Span;

pub(super) struct FieldRow {
    pub(super) line: usize,
    pub(super) item: String,
    pub(super) shown: String,
    pub(super) value: String,
    pub(super) unit: String,
    pub(super) used: bool,
}

pub(super) struct Fields {
    pub(super) first_line: usize,
    pub(super) rows: Vec<FieldRow>,
    pub(super) errors: Vec<(usize, String)>,
    pub(super) warnings: Vec<(usize, String)>,
}

impl Fields {
    pub(super) fn new(first_line: usize) -> Self {
        Self {
            first_line,
            rows: Vec::new(),
            errors: Vec::new(),
            warnings: Vec::new(),
        }
    }

    pub(super) fn error(&mut self, line: usize, m: String) {
        self.errors.push((line, m));
    }

    /// The first unused given called one of `names`, marked as used.
    pub(super) fn find(&mut self, label: &str, names: &[&str]) -> Option<usize> {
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

    pub(super) fn number(&mut self, label: &str, names: &[&str], symbol: &str) -> Option<f64> {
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

    pub(super) fn choice<T: Copy>(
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
                    "{label}: {:?} is not recognized (use {}).",
                    self.rows[i].value,
                    allowed.join(", ")
                ),
            );
        }
        found
    }

    /// Octaves or decades. Optional: a file that leaves it out gets octaves.
    pub(super) fn span(&mut self) -> Span {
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

pub(super) const R: &[&str] = &["r", "resistance", "resistor"];
pub(super) const L: &[&str] = &["l", "inductance", "inductor"];
pub(super) const C: &[&str] = &["c", "capacitance", "capacitor"];
pub(super) const RW: &[&str] = &["rw", "winding", "windingresistance", "rwwinding"];
pub(super) const VIN: &[&str] = &[
    "vin",
    "vinrms",
    "voltage",
    "vrms",
    "vac",
    "vacrms",
    "ac",
    "acvoltage",
];
pub(super) const FREQ: &[&str] = &["frequency", "f", "freq"];
pub(super) const FILTER: &[&str] = &["filter", "type", "output", "response"];

/// The model's own rules, plus a positive frequency, reported against the problem.
/// The reference frequency (cutoff, pole, f0 or fMid) is worked out only once the inputs are
/// valid, and must leave room for the grid: it reaches 1000 times either way.
pub(super) fn check(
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
                "These values put the circuit at {}, too far out to practice on.",
                si(reference, "Hz")
            ),
        );
        return None;
    }
    Some(())
}
