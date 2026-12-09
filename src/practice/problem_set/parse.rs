//! Reading one problem's givens out of its rows, per circuit.
use super::matching::{norm_choice, pretty, quantity};
use super::{Circuit, Problem};
use crate::model::colorcode::{encode, BandColor, Bands};
use crate::model::coupled::CoupledInput;
use crate::model::lcr::{LcrInput, LcrOutput};
use crate::model::rc::{FilterInput, RcOutput};
use crate::model::rl::{RlInput, RlOutput};
use crate::practice::{
    color_problem, coupled_problem, lcr_problem, rc_problem, rl_problem, si, Span,
};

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
                    "{label}: {:?} is not recognised (use {}).",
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

pub(super) fn parse_problem(kind: Circuit, f: &mut Fields) -> Option<Problem> {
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
                "These values put the circuit at {}, too far out to practise on.",
                si(reference, "Hz")
            ),
        );
        return None;
    }
    Some(())
}

pub(super) fn parse_color_problem(f: &mut Fields) -> Option<Problem> {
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
