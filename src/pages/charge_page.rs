//! Capacitor charge and discharge page: the voltage, current and energy of an RC circuit at a chosen moment,
//! the time to reach a chosen voltage, and the curve over five time constants.
use super::calc_page::{Choice, Circuit, FieldSpec, Fields, Picker};
use crate::model::charge::{ChargeInput, ChargePoint, SETTLED_TAUS};
use crate::model::transistor::short;
use crate::model::units::VoltageKind;
use crate::netlist::{self, Plan};
use crate::plot::{Model, TraceRole, Wave, WaveTrace};
use crate::practice::si;
use iced::widget::{text, Column};
use std::fmt;

pub struct ChargePage;

const SAMPLES: usize = 500;
/// Where a discharge starts, and the voltage it is timed down to.
const DISCHARGE_FROM_V: f64 = 12.0;
const DISCHARGE_TO_V: f64 = 3.0;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Mode {
    Charge,
    Discharge,
}

impl fmt::Display for Mode {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(match self {
            Self::Charge => "Charge",
            Self::Discharge => "Discharge",
        })
    }
}

/// What the page works out: which way, and the values. A discharge has a supply of 0 V.
#[derive(Debug, Clone, Copy)]
pub struct Run {
    pub mode: Mode,
    pub input: ChargeInput,
}

#[derive(Debug, Clone, Copy)]
pub struct RunResult {
    pub mode: Mode,
    pub point: ChargePoint,
}

/// How long the plot and the simulation run: until it has settled, or to the chosen time.
fn span_s(tau_s: f64, time_s: f64) -> f64 {
    (SETTLED_TAUS * tau_s).max(time_s)
}

