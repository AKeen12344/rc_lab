//! Capacitive reactance page: Xc, the current it lets through, and the reactive power.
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
        FieldSpec::new("capacitance", "Capacitance", "Capacitance (µF)", || {
            CapacitorInput::default().capacitance_f
        })
        .scale(1.0e-6),
    ];
    const OUTPUTS: &'static [Fixed] = &[Fixed::Only];

    fn default_output() -> Fixed {
        Fixed::Only
    }

    fn schematic_file(_: Fixed) -> &'static str {
        "xc.json"
    }

    fn subtitle(_: Fixed) -> &'static str {
        "Capacitive reactance"
    }

    fn build(f: &Fields, _: Fixed) -> CapacitorInput {
        CapacitorInput {
            voltage_rms: f.get("voltage"),
            capacitance_f: f.get("capacitance"),
        }
    }

    fn validate(input: &CapacitorInput) -> Result<(), String> {
        input.validate()
    }

    fn operating_point(input: &CapacitorInput, hz: f64) -> Result<CapacitorOperatingPoint, String> {
        input.operating_point(hz)
    }

    fn model(input: CapacitorInput) -> Model {
        Model::Xc(input)
    }

    fn netlist(input: &CapacitorInput, plan: &Plan) -> String {
        netlist::xc(input, plan)
    }

    fn result_lines<'a, M: 'a>(
        op: CapacitorOperatingPoint,
        _: VoltageKind,
        lines: Column<'a, M>,
    ) -> Column<'a, M> {
        lines
            .push(
                text(format!(
                    "Xc: {:.4} Ω  ({})",
                    op.reactance_ohm,
                    si(op.reactance_ohm, "Ω")
                ))
                .size(12),
            )
            .push(text(format!("Z: 0 − j{:.4} Ω", op.reactance_ohm)).size(12))
            .push(text("Phase of Z: -90°: current leads voltage by 90°").size(12))
            .push(text(format!("Current: {} RMS", si(op.current_rms, "A"))).size(12))
            .push(
                text(format!(
                    "Reactive power: {}",
                    si(op.reactive_power_var, "var")
                ))
                .size(12),
            )
    }
}
