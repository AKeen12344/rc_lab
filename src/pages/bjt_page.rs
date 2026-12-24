//! Transistor switch page: an NPN low-side switch driven by a PWM signal. It gives the currents,
//! VCE, the region and the power while the drive is high, and plots the drive and collector
//! voltages over two PWM cycles.
use super::calc_page::{Circuit, FieldSpec, Fields};
use crate::model::transistor::{short, PwmTiming, Region, SwitchInput, SwitchOperatingPoint};
use crate::model::units::VoltageKind;
use crate::netlist::{self, Plan};
use crate::plot::{Model, TraceRole, Wave, WaveTrace};
use crate::practice::si;
use iced::widget::{text, Column};
use std::fmt;

pub struct BjtPage;

const START_HZ: f64 = 1000.0;
const SAMPLES_PER_CYCLE: usize = 1000;
const START_DUTY: f64 = 50.0;

/// Which pair of boxes sets the square wave.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Timing {
    FrequencyDuty,
    OnOff,
}

impl fmt::Display for Timing {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(match self {
            Self::FrequencyDuty => "Frequency and duty cycle",
            Self::OnOff => "On time and off time",
        })
    }
}

/// The switch and how fast it is being switched.
#[derive(Debug, Clone, Copy)]
pub struct PwmSwitch {
    pub input: SwitchInput,
    pub duty_percent: f64,
    pub on_s: f64,
    pub off_s: f64,
}

/// The operating point with the drive high, and how much of the time that is.
#[derive(Debug, Clone, Copy)]
pub struct SwitchResult {
    pub high: SwitchOperatingPoint,
    pub duty: f64,
    pub period_s: f64,
}

impl Circuit for BjtPage {
    type Input = PwmSwitch;
    type Op = SwitchResult;
    type Output = Timing;

