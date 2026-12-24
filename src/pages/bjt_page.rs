//! Transistor switch page. The NPN low-side switch is driven by a DC supply and shows its
//! operating point. The PNP high-side switch (a first draft) is driven by a PWM signal: it gives
//! the operating point while the drive is low, and plots two PWM cycles.
use super::calc_page::{Choice, Circuit, FieldSpec, Fields, Picker};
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
/// How long the DC circuit is plotted and simulated.
const DC_PLOT_S: f64 = 5e-3;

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

/// Which transistor, and so which side of the load the switch is on.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Polarity {
    Npn,
    Pnp,
}

/// What the page is showing. Only the PNP is switched by a square wave, so only it has a
/// choice of how to enter the timing.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Setup {
    Npn,
    Pnp(Timing),
}

impl Setup {
    pub fn polarity(self) -> Polarity {
        match self {
            Self::Npn => Polarity::Npn,
            Self::Pnp(_) => Polarity::Pnp,
        }
    }
}

impl fmt::Display for Setup {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(match self.polarity() {
            Polarity::Npn => "NPN low-side",
            Polarity::Pnp => "PNP high-side",
        })
    }
}

/// The switch and how fast it is being switched.
#[derive(Debug, Clone, Copy)]
pub struct PwmSwitch {
    pub polarity: Polarity,
    /// `drive_v` is the NPN's DC drive, or the high level of the PNP's V1 pulse.
    pub input: SwitchInput,
    pub duty_percent: f64,
    pub on_s: f64,
    pub off_s: f64,
}

/// The operating point with the switch driven on, and how much of the time that is (all of
/// it for the DC-driven NPN).
#[derive(Debug, Clone, Copy)]
pub struct SwitchResult {
    pub polarity: Polarity,
    pub on: SwitchOperatingPoint,
    /// The other half of the cycle, for a PNP: not cut off when the drive's high level is
    /// too far below Vcc.
    pub off: Option<SwitchOperatingPoint>,
    pub duty: f64,
    pub period_s: f64,
}

impl PwmSwitch {
    /// The PNP's operating points with the drive high and with it low.
    fn pnp_levels(&self) -> Result<(SwitchOperatingPoint, SwitchOperatingPoint), String> {
        let s = self.input;
        Ok((
            s.high_side(s.drive_v).operating_point()?,
            s.high_side(s.drive_low_v).operating_point()?,
        ))
    }
}

impl Circuit for BjtPage {
    type Input = PwmSwitch;
    type Op = SwitchResult;
    type Output = Setup;

    const BREADCRUMB: &'static str = "RC FILTER LAB / CALCULATE / BJT";
    const RESULTS_TITLE: &'static str = "DC OPERATING POINT";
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
        FieldSpec::new("vin", "Vin", "V1 Drive Vin (V)", || {
            SwitchInput::default().drive_v
        }),
        FieldSpec::new("vhigh", "Vin", "V1 Drive high Vin (V)", || {
            SwitchInput::default().supply_v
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
    const OUTPUTS: &'static [Setup] = &[
        Setup::Npn,
        Setup::Pnp(Timing::FrequencyDuty),
        Setup::Pnp(Timing::OnOff),
    ];
    const SWITCH_LABEL: Option<&'static str> = Some("Enter on time and off time");

    fn default_output() -> Setup {
        Setup::Npn
    }

    fn pickers(output: Setup) -> Vec<Picker<Setup>> {
        let timing = match output {
            Setup::Npn => Timing::FrequencyDuty,
            Setup::Pnp(timing) => timing,
        };
        let choices = [Setup::Npn, Setup::Pnp(timing)]
            .map(|value| Choice {
                label: match value.polarity() {
                    Polarity::Npn => "NPN low-side",
                    Polarity::Pnp => "PNP high-side",
                },
                value,
            })
            .to_vec();
        vec![("Transistor", choices)]
    }

    fn switch_pair(output: Setup) -> Option<(Setup, Setup)> {
        match output {
            Setup::Npn => None,
            Setup::Pnp(_) => Some((Setup::Pnp(Timing::FrequencyDuty), Setup::Pnp(Timing::OnOff))),
        }
    }

    fn hides_box(output: Setup, key: &str) -> bool {
        let pnp = output.polarity() == Polarity::Pnp;
        match key {
            "frequency" | "duty" => output != Setup::Pnp(Timing::FrequencyDuty),
            "on_time" | "off_time" => output != Setup::Pnp(Timing::OnOff),
            // Each transistor keeps its own drive: 5 V logic cannot turn a PNP off.
            "vin" => pnp,
            "vhigh" | "vlow" => !pnp,
            _ => false,
        }
    }

    fn convert_from(output: Setup, value: &dyn Fn(&str) -> Option<f64>) -> Option<&'static str> {
        let positive = |key| value(key).is_some_and(|x| x.is_finite() && x > 0.0);
        let Setup::Pnp(timing) = output else {
            return None;
        };
        let (hidden_ok, source) = match timing {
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

    fn schematic_file(output: Setup) -> &'static str {
        match output.polarity() {
            Polarity::Npn => "bjt_switch_npn.qsch",
            Polarity::Pnp => "bjt_switch_pnp.qsch",
        }
    }

    fn subtitle(output: Setup) -> &'static str {
        match output.polarity() {
            Polarity::Npn => "NPN transistor as a low-side switch",
            Polarity::Pnp => "PNP transistor as a high-side switch (draft)",
        }
    }

