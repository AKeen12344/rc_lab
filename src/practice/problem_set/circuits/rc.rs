//! RC problems in a set.
use super::super::matching::Given;
use super::super::parse::{check, Fields, C, FILTER, FREQ, R, VIN};
use super::SetProblem;
use crate::model::rc::{FilterInput, RcOutput};
use crate::practice::{rc_problem, Rng, Span, Worksheet};

impl SetProblem for rc_problem::Setup {
    const NAME: &'static str = "RC";
    const ALIASES: &'static [&'static str] = &["rc"];

    fn random(rng: &mut Rng) -> Self {
        rc_problem::setup(rng)
    }

    fn parse(f: &mut Fields) -> Option<Self> {
        const LP: (&[&str], bool) = (&["lowpass", "lp", "lpf"], true);
        const HP: (&[&str], bool) = (&["highpass", "hp", "hpf"], false);
        let low = f.choice("Filter", FILTER, &[LP, HP]);
        let (r, c) = (f.number("R", R, "Ω"), f.number("C", C, "F"));
        let (v, hz) = (
            f.number("Vin (RMS)", VIN, "V"),
            f.number("Frequency", FREQ, "Hz"),
        );
        let span = f.span();
        let input = FilterInput::new(
            v?,
            r?,
            c?,
            if low? {
                RcOutput::LowPass
            } else {
                RcOutput::HighPass
            },
        );
        let hz = hz?;
        check(f, input.validate(), hz, || input.cutoff_hz())?;
        Some(Self {
            input,
            frequency_hz: hz,
            span,
        })
    }

    fn givens(&self) -> Vec<Given> {
        let hz = |f: f64| Given::quantity("Frequency", f, "Hz");
        let grid = |span: Span| Given::text("Grid", span.label());
        vec![
            Given::text(
                "Filter",
                if self.input.output == RcOutput::LowPass {
                    "Low-pass"
                } else {
                    "High-pass"
                },
            ),
            Given::quantity("R", self.input.resistance_ohm(), "Ω"),
            Given::quantity("C", self.input.capacitance_f(), "F"),
            Given::quantity("Vin (RMS)", self.input.voltage_rms(), "V"),
            hz(self.frequency_hz),
            grid(self.span),
        ]
    }

    fn worksheet(&self) -> Option<Worksheet> {
        Some(rc_problem::sheet(self))
    }
}
