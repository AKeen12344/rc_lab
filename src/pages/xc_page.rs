//! Capacitive reactance page (with ESR): Xc, |Z|, the phase and the power.
use super::calc_page::{Circuit, FieldSpec, Fields, Fixed};
use crate::model::reactance::{CapacitorInput, CapacitorOperatingPoint};
use crate::model::units::VoltageKind;
use crate::netlist::{self, Plan};
use crate::plot::Model;
use crate::practice::si;
use iced::widget::{text, Column};

pub struct XcPage;

const START_HZ: f64 = 1000.0;

impl Circuit for XcPage {
    type Input = CapacitorInput;
    type Op = CapacitorOperatingPoint;
    type Output = Fixed;

    const BREADCRUMB: &'static str = "RC FILTER LAB / CALCULATE / XC";
    const RESULTS_TITLE: &'static str = "REACTANCE";
    const RESULTS_HEIGHT: Option<f32> = None;
    const FIELDS: &'static [FieldSpec] = &[
        FieldSpec::frequency(|| START_HZ),
        FieldSpec::voltage("Voltage", || CapacitorInput::default().voltage_rms),
        FieldSpec::new("capacitance", "Capacitance", "Capacitance (F)", || {
            CapacitorInput::default().capacitance_f
        }),
        FieldSpec::new("esr", "ESR", "ESR (Ω)", || {
            CapacitorInput::default().esr_ohm
        }),
    ];
    const OUTPUTS: &'static [Fixed] = &[Fixed::Only];

    fn default_output() -> Fixed {
        Fixed::Only
    }

    fn part_keys(_: Fixed) -> &'static [(&'static str, &'static str)] {
        &[("R1", "esr")]
    }

    fn schematic_file(_: Fixed) -> &'static str {
        "xc.qsch"
    }

    fn subtitle(_: Fixed) -> &'static str {
        "Capacitive reactance"
    }

    fn build(f: &Fields, _: Fixed) -> CapacitorInput {
        CapacitorInput {
            voltage_rms: f.get("voltage"),
            capacitance_f: f.get("capacitance"),
            esr_ohm: f.get("esr"),
        }
    }

    fn validate(input: &CapacitorInput) -> Result<(), String> {
        input.validate()
    }

    fn operating_point(input: &CapacitorInput, hz: f64) -> Result<CapacitorOperatingPoint, String> {
        input.operating_point(hz)
    }

    fn model(input: CapacitorInput) -> Option<Model> {
        Some(Model::Xc(input))
    }

    fn netlist(input: &CapacitorInput, plan: &Plan) -> String {
        netlist::xc(input, plan)
    }

    fn result_lines<'a, M: 'a>(
        op: CapacitorOperatingPoint,
        _: VoltageKind,
        lines: Column<'a, M>,
    ) -> Column<'a, M> {
        // Z as the plane's rectangular coordinates (R, X), then the same phasor in
        // polar form underneath. R is not carried in the operating point, but it is
        // exactly the adjacent side: R = |Z|·cos(∠Z).
        let r = op.impedance_ohm * op.phase_deg.to_radians().cos();
        let q = match op.q_factor {
            Some(q) => format!("Q = Xc / ESR: {q:.3}"),
            None => "Q = Xc / ESR: ∞ (no series resistance)".to_string(),
        };
        lines
            .push(text(format!("Xc: {}", si(op.reactance_ohm, "Ω"))).size(12))
            .push(
                text(format!(
                    "Z = {} - j{}",
                    si(r, "Ω"),
                    si(op.reactance_ohm, "Ω")
                ))
                .size(12),
            )
            .push(
                text(format!(
                    "  = {} ∠ {:.2}° (current leads voltage)",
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
