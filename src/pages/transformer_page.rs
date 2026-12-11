//! Centre-tapped transformer page: the primary voltage, the whole-winding turns ratio and
//! the load on each half give the secondary voltages, the currents, the VA and what the
//! load reflects back to the primary.
//!
//! An ideal transformer has no frequency behaviour, so the plot is the reflected load as a
//! flat |Z| line; the frequency field exists for the QSPICE analysis and the picker.
use super::calc_page::{Circuit, FieldSpec, Fields, Fixed};
use crate::model::transformer::TransformerInput;
use crate::model::units::VoltageKind;
use crate::netlist::{self, Plan};
use crate::plot::Model;
use crate::practice::si;
use iced::widget::{text, Column};

pub struct TransformerPage;

const START_HZ: f64 = 1000.0;

impl Circuit for TransformerPage {
    type Input = TransformerInput;
    type Op = crate::model::transformer::TransformerOperatingPoint;
    type Output = Fixed;

    const BREADCRUMB: &'static str = "RC FILTER LAB / CALCULATE / XFMR";
    const RESULTS_TITLE: &'static str = "SECONDARY";
    const RESULTS_HEIGHT: Option<f32> = None;
    const FIELDS: &'static [FieldSpec] = &[
        FieldSpec::frequency(|| START_HZ),
        FieldSpec::voltage("Primary voltage", || TransformerInput::default().primary_rms),
        // Both move the flat |Z| line, so both count as curve fields.
        FieldSpec::new("ratio", "Turns ratio", "Turns ratio Np:Ns", || {
            TransformerInput::default().ratio
        }),
        FieldSpec::new("load", "Load per half", "Load per half (Ω)", || {
            TransformerInput::default().load_ohm
        }),
        FieldSpec::new("load_full", "Load full", "Load full (Ω)", || {
            TransformerInput::default().load_full_ohm
        }),
    ];
    const OUTPUTS: &'static [Fixed] = &[Fixed::Only];

    fn default_output() -> Fixed {
        Fixed::Only
    }

    fn schematic_file(_: Fixed) -> &'static str {
        "transformer.json"
    }

    fn subtitle(_: Fixed) -> &'static str {
        "Centre-tapped transformer"
    }

    fn build(f: &Fields, _: Fixed) -> TransformerInput {
        TransformerInput {
            primary_rms: f.get("voltage"),
            ratio: f.get("ratio"),
            load_ohm: f.get("load"),
            load_full_ohm: f.get("load_full"),
        }
    }

    fn validate(input: &TransformerInput) -> Result<(), String> {
        input.validate()
    }

    fn operating_point(
        input: &TransformerInput,
        hz: f64,
    ) -> Result<crate::model::transformer::TransformerOperatingPoint, String> {
        input.operating_point(hz)
    }

    fn model(input: TransformerInput) -> Model {
        Model::Transformer(input)
    }

    fn netlist(input: &TransformerInput, plan: &Plan) -> String {
        netlist::transformer(input, plan)
    }

    fn result_lines<'a, M: 'a>(
        op: crate::model::transformer::TransformerOperatingPoint,
        _: VoltageKind,
        lines: Column<'a, M>,
    ) -> Column<'a, M> {
        lines
            .push(text(format!("Vs (full): {}", si(op.secondary_rms, "V RMS"))).size(12))
            .push(text(format!("Vs (per half): {}", si(op.half_rms, "V RMS"))).size(12))
            .push(text(format!("I (per half): {}", si(op.half_current_rms, "A"))).size(12))
            .push(text(format!("I (full): {}", si(op.full_current_rms, "A"))).size(12))
            .push(text(format!("VA (per half): {}", si(op.half_va, "VA"))).size(12))
            .push(text(format!("VA (full): {}", si(op.full_va, "VA"))).size(12))
            .push(text(format!("VA (total): {}", si(op.total_va, "VA"))).size(12))
            .push(text(format!("I primary: {}", si(op.primary_current_rms, "A"))).size(12))
            .push(
                text(format!(
                    "Reflected load: {}",
                    si(op.reflected_ohm, "Ω")
                ))
                .size(12),
            )
    }
}
