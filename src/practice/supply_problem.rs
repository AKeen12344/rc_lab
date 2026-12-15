//! Power supply practice: a transformer feeding a half wave, center-tap or bridge rectifier
//! with a filter capacitor. The transformer's secondary, the rectified peak and average, the
//! ripple and the DC level the capacitor leaves, the diode and primary ratings, and the
//! capacitor that gives a target ripple. The numbers are the textbook estimates of
//! `model::supply`, which the calculator page uses too.
use super::*;
use crate::model::supply::{DiodeKind, PowerSupply, Rectifier, SupplyInput};
use crate::model::units::format_prefixed;
use crate::pages::calc_page::Circuit;
use crate::pages::supply_page::SupplyPage;

/// Mains as (volts RMS, hertz).
const MAINS: [(f64, f64); 3] = [(120.0, 60.0), (230.0, 50.0), (240.0, 50.0)];

/// Whole-winding turns ratios for step-down transformers.
const RATIOS: [f64; 8] = [4.0, 5.0, 6.0, 8.0, 10.0, 12.0, 15.0, 20.0];

/// The forward drops of the supply page's diode types.
const DIODE_DROPS: [f64; 3] = [0.7, 0.3, 0.2];

/// The type a drawn drop stands for, for the drawing's {diode_type}.
fn diode_type(drop_v: f64) -> &'static str {
    DiodeKind::from_drop(drop_v)
        .map(DiodeKind::short)
        .unwrap_or("Si")
}

/// Ripple targets for the design question, in volts peak to peak.
const RIPPLE_TARGETS: [f64; 6] = [0.1, 0.2, 0.5, 1.0, 2.0, 5.0];

/// The secondary, RMS, the practice problems keep to.
const SECONDARY_RANGE: RangeInclusive<f64> = 6.0..=40.0;

/// How much of the peak the capacitor lets the output sag, as a fraction: the filter is chosen
/// to land in here, so the small-ripple formula is the right one to use.
const DROOP_RANGE: RangeInclusive<f64> = 0.03..=0.15;

#[derive(Debug, Clone, Copy)]
pub struct Setup {
    pub supply: PowerSupply,
    /// A ripple, peak to peak, to find the capacitor for.
    pub target_ripple_v: f64,
}

/// The nearest E12 value in any decade, for a capacitor.
fn standard_value(x: f64) -> f64 {
    let decade = x.log10().floor();
    let mantissa = x / 10f64.powf(decade);
    let distance = |m: &f64| (m / mantissa).ln().abs();
    let best = E12
        .iter()
        .copied()
        .chain([10.0])
        .min_by(|a, b| distance(a).total_cmp(&distance(b)))
        .unwrap_or(1.0);
    round_sig(best * 10f64.powf(decade), 3)
}

pub fn setup(rng: &mut Rng) -> Setup {
    let (primary_rms, frequency_hz) = rng.pick(&MAINS);
    let rectifier = rng.pick(&Rectifier::ALL);
    let ratio = (0..200)
        .map(|_| rng.pick(&RATIOS))
        .find(|r| SECONDARY_RANGE.contains(&(primary_rms / r)))
        // 120 V and 230 V / 240 V all give a secondary in range at 10:1 or 20:1.
        .unwrap_or(10.0);
    let diode_drop_v = rng.pick(&DIODE_DROPS);
    let load_ohm = resistor(rng, 2..=3);
    let mut input = SupplyInput {
        primary_rms,
        ratio,
        frequency_hz,
        diode_drop_v,
        load_ohm,
        filter_f: 0.0,
    };
    // A capacitor that leaves a modest ripple: Vr = Vp / (fr R C), so C = 1 / (fr R droop).
    let shape = PowerSupply { input, rectifier };
    let droop = rng.log_uniform(*DROOP_RANGE.start(), *DROOP_RANGE.end());
    input.filter_f = standard_value(1.0 / (shape.ripple_hz() * load_ohm * droop));
    let supply = PowerSupply { input, rectifier };

    let peak = supply.peak_out();
    let own = peak / (supply.ripple_hz() * load_ohm * input.filter_f);
    // A target that is a sensible ripple for this supply, and not the one it already has.
    let target_ripple_v = (0..200)
        .map(|_| rng.pick(&RIPPLE_TARGETS))
        .find(|t| (0.02 * peak..=0.2 * peak).contains(t) && (t / own - 1.0).abs() > 0.1)
        .unwrap_or_else(|| round_sig(peak * 0.1, 1));
    Setup {
        supply,
        target_ripple_v,
    }
}

