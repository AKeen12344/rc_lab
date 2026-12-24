//! Power supply page: a transformer feeding a rectifier and a filter, each picked from its own
//! dropdown: half wave, full wave with a center tap or full wave with a bridge, then no filter,
//! a capacitor, an inductor, a C-L-C or C-R-C Pi filter or a Zener regulator. The page gives the secondary and output voltages, the
//! ripple, the diode ratings and the load current, and plots the secondary and output waveforms
//! over two cycles instead of a Bode curve: a rectifier has no frequency response to speak of.
//!
//! The frequency field is the mains frequency. QSPICE can run the waveform (the diodes are
//! real SPICE diodes) but not a frequency sweep, which means nothing for a nonlinear circuit.
use super::calc_page::{Choice, Circuit, FieldSpec, Fields, Picker};
use crate::model::supply::{Filter, PowerSupply, Rectifier, SupplyInput, SupplyOperatingPoint};
use crate::model::units::VoltageKind;
use crate::netlist::{self, Plan};
use crate::plot::{Model, TraceRole, Wave, WaveTrace};
use crate::practice::si;
use iced::widget::{text, Column};

pub struct SupplyPage;

/// What the page is showing: a rectifier and the filter behind it.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct SupplyKind {
    pub rectifier: Rectifier,
    pub filter: Filter,
}

impl std::fmt::Display for SupplyKind {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "{}, {}", self.rectifier, self.filter)
    }
}

const fn kind(rectifier: Rectifier, filter: Filter) -> SupplyKind {
    SupplyKind { rectifier, filter }
}

/// Every rectifier with every filter.
const KINDS: [SupplyKind; 18] = {
    let mut out = [kind(Rectifier::HalfWave, Filter::None); 18];
    let mut i = 0;
    while i < out.len() {
        out[i] = kind(Rectifier::ALL[i / 6], Filter::ALL[i % 6]);
        i += 1;
    }
    out
};

