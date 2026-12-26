//! RL problems in a set.
use super::super::matching::Given;
use super::super::parse::{check, Fields, FILTER, FREQ, L, R, RW, VIN};
use super::SetProblem;
use crate::model::rl::{RlInput, RlOutput};
use crate::practice::{rl_problem, Rng, Span, Worksheet};

impl SetProblem for rl_problem::Setup {
    const NAME: &'static str = "RL";
    const ALIASES: &'static [&'static str] = &["rl"];

    fn random(rng: &mut Rng) -> Self {
        rl_problem::setup(rng)
    }

    fn parse(f: &mut Fields) -> Option<Self> {
        const LP: (&[&str], bool) = (&["lowpass", "lp", "lpf"], true);
        const HP: (&[&str], bool) = (&["highpass", "hp", "hpf"], false);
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
        let output = if low? {
            RlOutput::LowPass
        } else {
            RlOutput::HighPass
        };
        let input = RlInput::new(v?, r?, l?, rw?, output);
        let hz = hz?;
        check(f, input.validate(), hz, || input.pole_hz())?;
        if input.dc_gain_db().is_none() {
            let at = f.first_line;
            f.error(at, "Rw must be greater than zero, and not tiny next to R (the questions ask for the DC gain).".into());
            return None;
        }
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
                if self.input.output == RlOutput::LowPass {
                    "Low-pass"
                } else {
                    "High-pass"
                },
            ),
            Given::quantity("R", self.input.resistance_ohm(), "Ω"),
            Given::quantity("L", self.input.inductance_h(), "H"),
            Given::quantity("Rw", self.input.winding_ohm(), "Ω"),
            Given::quantity("Vin (RMS)", self.input.voltage_rms(), "V"),
            hz(self.frequency_hz),
            grid(self.span),
        ]
    }

    fn worksheet(&self) -> Option<Worksheet> {
        Some(rl_problem::sheet(self))
    }
}