pub fn sheet(s: &Setup) -> Worksheet {
    let supply = s.supply;
    let input = supply.input;
    let op = supply
        .operating_point()
        .expect("generated problems are valid");
    let ripple = op.ripple.expect("generated problems have a filter");

    let mut given = vec![
        format!(
            "Primary: {} RMS at {}",
            si(input.primary_rms, "V"),
            si(input.frequency_hz, "Hz")
        ),
        format!("Turns ratio Np:Ns = {}:1", format_prefixed(input.ratio)),
        format!("Each diode drops {}", si(input.diode_drop_v, "V")),
        format!("Load R = {}", si(input.load_ohm, "Ω")),
        format!("Filter C = {}", si(input.filter_f, "F")),
    ];
    if supply.rectifier == Rectifier::CenterTap {
        given.insert(
            2,
            "The center tap splits the secondary in two equal halves".into(),
        );
    }

    let mut ws = Worksheet::new(
        "RC FILTER LAB / PRACTICE / SUPPLY",
        SupplyPage::subtitle(supply.rectifier),
        given,
        Drawing {
            file: SupplyPage::schematic_file(supply.rectifier),
            values: vec![
                ("frequency", format_prefixed(input.frequency_hz)),
                ("voltage", format_prefixed(input.primary_rms)),
                (
                    "source",
                    crate::practice::source_value(
                        input.primary_rms,
                        &format_prefixed(input.frequency_hz),
                    ),
                ),
                ("ratio", format_prefixed(input.ratio)),
                ("diode", format_prefixed(input.diode_drop_v)),
                ("diode_type", diode_type(input.diode_drop_v).into()),
                ("load", format_prefixed(input.load_ohm)),
                ("filter", format_prefixed(input.filter_f)),
                ("voltage_kind", "RMS".into()),
            ],
        },
    );

    let mut transformer = vec![
        Question::volts("Vs RMS", op.secondary_rms),
        Question::volts("Vs peak", op.secondary_peak),
    ];
    if supply.rectifier == Rectifier::CenterTap {
        transformer.push(Question::volts("Vpk per half", op.section_peak));
    }
    ws.rows(
        "TRANSFORMER",
        Some(
            "Vs = Vp / ratio, across the whole secondary. Peak = 1.414 × RMS. \
             A center tap splits the winding, so each half has half of it.",
        ),
        transformer,
    );
    ws.rows(
        "RECTIFIED OUTPUT, BEFORE THE CAPACITOR",
        Some(
            "Vp(out) = the peak into the diode minus its drop (two drops for a bridge). \
             Average = Vp(out) / π for half wave, 2 × Vp(out) / π for full wave. \
             The output pulses once per cycle for half wave, twice for full wave.",
        ),
        [
            Question::volts("Vp(out)", op.peak_out),
            Question::volts("Vdc no filter", op.unfiltered_dc),
            Question::hz("Ripple f", op.ripple_hz),
        ],
    );
    ws.rows(
        "WITH THE FILTER CAPACITOR",
        Some(
            "Vr(pp) = Vp(out) / (fr × R × C), with fr the ripple frequency. \
             Vdc = Vp(out) − Vr / 2. I = Vdc / R. \
             Ripple factor = Vr(rms) / Vdc, a plain ratio, where Vr(rms) = Vr(pp) / (2√3).",
        ),
        [
            Question::volts("Vr pp", ripple.peak_to_peak),
            Question::volts("Vdc", op.dc_out),
            Question::amps("I load", op.load_current),
            Question::ratio("Ripple factor", ripple.factor),
        ],
    );
    ws.rows(
        "RATINGS",
        Some(piv_hint(supply.rectifier)),
        [
            Question::volts("PIV", op.piv),
            Question::amps("I primary", op.primary_current_rms),
        ],
    );
    ws.rows(
        format!("DESIGN: RIPPLE OF {}", si(s.target_ripple_v, "V")),
        Some("C = Vp(out) / (fr × R × Vr), for the ripple Vr you want."),
        [Question::farads(
            "C for Vr",
            supply.capacitor_for_ripple(s.target_ripple_v),
        )],
    );
    ws
}

/// How to find the peak inverse voltage, which depends on the wiring.
fn piv_hint(rectifier: Rectifier) -> &'static str {
    match rectifier {
        Rectifier::HalfWave => {
            "PIV with a filter capacitor = 2 × the peak into the diode: the capacitor holds the \
             cathode at the peak while the secondary swings the other way. \
             I primary = power out / primary voltage, for an ideal transformer."
        }
        Rectifier::CenterTap => {
            "PIV = 2 × Vp(out) + Vf = 2 × the peak of one half − Vf. \
             I primary = power out / primary voltage, for an ideal transformer."
        }
        Rectifier::Bridge => {
            "PIV = Vp(out) + Vf = the secondary's peak − Vf. \
             I primary = power out / primary voltage, for an ideal transformer."
        }
    }
}

