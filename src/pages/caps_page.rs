//! Capacitor-network page: capacitors in series, in parallel, the series pair in parallel with
//! a third, or one capacitor in series with a parallel bank. The user adds and removes
//! capacitors (two at least, [`MAX_CAPS`] at most). The page gives the equivalent capacitance,
//! the reactance and current it gives at the operating frequency, and the voltage across and
//! current through every part.
use super::calc_page::{Circuit, FieldSpec, Fields, PartLimits};
use crate::model::capnet::{
    CapOperatingPoint, CapTopology, CapacitorNetwork, DEFAULT_CAPS, DEFAULT_COUNT, MAX_CAPS,
};
use crate::model::units::VoltageKind;
use crate::netlist::{self, Plan};
use crate::plot::Model;
use crate::practice::si;
use iced::widget::{text, Column};

pub struct CapsPage;

const START_HZ: f64 = 1000.0;

/// One drawing per part count, 2 to [`MAX_CAPS`]. Index 0 is for two parts.
const SERIES_DRAWINGS: [&str; 5] = [
    "cap_series_2.qsch",
    "cap_series_3.qsch",
    "cap_series_4.qsch",
    "cap_series_5.qsch",
    "cap_series_6.qsch",
];
const PARALLEL_DRAWINGS: [&str; 5] = [
    "cap_parallel_2.qsch",
    "cap_parallel_3.qsch",
    "cap_parallel_4.qsch",
    "cap_parallel_5.qsch",
    "cap_parallel_6.qsch",
];
/// C1 and a bank of at least two, so three parts to [`MAX_CAPS`]. Index 0 is for three parts.
const BANK_DRAWINGS: [&str; 4] = [
    "cap_bank_3.qsch",
    "cap_bank_4.qsch",
    "cap_bank_5.qsch",
    "cap_bank_6.qsch",
];

impl Circuit for CapsPage {
    type Input = CapacitorNetwork;
    type Op = CapOperatingPoint;
    type Output = CapTopology;

    const BREADCRUMB: &'static str = "RC FILTER LAB / CALCULATE / CAPS";
    const RESULTS_TITLE: &'static str = "EQUIVALENT NETWORK";
    const RESULTS_HEIGHT: Option<f32> = None;
    const FIELDS: &'static [FieldSpec] = &[
        FieldSpec::frequency(|| START_HZ),
        FieldSpec::voltage("Voltage", || CapacitorNetwork::default().voltage_rms),
        FieldSpec::new("c1", "C1", "C1 (F)", || DEFAULT_CAPS[0]),
        FieldSpec::new("c2", "C2", "C2 (F)", || DEFAULT_CAPS[1]),
        FieldSpec::new("c3", "C3", "C3 (F)", || DEFAULT_CAPS[2]),
        FieldSpec::new("c4", "C4", "C4 (F)", || DEFAULT_CAPS[3]),
        FieldSpec::new("c5", "C5", "C5 (F)", || DEFAULT_CAPS[4]),
        FieldSpec::new("c6", "C6", "C6 (F)", || DEFAULT_CAPS[5]),
    ];
    const OUTPUTS: &'static [CapTopology] = &CapTopology::ALL;

    fn default_output() -> CapTopology {
        CapTopology::Series
    }

    /// The drawing at the starting count.
    fn schematic_file(output: CapTopology) -> &'static str {
        Self::schematic_for(output, DEFAULT_COUNT)
    }

    fn part_limits(output: CapTopology) -> Option<PartLimits> {
        output.resizable().then(|| {
            let (min, max) = output.limits();
            PartLimits {
                min,
                max,
                initial: DEFAULT_COUNT.clamp(min, max),
                noun: "Capacitors",
            }
        })
    }

    /// Frequency and voltage, then one box per capacitor.
    fn used_fields(output: CapTopology, parts: usize) -> usize {
        2 + if output.resizable() {
            parts
        } else {
            output.limits().0
        }
    }

    // The series-parallel drawing calls the lone part C1, and the pair C2 and C3.
    fn part_keys(output: CapTopology) -> &'static [(&'static str, &'static str)] {
        match output {
            CapTopology::SeriesPair => &[("C1", "c3"), ("C2", "c1"), ("C3", "c2")],
            _ => &[],
        }
    }

    fn schematic_for(output: CapTopology, parts: usize) -> &'static str {
        let (min, max) = output.limits();
        let n = parts.clamp(min, max);
        match output {
            CapTopology::Series => SERIES_DRAWINGS[n - 2],
            CapTopology::Parallel => PARALLEL_DRAWINGS[n - 2],
            CapTopology::SeriesPair => "cap_series_parallel.qsch",
            CapTopology::SeriesBank => BANK_DRAWINGS[n - 3],
        }
    }

    fn subtitle(output: CapTopology) -> &'static str {
        match output {
            CapTopology::Series => "Capacitors in series",
            CapTopology::Parallel => "Capacitors in parallel",
            CapTopology::SeriesPair => "Series pair, parallel third",
            CapTopology::SeriesBank => "C1 in series with a parallel bank",
        }
    }

    fn build(f: &Fields, output: CapTopology) -> CapacitorNetwork {
        let (min, max) = output.limits();
        let count = if output.resizable() {
            f.parts().clamp(min, max)
        } else {
            min
        };
        let mut values = [0.0; MAX_CAPS];
        for (i, slot) in values.iter_mut().enumerate().take(count) {
            *slot = f.get(["c1", "c2", "c3", "c4", "c5", "c6"][i]);
        }
        CapacitorNetwork {
            voltage_rms: f.get("voltage"),
            values,
            count,
            topology: output,
        }
    }

    fn validate(input: &CapacitorNetwork) -> Result<(), String> {
        input.validate()
    }

    fn operating_point(input: &CapacitorNetwork, hz: f64) -> Result<CapOperatingPoint, String> {
        input.operating_point(hz)
    }

    fn model(input: CapacitorNetwork) -> Option<Model> {
        Some(Model::CapCombo(input))
    }

    fn netlist(input: &CapacitorNetwork, plan: &Plan) -> String {
        netlist::cap_combo(input, plan)
    }

    fn result_lines<'a, M: 'a>(
        op: CapOperatingPoint,
        _: VoltageKind,
        lines: Column<'a, M>,
    ) -> Column<'a, M> {
        let mut lines = lines
            .push(text(format!("Ceq: {}", si(op.equivalent, "F"))).size(12))
            .push(text(format!("Xc: {}", si(op.reactance_ohm, "Ω"))).size(12))
            .push(text(format!("Z: 0 − j{}", si(op.reactance_ohm, "Ω"))).size(12))
            .push(text("Phase of Z: −90°: current leads voltage by 90°").size(12))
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
                    "C{}: {} · {}",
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