    const BREADCRUMB: &'static str = "RC FILTER LAB / CALCULATE / BJT";
    const RESULTS_TITLE: &'static str = "DRIVE HIGH";
    const RESULTS_HEIGHT: Option<f32> = None;
    const WAVEFORM: bool = true;
    const AC_SWEEP: bool = false;
    const FIELDS: &'static [FieldSpec] = &[
        FieldSpec::frequency(|| START_HZ).labeled("V1 Frequency (Hz)"),
        FieldSpec::new("duty", "Duty cycle", "V1 Duty cycle (%)", || START_DUTY),
        FieldSpec::new("on_time", "On time", "V1 On time (s)", || {
            START_DUTY / 100.0 / START_HZ
        }),
        FieldSpec::new("off_time", "Off time", "V1 Off time (s)", || {
            (1.0 - START_DUTY / 100.0) / START_HZ
        }),
        FieldSpec::new("vcc", "Vcc", "V2 Supply Vcc (V)", || {
            SwitchInput::default().supply_v
        }),
        FieldSpec::new("vin", "Vin", "V1 Drive high Vin (V)", || {
            SwitchInput::default().drive_v
        }),
        FieldSpec::new("vlow", "Low voltage", "V1 Low voltage (V)", || {
            SwitchInput::default().drive_low_v
        }),
        FieldSpec::new("load", "Load", "RL Load (Ω)", || {
            SwitchInput::default().load_ohm
        }),
        FieldSpec::new("base", "Base resistor", "RB Base (Ω)", || {
            SwitchInput::default().base_ohm
        }),
        FieldSpec::new("beta", "Beta", "Q1 Current gain β", || {
            SwitchInput::default().beta
        }),
    ];
    const OUTPUTS: &'static [Timing] = &[Timing::FrequencyDuty, Timing::OnOff];
    const SWITCH_LABEL: Option<&'static str> = Some("Enter on time and off time");

    fn default_output() -> Timing {
        Timing::FrequencyDuty
    }

    fn hides_box(output: Timing, key: &str) -> bool {
        match key {
            "frequency" | "duty" => output != Timing::FrequencyDuty,
            "on_time" | "off_time" => output != Timing::OnOff,
            _ => false,
        }
    }

    fn convert_from(output: Timing, value: &dyn Fn(&str) -> Option<f64>) -> Option<&'static str> {
        let positive = |key| value(key).is_some_and(|x| x.is_finite() && x > 0.0);
        let (hidden_ok, source) = match output {
            Timing::FrequencyDuty => (positive("on_time") && positive("off_time"), "duty"),
            Timing::OnOff => (
                positive("frequency")
                    && positive("duty")
                    && value("duty").is_some_and(|d| d < 100.0),
                "on_time",
            ),
        };
        (!hidden_ok).then_some(source)
    }

    fn schematic_file(_: Timing) -> &'static str {
        "bjt_switch.qsch"
    }

    fn subtitle(_: Timing) -> &'static str {
        "NPN transistor as a low-side switch"
    }

    fn derived_values(value: &dyn Fn(&str) -> Option<f64>) -> Vec<(&'static str, String)> {
        let time = |key| value(key).filter(|s| *s > 0.0);
        let times = time("on_time").zip(time("off_time"));
        let timing = times.map_or_else(
            || PwmTiming::square(START_HZ),
            |(on, off)| PwmTiming::new(on, off),
        );
        let mut values = timing.drawing_values().to_vec();
        if times.is_none() {
            values.iter_mut().for_each(|(_, v)| *v = "?".into());
        }
        values
    }

    /// Frequency and duty cycle set the two times; the two times set frequency and duty cycle.
    fn linked_fields(
        changed: &str,
        value: &dyn Fn(&str) -> Option<f64>,
    ) -> Vec<(&'static str, String)> {
        let positive = |key| value(key).filter(|x| x.is_finite() && *x > 0.0);
        match changed {
            "frequency" | "duty" => {
                let duty = positive("duty").filter(|d| *d < 100.0);
                let Some((hz, duty)) = positive("frequency").zip(duty) else {
                    return Vec::new();
                };
                let period = 1.0 / hz;
                vec![
                    ("on_time", short(period * duty / 100.0)),
                    ("off_time", short(period * (1.0 - duty / 100.0))),
                ]
            }
            "on_time" | "off_time" => {
                let Some((on, off)) = positive("on_time").zip(positive("off_time")) else {
                    return Vec::new();
                };
                vec![
                    ("frequency", short(1.0 / (on + off))),
                    ("duty", short(100.0 * on / (on + off))),
                ]
            }
            _ => Vec::new(),
        }
    }

    fn build(f: &Fields, _: Timing) -> PwmSwitch {
        PwmSwitch {
            input: SwitchInput {
                supply_v: f.get("vcc"),
                drive_v: f.get("vin"),
                drive_low_v: f.get("vlow"),
                load_ohm: f.get("load"),
                base_ohm: f.get("base"),
                beta: f.get("beta"),
            },
            duty_percent: f.get("duty"),
            on_s: f.get("on_time"),
            off_s: f.get("off_time"),
        }
    }

    fn validate(s: &PwmSwitch) -> Result<(), String> {
        if !(s.duty_percent > 0.0 && s.duty_percent < 100.0) {
            return Err("Duty cycle must be between 0 and 100 %.".into());
        }
        if !(s.on_s > 0.0 && s.off_s > 0.0) {
            return Err("On time and off time must be greater than zero.".into());
        }
        s.input.validate()
    }

    fn operating_point(s: &PwmSwitch, _hz: f64) -> Result<SwitchResult, String> {
        let period_s = s.on_s + s.off_s;
        Ok(SwitchResult {
            high: s.input.operating_point()?,
            duty: s.on_s / period_s,
            period_s,
        })
    }

    fn model(_: PwmSwitch) -> Option<Model> {
        None
    }

    fn waveform(s: &PwmSwitch) -> Option<Wave> {
        let op = s.input.operating_point().ok()?;
        let period = s.on_s + s.off_s;
        let on_samples = (s.on_s / period * SAMPLES_PER_CYCLE as f64).round() as usize;
        let steps = 2 * SAMPLES_PER_CYCLE;
        let trace = |high: f64, low: f64| -> Vec<(f64, f64)> {
            (0..=steps)
                .map(|i| {
                    let on = i % SAMPLES_PER_CYCLE < on_samples;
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
                    points: trace(s.input.drive_v, s.input.drive_low_v),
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

    fn netlist(s: &PwmSwitch, _: &Plan) -> String {
        netlist::transistor_switch(&s.input, &PwmTiming::new(s.on_s, s.off_s))
    }

    fn result_lines<'a, M: 'a>(
        result: SwitchResult,
        _: VoltageKind,
        lines: Column<'a, M>,
    ) -> Column<'a, M> {
        let line = |s: String| text(s).size(12);
        let op = result.high;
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
            .push(line(format!("Period: {}", si(result.period_s, "s"))))
            .push(line(format!(
                "Average IC: {}",
                si(op.collector_a * result.duty, "A")
            )))
            .push(line(format!(
                "Average P load: {}",
                si(op.load_w * result.duty, "W")
            )))
    }
}
