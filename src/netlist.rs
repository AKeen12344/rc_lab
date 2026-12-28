//! SPICE netlists for the calculator circuits, built from the same values the pages hold.
//!
//! Pure text: no Iced, no QSPICE. Node names match the schematics (`N01` is the source side,
//! `Vout` the tap). The tests below solve each netlist as a small AC circuit and compare it with
//! the calculator model, so a wrong topology fails here rather than in QSPICE.
use crate::model::capnet::{CapTopology, CapacitorNetwork};
use crate::model::charge::ChargeInput;
use crate::model::coupled::CoupledInput;
use crate::model::divider::DividerInput;
use crate::model::indnet::{IndTopology, InductorNetwork};
use crate::model::lcr::{LcrInput, LcrOutput};
use crate::model::rc::{FilterInput, RcOutput};
use crate::model::reactance::{CapacitorInput, InductorInput, XlcrInput};
use crate::model::rl::{RlInput, RlOutput};
use crate::model::supply::{Filter, PowerSupply, Rectifier};
use crate::model::transformer::{TransformerMode, TransformerNetwork};
use crate::model::transistor::{PwmTiming, SwitchInput};
use std::f64::consts::SQRT_2;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Analysis {
    /// Frequency sweep: the Bode plot.
    Ac,
    /// Time waveform at the entered frequency and voltage.
    Transient,
}

#[derive(Debug, Clone, Copy)]
pub struct Plan {
    pub analysis: Analysis,
    /// The page's operating frequency; the transient runs at this frequency.
    pub frequency_hz: f64,
    /// Start and stop of the AC sweep.
    pub sweep_hz: (f64, f64),
}

/// A SPICE number. `{:e}` is exact and every SPICE reads it (`1e-4`, `4.7e-6`).
fn n(x: f64) -> String {
    format!("{x:e}")
}

/// Title, source, parts, plots, analysis. `vrms` is the page's voltage, as RMS.
fn deck(title: &str, plan: &Plan, vrms: f64, parts: Vec<String>) -> String {
    let mut out = vec![format!("* {title}")];
    out.push(match plan.analysis {
        // The AC magnitude is the entered RMS voltage, so Vout reads as RMS like the page.
        Analysis::Ac => format!("V1 N01 0 AC ={vrms}"),
        Analysis::Transient => format!("V1 N01 0 SIN(0 {} {})", vrms * SQRT_2, plan.frequency_hz),
    });
    out.extend(parts);
    out.push(".plot v(Vout)".into());
    match plan.analysis {
        Analysis::Ac => {
            let (lo, hi) = plan.sweep_hz;
            out.push(format!(".ac dec 20 {} {}", n(lo), n(hi)));
        }
        Analysis::Transient => {
            out.push(".plot v(N01)".into());
            // Ten cycles of the source.
            out.push(format!(".tran {}", n(10.0 / plan.frequency_hz)));
        }
    }
    out.push(".end".into());
    out.join("\n") + "\n"
}

/// An NPN low-side switch driven by a PWM square wave from 0 V to Vin, run as a transient
/// over five PWM cycles.
pub fn transistor_switch(s: &SwitchInput, t: &PwmTiming) -> String {
    let edge = n(t.edge_s());
    [
        "* Transistor switch".to_string(),
        format!("VCC VCC 0 {}", n(s.supply_v())),
        format!(
            "VIN N01 0 PULSE({} {} 0 {edge} {edge} {} {})",
            n(s.drive_low_v()),
            n(s.drive_v()),
            n(t.on_s()),
            n(t.period_s())
        ),
        format!("RB N01 B {}", n(s.base_ohm())),
        format!("RL VCC Vout {}", n(s.load_ohm())),
        "Q1 Vout B 0 QSW".to_string(),
        format!(".model QSW NPN(BF={})", n(s.beta())),
        ".plot v(Vout)".to_string(),
        ".plot v(N01)".to_string(),
        format!(".tran {}", n(5.0 * t.period_s())),
        ".end".to_string(),
    ]
    .join("\n")
        + "\n"
}

/// A PNP high-side switch: the emitter on the supply, the load from the collector to ground,
/// driven by a PWM square wave. It conducts while the drive is low.
pub fn transistor_switch_pnp(s: &SwitchInput, t: &PwmTiming) -> String {
    let edge = n(t.edge_s());
    [
        "* PNP high-side switch".to_string(),
        format!("VCC VCC 0 {}", n(s.supply_v())),
        format!(
            "VIN N01 0 PULSE({} {} 0 {edge} {edge} {} {})",
            n(s.drive_low_v()),
            n(s.drive_v()),
            n(t.on_s()),
            n(t.period_s())
        ),
        format!("RB N01 B {}", n(s.base_ohm())),
        "Q1 Vout B VCC QSW".to_string(),
        format!("RL Vout 0 {}", n(s.load_ohm())),
        format!(".model QSW PNP(BF={})", n(s.beta())),
        ".plot v(Vout)".to_string(),
        ".plot v(N01)".to_string(),
        format!(".tran {}", n(5.0 * t.period_s())),
        ".end".to_string(),
    ]
    .join("\n")
        + "\n"
}