/// The `.tran` length the drawing's directives use. Micro is written `u`.
pub fn drawing_timing(span_s: Option<f64>) -> [(&'static str, String); 1] {
    let stop = span_s.map_or_else(|| "?".into(), |s| short(s).replace('µ', "u"));
    [("stop", stop)]
}

impl Circuit for ChargePage {
    type Input = Run;
    type Op = RunResult;
    type Output = Mode;

    const BREADCRUMB: &'static str = "RC FILTER LAB / CALCULATE / CHARGE";
    const RESULTS_TITLE: &'static str = "AT TIME t";
    const RESULTS_HEIGHT: Option<f32> = None;
    const WAVEFORM: bool = true;
    const AC_SWEEP: bool = false;
    const FIELDS: &'static [FieldSpec] = &[
        FieldSpec::new("vin", "Supply", "V1 Supply (V)", || {
            ChargeInput::default().supply_v
        }),
        FieldSpec::new("v0", "Start voltage", "C1 Start voltage (V)", || {
            ChargeInput::default().start_v
        }),
        FieldSpec::new("vc0", "Start voltage", "C1 Start voltage (V)", || {
            DISCHARGE_FROM_V
        }),
        FieldSpec::new("resistance", "Resistance", "R1 Resistance (Ω)", || {
            ChargeInput::default().resistance_ohm
        }),
        FieldSpec::new("capacitance", "Capacitance", "C1 Capacitance (F)", || {
            ChargeInput::default().capacitance_f
        }),
        FieldSpec::new("time", "Time", "Time t (s)", || {
            ChargeInput::default().time_s
        }),
        FieldSpec::new("target", "Target voltage", "Target voltage (V)", || {
            ChargeInput::default().target_v
        }),
        FieldSpec::new("target_d", "Target voltage", "Target voltage (V)", || {
            DISCHARGE_TO_V
        }),
    ];
    const OUTPUTS: &'static [Mode] = &[Mode::Charge, Mode::Discharge];

    fn default_output() -> Mode {
        Mode::Charge
    }

    fn pickers(_: Mode) -> Vec<Picker<Mode>> {
        let choices = [(Mode::Charge, "Charge"), (Mode::Discharge, "Discharge")]
            .map(|(value, label)| Choice { label, value })
            .to_vec();
        vec![("Mode", choices)]
    }

    fn hides_box(output: Mode, key: &str) -> bool {
        match key {
            "vin" | "v0" | "target" => output != Mode::Charge,
            "vc0" | "target_d" => output != Mode::Discharge,
            _ => false,
        }
    }

    fn schematic_file(output: Mode) -> &'static str {
        match output {
            Mode::Charge => "cap_charge.qsch",
            Mode::Discharge => "cap_discharge.qsch",
        }
    }

    fn subtitle(output: Mode) -> &'static str {
        match output {
            Mode::Charge => "Capacitor charging through a resistor",
            Mode::Discharge => "Capacitor discharging through a resistor",
        }
    }

    fn derived_values(value: &dyn Fn(&str) -> Option<f64>) -> Vec<(&'static str, String)> {
        let span = value("resistance")
            .zip(value("capacitance"))
            .map(|(r, c)| span_s(r * c, value("time").unwrap_or(0.0)))
            .filter(|s| s.is_finite() && *s > 0.0);
        drawing_timing(span).to_vec()
    }

    fn build(f: &Fields, output: Mode) -> Run {
        let (supply_v, start_v, target) = match output {
            Mode::Charge => (f.get("vin"), f.get("v0"), "target"),
            Mode::Discharge => (0.0, f.get("vc0"), "target_d"),
        };
        Run {
            mode: output,
            input: ChargeInput {
                supply_v,
                start_v,
                resistance_ohm: f.get("resistance"),
                capacitance_f: f.get("capacitance"),
                time_s: f.get("time"),
                target_v: f.get(target),
            },
        }
    }

    fn validate(run: &Run) -> Result<(), String> {
        run.input.validate()?;
        match run.mode {
            Mode::Charge if run.input.supply_v <= run.input.start_v => {
                Err("The supply must be above the start voltage to charge.".into())
            }
            Mode::Discharge if run.input.start_v <= 0.0 => {
                Err("The start voltage must be above 0 V to discharge.".into())
            }
            _ => Ok(()),
        }
    }

    fn operating_point(run: &Run, _hz: f64) -> Result<RunResult, String> {
        Ok(RunResult {
            mode: run.mode,
            point: run.input.point()?,
        })
    }

    fn model(_: Run) -> Option<Model> {
        None
    }

    fn waveform(run: &Run) -> Option<Wave> {
        Self::validate(run).ok()?;
        let s = &run.input;
        let duration_s = span_s(s.tau_s(), s.time_s);
        let curve = (0..=SAMPLES)
            .map(|i| {
                let t = duration_s * i as f64 / SAMPLES as f64;
                (t, s.voltage_at(t))
            })
            .collect();
        let mut traces = vec![WaveTrace {
            name: "VC",
            role: TraceRole::Output,
            points: curve,
        }];
        // A discharge has no source to show.
        if run.mode == Mode::Charge {
            let supply = vec![(0.0, s.supply_v), (duration_s, s.supply_v)];
            traces.insert(
                0,
                WaveTrace {
                    name: "V1",
                    role: TraceRole::Source,
                    points: supply,
                },
            );
        }
        Some(Wave {
            duration_s,
            tau_s: Some(s.tau_s()),
            traces,
            levels: s
                .time_to(s.target_v)
                .map(|_| (s.target_v, "Target".into()))
                .into_iter()
                .collect(),
        })
    }

    fn netlist(run: &Run, _: &Plan) -> String {
        let s = &run.input;
        let stop_s = span_s(s.tau_s(), s.time_s);
        match run.mode {
            Mode::Charge => netlist::capacitor_charge(s, stop_s),
            Mode::Discharge => netlist::capacitor_discharge(s, stop_s),
        }
    }

    fn result_lines<'a, M: 'a>(
        result: RunResult,
        _: VoltageKind,
        lines: Column<'a, M>,
    ) -> Column<'a, M> {
        let line = |s: String| text(s).size(12);
        let p = result.point;
        // A discharge current flows the other way; its size is what is asked for.
        let (current, start_current, total) = match result.mode {
            Mode::Charge => (p.current_a, p.start_current_a, "Final energy"),
            Mode::Discharge => (-p.current_a, -p.start_current_a, "Starting energy"),
        };
        let total_j = match result.mode {
            Mode::Charge => p.final_energy_j,
            Mode::Discharge => p.start_energy_j,
        };
        let target = p.to_target_s.map_or_else(
            || "Target: never reached".into(),
            |t| format!("Time to target: {}", si(t, "s")),
        );
        lines
            .push(line(format!("τ = R × C: {}", si(p.tau_s, "s"))))
            .push(line(format!(
                "Settled (5τ): {}",
                si(SETTLED_TAUS * p.tau_s, "s")
            )))
            .push(line(format!("VC: {}", si(p.capacitor_v, "V"))))
            .push(line(format!("VR: {}", si(p.resistor_v, "V"))))
            .push(line(format!("Current: {}", si(current, "A"))))
            .push(line(format!(
                "Starting current: {}",
                si(start_current, "A")
            )))
            .push(line(format!("Charge: {}", si(p.charge_c, "C"))))
            .push(line(format!("Energy: {}", si(p.energy_j, "J"))))
            .push(line(format!("{total}: {}", si(total_j, "J"))))
            .push(line(target))
    }
}
