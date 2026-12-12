//! Inductor-network page: three inductors in series, in parallel, the series pair in
//! parallel with the third, or the first in series with the other two in parallel — the equivalent inductance, the reactance and current it gives
//! at the operating frequency, and how the source voltage divides across the parts.
use super::calc_page::{Circuit, FieldSpec, Fields};
use crate::model::combo::{ComboInput, InductorNetwork, Topology};
use crate::model::units::VoltageKind;
use crate::netlist::{self, Plan};
use crate::plot::Model;
use crate::practice::si;
use iced::widget::{text, Column};

pub struct IndsPage;

const START_HZ: f64 = 1000.0;

impl Circuit for IndsPage {
    type Input = InductorNetwork;
    type Op = crate::model::combo::ComboOperatingPoint;
    type Output = Topology;

    const BREADCRUMB: &'static str = "RC FILTER LAB / CALCULATE / INDS";
    const RESULTS_TITLE: &'static str = "EQUIVALENT NETWORK";
    const RESULTS_HEIGHT: Option<f32> = None;
    const FIELDS: &'static [FieldSpec] = &[
        FieldSpec::frequency(|| START_HZ),
        FieldSpec::voltage("Voltage", || ComboInput::default().voltage_rms),
        FieldSpec::new("l1", "L1", "L1 (H)", || {
            ComboInput {
                part1: 1.0e-3,
                ..ComboInput::default()
            }
            .part1
        }),
        FieldSpec::new("l2", "L2", "L2 (H)", || {
            ComboInput {
                part2: 2.2e-3,
                ..ComboInput::default()
            }
            .part2
        }),
        FieldSpec::new("l3", "L3", "L3 (H)", || {
            ComboInput {
                part3: 4.7e-3,
                ..ComboInput::default()
            }
            .part3
        }),
    ];
    const OUTPUTS: &'static [Topology] = &Topology::ALL;

    fn default_output() -> Topology {
        Topology::Series
    }

    fn schematic_file(output: Topology) -> &'static str {
        match output {
            Topology::Series => "ind_series.json",
            Topology::Parallel => "ind_parallel.json",
            Topology::SeriesParallel => "ind_series_parallel.json",
            Topology::SeriesBank => "ind_bank.json",
        }
    }

    fn subtitle(output: Topology) -> &'static str {
        match output {
            Topology::Series => "Inductors in series",
            Topology::Parallel => "Inductors in parallel",
            Topology::SeriesParallel => "Series pair, parallel third",
            Topology::SeriesBank => "L1 in series with a parallel bank",
        }
    }

    fn build(f: &Fields, output: Topology) -> InductorNetwork {
        InductorNetwork {
            input: ComboInput {
                voltage_rms: f.get("voltage"),
                part1: f.get("l1"),
                part2: f.get("l2"),
                part3: f.get("l3"),
            },
            topology: output,
        }
    }

    fn validate(input: &InductorNetwork) -> Result<(), String> {
        input.input.validate()
    }

    fn operating_point(
        input: &InductorNetwork,
        hz: f64,
    ) -> Result<crate::model::combo::ComboOperatingPoint, String> {
        input.operating_point(hz)
    }

    fn model(input: InductorNetwork) -> Model {
        Model::IndCombo(input)
    }

    fn netlist(input: &InductorNetwork, plan: &Plan) -> String {
        netlist::ind_combo(input, plan)
    }

    fn result_lines<'a, M: 'a>(
        op: crate::model::combo::ComboOperatingPoint,
        _: VoltageKind,
        lines: Column<'a, M>,
    ) -> Column<'a, M> {
        lines
            .push(text(format!("Leq: {}", si(op.equivalent, "H"))).size(12))
            .push(text(format!("XL: {}", si(op.reactance_ohm, "Ω"))).size(12))
            .push(text(format!("Z: 0 + j{}", si(op.reactance_ohm, "Ω"))).size(12))
            .push(text("Phase of Z: +90°: voltage leads current by 90°").size(12))
            .push(text(format!("Current: {} RMS", si(op.current_rms, "A"))).size(12))
            .push(
                text(format!(
                    "Reactive power: {}",
                    si(op.reactive_power_var, "var")
                ))
                .size(12),
            )
            .push(text(format!("V L1: {}", si(op.part_volts_rms[0], "V RMS"))).size(12))
            .push(text(format!("V L2: {}", si(op.part_volts_rms[1], "V RMS"))).size(12))
            .push(text(format!("V L3: {}", si(op.part_volts_rms[2], "V RMS"))).size(12))
    }
}