/// A capacitor charging or discharging through a resistor from a DC supply. `.ic` holds the
/// capacitor at its starting voltage for the operating point and lets go at t = 0; without
/// it, a DC source would start with the capacitor already settled.
pub fn capacitor_charge(s: &ChargeInput, stop_s: f64) -> String {
    [
        "* Capacitor charge".to_string(),
        format!("V1 N01 0 {}", n(s.supply_v())),
        format!("R1 N01 Vout {}", n(s.resistance_ohm())),
        format!("C1 Vout 0 {}", n(s.capacitance_f())),
        format!(".ic V(Vout)={}", n(s.start_v())),
        ".plot v(Vout)".to_string(),
        ".plot v(N01)".to_string(),
        format!(".tran {}", n(stop_s)),
        ".end".to_string(),
    ]
    .join("\n")
        + "\n"
}

/// An inductor with its winding resistance in series, from `a` to `b`. No resistor is written
/// when the winding is 0, because SPICE rejects a 0 Ω resistor.
fn inductor(tag: &str, a: &str, b: &str, l: f64, winding: f64) -> Vec<String> {
    if winding > 0.0 {
        vec![
            format!("L{tag} {a} N{tag}w {}", n(l)),
            format!("RW{tag} N{tag}w {b} {}", n(winding)),
        ]
    } else {
        vec![format!("L{tag} {a} {b} {}", n(l))]
    }
}

/// A capacitor with its ESR in series, from `a` to `b`, exactly like [`inductor`]: no
/// resistor is written when the ESR is 0, because SPICE rejects a 0 Ω resistor.
fn capacitor(tag: &str, a: &str, b: &str, c: f64, esr: f64) -> Vec<String> {
    if esr > 0.0 {
        vec![
            format!("C{tag} {a} N{tag}e {}", n(c)),
            format!("RE{tag} N{tag}e {b} {}", n(esr)),
        ]
    } else {
        vec![format!("C{tag} {a} {b} {}", n(c))]
    }
}

pub fn divider(i: &DividerInput, duration_s: f64) -> String {
    [
        "* DC voltage divider".to_string(),
        format!("V1 N01 0 {}", n(i.supply_v())),
        format!("R1 N01 Vout {}", n(i.r1_ohm())),
        format!("R2 Vout 0 {}", n(i.r2_ohm())),
        ".plot v(Vout)".to_string(),
        ".plot v(N01)".to_string(),
        format!(".tran {}", n(duration_s)),
        ".end".to_string(),
    ]
    .join("\n")
        + "\n"
}

pub fn rc(i: &FilterInput, plan: &Plan) -> String {
    let (r, c) = (n(i.resistance_ohm()), n(i.capacitance_f()));
    let parts = match i.output {
        RcOutput::HighPass => vec![format!("C1 N01 Vout {c}"), format!("R1 Vout 0 {r}")],
        RcOutput::LowPass => vec![format!("R1 N01 Vout {r}"), format!("C1 Vout 0 {c}")],
    };
    deck("RC filter", plan, i.voltage_rms(), parts)
}

pub fn rl(i: &RlInput, plan: &Plan) -> String {
    let r = n(i.resistance_ohm());
    let parts = match i.output {
        // Series inductor, output across R.
        RlOutput::LowPass => {
            let mut p = inductor("1", "N01", "Vout", i.inductance_h(), i.winding_ohm());
            p.push(format!("R1 Vout 0 {r}"));
            p
        }
        // Series R, output across the inductor and its winding.
        RlOutput::HighPass => {
            let mut p = vec![format!("R1 N01 Vout {r}")];
            p.extend(inductor(
                "1",
                "Vout",
                "0",
                i.inductance_h(),
                i.winding_ohm(),
            ));
            p
        }
    };
    deck("RL filter", plan, i.voltage_rms(), parts)
}

/// The part sits straight across the source, with a current-sense resistor to ground under it.
/// `Vout` is the voltage across that resistor, so with 1 mΩ it reads the current in the part
/// at 1 mV per ampere. The resistor is far smaller than any reactance the plots cover (≥ 0.1 Ω),
/// so it does not disturb the circuit.
const SENSE_OHM: f64 = 1.0e-3;

pub fn xc(i: &CapacitorInput, plan: &Plan) -> String {
    let mut parts = capacitor("1", "N01", "Vout", i.capacitance_f(), i.esr_ohm());
    parts.push(format!("RS Vout 0 {}", n(SENSE_OHM)));
    deck("Capacitor reactance", plan, i.voltage_rms(), parts)
}

pub fn xl(i: &InductorInput, plan: &Plan) -> String {
    let mut parts = inductor("1", "N01", "Vout", i.inductance_h(), i.winding_ohm());
    parts.push(format!("RS Vout 0 {}", n(SENSE_OHM)));
    deck("Inductor reactance", plan, i.voltage_rms(), parts)
}

/// Series R - L - C across the source, with the sense resistor reading the loop
/// current. The R is written only when it is non-zero (SPICE rejects a 0 Ω resistor),
/// which collapses its node exactly like [`inductor`]'s winding does.
pub fn xlcr(i: &XlcrInput, plan: &Plan) -> String {
    let mut parts = Vec::new();
    let start = if i.resistance_ohm() > 0.0 {
        parts.push(format!("R1 N01 NR {}", n(i.resistance_ohm())));
        "NR"
    } else {
        "N01"
    };
    parts.extend(inductor("1", start, "NC", i.inductance_h(), 0.0));
    parts.push(format!("C1 NC Vout {}", n(i.capacitance_f())));
    parts.push(format!("RS Vout 0 {}", n(SENSE_OHM)));
    deck("Series RLC impedance", plan, i.voltage_rms(), parts)
}

