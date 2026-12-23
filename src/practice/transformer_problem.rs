//! Transformer practice in both wirings: the secondary voltages, the load current and
//! VA, what the primary draws, and the turns ratio and load that hit a target. An ideal
//! transformer is frequency-independent, so there is no frequency grid here — the
//! variable worth drilling is the ratio.
use super::*;
use crate::model::transformer::{TransformerInput, TransformerMode, TransformerNetwork};
use crate::model::units::format_prefixed;
use crate::pages::calc_page::Circuit;
use crate::pages::transformer_page::TransformerPage;

/// Whole-winding ratios people actually meet: 1:1 isolation, 2:1 and 4:1 step-downs, 120 V
/// to 12.6 V heater and 240→120 splits, and a 10:1 for a high-voltage tap.
const RATIOS: [f64; 6] = [1.0, 2.0, 3.0, 4.0, 5.0, 10.0];

#[derive(Debug, Clone, Copy)]
pub struct Setup {
    pub network: TransformerNetwork,
    /// The frequency written on the drawing; every answer is the same at any frequency.
    pub frequency_hz: f64,
    /// A target full-secondary voltage, to find the ratio for.
    pub target_rms: f64,
}

pub fn setup(rng: &mut Rng) -> Setup {
    let network = TransformerNetwork {
        input: TransformerInput {
            primary_rms: source_voltage(rng),
            ratio: rng.pick(&RATIOS),
            load_ohm: resistor(rng, 0..=3),
        },
        mode: rng.pick(&TransformerMode::ALL),
    };
    // A target full-secondary voltage that a ratio from the table actually reaches, but
    // that is not the one the setup already has.
    let target_rms = (0..200)
        .find_map(|_| {
            let other = rng.pick(&RATIOS);
            let v = network.input.primary_rms / other;
            (other != network.input.ratio && (0.1..=100.0).contains(&v)).then_some(v)
        })
        .unwrap_or(network.input.primary_rms / (network.input.ratio * 2.0));
    Setup {
        network,
        frequency_hz: nice_frequency(rng),
        target_rms,
    }
}

pub fn sheet(s: &Setup) -> Worksheet {
    let net = s.network;
    let input = net.input;
    let op = net
        .operating_point(s.frequency_hz)
        .expect("generated problems are valid");
    let tapped = net.mode == TransformerMode::CentreTap;

    let mut given = vec![
        format!("Vp = {} RMS", si(input.primary_rms, "V")),
        format!("Turns ratio Np:Ns = {}", format_ratio(input.ratio)),
    ];
    given.push(if tapped {
        format!("Load per half = {}", si(input.load_ohm, "Ω"))
    } else {
        format!("Load = {}", si(input.load_ohm, "Ω"))
    });
    given.push(format!("Frequency = {}", si(s.frequency_hz, "Hz")));

    let mut ws = Worksheet::new(
        "RC FILTER LAB / PRACTICE / XFMR",
        TransformerPage::subtitle(net.mode),
        given,
        Drawing {
            file: TransformerPage::schematic_file(net.mode),
            values: vec![
                ("frequency", format_prefixed(s.frequency_hz)),
                ("voltage", format_prefixed(input.primary_rms)),
                ("voltage_kind", "RMS".into()),
                ("ratio", format_prefixed(input.ratio)),
                ("load", format_prefixed(input.load_ohm)),
            ],
        }
        .naming(TransformerPage::part_keys(net.mode)),
    );

    // The tap halves the winding; without it the one load sees the full secondary. The
    // section names and hints follow the wiring so the sheet reads like its drawing.
    let (vs_label, i_label, vs_hint) = if tapped {
        (
            "Vs full",
            "I half",
            "Vs = Vp / ratio across the full winding; the tap halves it. Each half \
             carries its own load: I = Vs/2 / R.",
        )
    } else {
        (
            "Vs",
            "I",
            "Vs = Vp / ratio across the secondary. The one load sees all of it: \
             I = Vs / R.",
        )
    };
    let mut secondary = vec![
        Question::volts(vs_label, op.secondary_rms),
        Question::amps(i_label, op.current_rms),
        Question::va("VA total", op.total_va),
    ];
    if tapped {
        // "Vs half" and "I half" name the tap-to-end quantities.
        secondary.insert(1, Question::volts("Vs half", op.load_rms));
    }

    ws.rows("SECONDARY", Some(vs_hint), secondary);

    ws.rows(
        "PRIMARY SIDE",
        Some(
            "An ideal transformer conserves VA: I primary = VA total / Vp. Each load \
              reflects by the square of the turns in front of it — a half by (2·ratio)², \
              the full winding by ratio² — and two identical halves add in parallel.",
        ),
        [
            Question::amps("I primary", op.primary_current_rms),
            Question::ohms("Zin", op.reflected_ohm),
        ],
    );

    // "Load for 1 A": per half when tapped (each load is asked to carry 1 A), across the
    // whole secondary when not.
    let r_for_1a = op.load_rms / 1.0;
    ws.rows(
        "DESIGN",
        Some(
            "Ratio for a target: Np/Ns = Vp / Vs. Load for a target current: \
              R = V load / I.",
        ),
        [
            Question::ratio("Ratio", input.primary_rms / s.target_rms),
            Question::ohms("R for 1A", r_for_1a),
        ],
    );

    ws
}

