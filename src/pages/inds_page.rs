//! Inductor-network page: inductors in series, in parallel, the series pair in parallel with
//! a third, or one inductor in series with a parallel bank. The user adds and removes
//! inductors (two at least, [`MAX_INDS`] at most). The page gives the equivalent inductance,
//! the reactance and current it gives at the operating frequency, and the voltage across and
//! current through every part.
use super::calc_page::{Circuit, FieldSpec, Fields, PartLimits};
use crate::model::indnet::{
    IndOperatingPoint, IndTopology, InductorNetwork, DEFAULT_COUNT, DEFAULT_INDS, MAX_INDS,
};
use crate::model::units::VoltageKind;
use crate::netlist::{self, Plan};
use crate::plot::Model;
use crate::practice::si;
use iced::widget::{text, Column};

pub struct IndsPage;

const START_HZ: f64 = 1000.0;

/// One drawing per part count, 2 to [`MAX_INDS`]. Index 0 is for two parts.
const SERIES_DRAWINGS: [&str; 5] = [
    "ind_series_2.qsch",
    "ind_series_3.qsch",
    "ind_series_4.qsch",
    "ind_series_5.qsch",
    "ind_series_6.qsch",
];
const PARALLEL_DRAWINGS: [&str; 5] = [
    "ind_parallel_2.qsch",
    "ind_parallel_3.qsch",
    "ind_parallel_4.qsch",
    "ind_parallel_5.qsch",
    "ind_parallel_6.qsch",
];
/// L1 and a bank of at least two, so three parts to [`MAX_INDS`]. Index 0 is for three parts.
const BANK_DRAWINGS: [&str; 4] = [
    "ind_bank_3.qsch",
    "ind_bank_4.qsch",
    "ind_bank_5.qsch",
    "ind_bank_6.qsch",
];

impl Circuit for IndsPage {
    type Input = InductorNetwork;
    type Op = IndOperatingPoint;
    type Output = IndTopology;

    const BREADCRUMB: &'static str = "RC FILTER LAB / CALCULATE / INDS";
    const RESULTS_TITLE: &'static str = "EQUIVALENT NETWORK";
    const RESULTS_HEIGHT: Option<f32> = None;
    const FIELDS: &'static [FieldSpec] = &[
        FieldSpec::frequency(|| START_HZ),
        FieldSpec::voltage("Voltage", || InductorNetwork::default().voltage_rms),
        FieldSpec::new("l1", "L1", "L1 (H)", || DEFAULT_INDS[0]),
        FieldSpec::new("l2", "L2", "L2 (H)", || DEFAULT_INDS[1]),
        FieldSpec::new("l3", "L3", "L3 (H)", || DEFAULT_INDS[2]),
        FieldSpec::new("l4", "L4", "L4 (H)", || DEFAULT_INDS[3]),
        FieldSpec::new("l5", "L5", "L5 (H)", || DEFAULT_INDS[4]),
        FieldSpec::new("l6", "L6", "L6 (H)", || DEFAULT_INDS[5]),
    ];
    const OUTPUTS: &'static [IndTopology] = &IndTopology::ALL;

    fn default_output() -> IndTopology {
        IndTopology::Series
    }

    /// The drawing at the starting count.
    fn schematic_file(output: IndTopology) -> &'static str {
        Self::schematic_for(output, DEFAULT_COUNT)
    }

    fn part_limits(output: IndTopology) -> Option<PartLimits> {
        output.resizable().then(|| {
            let (min, max) = output.limits();
            PartLimits {
                min,
                max,
                initial: DEFAULT_COUNT.clamp(min, max),
                noun: "Inductors",
            }
        })
    }

    /// Frequency and voltage, then one box per inductor.
    fn used_fields(output: IndTopology, parts: usize) -> usize {
        2 + if output.resizable() {
            parts
        } else {
            output.limits().0
        }
    }

    // The series-parallel drawing calls the lone part L1, and the pair L2 and L3.
    fn part_keys(output: IndTopology) -> &'static [(&'static str, &'static str)] {
        match output {
            IndTopology::SeriesPair => &[("L1", "l3"), ("L2", "l1"), ("L3", "l2")],
            _ => &[],
        }
    }

    fn schematic_for(output: IndTopology, parts: usize) -> &'static str {
        let (min, max) = output.limits();
        let n = parts.clamp(min, max);
        match output {
            IndTopology::Series => SERIES_DRAWINGS[n - 2],
            IndTopology::Parallel => PARALLEL_DRAWINGS[n - 2],
            IndTopology::SeriesPair => "ind_series_parallel.qsch",
            IndTopology::SeriesBank => BANK_DRAWINGS[n - 3],
        }
    }

    fn subtitle(output: IndTopology) -> &'static str {
        match output {
            IndTopology::Series => "Inductors in series",
            IndTopology::Parallel => "Inductors in parallel",
            IndTopology::SeriesPair => "Series pair, parallel third",
            IndTopology::SeriesBank => "L1 in series with a parallel bank",
        }
    }

    fn build(f: &Fields, output: IndTopology) -> InductorNetwork {
        let (min, max) = output.limits();
        let count = if output.resizable() {
            f.parts().clamp(min, max)
        } else {
            min
        };
        let mut values = [0.0; MAX_INDS];
        for (i, slot) in values.iter_mut().enumerate().take(count) {
            *slot = f.get(["l1", "l2", "l3", "l4", "l5", "l6"][i]);
        }
        InductorNetwork {
            voltage_rms: f.get("voltage"),
            values,
            count,
            topology: output,
        }
    }

    fn validate(input: &InductorNetwork) -> Result<(), String> {
        input.validate()
    }

    fn operating_point(input: &InductorNetwork, hz: f64) -> Result<IndOperatingPoint, String> {
        input.operating_point(hz)
    }

    fn model(input: InductorNetwork) -> Option<Model> {
        Some(Model::IndCombo(input))
    }

    fn netlist(input: &InductorNetwork, plan: &Plan) -> String {
        netlist::ind_combo(input, plan)
    }

    fn result_lines<'a, M: 'a>(
        op: IndOperatingPoint,
        _: VoltageKind,
        lines: Column<'a, M>,
    ) -> Column<'a, M> {
        let mut lines = lines
            .push(text(format!("Leq: {}", si(op.equivalent, "H"))).size(12))
            .push(text(format!("XL: {}", si(op.reactance_ohm, "Ω"))).size(12))
            .push(text(format!("Z: 0 + j{}", si(op.reactance_ohm, "Ω"))).size(12))
            .push(text("Phase of Z: +90°: current lags voltage by 90°").size(12))
            .push(text(format!("Current: {} RMS", si(op.current_rms, "A"))).size(12))
            .push(
                text(format!(
                    "Reactive power: {}",
                    si(op.reactive_power_var, "var")
                ))
                .size(12),
            );
        for i in 0..op.count {
            lines = lines.push(
                text(format!(
                    "L{}: {} · {}",
                    i + 1,
                    si(op.part_volts_rms[i], "V RMS"),
                    si(op.part_amps_rms[i], "A RMS"),
                ))
                .size(12),
            );
        }
        lines
    }
}