pub fn cap_combo(i: &CapacitorNetwork, plan: &Plan) -> String {
    // Same shape as the reactance deck: the network hangs off the source, and the 1 mΩ
    // sense resistor reads its current at 1 mV per ampere.
    let c: Vec<String> = i.parts().iter().map(|v| n(*v)).collect();
    let last = c.len() - 1;
    let mut parts = Vec::new();
    match i.topology {
        // 1 — 2 — … — n, end to end: node k to node k+1, the last one into Vout.
        CapTopology::Series => {
            for (k, v) in c.iter().enumerate() {
                let to = if k == last {
                    "Vout".to_string()
                } else {
                    format!("N{:02}", k + 2)
                };
                parts.push(format!("C{} N{:02} {to} {v}", k + 1, k + 1));
            }
        }
        CapTopology::Parallel => {
            for (k, v) in c.iter().enumerate() {
                parts.push(format!("C{} N01 Vout {v}", k + 1));
            }
        }
        // The series pair (C1, C2) in parallel with C3.
        CapTopology::SeriesPair => {
            parts.push(format!("C1 N01 N02 {}", c[0]));
            parts.push(format!("C2 N02 Vout {}", c[1]));
            parts.push(format!("C3 N01 Vout {}", c[2]));
        }
        // C1 in series with a bank of parallel capacitors C2 … Cn.
        CapTopology::SeriesBank => {
            parts.push(format!("C1 N01 N02 {}", c[0]));
            for (k, v) in c.iter().enumerate().skip(1) {
                parts.push(format!("C{} N02 Vout {v}", k + 1));
            }
        }
    }
    parts.push(format!("RS Vout 0 {}", n(SENSE_OHM)));
    deck("Capacitor network", plan, i.voltage_rms(), parts)
}

pub fn ind_combo(i: &InductorNetwork, plan: &Plan) -> String {
    let count = i.count;
    let last = count - 1;
    // An ideal network has no winding resistance to model; the coils are bare.
    let coil =
        |k: usize, from: &str, to: &str| inductor(&(k + 1).to_string(), from, to, i.value(k), 0.0);
    let mut parts = Vec::new();
    match i.topology {
        // 1 — 2 — … — n, end to end: node k to node k+1, the last one into Vout.
        IndTopology::Series => {
            for k in 0..count {
                let from = format!("N{:02}", k + 1);
                let to = if k == last {
                    "Vout".to_string()
                } else {
                    format!("N{:02}", k + 2)
                };
                parts.extend(coil(k, &from, &to));
            }
        }
        IndTopology::Parallel => {
            for k in 0..count {
                parts.extend(coil(k, "N01", "Vout"));
            }
        }
        // The series pair (L1, L2) in parallel with L3.
        IndTopology::SeriesPair => {
            parts.extend(coil(0, "N01", "N02"));
            parts.extend(coil(1, "N02", "Vout"));
            parts.extend(coil(2, "N01", "Vout"));
        }
        // L1 in series with a bank of parallel inductors L2 … Ln.
        IndTopology::SeriesBank => {
            parts.extend(coil(0, "N01", "N02"));
            for k in 1..count {
                parts.extend(coil(k, "N02", "Vout"));
            }
        }
    }
    parts.push(format!("RS Vout 0 {}", n(SENSE_OHM)));
    deck("Inductor network", plan, i.voltage_rms(), parts)
}

/// The centre-tapped transformer as two coupled half-secondaries. SPICE has no ideal
/// transformer: the ratio comes from coupling real inductors with k = 1, whose inductances
/// stand in for the turns (Ls_full = Lp / ratio²). The primary inductance is a fixture
/// 10 H so the magnetising current stays small next to the reflected load over the sweep.
pub fn transformer(net: &TransformerNetwork, plan: &Plan) -> String {
    let i = &net.input;
    // Fixture primary inductance, documented: an ideal coupling (K = 1) makes the
    // exact value irrelevant to the voltages and currents.
    let lp = 10.0;
    let ls_full = lp / (i.ratio() * i.ratio());
    let mut parts = vec![format!("L1 N01 0 {}", n(lp))];
    match net.mode {
        TransformerMode::CentreTap => {
            let ls_half = ls_full / 2.0;
            // The tap is grounded, so each half swings either side of ground, 180°
            // apart.
            parts.extend([
                format!("L2 Vout 0 {}", n(ls_half)),
                format!("L3 0 N03 {}", n(ls_half)),
                "K1 L1 L2 L3 1".to_string(),
                // One half's load, across which Vout is plotted.
                format!("RL Vout 0 {}", n(i.load_ohm())),
            ]);
        }
        TransformerMode::Simple => {
            // One secondary winding, one end grounded, one load across it.
            parts.extend([
                format!("L2 Vout 0 {}", n(ls_full)),
                "K1 L1 L2 1".to_string(),
                format!("RL Vout 0 {}", n(i.load_ohm())),
            ]);
        }
    }
    deck("Transformer", plan, i.primary_rms(), parts)
}

pub fn lcr(i: &LcrInput, plan: &Plan) -> String {
    let (r, c) = (n(i.resistance_ohm()), n(i.capacitance_f()));
    let l = |a: &str, b: &str| inductor("1", a, b, i.inductance_h(), i.winding_ohm());
    // One loop of R, L (with winding) and C; where Vout sits and where the loop meets ground
    // is what picks the response.
    let parts = match i.output {
        LcrOutput::BandPass => {
            let mut p = l("N01", "N02");
            p.extend([format!("C1 N02 Vout {c}"), format!("R1 Vout 0 {r}")]);
            p
        }
        LcrOutput::LowPass => {
            let mut p = vec![format!("R1 N01 N02 {r}")];
            p.extend(l("N02", "Vout"));
            p.push(format!("C1 Vout 0 {c}"));
            p
        }
        LcrOutput::HighPass => {
            let mut p = vec![format!("R1 N01 N02 {r}"), format!("C1 N02 Vout {c}")];
            p.extend(l("Vout", "0"));
            p
        }
        LcrOutput::BandStop => {
            let mut p = vec![format!("R1 N01 Vout {r}")];
            p.extend(l("Vout", "N02"));
            p.push(format!("C1 N02 0 {c}"));
            p
        }
    };
    deck("Series LCR filter", plan, i.voltage_rms(), parts)
}

