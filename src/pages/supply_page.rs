//! Power supply page: a transformer feeding a rectifier, in three wirings picked by the output
//! picker (half wave, full wave with a center tap, full wave with a bridge), with an optional
//! filter capacitor across the load. The page gives the secondary and output voltages, the
//! ripple, the diode ratings and the load current, and plots the secondary and output waveforms
//! over two cycles instead of a Bode curve: a rectifier has no frequency response to speak of.
//!
//! The frequency field is the mains frequency. QSPICE can run the waveform (the diodes are
//! real SPICE diodes) but not a frequency sweep, which means nothing for a nonlinear circuit.
use super::calc_page::{Circuit, FieldSpec, Fields};
use crate::model::supply::{PowerSupply, Rectifier, SupplyInput, SupplyOperatingPoint};
use crate::model::units::VoltageKind;
use crate::netlist::{self, Plan};
use crate::plot::{Model, TraceRole, Wave, WaveTrace};
use crate::practice::si;
use iced::widget::{text, Column};

pub struct SupplyPage;

impl Circuit for SupplyPage {
    type Input = PowerSupply;
    type Op = SupplyOperatingPoint;
    type Output = Rectifier;

    const BREADCRUMB: &'static str = "RC FILTER LAB / CALCULATE / SUPPLY";
    const RESULTS_TITLE: &'static str = "POWER SUPPLY";
    const RESULTS_HEIGHT: Option<f32> = None;
    const WAVEFORM: bool = true;
    const AC_SWEEP: bool = false;
    const FIELDS: &'static [FieldSpec] = &[
        FieldSpec::frequency(|| SupplyInput::default().frequency_hz),
        FieldSpec::voltage("Primary voltage", || SupplyInput::default().primary_rms),
        FieldSpec::new("ratio", "Turns ratio", "Turns ratio Np:Ns", || {
            SupplyInput::default().ratio
        }),
        FieldSpec::diode("Diode drop", || SupplyInput::default().diode_drop_v),
        FieldSpec::new("load", "Load", "Load (Ω)", || {
            SupplyInput::default().load_ohm
        }),
        FieldSpec::new(
            "filter",
            "Filter capacitor",
            "Filter C (F), 0 = none",
            || SupplyInput::default().filter_f,
        ),
    ];
    const OUTPUTS: &'static [Rectifier] = &Rectifier::ALL;

    fn default_output() -> Rectifier {
        Rectifier::HalfWave
    }

    fn schematic_file(output: Rectifier) -> &'static str {
        match output {
            Rectifier::HalfWave => "supply_half.qsch",
            Rectifier::CenterTap => "supply_center_tap.qsch",
            Rectifier::Bridge => "supply_bridge.qsch",
        }
    }

    fn subtitle(output: Rectifier) -> &'static str {
        match output {
            Rectifier::HalfWave => "Half wave rectifier",
            Rectifier::CenterTap => "Full wave rectifier, center-tapped transformer",
            Rectifier::Bridge => "Full wave rectifier, bridge",
        }
    }

    fn drawing_gap(_: &Self::Input) -> Option<&'static str> {
        Some("the supply drawing has no filter capacitor or diode model")
    }

    fn build(f: &Fields, output: Rectifier) -> PowerSupply {
        PowerSupply {
            input: SupplyInput {
                primary_rms: f.get("voltage"),
                ratio: f.get("ratio"),
                frequency_hz: f.get("frequency"),
                diode_drop_v: f.get("diode"),
                load_ohm: f.get("load"),
                filter_f: f.get("filter"),
            },
            rectifier: output,
        }
    }

    fn validate(input: &PowerSupply) -> Result<(), String> {
        input.validate()
    }

    fn operating_point(input: &PowerSupply, _hz: f64) -> Result<SupplyOperatingPoint, String> {
        input.operating_point()
    }

    /// There is no Bode curve: the page draws [`waveform`](Self::waveform) instead.
    fn model(_: PowerSupply) -> Option<Model> {
        None
    }

    fn waveform(input: &PowerSupply) -> Option<Wave> {
        let w = input.waveforms().ok()?;
        let op = input.operating_point().ok()?;
        Some(Wave {
            duration_s: w.duration_s,
            traces: vec![
                WaveTrace {
                    name: "Secondary",
                    role: TraceRole::Source,
                    points: w.secondary,
                },
                WaveTrace {
                    name: "Output",
                    role: TraceRole::Output,
                    points: w.output,
                },
            ],
            levels: vec![(op.dc_out, "Vdc".into())],
        })
    }

    fn netlist(input: &PowerSupply, plan: &Plan) -> String {
        netlist::supply(input, plan)
    }

    fn result_lines<'a, M: 'a>(
        op: SupplyOperatingPoint,
        _: VoltageKind,
        lines: Column<'a, M>,
    ) -> Column<'a, M> {
        let line = |s: String| text(s).size(12);
        let mut lines = lines
            .push(line(format!("Vs: {}", si(op.secondary_rms, "V RMS"))))
            .push(line(format!("Vs peak: {}", si(op.secondary_peak, "V"))));
        if op.rectifier == Rectifier::CenterTap {
            lines = lines.push(line(format!("Vpk per half: {}", si(op.section_peak, "V"))));
        }
        lines = lines
            .push(line(format!("Vp(out): {}", si(op.peak_out, "V"))))
            .push(line(format!(
                "Ripple frequency: {}",
                si(op.ripple_hz, "Hz")
            )));
        lines = match op.ripple {
            Some(r) => {
                let mut l = lines
                    .push(line(format!("Vdc (filtered): {}", si(op.dc_out, "V"))))
                    .push(line(format!("Vr (pp): {}", si(r.peak_to_peak, "V"))))
                    .push(line(format!("Ripple factor: {:.2} %", r.factor * 100.0)))
                    .push(line(format!(
                        "Vdc without filter: {}",
                        si(op.unfiltered_dc, "V")
                    )));
                if r.sags_to_zero {
                    l = l.push(line(
                        "The capacitor is too small: the output falls to zero between peaks, \
                         so these are only bounds."
                            .to_string(),
                    ));
                }
                l
            }
            None => lines
                .push(line(format!("Vdc (average): {}", si(op.dc_out, "V"))))
                .push(line(format!(
                    "Vrms (output): {}",
                    si(op.unfiltered_rms, "V")
                )))
                .push(line(format!(
                    "Ripple factor: {:.2}",
                    op.unfiltered_ripple_factor
                ))),
        };
        lines
            .push(line(format!("I load (dc): {}", si(op.load_current, "A"))))
            .push(line(format!("P out (dc): {}", si(op.dc_power, "W"))))
            .push(line(format!("PIV per diode: {}", si(op.piv, "V"))))
            .push(line(format!(
                "I primary (≈): {}",
                si(op.primary_current_rms, "A")
            )))
    }
}
