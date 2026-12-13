//! First-order RC filter page.
use super::calc_page::{Circuit, FieldSpec, Fields};
use crate::model::rc::{FilterInput, OperatingPoint, RcOutput};
use crate::model::units::VoltageKind;
use crate::netlist::{self, Plan};
use crate::plot::Model;
use crate::practice::si;
use crate::ui::push_vout_lines;
use iced::widget::{text, Column};

pub struct RcPage;

/// The model has no operating frequency of its own, so the page picks a starting one.
const START_HZ: f64 = 1000.0;

impl Circuit for RcPage {
    type Input = FilterInput;
    type Op = OperatingPoint;
    type Output = RcOutput;

    const BREADCRUMB: &'static str = "RC FILTER LAB / CALCULATE / RC";
    const RESULTS_HEIGHT: Option<f32> = Some(190.0);
    const FIELDS: &'static [FieldSpec] = &[
        FieldSpec::frequency(|| START_HZ),
        FieldSpec::voltage("Voltage", || FilterInput::default().voltage_rms),
        FieldSpec::new("resistance", "Resistance", "Resistance (Ω)", || {
            FilterInput::default().resistance_ohm
        }),
        FieldSpec::new("capacitance", "Capacitance", "Capacitance (F)", || {
            FilterInput::default().capacitance_f
        }),
    ];
    const OUTPUTS: &'static [RcOutput] = &RcOutput::ALL;

    fn default_output() -> RcOutput {
        FilterInput::default().output
    }

    fn schematic_file(output: RcOutput) -> &'static str {
        match output {
            RcOutput::HighPass => "rc_highpass.json",
            RcOutput::LowPass => "rc_lowpass.json",
        }
    }

    fn subtitle(output: RcOutput) -> &'static str {
        output.subtitle()
    }

    fn build(f: &Fields, output: RcOutput) -> FilterInput {
        FilterInput {
            voltage_rms: f.get("voltage"),
            resistance_ohm: f.get("resistance"),
            capacitance_f: f.get("capacitance"),
            output,
        }
    }

    fn validate(input: &FilterInput) -> Result<(), String> {
        input.validate()
    }

    fn operating_point(input: &FilterInput, hz: f64) -> Result<OperatingPoint, String> {
        input.operating_point(hz)
    }

    fn model(input: FilterInput) -> Option<Model> {
        Some(Model::Rc(input))
    }

    fn netlist(input: &FilterInput, plan: &Plan) -> String {
        netlist::rc(input, plan)
    }

    fn result_lines<'a, M: 'a>(
        op: OperatingPoint,
        kind: VoltageKind,
        lines: Column<'a, M>,
    ) -> Column<'a, M> {
        let lines = lines
            .push(text(format!("Cutoff: {}", si(op.cutoff_hz, "Hz"))).size(12))
            .push(text(format!("Gain: {:.4} (Vout/Vin)", op.gain_linear)).size(12))
            .push(text(format!("Gain: {:.3} dB", op.gain_db)).size(12))
            .push(text(format!("Phase: {:.2}°", op.phase_deg)).size(12));
        push_vout_lines(lines, op.output_voltage_rms, kind)
    }
}