    fn results_title(output: Setup) -> &'static str {
        match output.polarity() {
            Polarity::Npn => Self::RESULTS_TITLE,
            Polarity::Pnp => "DRIVE LOW (SWITCH ON)",
        }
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
            "vcc" => positive("vcc")
                .map(|vcc| vec![("vhigh", short(vcc))])
                .unwrap_or_default(),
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

    fn build(f: &Fields, output: Setup) -> PwmSwitch {
        PwmSwitch {
            polarity: output.polarity(),
            input: SwitchInput {
                supply_v: f.get("vcc"),
                drive_v: f.get(match output.polarity() {
                    Polarity::Npn => "vin",
                    Polarity::Pnp => "vhigh",
                }),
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
        if s.polarity == Polarity::Pnp {
            if !(s.duty_percent > 0.0 && s.duty_percent < 100.0) {
                return Err("Duty cycle must be between 0 and 100 %.".into());
            }
            if !(s.on_s > 0.0 && s.off_s > 0.0) {
                return Err("On time and off time must be greater than zero.".into());
            }
            if !(s.input.drive_low_v.is_finite() && s.input.drive_v > s.input.drive_low_v) {
                return Err("Drive high must be above the low voltage.".into());
            }
        }
        s.input.validate()
    }

    fn operating_point(s: &PwmSwitch, _hz: f64) -> Result<SwitchResult, String> {
        let period_s = s.on_s + s.off_s;
        let (on, off, duty) = match s.polarity {
            Polarity::Npn => (s.input.operating_point()?, None, 1.0),
            // The V1 pulse is high for the on time, which is when a PNP is off.
            Polarity::Pnp => {
                let (high, low) = s.pnp_levels()?;
                (low, Some(high), s.off_s / period_s)
            }
        };
        Ok(SwitchResult {
            polarity: s.polarity,
            on,
            off,
            duty,
            period_s,
        })
    }

    fn model(_: PwmSwitch) -> Option<Model> {
        None
    }

    fn waveform(s: &PwmSwitch) -> Option<Wave> {
        let (duration_s, drive, out) = match s.polarity {
            // Nothing changes with time: the drive and VCE are two level lines.
            Polarity::Npn => {
                let vce = s.input.operating_point().ok()?.vce;
                let level = |v: f64| vec![(0.0, v), (DC_PLOT_S, v)];
                (DC_PLOT_S, level(s.input.drive_v), ("VCE", level(vce)))
            }
            Polarity::Pnp => {
                let (high, low) = s.pnp_levels().ok()?;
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
                (
                    2.0 * period,
                    trace(s.input.drive_v, s.input.drive_low_v),
                    ("Vout", trace(high.load_v, low.load_v)),
                )
            }
        };
        Some(Wave {
            duration_s,
            traces: vec![
                WaveTrace {
                    name: "Vin",
                    role: TraceRole::Source,
                    points: drive,
                },
                WaveTrace {
                    name: out.0,
                    role: TraceRole::Output,
                    points: out.1,
                },
            ],
            levels: Vec::new(),
        })
    }

    fn netlist(s: &PwmSwitch, _: &Plan) -> String {
        match s.polarity {
            Polarity::Npn => netlist::transistor_switch(&s.input, DC_PLOT_S),
            Polarity::Pnp => {
                netlist::transistor_switch_pnp(&s.input, &PwmTiming::new(s.on_s, s.off_s))
            }
        }
    }

    fn result_lines<'a, M: 'a>(
        result: SwitchResult,
        _: VoltageKind,
        lines: Column<'a, M>,
    ) -> Column<'a, M> {
        let line = |s: String| text(s).size(12);
        let op = result.on;
        let across = match result.polarity {
            Polarity::Npn => "VCE",
            Polarity::Pnp => "VEC",
        };
        let mut lines = lines
            .push(line(format!("Region: {}", op.region.label())))
            .push(line(format!("IB: {}", si(op.base_a, "A"))))
            .push(line(format!("IC(sat): {}", si(op.saturation_a, "A"))))
            .push(line(format!("IC: {}", si(op.collector_a, "A"))))
            .push(line(format!("{across}: {}", si(op.vce, "V"))))
            .push(line(format!("Load voltage: {}", si(op.load_v, "V"))))
            .push(line(format!("P load: {}", si(op.load_w, "W"))))
            .push(line(format!("P collector: {}", si(op.collector_w, "W"))))
            .push(line(format!("P base: {}", si(op.base_w, "W"))));
        if op.region != Region::Cutoff {
            lines = lines
                .push(line(format!("Forced β (IC/IB): {:.1}", op.forced_beta)))
                .push(line(format!("Overdrive: {:.2} ×", op.overdrive)));
        }
        if let Some(off) = result.off.filter(|off| off.region != Region::Cutoff) {
            lines = lines.push(line(format!(
                "Drive high does NOT turn it off (IC {}): raise it to Vcc.",
                si(off.collector_a, "A")
            )));
        }
        // Averages over the cycle include whatever still flows while it should be off.
        let (off_a, off_w) = result
            .off
            .map_or((0.0, 0.0), |off| (off.collector_a, off.load_w));
        // A DC drive has no cycle to average over.
        if result.polarity == Polarity::Npn {
            return lines;
        }
        lines
            .push(line(format!("Period: {}", si(result.period_s, "s"))))
            .push(line(format!(
                "Average IC: {}",
                si(
                    op.collector_a * result.duty + off_a * (1.0 - result.duty),
                    "A"
                )
            )))
            .push(line(format!(
                "Average P load: {}",
                si(op.load_w * result.duty + off_w * (1.0 - result.duty), "W")
            )))
    }
}
