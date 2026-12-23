//! First-order RL filter page (with optional inductor winding resistance).
use super::calc_page::{Circuit, FieldSpec, Fields};
use crate::model::rl::{RlInput, RlOperatingPoint, RlOutput};
use crate::model::units::VoltageKind;
use crate::netlist::{self, Plan};
use crate::plot::Model;
use crate::practice::si;
use crate::ui::push_vout_lines;
use iced::widget::{text, Column};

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
        FieldSpec::new("inductance", "Inductance", "Inductance (H)", || {
            RlInput::default().inductance_h
        }),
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
            RlOutput::LowPass => "rl_lowpass.qsch",
            RlOutput::HighPass => "rl_highpass.qsch",
        }
    }

    fn subtitle(output: RlOutput) -> &'static str {
        output.subtitle()
    }

    // In the low-pass drawing R1 is the winding and R2 the load.
    fn part_keys(output: RlOutput) -> &'static [(&'static str, &'static str)] {
        match output {
            RlOutput::LowPass => &[("R1", "winding"), ("R2", "resistance")],
            RlOutput::HighPass => &[],
        }
    }

    fn drawing_gap(input: &RlInput) -> Option<&'static str> {
        (input.output == RlOutput::HighPass && input.winding_ohm > 0.0)
            .then_some("the drawing does not show the winding resistance")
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

    fn model(input: RlInput) -> Option<Model> {
        Some(Model::Rl(input))
    }

    fn netlist(input: &RlInput, plan: &Plan) -> String {
        netlist::rl(input, plan)
    }

    fn result_lines<'a, M: 'a>(
        op: RlOperatingPoint,
        kind: VoltageKind,
        lines: Column<'a, M>,
    ) -> Column<'a, M> {
        let mut lines = lines.push(text(format!("Pole fp: {}", si(op.pole_hz, "Hz"))).size(12));
        if let Some(fz) = op.zero_hz {
            lines = lines.push(text(format!("Zero fz: {}", si(fz, "Hz"))).size(12));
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