pub fn coupled(i: &CoupledInput, plan: &Plan) -> String {
    let mut parts = vec![
        format!("R1 N01 N02 {}", n(i.r1_ohm())),
        format!("C1 N02 N03 {}", n(i.c1_f())),
        format!("R2 N03 Vout {}", n(i.r2_ohm())),
        format!("R5 Vout Vdc {}", n(i.r5_ohm())),
        format!("V2 Vdc 0 {}", n(i.vdc())),
    ];
    // R3 = 0 puts C2's junction on Vout itself.
    let junction = if i.r3_ohm() > 0.0 {
        parts.push(format!("R3 Vout N04 {}", n(i.r3_ohm())));
        "N04"
    } else {
        "Vout"
    };
    parts.push(format!("R4 {junction} 0 {}", n(i.r4_ohm())));
    parts.push(format!("C2 {junction} 0 {}", n(i.c2_f())));
    deck("AC-coupled bias network", plan, i.ac_rms(), parts)
}

/// A transformer-fed rectifier, with the filter capacitor and the load on `Vout`. Only the
/// transient is meaningful: with diodes in it the circuit is nonlinear, so the AC deck is built
/// (so every page has one) but the page does not offer it.
///
/// The transformer is the coupled inductors of [`transformer`] (k = 1, Ls = Lp / ratio²). Here
/// the primary is made large enough that its magnetizing reactance at the mains frequency is a
/// hundred times the load as the primary sees it, so it draws almost no current of its own. The
/// diode model's saturation current is set so it drops `diode_drop_v` at the peak load current;
/// at the larger pulses of a filtered supply a real diode drops somewhat more.
pub fn supply(net: &PowerSupply, plan: &Plan) -> String {
    let i = &net.input;
    let reflected_ohm = i.load_ohm() * i.ratio() * i.ratio();
    let lp = (100.0 * reflected_ohm / (2.0 * std::f64::consts::PI * i.frequency_hz())).max(1.0);
    let ls = lp / (i.ratio() * i.ratio());
    let mut parts = vec![format!("L1 N01 0 {}", n(lp))];
    // With a filter the rectifier feeds `Rect`, and the filter leads on to `Vout`.
    let rect = match net.filter {
        Filter::None | Filter::Capacitor => "Vout",
        Filter::Inductor | Filter::Pi | Filter::PiRc | Filter::Zener => "Rect",
    };
    match net.rectifier {
        Rectifier::HalfWave => parts.extend([
            format!("L2 S1 0 {}", n(ls)),
            "K1 L1 L2 1".to_string(),
            format!("D1 S1 {rect} DX"),
        ]),
        Rectifier::CenterTap => parts.extend([
            // The tap is grounded: each half swings either side of ground, 180° apart.
            format!("L2 S1 0 {}", n(ls / 2.0)),
            format!("L3 0 S2 {}", n(ls / 2.0)),
            "K1 L1 L2 L3 1".to_string(),
            format!("D1 S1 {rect} DX"),
            format!("D2 S2 {rect} DX"),
        ]),
        Rectifier::Bridge => parts.extend([
            // The secondary floats; the diodes tie both ends to the output and to ground.
            format!("L2 S1 S2 {}", n(ls)),
            "K1 L1 L2 1".to_string(),
            format!("D1 S1 {rect} DX"),
            format!("D2 S2 {rect} DX"),
            "D3 0 S1 DX".to_string(),
            "D4 0 S2 DX".to_string(),
        ]),
    }
    parts.push(format!("RL Vout 0 {}", n(i.load_ohm())));
    if net.filter.has_input_capacitor() {
        parts.push(format!("C1 {rect} 0 {}", n(i.filter_f())));
    }
    match net.filter {
        Filter::None | Filter::Capacitor => {}
        // Lf and not L4: L1 to L3 are the transformer's windings.
        Filter::Inductor => parts.push(format!("Lf Rect Vout {}", n(i.inductance_h()))),
        Filter::Pi => parts.extend([
            format!("Lf Rect Vout {}", n(i.inductance_h())),
            format!("C2 Vout 0 {}", n(i.filter2_f())),
        ]),
        Filter::PiRc => parts.extend([
            format!("RS Rect Vout {}", n(i.series_ohm())),
            format!("C2 Vout 0 {}", n(i.filter2_f())),
        ]),
        // The Zener is a diode used backwards, breaking down at its own voltage.
        Filter::Zener => parts.extend([
            format!("RS Rect Vout {}", n(i.series_ohm())),
            "DZ 0 Vout DZEN".to_string(),
            format!(".model DZEN D(BV={} IBV=5m)", n(i.zener_v())),
        ]),
    }
    // Is for a drop of Vf at the peak load current: Id = Is (e^(Vf/Vt) - 1), Vt = 25.85 mV. A
    // drop of 0 is not a diode, so a small one stands in.
    let peak_load_a = (net.peak_out() / i.load_ohm()).max(1e-6);
    let is = peak_load_a / ((i.diode_drop_v().max(0.05) / 0.02585).exp() - 1.0);
    parts.push(format!(".model DX D(Is={} N=1)", n(is)));
    deck("Power supply", plan, i.primary_rms(), parts)
}

