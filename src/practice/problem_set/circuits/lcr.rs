//! LCR problems in a set.
use super::super::matching::Given;
use super::super::parse::{check, Fields, C, FILTER, FREQ, L, R, RW, VIN};
use super::SetProblem;
use crate::model::lcr::{LcrInput, LcrOutput};
use crate::practice::{lcr_problem, Rng, Span, Worksheet};

impl SetProblem for lcr_problem::Setup {
    const NAME: &'static str = "LCR";
    const ALIASES: &'static [&'static str] = &["lcr", "rlc"];

    fn random(rng: &mut Rng) -> Self {
        lcr_problem::setup(rng)
    }

    fn parse(f: &mut Fields) -> Option<Self> {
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
        let output = out?;
        let input = LcrInput::new(v?, r?, l?, rw?, c?, output);
        let hz = hz?;
        check(f, input.validate(), hz, || input.resonant_hz())?;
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
            Given::text("Filter", lcr_filter_name(self.input.output)),
            Given::quantity("R", self.input.resistance_ohm(), "Ω"),
            Given::quantity("L", self.input.inductance_h(), "H"),
            Given::quantity("Rw", self.input.winding_ohm(), "Ω"),
            Given::quantity("C", self.input.capacitance_f(), "F"),
            Given::quantity("Vin (RMS)", self.input.voltage_rms(), "V"),
            hz(self.frequency_hz),
            grid(self.span),
        ]
    }

    fn worksheet(&self) -> Option<Worksheet> {
        Some(lcr_problem::sheet(self))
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
