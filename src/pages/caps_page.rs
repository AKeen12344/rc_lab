//! Capacitor-network page: three capacitors in series, in parallel, or the series pair in
//! parallel with the third — the equivalent capacitance, the reactance and current it gives
//! at the operating frequency, and how the source voltage divides across the parts.
use super::calc_page::{Circuit, FieldSpec, Fields};
use crate::model::combo::{CapacitorNetwork, ComboInput, Topology};
use crate::model::units::VoltageKind;
use crate::netlist::{self, Plan};
use crate::plot::Model;
use crate::practice::si;
use iced::widget::{text, Column};

pub struct CapsPage;

const START_HZ: f64 = 1000.0;

impl Circuit for CapsPage {
    type Input = CapacitorNetwork;
    type Op = crate::model::combo::ComboOperatingPoint;
    type Output = Topology;

    const BREADCRUMB: &'static str = "RC FILTER LAB / CALCULATE / CAPS";
    const RESULTS_TITLE: &'static str = "EQUIVALENT NETWORK";
    const RESULTS_HEIGHT: Option<f32> = None;
    const FIELDS: &'static [FieldSpec] = &[
        FieldSpec::frequency(|| START_HZ),
        FieldSpec::voltage("Voltage", || ComboInput::default().voltage_rms),
        FieldSpec::new("c1", "C1", "C1 (F)", || ComboInput::default().part1),
        FieldSpec::new("c2", "C2", "C2 (F)", || ComboInput::default().part2),
        FieldSpec::new("c3", "C3", "C3 (F)", || ComboInput::default().part3),
    ];
    const OUTPUTS: &'static [Topology] = &Topology::ALL;

    fn default_output() -> Topology {
        Topology::Series
    }

    fn schematic_file(output: Topology) -> &'static str {
        match output {
            Topology::Series => "cap_series.json",
            Topology::Parallel => "cap_parallel.json",
            Topology::SeriesParallel => "cap_series_parallel.json",
        }
    }

    fn subtitle(output: Topology) -> &'static str {
        match output {
            Topology::Series => "Capacitors in series",
            Topology::Parallel => "Capacitors in parallel",
            Topology::SeriesParallel => "Series pair, parallel third",
        }
    }

    fn build(f: &Fields, output: Topology) -> CapacitorNetwork {
        CapacitorNetwork {
            input: ComboInput {
                voltage_rms: f.get("voltage"),
                part1: f.get("c1"),
                part2: f.get("c2"),
                part3: f.get("c3"),
            },
            topology: output,
        }
    }

    fn validate(input: &CapacitorNetwork) -> Result<(), String> {
        input.input.validate()
    }

    fn operating_point(
        input: &CapacitorNetwork,
        hz: f64,
    ) -> Result<crate::model::combo::ComboOperatingPoint, String> {
        input.operating_point(hz)
    }

    fn model(input: CapacitorNetwork) -> Model {
        Model::CapCombo(input)
    }

    fn netlist(input: &CapacitorNetwork, plan: &Plan) -> String {
        netlist::cap_combo(input, plan)
    }

    fn result_lines<'a, M: 'a>(
        op: crate::model::combo::ComboOperatingPoint,
        _: VoltageKind,
        lines: Column<'a, M>,
    ) -> Column<'a, M> {
        lines
            .push(
                text(format!("Ceq: {}", si(op.equivalent, "F"))).size(12),
            )
            .push(
                text(format!(
                    "Xc: {:.4} Ω  ({})",
                    op.reactance_ohm,
                    si(op.reactance_ohm, "Ω")
                ))
                .size(12),
            )
            .push(text(format!("Z: 0 − j{:.4} Ω", op.reactance_ohm)).size(12))
            .push(text("Phase of Z: −90°: current leads voltage by 90°").size(12))
            .push(text(format!("Current: {} RMS", si(op.current_rms, "A"))).size(12))
            .push(
                text(format!(
                    "Reactive power: {}",
                    si(op.reactive_power_var, "var")
                ))
                .size(12),
            )
            .push(text(format!("V C1: {}", si(op.part_volts_rms[0], "V RMS"))).size(12))
            .push(text(format!("V C2: {}", si(op.part_volts_rms[1], "V RMS"))).size(12))
            .push(text(format!("V C3: {}", si(op.part_volts_rms[2], "V RMS"))).size(12))
    }
}
