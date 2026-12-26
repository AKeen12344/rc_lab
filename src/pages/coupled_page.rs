//! AC-coupled, DC-biased resistor network page.
use super::calc_page::{Circuit, FieldSpec, Fields, Fixed};
use crate::drawings;
use crate::model::coupled::{reference, CoupledInput, CoupledOperatingPoint};
use crate::model::units::si;
use crate::model::units::VoltageKind;
use crate::netlist::{self, Plan};
use crate::plot::Model;
use crate::ui::push_vout_lines;
use iced::widget::{text, Column, Space};

pub struct CoupledPage;

const AC: &str = "AC SIGNAL";
const DC: &str = "DC BIAS";

impl Circuit for CoupledPage {
    type Input = CoupledInput;
    type Op = CoupledOperatingPoint;
    type Output = Fixed;

    const BREADCRUMB: &'static str = "RC FILTER LAB / CALCULATE / AC+DC";
    const RESULTS_TITLE: &'static str = "DC LEVELS";
    const RESULTS_HEIGHT: Option<f32> = None;
    // Every default comes from the reference circuit in `coupled.rs`.
    const FIELDS: &'static [FieldSpec] = &[
        FieldSpec::frequency(|| reference::FREQUENCY_HZ).group(AC),
        FieldSpec::voltage("AC voltage", || CoupledInput::default().ac_rms()).group(AC),
        FieldSpec::new("r1", "R1", "R1 source (Ω)", || {
            CoupledInput::default().r1_ohm()
        })
        .group(AC),
        FieldSpec::new("c1", "C1", "C1 coupling (F)", || {
            CoupledInput::default().c1_f()
        })
        .group(AC),
        FieldSpec::new("r2", "R2", "R2 series (Ω)", || {
            CoupledInput::default().r2_ohm()
        })
        .group(AC),
        FieldSpec::new("vdc", "DC supply", "V2 supply (V)", || {
            CoupledInput::default().vdc()
        })
        .no_curve() // shifts the DC level only; the AC response is unchanged
        .group(DC),
        FieldSpec::new("r5", "R5", "R5 to V2 (Ω)", || {
            CoupledInput::default().r5_ohm()
        })
        .group(DC),
        FieldSpec::new("r3", "R3", "R3 to C2 (Ω, 0 = C2 on Vout)", || {
            CoupledInput::default().r3_ohm()
        })
        .group(DC),
        FieldSpec::new("r4", "R4", "R4 (C2 to GND) (Ω)", || {
            CoupledInput::default().r4_ohm()
        })
        .group(DC),
        FieldSpec::new("c2", "C2", "C2 shunt (F)", || {
            CoupledInput::default().c2_f()
        })
        .group(DC),
    ];
    const OUTPUTS: &'static [Fixed] = &[Fixed::Only];

    fn default_output() -> Fixed {
        Fixed::Only
    }

    // The drawing numbers the three resistors below the output differently from the fields.
    fn part_keys(_: Fixed) -> &'static [(&'static str, &'static str)] {
        drawings::coupled::part_keys()
    }

    fn schematic_file(_: Fixed) -> &'static str {
        drawings::coupled::schematic_file()
    }

    fn subtitle(_: Fixed) -> &'static str {
        drawings::coupled::subtitle()
    }

    fn build(f: &Fields, _: Fixed) -> CoupledInput {
        CoupledInput::new(
            f.get("vdc"),
            [
                f.get("r1"),
                f.get("r2"),
                f.get("r3"),
                f.get("r4"),
                f.get("r5"),
            ],
            [f.get("c1"), f.get("c2")],
            f.get("voltage"),
        )
    }

    fn validate(input: &CoupledInput) -> Result<(), String> {
        input.validate()
    }

    fn operating_point(input: &CoupledInput, hz: f64) -> Result<CoupledOperatingPoint, String> {
        input.operating_point(hz)
    }

    fn model(input: CoupledInput) -> Option<Model> {
        Some(Model::Coupled(input))
    }

    fn netlist(input: &CoupledInput, plan: &Plan) -> String {
        netlist::coupled(input, plan)
    }

    fn result_lines<'a, M: 'a>(
        op: CoupledOperatingPoint,
        kind: VoltageKind,
        lines: Column<'a, M>,
    ) -> Column<'a, M> {
        let lines = lines
            .push(text(format!("Vout DC: {}", si(op.vout_dc, "V"))).size(12))
            .push(text(format!("R5 current: {}", si(op.r5_current_a, "A"))).size(12))
            .push(text(format!("C1 holds {} DC (+ toward R2)", si(op.c1_dc_v, "V"))).size(12))
            .push(Space::new().height(6))
            .push(text("AC RESPONSE").size(13))
            .push(text(format!("Rp = R5 ∥ (R3+R4): {}", si(op.rp_ohm, "Ω"))).size(12))
            .push(
                text(format!(
                    "Passband gain: {:.3} ({:.2} dB)",
                    op.passband_gain, op.passband_gain_db
                ))
                .size(12),
            )
            .push(
                text(format!(
                    "High-pass corner (C1): {}",
                    si(op.high_pass_hz, "Hz")
                ))
                .size(12),
            )
            .push(
                text(format!(
                    "Low-pass corner (C2): {}",
                    si(op.low_pass_hz, "Hz")
                ))
                .size(12),
            )
            .push(text(format!("C2 holds {} DC", si(op.c2_dc_v, "V"))).size(12))
            .push(match (op.zero_hz, op.shelf_gain_db) {
                (Some(z), Some(g)) => text(format!(
                    "C2 on the R3/R4 junction: zero at {}, then levels off at {g:.2} dB",
                    si(z, "Hz")
                ))
                .size(12),
                _ => text("R3 = 0: C2 is straight from Vout to ground").size(12),
            })
            .push(
                text(format!(
                    "fMid (√(fHP·fLP)): {}",
                    si((op.high_pass_hz * op.low_pass_hz).sqrt(), "Hz")
                ))
                .size(12),
            )
            .push(Space::new().height(6))
            .push(text("AT OPERATING FREQUENCY").size(13))
            .push(text(format!("Gain: {:.3} dB", op.gain_db)).size(12))
            .push(text(format!("Phase: {:.2}°", op.phase_deg)).size(12))
            .push(text("Vout AC component:").size(12));
        push_vout_lines(lines, op.vout_ac_rms, kind)
            .push(
                text(format!(
                    "Vout total: {} DC ± {} pk",
                    si(op.vout_dc, "V"),
                    si(op.vout_ac_peak, "V")
                ))
                .size(12),
            )
            .push(
                text(format!(
                    "Swing: {} to {}",
                    si(op.vout_min, "V"),
                    si(op.vout_max, "V")
                ))
                .size(11),
            )
            .push(
                text(format!(
                    "Source current: {} RMS",
                    si(op.source_current_rms, "A")
                ))
                .size(11),
            )
    }
}
