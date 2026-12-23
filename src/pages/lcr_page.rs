//! Series LCR filter page.
use super::calc_page::{Circuit, FieldSpec, Fields};
use crate::model::lcr::{LcrInput, LcrOperatingPoint, LcrOutput};
use crate::model::units::VoltageKind;
use crate::netlist::{self, Plan};
use crate::plot::Model;
use crate::practice::si;
use crate::ui::push_vout_lines;
use iced::widget::{text, Column};

pub struct LcrPage;

const START_HZ: f64 = 500.0;

impl Circuit for LcrPage {
    type Input = LcrInput;
    type Op = LcrOperatingPoint;
    type Output = LcrOutput;

    const BREADCRUMB: &'static str = "RC FILTER LAB / CALCULATE / LCR";
    const RESULTS_HEIGHT: Option<f32> = Some(235.0);
    const FIELDS: &'static [FieldSpec] = &[
        FieldSpec::frequency(|| START_HZ),
        FieldSpec::voltage("Voltage", || LcrInput::default().voltage_rms),
        FieldSpec::new("resistance", "Resistance", "Resistance (Ω)", || {
            LcrInput::default().resistance_ohm
        }),
        FieldSpec::new("inductance", "Inductance", "Inductance (H)", || {
            LcrInput::default().inductance_h
        }),
        FieldSpec::new("winding", "Winding resistance", "Winding R (Ω)", || {
            LcrInput::default().winding_ohm
        }),
        FieldSpec::new("capacitance", "Capacitance", "Capacitance (F)", || {
            LcrInput::default().capacitance_f
        }),
    ];
    const OUTPUTS: &'static [LcrOutput] = &LcrOutput::ALL;

    fn default_output() -> LcrOutput {
        LcrInput::default().output
    }

    // Each drawing has two resistors, the load R and the winding, numbered its own way.
    fn part_keys(output: LcrOutput) -> &'static [(&'static str, &'static str)] {
        match output {
            LcrOutput::BandPass => &[("R1", "winding"), ("R2", "resistance")],
            LcrOutput::LowPass => &[("R1", "resistance"), ("R2", "winding")],
            LcrOutput::HighPass | LcrOutput::BandStop => &[("R1", "winding"), ("R2", "resistance")],
        }
    }

    fn schematic_file(output: LcrOutput) -> &'static str {
        match output {
            LcrOutput::BandPass => "lcr_bandpass.qsch",
            LcrOutput::LowPass => "lcr_lowpass.qsch",
            LcrOutput::HighPass => "lcr_highpass.qsch",
            LcrOutput::BandStop => "lcr_bandstop.qsch",
        }
    }

    fn subtitle(_: LcrOutput) -> &'static str {
        "Series LCR filter"
    }

    fn build(f: &Fields, output: LcrOutput) -> LcrInput {
        LcrInput {
            voltage_rms: f.get("voltage"),
            resistance_ohm: f.get("resistance"),
            winding_ohm: f.get("winding"),
            inductance_h: f.get("inductance"),
            capacitance_f: f.get("capacitance"),
            output,
        }
    }

    fn validate(input: &LcrInput) -> Result<(), String> {
        input.validate()
    }

    fn operating_point(input: &LcrInput, hz: f64) -> Result<LcrOperatingPoint, String> {
        input.operating_point(hz)
    }

    fn model(input: LcrInput) -> Option<Model> {
        Some(Model::Lcr(input))
    }

    fn netlist(input: &LcrInput, plan: &Plan) -> String {
        netlist::lcr(input, plan)
    }

    fn result_lines<'a, M: 'a>(
        op: LcrOperatingPoint,
        kind: VoltageKind,
        lines: Column<'a, M>,
    ) -> Column<'a, M> {
        let lines = lines
            .push(text(format!("Resonance f0: {}", si(op.resonant_hz, "Hz"))).size(12))
            .push(text(format!("Q factor: {:.3}", op.q_factor)).size(12))
            .push(text(format!("Bandwidth: {}", si(op.bandwidth_hz, "Hz"))).size(12))
            .push(text(format!("Gain: {:.3} dB", op.gain_db)).size(12))
            .push(text(format!("Phase: {:.2}°", op.phase_deg)).size(12));
        push_vout_lines(lines, op.output_voltage_rms, kind)
    }
}