#[cfg(test)]
mod tests {
    #[test]
    fn the_transistor_switch_deck_drives_the_base_through_its_resistor() {
        let timing = super::PwmTiming::square(1000.0);
        let deck = super::transistor_switch(&Default::default(), &timing);
        for part in [
            "VCC VCC 0 1.2e1",
            "RB N01 B 1e3",
            "RL VCC Vout 1.2e2",
            "Q1 Vout B 0 QSW",
            "NPN(BF=1e2)",
            ".tran 5e-3",
        ] {
            assert!(deck.contains(part), "{part}: {deck}");
        }
    }

    #[test]
    fn the_transistor_switch_deck_uses_the_drives_low_level() {
        let timing = super::PwmTiming::square(1000.0);
        let input = crate::model::transistor::SwitchInput::default().with_drive_low_v(1.0);
        let deck = super::transistor_switch(&input, &timing);
        assert!(
            deck.contains(&format!("PULSE({} ", super::n(1.0))),
            "{deck}"
        );
    }

    use super::*;
    use crate::model::transformer::TransformerInput;
    use std::collections::HashMap;
    use std::ops::{Add, Div, Mul, Sub};

    // --- a small AC circuit solver, only to check the netlists above -------------------------

    #[derive(Clone, Copy, Debug, PartialEq)]
    struct Z(f64, f64);
    impl Add for Z {
        type Output = Z;
        fn add(self, o: Z) -> Z {
            Z(self.0 + o.0, self.1 + o.1)
        }
    }
    impl Sub for Z {
        type Output = Z;
        fn sub(self, o: Z) -> Z {
            Z(self.0 - o.0, self.1 - o.1)
        }
    }
    impl Mul for Z {
        type Output = Z;
        fn mul(self, o: Z) -> Z {
            Z(self.0 * o.0 - self.1 * o.1, self.0 * o.1 + self.1 * o.0)
        }
    }
    impl Div for Z {
        type Output = Z;
        fn div(self, o: Z) -> Z {
            let d = o.0 * o.0 + o.1 * o.1;
            Z(
                (self.0 * o.0 + self.1 * o.1) / d,
                (self.1 * o.0 - self.0 * o.1) / d,
            )
        }
    }

    /// Parse a netlist the way a SPICE does (R, C, L, V only) and return `Vout` at `hz`.
    fn solve(netlist: &str, hz: f64) -> Z {
        let w = 2.0 * std::f64::consts::PI * hz;
        let mut nodes: HashMap<String, usize> = HashMap::new();
        let mut node = |name: &str| -> Option<usize> {
            if name == "0" {
                return None;
            }
            let k = nodes.len();
            Some(*nodes.entry(name.to_ascii_lowercase()).or_insert(k))
        };
        // (kind, a, b, value, ac magnitude for sources)
        let mut parts: Vec<(char, Option<usize>, Option<usize>, f64)> = Vec::new();
        for line in netlist.lines() {
            let t: Vec<&str> = line.split_whitespace().collect();
            if t.is_empty() || line.starts_with('*') || line.starts_with('.') {
                continue;
            }
            let kind = t[0].chars().next().unwrap().to_ascii_uppercase();
            assert!("RCLV".contains(kind), "unexpected element {line}");
            let (a, b) = (node(t[1]), node(t[2]));
            let value = if kind == 'V' {
                match t.iter().position(|x| x.eq_ignore_ascii_case("AC")) {
                    Some(p) => t[p + 1].trim_start_matches('=').parse().unwrap(),
                    None => 0.0, // a DC source is an AC ground
                }
            } else {
                t[3].parse().unwrap()
            };
            parts.push((kind, a, b, value));
        }
        let vout = nodes["vout"];
        let sources = parts.iter().filter(|p| p.0 == 'V').count();
        let size = nodes.len() + sources;
        let mut m = vec![vec![Z(0.0, 0.0); size + 1]; size];
        let mut next_src = nodes.len();
        for &(kind, a, b, value) in &parts {
            if kind == 'V' {
                let row = next_src;
                next_src += 1;
                for (node, sign) in [(a, 1.0), (b, -1.0)] {
                    if let Some(k) = node {
                        m[k][row] = m[k][row] + Z(sign, 0.0);
                        m[row][k] = m[row][k] + Z(sign, 0.0);
                    }
                }
                m[row][size] = Z(value, 0.0);
                continue;
            }
            let y = match kind {
                'R' => Z(1.0 / value, 0.0),
                'C' => Z(0.0, w * value),
                _ => Z(1.0, 0.0) / Z(0.0, w * value),
            };
            for (p, q, s) in [(a, a, 1.0), (b, b, 1.0), (a, b, -1.0), (b, a, -1.0)] {
                if let (Some(p), Some(q)) = (p, q) {
                    m[p][q] = m[p][q] + y * Z(s, 0.0);
                }
            }
        }
        // Gaussian elimination with partial pivoting.
        for col in 0..size {
            let pivot = (col..size)
                .max_by(|&x, &y| {
                    let mag = |r: usize| m[r][col].0.hypot(m[r][col].1);
                    mag(x).partial_cmp(&mag(y)).unwrap()
                })
                .unwrap();
            m.swap(col, pivot);
            for row in 0..size {
                if row != col {
                    let f = m[row][col] / m[col][col];
                    #[allow(clippy::needless_range_loop)]
                    for k in col..=size {
                        let sub = f * m[col][k];
                        m[row][k] = m[row][k] - sub;
                    }
                }
            }
        }
        m[vout][size] / m[vout][vout]
    }