/// "3:1", trimming a trailing ".0" so 2.0 reads as 2.
fn format_ratio(ratio: f64) -> String {
    if (ratio - ratio.round()).abs() < 1e-9 {
        format!("{}:1", ratio.round() as i64)
    } else {
        format!("{ratio}:1")
    }
}

pub fn generate(rng: &mut Rng) -> Worksheet {
    sheet(&setup(rng))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn many() -> impl Iterator<Item = Setup> {
        let mut rng = Rng::from_seed(24);
        (0..500).map(move |_| setup(&mut rng))
    }

    #[test]
    fn setups_are_valid_and_ratios_come_from_the_table() {
        for s in many() {
            s.network.validate().unwrap();
            assert!(RATIOS.contains(&s.network.input.ratio));
            assert!(FREQ_RANGE_HZ.contains(&s.frequency_hz));
        }
    }

    #[test]
    fn the_answers_follow_the_ideal_transformer_rules() {
        for s in many() {
            let ws = sheet(&s);
            let (vp, n, r) = (
                s.network.input.primary_rms,
                s.network.input.ratio,
                s.network.input.load_ohm,
            );
            let vs = ws.answer_of("Vs full").unwrap_or_else(|| {
                ws.answer_of("Vs")
                    .expect("every sheet names its secondary voltage")
            });
            assert!((vs * n - vp).abs() < 1e-9);
            let loads = if s.network.mode == TransformerMode::CentreTap {
                2.0
            } else {
                1.0
            };
            let i = ws
                .answer_of("I half")
                .unwrap_or_else(|| ws.answer_of("I").unwrap());
            assert!(
                (i * r - vs / loads).abs() < 1e-9,
                "current times load gives the per-load voltage"
            );
            let va = ws.answer_of("VA total").unwrap();
            assert!((va - loads * (vs / loads) * i).abs() < 1e-9);
            // VA in = VA out.
            let ip = ws.answer_of("I primary").unwrap();
            assert!((ip * vp - va).abs() < 1e-9);
            // Each load reflects by the square of its own turns.
            let zin = ws.answer_of("Zin").unwrap();
            let expected = match s.network.mode {
                TransformerMode::CentreTap => 2.0 * r * n * n,
                TransformerMode::Simple => r * n * n,
            };
            assert!((zin - expected).abs() < 1e-9);
        }
    }

    #[test]
    fn the_design_ratio_really_produces_the_target() {
        for s in many() {
            let ws = sheet(&s);
            let n = ws.answer_of("Ratio").unwrap();
            assert!((s.network.input.primary_rms / n - s.target_rms).abs() < 1e-9);
            assert!(n > 0.0);
            let r = ws.answer_of("R for 1A").unwrap();
            let v_load = if s.network.mode == TransformerMode::CentreTap {
                s.network.input.primary_rms / s.network.input.ratio / 2.0
            } else {
                s.network.input.primary_rms / s.network.input.ratio
            };
            assert!((r - v_load).abs() < 1e-9); // 1 A through R drops V load
        }
    }

    #[test]
    fn the_frequency_never_changes_an_answer() {
        for s in many() {
            let a = sheet(&s);
            let mut other = s;
            other.frequency_hz *= 7.0;
            let b = sheet(&other);
            for (qa, qb) in a.questions.iter().zip(&b.questions) {
                assert_eq!(qa.answer, qb.answer, "{}", qa.label);
            }
        }
    }
}
