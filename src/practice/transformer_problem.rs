//! Centre-tapped transformer practice: the secondary voltages, the per-half current and VA,
//! what the primary draws, and the turns ratio and load that hit a target. An ideal
//! transformer is frequency-independent, so there is no frequency grid here — the variable
//! worth drilling is the ratio.
use super::*;
use crate::model::transformer::TransformerInput;
use crate::model::units::format_prefixed;
use crate::pages::calc_page::Circuit;
use crate::pages::transformer_page::TransformerPage;

/// Whole-winding ratios people actually meet: 1:1 isolation, 2:1 and 4:1 step-downs, 120 V
/// to 12.6 V heater and 240→120 splits, and a 10:1 for a high-voltage tap.
const RATIOS: [f64; 6] = [1.0, 2.0, 3.0, 4.0, 5.0, 10.0];

#[derive(Debug, Clone, Copy)]
pub struct Setup {
    pub input: TransformerInput,
    /// The frequency written on the drawing; every answer is the same at any frequency.
    pub frequency_hz: f64,
    /// A target full-secondary voltage, to find the ratio for.
    pub target_rms: f64,
}

pub fn setup(rng: &mut Rng) -> Setup {
    let ratio = rng.pick(&RATIOS);
    let input = TransformerInput {
        primary_rms: source_voltage(rng),
        ratio,
        load_ohm: resistor(rng, 0..=3),
        load_full_ohm: resistor(rng, 0..=3),
    };
    // A target full-secondary voltage that a ratio from the table actually reaches, but
    // that is not the one the setup already has.
    let target_rms = (0..200)
        .find_map(|_| {
            let other = rng.pick(&RATIOS);
            let v = input.primary_rms / other;
            (other != ratio && (0.1..=100.0).contains(&v)).then_some(v)
        })
        .unwrap_or(input.primary_rms / (ratio * 2.0));
    Setup {
        input,
        frequency_hz: nice_frequency(rng),
        target_rms,
    }
}

pub fn sheet(s: &Setup) -> Worksheet {
    let input = s.input;
    let op = input
        .operating_point(s.frequency_hz)
        .expect("generated problems are valid");

    let mut ws = Worksheet::new(
        "RC FILTER LAB / PRACTICE / XFMR",
        TransformerPage::subtitle(crate::pages::calc_page::Fixed::Only),
        vec![
            format!("Vp = {} RMS", si(input.primary_rms, "V")),
            format!("Turns ratio Np:Ns = {}", format_ratio(input.ratio)),
            format!("Load per half = {}", si(input.load_ohm, "Ω")),
            format!("Load full = {}", si(input.load_full_ohm, "Ω")),
            format!("Frequency = {}", si(s.frequency_hz, "Hz")),
        ],
        Drawing {
            file: TransformerPage::schematic_file(crate::pages::calc_page::Fixed::Only),
            values: vec![
                ("frequency", format_prefixed(s.frequency_hz)),
                ("voltage", format_prefixed(input.primary_rms)),
                ("voltage_kind", "RMS".into()),
                ("ratio", format_prefixed(input.ratio)),
                ("load", format_prefixed(input.load_ohm)),
                ("load_full", format_prefixed(input.load_full_ohm)),
            ],
        },
    );

    ws.rows(
        "SECONDARY",
        Some("Vs = Vp / ratio across the full winding; the tap halves it. Each half \
              carries its own load: I = Vs/2 / R. The full-winding load sees all of Vs: \
              I = Vs / Rf."),
        [
            Question::volts("Vs full", op.secondary_rms),
            Question::volts("Vs half", op.half_rms),
            Question::amps("I half", op.half_current_rms),
            Question::amps("I full", op.full_current_rms),
            Question::va("VA total", op.total_va),
        ],
    );

    ws.rows(
        "PRIMARY SIDE",
        Some("An ideal transformer conserves VA: I primary = VA total / Vp. Each load \
              reflects by the square of the turns in front of it — a half by (2·ratio)², \
              the full winding by ratio² — and the reflections add as conductances."),
        [
            Question::amps("I primary", op.primary_current_rms),
            Question::ohms("Zin", op.reflected_ohm),
        ],
    );

    ws.rows(
        "DESIGN",
        Some("Ratio for a target: Np/Ns = Vp / Vs. Load for a target current: \
              R = (Vs/2) / I."),
        [
            Question::ratio("Ratio", input.primary_rms / s.target_rms),
            Question::ohms(
                "R for 1A",
                op.half_rms / 1.0,
            ),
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
            s.input.validate().unwrap();
            assert!(RATIOS.contains(&s.input.ratio));
            assert!(FREQ_RANGE_HZ.contains(&s.frequency_hz));
        }
    }

    #[test]
    fn the_answers_follow_the_ideal_transformer_rules() {
        for s in many() {
            let ws = sheet(&s);
            let (vp, n) = (s.input.primary_rms, s.input.ratio);
            let vs = ws.answer_of("Vs full").unwrap();
            assert!((vs * n - vp).abs() < 1e-9);
            let half = ws.answer_of("Vs half").unwrap();
            assert!((half * 2.0 - vs).abs() < 1e-9);
            let i = ws.answer_of("I half").unwrap();
            assert!((i * s.input.load_ohm - half).abs() < 1e-9);
            let ifull = ws.answer_of("I full").unwrap();
            assert!((ifull * s.input.load_full_ohm - vs).abs() < 1e-9);
            let va = ws.answer_of("VA total").unwrap();
            assert!((va - 2.0 * half * i - vs * ifull).abs() < 1e-9);
            // VA in = VA out.
            let ip = ws.answer_of("I primary").unwrap();
            assert!((ip * vp - va).abs() < 1e-9);
            // Each load reflects by the square of its own turns; reflections add as
            // conductances.
            let zin = ws.answer_of("Zin").unwrap();
            let expected = n * n / (1.0 / (2.0 * s.input.load_ohm) + 1.0 / s.input.load_full_ohm);
            assert!((zin - expected).abs() < 1e-9);
        }
    }

    #[test]
    fn the_design_ratio_really_produces_the_target() {
        for s in many() {
            let ws = sheet(&s);
            let n = ws.answer_of("Ratio").unwrap();
            assert!((s.input.primary_rms / n - s.target_rms).abs() < 1e-9);
            assert!(n > 0.0);
            let r = ws.answer_of("R for 1A").unwrap();
            let half = s.input.primary_rms / s.input.ratio / 2.0;
            assert!((r - half).abs() < 1e-9); // 1 A through R drops Vs/2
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
