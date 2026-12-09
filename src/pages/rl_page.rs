//! First-order RL filter page (with optional inductor winding resistance).
use super::calc_page::{CalcMsg, CalcState, Circuit, FieldSpec, Fields};
use crate::model::rl::{RlInput, RlOperatingPoint, RlOutput};
use crate::model::units::VoltageKind;
use crate::netlist::{self, Plan};
use crate::plot::Model;
use crate::ui::push_vout_lines;
use crate::Message;
use iced::widget::{text, Column};

pub type State = CalcState<RlPage>;

pub struct RlPage;

const START_HZ: f64 = 1000.0;

impl Circuit for RlPage {
    type Input = RlInput;
    type Op = RlOperatingPoint;
    type Output = RlOutput;

    const BREADCRUMB: &'static str = "RC FILTER LAB / CALCULATE / RL";
    const RESULTS_HEIGHT: Option<f32> = Some(235.0);
    const FIELDS: &'static [FieldSpec] = &[
        FieldSpec::frequency(|| START_HZ),
        FieldSpec::voltage("Voltage", || RlInput::default().voltage_rms),
        FieldSpec::new("resistance", "Resistance", "Resistance (Ω)", || {
            RlInput::default().resistance_ohm
        }),
        FieldSpec::new("inductance", "Inductance", "Inductance (mH)", || {
            RlInput::default().inductance_h
        })
        .scale(1.0e-3),
        FieldSpec::new("winding", "Winding resistance", "Winding R (Ω)", || {
            RlInput::default().winding_ohm
        }),
    ];
    const OUTPUTS: &'static [RlOutput] = &RlOutput::ALL;

    fn default_output() -> RlOutput {
        RlInput::default().output
    }

    fn schematic_file(output: RlOutput) -> &'static str {
        match output {
            RlOutput::LowPass => "rl_lowpass.json",
            RlOutput::HighPass => "rl_highpass.json",
        }
    }

    fn subtitle(output: RlOutput) -> &'static str {
        output.subtitle()
    }

    fn wrap(msg: CalcMsg<RlOutput>) -> Message {
        Message::Rl(msg)
    }

    fn build(f: &Fields, output: RlOutput) -> RlInput {
        RlInput {
            voltage_rms: f.get("voltage"),
            resistance_ohm: f.get("resistance"),
            inductance_h: f.get("inductance"),
            winding_ohm: f.get("winding"),
            output,
        }
    }

    fn validate(input: &RlInput) -> Result<(), String> {
        input.validate()
    }

    fn operating_point(input: &RlInput, hz: f64) -> Result<RlOperatingPoint, String> {
        input.operating_point(hz)
    }

    fn model(input: RlInput) -> Model {
        Model::Rl(input)
    }

    fn netlist(input: &RlInput, plan: &Plan) -> String {
        netlist::rl(input, plan)
    }

    fn result_lines<'a>(
        op: RlOperatingPoint,
        kind: VoltageKind,
        lines: Column<'a, Message>,
    ) -> Column<'a, Message> {
        let mut lines = lines.push(text(format!("Pole fp: {:.3} Hz", op.pole_hz)).size(12));
        if let Some(fz) = op.zero_hz {
            lines = lines.push(text(format!("Zero fz: {:.3} Hz", fz)).size(12));
        }
        let dc = match op.dc_gain_db {
            Some(g) => format!("DC gain: {g:.2} dB"),
            None => "DC gain: -inf dB (0)".to_string(),
        };
        let lines = lines
            .push(text(dc).size(12))
            .push(text(format!("Gain: {:.3} dB", op.gain_db)).size(12))
            .push(text(format!("Phase: {:.2}°", op.phase_deg)).size(12));
        push_vout_lines(lines, op.output_voltage_rms, kind)
    }
}
