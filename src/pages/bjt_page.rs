//! Transistor switch page: an NPN low-side switch driven by a PWM signal. It gives the currents,
//! VCE, the region and the power while the drive is high, and plots the drive and collector
//! voltages over two PWM cycles.
use super::calc_page::{Circuit, FieldSpec, Fields, Fixed};
use crate::model::transistor::{PwmTiming, Region, SwitchInput, SwitchOperatingPoint};
use crate::model::units::VoltageKind;
use crate::netlist::{self, Plan};
use crate::plot::{Model, TraceRole, Wave, WaveTrace};
use crate::practice::si;
use iced::widget::{text, Column};

pub struct BjtPage;

const START_HZ: f64 = 1000.0;
const SAMPLES_PER_CYCLE: usize = 200;

/// The switch and how fast it is being switched.
#[derive(Debug, Clone, Copy)]
pub struct PwmSwitch {
    pub input: SwitchInput,
    pub frequency_hz: f64,
}

impl Circuit for BjtPage {
    type Input = PwmSwitch;
    type Op = SwitchOperatingPoint;
    type Output = Fixed;

    const BREADCRUMB: &'static str = "RC FILTER LAB / CALCULATE / BJT";
    const RESULTS_TITLE: &'static str = "DRIVE HIGH";
    const RESULTS_HEIGHT: Option<f32> = None;
    const WAVEFORM: bool = true;
    const AC_SWEEP: bool = false;
    const FIELDS: &'static [FieldSpec] = &[
        FieldSpec::frequency(|| START_HZ),
        FieldSpec::new("vcc", "Vcc", "Supply Vcc (V)", || {
            SwitchInput::default().supply_v
        }),
        FieldSpec::new("vin", "Vin", "Drive high Vin (V)", || {
            SwitchInput::default().drive_v
        }),
        FieldSpec::new("load", "Load", "Load RL (Ω)", || {
            SwitchInput::default().load_ohm
        }),
        FieldSpec::new("base", "Base resistor", "Base RB (Ω)", || {
            SwitchInput::default().base_ohm
        }),
        FieldSpec::new("beta", "Beta", "Current gain β", || {
            SwitchInput::default().beta
        }),
    ];
    const OUTPUTS: &'static [Fixed] = &[Fixed::Only];

    fn default_output() -> Fixed {
        Fixed::Only
    }

    fn schematic_file(_: Fixed) -> &'static str {
        "bjt_switch.qsch"
    }

    fn subtitle(_: Fixed) -> &'static str {
        "NPN transistor as a low-side switch"
    }

    fn timing_values(frequency_hz: Option<f64>) -> Vec<(&'static str, String)> {
        let mut values = PwmTiming::at(frequency_hz.unwrap_or(START_HZ))
            .drawing_values()
            .to_vec();
        if frequency_hz.is_none() {
            values.iter_mut().for_each(|(_, v)| *v = "?".into());
        }
        values
    }

    fn build(f: &Fields, _: Fixed) -> PwmSwitch {
        PwmSwitch {
            input: SwitchInput {
                supply_v: f.get("vcc"),
                drive_v: f.get("vin"),
                load_ohm: f.get("load"),
                base_ohm: f.get("base"),
                beta: f.get("beta"),
            },
            frequency_hz: f.get("frequency"),
        }
    }

    fn validate(s: &PwmSwitch) -> Result<(), String> {
        s.input.validate()
    }

    fn operating_point(s: &PwmSwitch, _hz: f64) -> Result<SwitchOperatingPoint, String> {
        s.input.operating_point()
    }

    fn model(_: PwmSwitch) -> Option<Model> {
        None
    }

    fn waveform(s: &PwmSwitch) -> Option<Wave> {
        let op = s.input.operating_point().ok()?;
        let period = 1.0 / s.frequency_hz;
        let steps = 2 * SAMPLES_PER_CYCLE;
        let trace = |high: f64, low: f64| -> Vec<(f64, f64)> {
            (0..=steps)
                .map(|i| {
                    let on = i % SAMPLES_PER_CYCLE < SAMPLES_PER_CYCLE / 2;
                    let t = i as f64 / SAMPLES_PER_CYCLE as f64 * period;
                    (t, if on { high } else { low })
                })
                .collect()
        };
        Some(Wave {
            duration_s: 2.0 * period,
            traces: vec![
                WaveTrace {
                    name: "Vin",
                    role: TraceRole::Source,
                    points: trace(s.input.drive_v, 0.0),
                },
                WaveTrace {
                    name: "VCE",
                    role: TraceRole::Output,
                    points: trace(op.vce, s.input.supply_v),
                },
            ],
            levels: Vec::new(),
        })
    }

    fn netlist(s: &PwmSwitch, plan: &Plan) -> String {
        netlist::transistor_switch(&s.input, plan)
    }

    fn result_lines<'a, M: 'a>(
        op: SwitchOperatingPoint,
        _: VoltageKind,
        lines: Column<'a, M>,
    ) -> Column<'a, M> {
        let line = |s: String| text(s).size(12);
        let mut lines = lines
            .push(line(format!("Region: {}", op.region.label())))
            .push(line(format!("IB: {}", si(op.base_a, "A"))))
            .push(line(format!("IC(sat): {}", si(op.saturation_a, "A"))))
            .push(line(format!("IC: {}", si(op.collector_a, "A"))))
            .push(line(format!("VCE: {}", si(op.vce, "V"))))
            .push(line(format!("Load voltage: {}", si(op.load_v, "V"))))
            .push(line(format!("P load: {}", si(op.load_w, "W"))))
            .push(line(format!("P collector: {}", si(op.collector_w, "W"))))
            .push(line(format!("P base: {}", si(op.base_w, "W"))));
        if op.region != Region::Cutoff {
            lines = lines
                .push(line(format!("Forced β (IC/IB): {:.1}", op.forced_beta)))
                .push(line(format!("Overdrive: {:.2} ×", op.overdrive)));
        }
        lines
    }
}