    fn plan(analysis: Analysis) -> Plan {
        Plan {
            analysis,
            frequency_hz: 1000.0,
            sweep_hz: (1.0, 1.0e5),
        }
    }

    /// Solved |Vout| and phase against the model (gain × entered RMS voltage).
    fn agrees(netlist: &str, vrms: f64, model_gain: impl Fn(f64) -> (f64, f64)) {
        for hz in [3.0, 47.0, 330.0, 1000.0, 5200.0, 41_000.0] {
            let z = solve(netlist, hz);
            let (gain, phase) = model_gain(hz);
            assert!(
                (z.0.hypot(z.1) - gain * vrms).abs() < 1e-9 * vrms.max(1.0),
                "{hz} Hz gain\n{netlist}"
            );
            let d = (z.1.atan2(z.0).to_degrees() - phase + 180.0).rem_euclid(360.0) - 180.0;
            assert!(d.abs() < 1e-6, "{hz} Hz phase {d}\n{netlist}");
        }
    }

    #[test]
    fn divider_netlist_uses_a_dc_source_and_the_two_resistors() {
        let input = crate::model::divider::DividerInput::new(10.0, 1_000.0, 3_000.0);
        let deck = divider(&input, 1.0e-3);
        for line in [
            "V1 N01 0 1e1",
            "R1 N01 Vout 1e3",
            "R2 Vout 0 3e3",
            ".plot v(Vout)",
            ".tran 1e-3",
        ] {
            assert!(deck.contains(line), "{line}: {deck}");
        }
    }

    #[test]
    fn rc_netlists_match_the_model() {
        for output in RcOutput::ALL {
            let i = FilterInput::default()
                .with_voltage_rms(2.0)
                .with_output(output);
            agrees(&rc(&i, &plan(Analysis::Ac)), 2.0, |f| {
                (i.magnitude(f), i.phase_deg(f))
            });
        }
    }

    #[test]
    fn rl_netlists_match_the_model_with_and_without_winding() {
        for output in RlOutput::ALL {
            for winding in [0.0, 5.0, 30.0] {
                let i = RlInput::default()
                    .with_voltage_rms(1.5)
                    .with_winding_ohm(winding)
                    .with_output(output);
                agrees(&rl(&i, &plan(Analysis::Ac)), 1.5, |f| {
                    (i.magnitude(f), i.phase_deg(f))
                });
            }
        }
    }

    #[test]
    fn reactance_netlists_give_the_current_through_the_part() {
        // Vout is the voltage across the 1 mΩ sense resistor, so |Vout| / 1 mΩ is the current
        // the model predicts, and Vout is in phase with it.
        let c = CapacitorInput::default().with_voltage_rms(2.0);
        let net = xc(&c, &plan(Analysis::Ac));
        for hz in [3.0, 47.0, 1000.0, 41_000.0] {
            let z = solve(&net, hz);
            let amps = z.0.hypot(z.1) / SENSE_OHM;
            let want = c.operating_point(hz).unwrap().current_rms;
            assert!(
                (amps / want - 1.0).abs() < 1e-3,
                "{hz} Hz: {amps} vs {want}"
            );
            // Current leads the source (at 0°) by 90° in a capacitor.
            assert!((z.1.atan2(z.0).to_degrees() - 90.0).abs() < 0.1);
        }
        for winding in [0.0, 5.0, 30.0] {
            let l = InductorInput::default()
                .with_voltage_rms(1.5)
                .with_winding_ohm(winding);
            let net = xl(&l, &plan(Analysis::Ac));
            for hz in [3.0, 47.0, 1000.0, 41_000.0] {
                let z = solve(&net, hz);
                let amps = z.0.hypot(z.1) / SENSE_OHM;
                let op = l.operating_point(hz).unwrap();
                assert!(
                    (amps / op.current_rms - 1.0).abs() < 1e-3,
                    "{hz} Hz, Rw {winding}: {amps} vs {}",
                    op.current_rms
                );
                // The current lags the voltage by the impedance angle. At 3 Hz an ideal 10 mH
                // coil is only 0.19 Ω, where the 1 mΩ sense resistor moves the phase by 0.3°.
                let lag = -z.1.atan2(z.0).to_degrees();
                assert!(
                    (lag - op.phase_deg).abs() < 0.5,
                    "{lag} vs {}",
                    op.phase_deg
                );
            }
        }
    }

    #[test]
    fn the_series_rlc_netlist_matches_the_model_around_resonance() {
        // Vout is the voltage across the 1 mΩ sense resistor, so |Vout| / 1 mΩ is the
        // current the model predicts; the current lags the source by the loop's angle.
        let i = XlcrInput::default().with_voltage_rms(1.5);
        let f0 = i.resonant_hz();
        let net = xlcr(&i, &plan(Analysis::Ac));
        for hz in [f0 * 0.3, f0 * 0.9, f0, f0 * 1.1, f0 * 3.0] {
            let z = solve(&net, hz);
            let amps = z.0.hypot(z.1) / SENSE_OHM;
            let op = i.operating_point(hz).unwrap();
            assert!(
                (amps / op.current_rms - 1.0).abs() < 1e-3,
                "{hz} Hz: {amps} vs {}",
                op.current_rms
            );
            let lag = -z.1.atan2(z.0).to_degrees();
            assert!(
                (lag - op.phase_deg).abs() < 0.5,
                "{hz} Hz: {lag} vs {}",
                op.phase_deg
            );
        }
    }