pub fn generate(rng: &mut Rng) -> Worksheet {
    sheet(&setup(rng))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn many() -> impl Iterator<Item = Setup> {
        let mut rng = Rng::from_seed(77);
        (0..500).map(move |_| setup(&mut rng))
    }

    #[test]
    fn setups_are_valid_with_a_modest_ripple_from_a_standard_capacitor() {
        for s in many() {
            s.supply.validate().unwrap();
            let input = s.supply.input;
            assert!(
                SECONDARY_RANGE.contains(&s.supply.secondary_rms()),
                "{input:?}"
            );
            let op = s.supply.operating_point().unwrap();
            let r = op.ripple.unwrap();
            assert!(!r.sags_to_zero);
            // Standard rounding moves the droop a little outside the range it was drawn from.
            let droop = r.peak_to_peak / op.peak_out;
            assert!((0.025..=0.17).contains(&droop), "{droop}");
            assert!(op.dc_out > 0.0 && op.load_current > 0.0);
            let c = input.filter_f;
            let mantissa = c / 10f64.powf(c.log10().floor());
            assert!(
                E12.iter()
                    .chain([&10.0])
                    .any(|m| (m - mantissa).abs() < 1e-6 * m),
                "{c}"
            );
        }
    }

    #[test]
    fn every_rectifier_comes_up() {
        for want in Rectifier::ALL {
            assert!(many().any(|s| s.supply.rectifier == want), "{want}");
        }
    }

    #[test]
    fn the_design_target_is_a_sensible_different_ripple() {
        for s in many() {
            let op = s.supply.operating_point().unwrap();
            let own = op.ripple.unwrap().peak_to_peak;
            assert!(s.target_ripple_v > 0.0);
            assert!(own > 0.0);
            assert!(s.target_ripple_v < op.peak_out, "{}", s.target_ripple_v);
        }
    }

    #[test]
    fn the_sheet_asks_the_questions_in_order_and_the_center_tap_one_more() {
        let mut rng = Rng::from_seed(5);
        for _ in 0..200 {
            let s = setup(&mut rng);
            let ws = sheet(&s);
            let boxes = ws.questions.len();
            let want = if s.supply.rectifier == Rectifier::CenterTap {
                13
            } else {
                12
            };
            assert_eq!(boxes, want, "{:?}", s.supply.rectifier);
            assert_eq!(ws.sections.len(), 5);
            assert!(matches!(ws.sections[0].body, Body::Rows(_)));
        }
    }

    #[test]
    fn the_answers_agree_with_the_calculator_model() {
        let mut rng = Rng::from_seed(9);
        for _ in 0..100 {
            let s = setup(&mut rng);
            let ws = sheet(&s);
            let op = s.supply.operating_point().unwrap();
            let answer = |label: &str| {
                ws.questions
                    .iter()
                    .find(|q| q.label == label)
                    .unwrap_or_else(|| panic!("no {label}"))
                    .answer
            };
            assert_eq!(answer("Vs RMS"), op.secondary_rms);
            assert_eq!(answer("Vp(out)"), op.peak_out);
            assert_eq!(answer("Vdc"), op.dc_out);
            assert_eq!(answer("PIV"), op.piv);
            // The capacitor asked for gives the ripple asked for.
            let c = answer("C for Vr");
            let back = PowerSupply {
                input: SupplyInput {
                    filter_f: c,
                    ..s.supply.input
                },
                rectifier: s.supply.rectifier,
            };
            let got = back.operating_point().unwrap().ripple.unwrap().peak_to_peak;
            assert!((got / s.target_ripple_v - 1.0).abs() < 1e-9);
        }
    }

    #[test]
    fn a_perfect_answer_grades_correct_and_one_far_off_does_not() {
        let ws = sheet(&setup(&mut Rng::from_seed(3)));
        for (i, q) in ws.questions.iter().enumerate() {
            assert_eq!(
                ws.grade(i, &format!("{}", q.answer)),
                Verdict::Correct,
                "{}",
                q.label
            );
            assert_eq!(
                ws.grade(i, &format!("{}", q.answer * 1.5)),
                Verdict::Incorrect,
                "{}",
                q.label
            );
        }
    }
}
