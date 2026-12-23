//! Inductive reactance page (with winding resistance): XL, |Z|, the phase and the power.
use super::calc_page::{Circuit, FieldSpec, Fields, Fixed};
use crate::model::reactance::{InductorInput, InductorOperatingPoint};
use crate::model::units::VoltageKind;
use crate::netlist::{self, Plan};
use crate::plot::Model;
use crate::practice::si;
use iced::widget::{text, Column};

pub struct XlPage;

const START_HZ: f64 = 1000.0;

impl Circuit for XlPage {
    type Input = InductorInput;
    type Op = InductorOperatingPoint;
    type Output = Fixed;

    const BREADCRUMB: &'static str = "RC FILTER LAB / CALCULATE / XL";
    const RESULTS_TITLE: &'static str = "REACTANCE";
    const RESULTS_HEIGHT: Option<f32> = None;
    const FIELDS: &'static [FieldSpec] = &[
        FieldSpec::frequency(|| START_HZ),
        FieldSpec::voltage("Voltage", || InductorInput::default().voltage_rms),
        FieldSpec::new("inductance", "Inductance", "Inductance (H)", || {
            InductorInput::default().inductance_h
        }),
        FieldSpec::new("winding", "Winding resistance", "Winding R (Ω)", || {
            InductorInput::default().winding_ohm
        }),
    ];
    const OUTPUTS: &'static [Fixed] = &[Fixed::Only];

    fn default_output() -> Fixed {
        Fixed::Only
    }

    fn part_keys(_: Fixed) -> &'static [(&'static str, &'static str)] {
        &[("R1", "winding")]
    }

    fn schematic_file(_: Fixed) -> &'static str {
        "xl.qsch"
    }

    fn subtitle(_: Fixed) -> &'static str {
        "Inductive reactance"
    }

    fn build(f: &Fields, _: Fixed) -> InductorInput {
        InductorInput {
            voltage_rms: f.get("voltage"),
            inductance_h: f.get("inductance"),
            winding_ohm: f.get("winding"),
        }
    }

    fn validate(input: &InductorInput) -> Result<(), String> {
        input.validate()
    }

    fn operating_point(input: &InductorInput, hz: f64) -> Result<InductorOperatingPoint, String> {
        input.operating_point(hz)
    }

    fn model(input: InductorInput) -> Option<Model> {
        Some(Model::Xl(input))
    }

    fn netlist(input: &InductorInput, plan: &Plan) -> String {
        netlist::xl(input, plan)
    }

    fn result_lines<'a, M: 'a>(
        op: InductorOperatingPoint,
        _: VoltageKind,
        lines: Column<'a, M>,
    ) -> Column<'a, M> {
        let q = match op.q_factor {
            Some(q) => format!("Q = XL / Rw: {q:.3}"),
            None => "Q = XL / Rw: ∞ (no winding resistance)".to_string(),
        };
        // Z as the plane's rectangular coordinates (R, X), then the same phasor in
        // polar form underneath. R is not carried in the operating point, but it is
        // exactly the adjacent side: R = |Z|·cos(∠Z).
        let r = op.impedance_ohm * op.phase_deg.to_radians().cos();
        lines
            .push(text(format!("XL: {}", si(op.reactance_ohm, "Ω"))).size(12))
            .push(
                text(format!(
                    "Z = {} + j{}",
                    si(r, "Ω"),
                    si(op.reactance_ohm, "Ω")
                ))
                .size(12),
            )
            .push(
                text(format!(
                    "  = {} ∠ {:.2}° (voltage leads current)",
                    si(op.impedance_ohm, "Ω"),
                    op.phase_deg
                ))
                .size(12),
            )
            .push(text(q).size(12))
            .push(text(format!("Current: {} RMS", si(op.current_rms, "A"))).size(12))
            .push(text(format!("Real power: {}", si(op.real_power_w, "W"))).size(12))
            .push(
                text(format!(
                    "Reactive power: {}",
                    si(op.reactive_power_var, "var")
                ))
                .size(12),
            )
    }
}