    #[test]
    fn lcr_netlists_match_the_model_for_every_output() {
        for output in LcrOutput::ALL {
            for winding in [0.0, 2.0] {
                let i = LcrInput::default()
                    .with_winding_ohm(winding)
                    .with_output(output);
                agrees(&lcr(&i, &plan(Analysis::Ac)), i.voltage_rms(), |f| {
                    (i.magnitude(f), i.phase_deg(f))
                });
            }
        }
    }

    #[test]
    fn coupled_netlist_matches_the_model_with_r3_zero_and_not() {
        for r3 in [0.0, 324.0] {
            let i = CoupledInput::default().with_r3_ohm(r3);
            agrees(&coupled(&i, &plan(Analysis::Ac)), i.ac_rms(), |f| {
                (i.magnitude(f), i.phase_deg(f))
            });
        }
    }

    #[test]
    fn capacitor_netlists_match_the_model_for_every_topology_and_count() {
        for topology in CapTopology::ALL {
            let (min, max) = topology.limits();
            for count in min..=max {
                let c = CapacitorNetwork::default()
                    .with_voltage_rms(2.0)
                    .with_count(count)
                    .with_topology(topology);
                let net = cap_combo(&c, &plan(Analysis::Ac));
                // One capacitor line per part, and nothing from the spare slots.
                let caps = net.lines().filter(|l| l.starts_with('C')).count();
                assert_eq!(caps, count, "{topology} × {count}\n{net}");
                for hz in [3.0, 47.0, 1000.0, 41_000.0] {
                    let z = solve(&net, hz);
                    let amps = z.0.hypot(z.1) / SENSE_OHM;
                    let want = c.operating_point(hz).unwrap().current_rms;
                    assert!(
                        (amps / want - 1.0).abs() < 1e-3,
                        "{topology} × {count} at {hz} Hz\n{net}"
                    );
                    // Current leads the source by 90° in a capacitor network.
                    assert!(
                        (z.1.atan2(z.0).to_degrees() - 90.0).abs() < 0.5,
                        "{topology} × {count} at {hz} Hz: {}°\n{net}",
                        z.1.atan2(z.0).to_degrees()
                    );
                }
            }
        }
    }

    #[test]
    fn inductor_netlists_match_the_model_for_every_topology_and_count() {
        for topology in IndTopology::ALL {
            let (min, max) = topology.limits();
            for count in min..=max {
                let l = InductorNetwork::default()
                    .with_voltage_rms(1.5)
                    .with_count(count)
                    .with_topology(topology);
                let net = ind_combo(&l, &plan(Analysis::Ac));
                // One inductor line per part, and nothing from the spare slots.
                let coils = net.lines().filter(|l| l.starts_with('L')).count();
                assert_eq!(coils, count, "{topology} × {count}\n{net}");
                for hz in [3.0, 47.0, 1000.0, 41_000.0] {
                    let z = solve(&net, hz);
                    // Only compare where the network's reactance dwarfs the sense resistor.
                    // A parallel 1 mH trio is ~11 mΩ at 3 Hz, the same order as RS itself, so
                    // there the deck genuinely reads a different circuit than the ideal model.
                    if l.reactance_ohm(hz) > 100.0 * SENSE_OHM {
                        let amps = z.0.hypot(z.1) / SENSE_OHM;
                        let want = l.operating_point(hz).unwrap().current_rms;
                        assert!(
                            (amps / want - 1.0).abs() < 1e-3,
                            "{topology} × {count} at {hz} Hz\n{net}"
                        );
                        // Current lags the source by 90° in an inductor network.
                        let lag = -z.1.atan2(z.0).to_degrees();
                        assert!(
                            (lag - 90.0).abs() < 0.5,
                            "{topology} × {count} at {hz} Hz: lag {lag}\n{net}"
                        );
                    }
                }
            }
        }
    }