impl Circuit for SupplyPage {
    type Input = PowerSupply;
    type Op = SupplyOperatingPoint;
    type Output = SupplyKind;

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
        FieldSpec::new("filter", "Capacitor C1", "Capacitor C1 (F)", || {
            SupplyInput::default().filter_f
        }),
        FieldSpec::new("inductance", "Inductance", "Inductor L (H)", || {
            SupplyInput::default().inductance_h
        }),
        FieldSpec::new("filter2", "Capacitor C2", "Capacitor C2 (F)", || {
            SupplyInput::default().filter2_f
        }),
        FieldSpec::new("series", "Series resistor", "Series Rs (Ω)", || {
            SupplyInput::default().series_ohm
        }),
        FieldSpec::new("zener", "Zener voltage", "Zener Vz (V)", || {
            SupplyInput::default().zener_v
        }),
    ];
    const OUTPUTS: &'static [SupplyKind] = &KINDS;

    fn default_output() -> SupplyKind {
        kind(Rectifier::HalfWave, Filter::Capacitor)
    }

    fn pickers(output: SupplyKind) -> Vec<Picker<SupplyKind>> {
        let rectifiers = Rectifier::ALL.map(|r| Choice {
            label: r.label(),
            value: kind(r, output.filter),
        });
        let filters = Filter::ALL.map(|f| Choice {
            label: f.label(),
            value: kind(output.rectifier, f),
        });
        vec![
            ("Rectifier", rectifiers.to_vec()),
            ("Filter", filters.to_vec()),
        ]
    }

    fn shows_field(output: SupplyKind, key: &str) -> bool {
        match key {
            "filter" => output.filter.has_input_capacitor(),
            "inductance" => output.filter.has_inductor(),
            "filter2" => matches!(output.filter, Filter::Pi | Filter::PiRc),
            "series" => matches!(output.filter, Filter::PiRc | Filter::Zener),
            "zener" => output.filter == Filter::Zener,
            _ => true,
        }
    }

    fn schematic_file(output: SupplyKind) -> &'static str {
        use Filter as F;
        use Rectifier as R;
        match (output.rectifier, output.filter) {
            (R::HalfWave, F::None) => "supply_half.qsch",
            (R::HalfWave, F::Capacitor) => "supply_half_c.qsch",
            (R::HalfWave, F::Inductor) => "supply_half_l.qsch",
            (R::HalfWave, F::Pi) => "supply_half_pi.qsch",
            (R::HalfWave, F::PiRc) => "supply_half_rc.qsch",
            (R::HalfWave, F::Zener) => "supply_half_zener.qsch",
            (R::CenterTap, F::None) => "supply_center_tap.qsch",
            (R::CenterTap, F::Capacitor) => "supply_center_tap_c.qsch",
            (R::CenterTap, F::Inductor) => "supply_center_tap_l.qsch",
            (R::CenterTap, F::Pi) => "supply_center_tap_pi.qsch",
            (R::CenterTap, F::PiRc) => "supply_center_tap_rc.qsch",
            (R::CenterTap, F::Zener) => "supply_center_tap_zener.qsch",
            (R::Bridge, F::None) => "supply_bridge.qsch",
            (R::Bridge, F::Capacitor) => "supply_bridge_c.qsch",
            (R::Bridge, F::Inductor) => "supply_bridge_l.qsch",
            (R::Bridge, F::Pi) => "supply_bridge_pi.qsch",
            (R::Bridge, F::PiRc) => "supply_bridge_rc.qsch",
            (R::Bridge, F::Zener) => "supply_bridge_zener.qsch",
        }
    }

    fn subtitle(output: SupplyKind) -> &'static str {
        match output.rectifier {
            Rectifier::HalfWave => "Half wave rectifier",
            Rectifier::CenterTap => "Full wave rectifier, center-tapped transformer",
            Rectifier::Bridge => "Full wave rectifier, bridge",
        }
    }

    fn drawing_gap(_: &Self::Input) -> Option<&'static str> {
        Some("the supply drawing has no filter capacitor or diode model")
    }

    fn build(f: &Fields, output: SupplyKind) -> PowerSupply {
        PowerSupply {
            input: SupplyInput {
                primary_rms: f.get("voltage"),
                ratio: f.get("ratio"),
                frequency_hz: f.get("frequency"),
                diode_drop_v: f.get("diode"),
                load_ohm: f.get("load"),
                filter_f: f.get("filter"),
                inductance_h: f.get("inductance"),
                filter2_f: f.get("filter2"),
                series_ohm: f.get("series"),
                zener_v: f.get("zener"),
            },
            rectifier: output.rectifier,
            filter: output.filter,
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
            tau_s: None,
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
                let mut l = lines.push(line(format!("Vdc (load): {}", si(op.dc_out, "V"))));
                if let Some(pp) = op.input_ripple_pp {
                    if op.filter != Filter::Capacitor {
                        l = l.push(line(format!("Vr on C1 (pp): {}", si(pp, "V"))));
                    }
                }
                l = l
                    .push(line(format!("Vr out (pp): {}", si(r.peak_to_peak, "V"))))
                    .push(line(format!("Vr out (rms): {}", si(r.rms, "V"))))
                    .push(line(format!("Ripple factor: {:.3} %", r.factor * 100.0)))
                    .push(line(format!(
                        "Vdc without filter: {}",
                        si(op.unfiltered_dc, "V")
                    )));
                if r.sags_to_zero {
                    l = l.push(line(
                        "C1 is too small: it empties between peaks, so these are only bounds."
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
        if let Some(drop) = op.series_drop_v {
            lines = lines
                .push(line(format!("Vdc on C1: {}", si(op.dc_out + drop, "V"))))
                .push(line(format!("Drop across Rs: {}", si(drop, "V"))))
                .push(line(format!(
                    "P Rs (dc): {}",
                    si(drop * op.load_current, "W")
                )));
        }
        if let Some(z) = op.regulator {
            lines = lines
                .push(line(format!("Vdc on C1: {}", si(z.input_dc, "V"))))
                .push(line(format!("I through Rs: {}", si(z.series_current, "A"))))
                .push(line(format!("I Zener: {}", si(z.zener_current, "A"))))
                .push(line(format!("P Zener: {}", si(z.zener_power, "W"))))
                .push(line(format!("P Rs: {}", si(z.series_power, "W"))));
            if !z.regulating {
                lines = lines.push(line(
                    "Not regulating: Rs passes too little current at the ripple's trough."
                        .to_string(),
                ));
            }
        }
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
