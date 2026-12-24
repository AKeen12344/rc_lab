//! Capacitor charge page: the voltage, current and energy of an RC circuit at a chosen moment,
//! the time to reach a chosen voltage, and the curve over five time constants.
use super::calc_page::{Circuit, FieldSpec, Fields, Fixed};
use crate::model::charge::{ChargeInput, ChargePoint, SETTLED_TAUS};
use crate::model::transistor::short;
use crate::model::units::VoltageKind;
use crate::netlist::{self, Plan};
use crate::plot::{Model, TraceRole, Wave, WaveTrace};
use crate::practice::si;
use iced::widget::{text, Column};

pub struct ChargePage;

const SAMPLES: usize = 500;

/// How long the plot and the simulation run: until it has settled, or to the chosen time.
fn span_s(tau_s: f64, time_s: f64) -> f64 {
    (SETTLED_TAUS * tau_s).max(time_s)
}

/// The `{names}` the drawing's pulse and directives use. Micro is written `u`.
pub fn drawing_timing(span_s: Option<f64>) -> [(&'static str, String); 3] {
    let show = |s: Option<f64>| s.map_or_else(|| "?".into(), |s| short(s).replace('µ', "u"));
    [
        ("edge", show(span_s.map(|s| s / 10_000.0))),
        ("stop", show(span_s)),
        ("period", show(span_s.map(|s| 2.0 * s))),
    ]
}

impl Circuit for ChargePage {
    type Input = ChargeInput;
    type Op = ChargePoint;
    type Output = Fixed;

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
    ];
    const OUTPUTS: &'static [Fixed] = &[Fixed::Only];

    fn default_output() -> Fixed {
        Fixed::Only
    }

    fn schematic_file(_: Fixed) -> &'static str {
        "cap_charge.qsch"
    }

    fn subtitle(_: Fixed) -> &'static str {
        "Capacitor charge and discharge through a resistor"
    }

    fn derived_values(value: &dyn Fn(&str) -> Option<f64>) -> Vec<(&'static str, String)> {
        let span = value("resistance")
            .zip(value("capacitance"))
            .map(|(r, c)| span_s(r * c, value("time").unwrap_or(0.0)))
            .filter(|s| s.is_finite() && *s > 0.0);
        drawing_timing(span).to_vec()
    }

    fn build(f: &Fields, _: Fixed) -> ChargeInput {
        ChargeInput {
            supply_v: f.get("vin"),
            start_v: f.get("v0"),
            resistance_ohm: f.get("resistance"),
            capacitance_f: f.get("capacitance"),
            time_s: f.get("time"),
            target_v: f.get("target"),
        }
    }

    fn validate(input: &ChargeInput) -> Result<(), String> {
        input.validate()
    }

    fn operating_point(input: &ChargeInput, _hz: f64) -> Result<ChargePoint, String> {
        input.point()
    }

    fn model(_: ChargeInput) -> Option<Model> {
        None
    }

    fn waveform(s: &ChargeInput) -> Option<Wave> {
        s.validate().ok()?;
        let duration_s = span_s(s.tau_s(), s.time_s);
        let curve = (0..=SAMPLES)
            .map(|i| {
                let t = duration_s * i as f64 / SAMPLES as f64;
                (t, s.voltage_at(t))
            })
            .collect();
        let step = vec![
            (0.0, s.start_v),
            (0.0, s.supply_v),
            (duration_s, s.supply_v),
        ];
        Some(Wave {
            duration_s,
            traces: vec![
                WaveTrace {
                    name: "V1",
                    role: TraceRole::Source,
                    points: step,
                },
                WaveTrace {
                    name: "VC",
                    role: TraceRole::Output,
                    points: curve,
                },
            ],
            levels: s
                .time_to(s.target_v)
                .map(|_| (s.target_v, "Target".into()))
                .into_iter()
                .collect(),
        })
    }

    fn netlist(s: &ChargeInput, _: &Plan) -> String {
        netlist::capacitor_charge(s, span_s(s.tau_s(), s.time_s))
    }

    fn result_lines<'a, M: 'a>(
        p: ChargePoint,
        _: VoltageKind,
        lines: Column<'a, M>,
    ) -> Column<'a, M> {
        let line = |s: String| text(s).size(12);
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
            .push(line(format!("Current: {}", si(p.current_a, "A"))))
            .push(line(format!(
                "Starting current: {}",
                si(p.start_current_a, "A")
            )))
            .push(line(format!("Charge: {}", si(p.charge_c, "C"))))
            .push(line(format!("Energy: {}", si(p.energy_j, "J"))))
            .push(line(format!("Final energy: {}", si(p.final_energy_j, "J"))))
            .push(line(target))
    }
}
