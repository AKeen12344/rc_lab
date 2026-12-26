//! AC+DC problems in a set.
use super::super::matching::Given;
use super::super::parse::{check, Fields, FREQ, VIN};
use super::SetProblem;
use crate::model::coupled::CoupledInput;
use crate::practice::{coupled_problem, Rng, Span, Worksheet};

impl SetProblem for coupled_problem::Setup {
    const NAME: &'static str = "AC+DC";
    const ALIASES: &'static [&'static str] = &["acdc", "coupled", "acdcbias"];

    fn random(rng: &mut Rng) -> Self {
        coupled_problem::setup(rng)
    }

    fn parse(f: &mut Fields) -> Option<Self> {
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
        let input = CoupledInput::new(vdc?, [r1?, r2?, r3?, r4?, r5?], [c1?, c2?], ac?);
        let hz = hz?;
        check(f, input.validate(), hz, || {
            (input.high_pass_hz() * input.low_pass_hz()).sqrt()
        })?;
        Some(Self {
            input,
            frequency_hz: hz,
            span,
        })
    }

    fn givens(&self) -> Vec<Given> {
        let hz = |f: f64| Given::quantity("Frequency", f, "Hz");
        let grid = |span: Span| Given::text("Grid", span.label());
        let i = &self.input;
        vec![
            Given::quantity("V2 (DC)", i.vdc(), "V"),
            Given::quantity("Vin (RMS)", i.ac_rms(), "V"),
            Given::quantity("R1", i.r1_ohm(), "Ω"),
            Given::quantity("R2", i.r2_ohm(), "Ω"),
            Given::quantity("R3", i.r3_ohm(), "Ω"),
            Given::quantity("R4", i.r4_ohm(), "Ω"),
            Given::quantity("R5", i.r5_ohm(), "Ω"),
            Given::quantity("C1", i.c1_f(), "F"),
            Given::quantity("C2", i.c2_f(), "F"),
            hz(self.frequency_hz),
            grid(self.span),
        ]
    }

    fn worksheet(&self) -> Option<Worksheet> {
        Some(coupled_problem::sheet(self))
    }
}
