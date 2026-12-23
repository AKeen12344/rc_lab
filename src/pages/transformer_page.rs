//! Transformer page, in two wirings picked by the output picker: centre-tapped (a load
//! on each half, meeting at the tap) or simple (one load across the whole secondary,
//! the tap not used). Either way the page gives the secondary voltages, the currents,
//! the VA and what the load reflects back to the primary.
//!
//! An ideal transformer has no frequency behaviour, so the plot is the reflected load as a
//! flat |Z| line; the frequency field exists for the QSPICE analysis and the picker.
use super::calc_page::{Circuit, FieldSpec, Fields};
use crate::model::transformer::{TransformerInput, TransformerMode, TransformerNetwork};
use crate::model::units::VoltageKind;
use crate::netlist::{self, Plan};
use crate::plot::Model;
use crate::practice::si;
use iced::widget::{text, Column};

pub struct TransformerPage;

const START_HZ: f64 = 1000.0;

impl Circuit for TransformerPage {
    type Input = TransformerNetwork;
    type Op = crate::model::transformer::TransformerOperatingPoint;
    type Output = TransformerMode;

    const BREADCRUMB: &'static str = "RC FILTER LAB / CALCULATE / XFMR";
    const RESULTS_TITLE: &'static str = "SECONDARY";
    const RESULTS_HEIGHT: Option<f32> = None;
    const FIELDS: &'static [FieldSpec] = &[
        FieldSpec::frequency(|| START_HZ),
        FieldSpec::voltage("Primary voltage", || {
            TransformerInput::default().primary_rms
        }),
        // Both move the flat |Z| line, so both count as curve fields.
        FieldSpec::new("ratio", "Turns ratio", "Turns ratio Np:Ns", || {
            TransformerInput::default().ratio
        }),
        // Per half when the tap is used, across the whole secondary when it is not;
        // the wiring's drawing and results say which.
        FieldSpec::new("load", "Load", "Load (Ω)", || {
            TransformerInput::default().load_ohm
        }),
    ];
    const OUTPUTS: &'static [TransformerMode] = &TransformerMode::ALL;

    fn default_output() -> TransformerMode {
        TransformerMode::CentreTap
    }

    fn part_keys(_: TransformerMode) -> &'static [(&'static str, &'static str)] {
        &[("RL", "load"), ("RL1", "load"), ("RL2", "load")]
    }

    fn schematic_file(output: TransformerMode) -> &'static str {
        match output {
            TransformerMode::CentreTap => "transformer.qsch",
            TransformerMode::Simple => "transformer_simple.qsch",
        }
    }

    fn subtitle(output: TransformerMode) -> &'static str {
        match output {
            TransformerMode::CentreTap => "Centre-tapped transformer",
            TransformerMode::Simple => "Transformer, single load",
        }
    }

    fn build(f: &Fields, output: TransformerMode) -> TransformerNetwork {
        TransformerNetwork {
            input: TransformerInput {
                primary_rms: f.get("voltage"),
                ratio: f.get("ratio"),
                load_ohm: f.get("load"),
            },
            mode: output,
        }
    }

    fn validate(input: &TransformerNetwork) -> Result<(), String> {
        input.validate()
    }

    fn operating_point(
        input: &TransformerNetwork,
        hz: f64,
    ) -> Result<crate::model::transformer::TransformerOperatingPoint, String> {
        input.operating_point(hz)
    }

    fn model(input: TransformerNetwork) -> Option<Model> {
        Some(Model::Transformer(input))
    }

    fn netlist(input: &TransformerNetwork, plan: &Plan) -> String {
        netlist::transformer(input, plan)
    }

    fn result_lines<'a, M: 'a>(
        op: crate::model::transformer::TransformerOperatingPoint,
        _: VoltageKind,
        lines: Column<'a, M>,
    ) -> Column<'a, M> {
        match op.mode {
            TransformerMode::CentreTap => lines
                .push(text(format!("Vs (full): {}", si(op.secondary_rms, "V RMS"))).size(12))
                .push(text(format!("Vs (per half): {}", si(op.load_rms, "V RMS"))).size(12))
                .push(text(format!("I (per half): {}", si(op.current_rms, "A"))).size(12))
                .push(text(format!("VA (per half): {}", si(op.total_va / 2.0, "VA"))).size(12))
                .push(text(format!("VA (total): {}", si(op.total_va, "VA"))).size(12))
                .push(text(format!("I primary: {}", si(op.primary_current_rms, "A"))).size(12))
                .push(text(format!("Reflected load: {}", si(op.reflected_ohm, "Ω"))).size(12)),
            TransformerMode::Simple => lines
                .push(text(format!("Vs: {}", si(op.secondary_rms, "V RMS"))).size(12))
                .push(text(format!("I: {}", si(op.current_rms, "A"))).size(12))
                .push(text(format!("VA: {}", si(op.total_va, "VA"))).size(12))
                .push(text(format!("I primary: {}", si(op.primary_current_rms, "A"))).size(12))
                .push(text(format!("Reflected load: {}", si(op.reflected_ohm, "Ω"))).size(12)),
        }
    }
}
