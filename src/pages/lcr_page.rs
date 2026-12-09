//! Series LCR filter page.
use super::calc_page::{CalcMsg, CalcState, Circuit, FieldSpec, Fields};
use crate::model::lcr::{LcrInput, LcrOperatingPoint, LcrOutput};
use crate::model::units::VoltageKind;
use crate::netlist::{self, Plan};
use crate::plot::Model;
use crate::ui::push_vout_lines;
use crate::Message;
use iced::widget::{text, Column};

pub type State = CalcState<LcrPage>;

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
        FieldSpec::new("inductance", "Inductance", "Inductance (mH)", || {
            LcrInput::default().inductance_h
        })
        .scale(1.0e-3),
        FieldSpec::new("winding", "Winding resistance", "Winding R (Ω)", || {
            LcrInput::default().winding_ohm
        }),
        FieldSpec::new("capacitance", "Capacitance", "Capacitance (µF)", || {
            LcrInput::default().capacitance_f
        })
        .scale(1.0e-6),
    ];
    const OUTPUTS: &'static [LcrOutput] = &LcrOutput::ALL;

    fn default_output() -> LcrOutput {
        LcrInput::default().output
    }

    fn schematic_file(output: LcrOutput) -> &'static str {
        match output {
            LcrOutput::BandPass => "lcr_bandpass.json",
            LcrOutput::LowPass => "lcr_lowpass.json",
            LcrOutput::HighPass => "lcr_highpass.json",
            LcrOutput::BandStop => "lcr_bandstop.json",
        }
    }

    fn subtitle(_: LcrOutput) -> &'static str {
        "Series LCR filter"
    }

    fn wrap(msg: CalcMsg<LcrOutput>) -> Message {
        Message::Lcr(msg)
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

    fn model(input: LcrInput) -> Model {
        Model::Lcr(input)
    }

    fn netlist(input: &LcrInput, plan: &Plan) -> String {
        netlist::lcr(input, plan)
    }

    fn result_lines<'a>(
        op: LcrOperatingPoint,
        kind: VoltageKind,
        lines: Column<'a, Message>,
    ) -> Column<'a, Message> {
        let lines = lines
            .push(text(format!("Resonance f0: {:.3} Hz", op.resonant_hz)).size(12))
            .push(text(format!("Q factor: {:.3}", op.q_factor)).size(12))
            .push(text(format!("Bandwidth: {:.3} Hz", op.bandwidth_hz)).size(12))
            .push(text(format!("Gain: {:.3} dB", op.gain_db)).size(12))
            .push(text(format!("Phase: {:.2}°", op.phase_deg)).size(12));
        push_vout_lines(lines, op.output_voltage_rms, kind)
    }
}