    #[test]
    fn the_supply_netlists_wire_each_rectifier_and_only_add_a_capacitor_when_there_is_one() {
        use crate::model::supply::SupplyInput;
        let deck_of = |rectifier, filter| {
            supply(
                &PowerSupply {
                    input: SupplyInput::default(),
                    rectifier,
                    filter,
                },
                &plan(Analysis::Transient),
            )
        };
        let half = deck_of(Rectifier::HalfWave, Filter::Capacitor);
        assert!(
            half.contains("K1 L1 L2 1") && half.contains("D1 S1 Vout DX"),
            "{half}"
        );
        assert!(!half.contains("D2"), "{half}");
        assert!(half.contains("C1 Vout 0 1e-3"), "{half}");
        assert!(
            half.contains(".plot v(Vout)") && half.contains(".tran"),
            "{half}"
        );

        // A center tap couples three coils and takes one diode from each half.
        let tapped = deck_of(Rectifier::CenterTap, Filter::Capacitor);
        assert!(tapped.contains("K1 L1 L2 L3 1"), "{tapped}");
        assert!(tapped.contains("D1 S1 Vout DX") && tapped.contains("D2 S2 Vout DX"));
        assert!(!tapped.contains("D3"), "{tapped}");

        // The bridge has four, two to the output and two to ground.
        let bridge = deck_of(Rectifier::Bridge, Filter::Capacitor);
        for d in ["D1 S1 Vout DX", "D2 S2 Vout DX", "D3 0 S1 DX", "D4 0 S2 DX"] {
            assert!(bridge.contains(d), "{d}: {bridge}");
        }
        assert!(bridge.contains("L2 S1 S2"), "{bridge}");

        // No filter, no capacitor (a 0 F capacitor is not a part), and the diode model is there.
        let bare = deck_of(Rectifier::Bridge, Filter::None);
        assert!(!bare.contains("C1 "), "{bare}");
        assert!(bare.contains(".model DX D(Is="), "{bare}");
        assert!(bare.contains("RL Vout 0 2.2e2"), "{bare}");

        // The other filters put the diodes on `Rect` and lead on from there.
        let choke = deck_of(Rectifier::Bridge, Filter::Inductor);
        assert!(choke.contains("D1 S1 Rect DX") && choke.contains("Lf Rect Vout 1e-1"));
        assert!(!choke.contains("C1 "), "{choke}");
        let pi = deck_of(Rectifier::HalfWave, Filter::Pi);
        for part in ["D1 S1 Rect DX", "C1 Rect 0", "Lf Rect Vout", "C2 Vout 0"] {
            assert!(pi.contains(part), "{part}: {pi}");
        }
        let crc = deck_of(Rectifier::Bridge, Filter::PiRc);
        for part in ["C1 Rect 0", "RS Rect Vout 4.7e1", "C2 Vout 0"] {
            assert!(crc.contains(part), "{part}: {crc}");
        }
        let zener = deck_of(Rectifier::CenterTap, Filter::Zener);
        for part in [
            "D2 S2 Rect DX",
            "RS Rect Vout 4.7e1",
            "DZ 0 Vout DZEN",
            "BV=5.1e0",
        ] {
            assert!(zener.contains(part), "{part}: {zener}");
        }
    }

    #[test]
    fn the_supply_primary_is_big_enough_not_to_load_the_mains() {
        use crate::model::supply::SupplyInput;
        let input = SupplyInput::default(); // 220 Ω load, 10:1, 60 Hz
        let net = PowerSupply {
            input,
            rectifier: Rectifier::HalfWave,
            filter: Filter::Capacitor,
        };
        let deck = supply(&net, &plan(Analysis::Transient));
        let lp: f64 = deck
            .lines()
            .find_map(|l| l.strip_prefix("L1 N01 0 "))
            .and_then(|v| v.parse().ok())
            .expect("a primary inductance");
        let reflected = input.load_ohm() * input.ratio() * input.ratio();
        let magnetizing = 2.0 * std::f64::consts::PI * input.frequency_hz() * lp;
        assert!(
            magnetizing >= 99.0 * reflected,
            "{magnetizing} vs {reflected}"
        );
    }

    #[test]
    fn the_transformer_netlists_couple_coils_and_load_the_secondary() {
        // The little solver above only knows R, C, L and V, so it cannot solve a coupled
        // deck; the shape is what matters here, and QSPICE does the physics.
        let net = TransformerNetwork {
            input: TransformerInput::default(),
            mode: TransformerMode::CentreTap,
        };
        let deck = transformer(&net, &plan(Analysis::Ac));
        assert!(deck.contains("K1 L1 L2 L3 1"), "{deck}");
        assert!(deck.contains(".plot v(Vout)"));
        let load = format!("RL Vout 0 {}", n(TransformerInput::default().load_ohm()));
        assert!(deck.contains(&load), "{deck}");

        // The simple wiring couples two coils, not three.
        let deck = transformer(
            &TransformerNetwork {
                mode: TransformerMode::Simple,
                ..net
            },
            &plan(Analysis::Ac),
        );
        assert!(deck.contains("K1 L1 L2 1"), "{deck}");
        assert!(!deck.contains("L3"), "{deck}");
        assert!(deck.contains(&load), "{deck}");
    }

    #[test]
    fn the_ac_deck_has_the_directives_qspice_wrote_for_the_user_s_own_file() {
        let net = rc(
            &FilterInput::default(),
            &Plan {
                analysis: Analysis::Ac,
                frequency_hz: 1.0,
                sweep_hz: (1.0, 1.0e5),
            },
        );
        assert!(net.contains("V1 N01 0 AC =1\n"));
        assert!(net.contains("C1 N01 Vout 1e-4\n"));
        assert!(net.contains("R1 Vout 0 1e3\n"));
        assert!(net.contains(".plot v(Vout)\n"));
        assert!(net.contains(".ac dec 20 1e0 1e5\n"));
        assert!(net.ends_with(".end\n"));
        assert!(net.is_ascii());
    }

    #[test]
    fn the_transient_deck_drives_a_sine_at_the_entered_peak_and_frequency() {
        let i = FilterInput::default().with_voltage_rms(1.0);
        let net = rc(
            &i,
            &Plan {
                analysis: Analysis::Transient,
                frequency_hz: 50.0,
                sweep_hz: (1.0, 1.0e5),
            },
        );
        assert!(net.contains(&format!("V1 N01 0 SIN(0 {} 50)\n", SQRT_2)));
        assert!(net.contains(".tran 2e-1\n")); // ten cycles at 50 Hz
        assert!(!net.contains(".ac"));
    }

    #[test]
    fn no_zero_ohm_resistors_are_written() {
        let i = RlInput::default().with_winding_ohm(0.0);
        assert!(!rl(&i, &plan(Analysis::Ac))
            .lines()
            .any(|l| l.starts_with("RW")));
        let i = CoupledInput::default().with_r3_ohm(0.0);
        assert!(!coupled(&i, &plan(Analysis::Ac))
            .lines()
            .any(|l| l.starts_with("R3")));
    }
}
