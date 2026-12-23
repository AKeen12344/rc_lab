//! Series LCR practice (a real inductor, with winding resistance Rw): resonance, Q and
//! bandwidth, the response at one frequency, and a grid of net reactance, gain and phase around
//! f0. Rw adds to R in the loop, so it lowers Q and widens the bandwidth.
use super::*;
use crate::model::lcr::{LcrInput, LcrOutput};
use crate::model::units::format_prefixed;
use crate::pages::calc_page::Circuit;
use crate::pages::lcr_page::LcrPage;

/// Q worth practicing: low enough to see a broad peak, high enough to see a sharp one.
const Q_RANGE: RangeInclusive<f64> = 0.5..=15.0;

#[derive(Debug, Clone, Copy)]
pub struct Setup {
    pub input: LcrInput,
    pub frequency_hz: f64,
    pub span: Span,
}

/// Where the fallback circuits land, if no roll fits: (L, C, R, Rw).
const FALLBACKS: [(Span, (f64, f64, f64, f64)); 2] = [
    (Span::Octaves, (10.0e-3, 10.0e-6, 10.0, 5.0)), // 503 Hz, Q 2.1
    (Span::Decades, (1.0e-3, 10.0e-6, 3.3, 1.6)),   // 1.59 kHz, Q 2.0
];

/// Roll L, C, R and Rw until f0 is where the grid needs it and Q (set by R + Rw) is interesting.
fn components(rng: &mut Rng, span: Span) -> (f64, f64, f64, f64) {
    let range = reference_range(span);
    (0..5000)
        .find_map(|_| {
            let l = inductor(rng);
            let (c, r, rw) = (
                capacitor(rng),
                resistor(rng, 0..=3),
                winding_resistance(rng, l),
            );
            let probe = LcrInput {
                resistance_ohm: r,
                inductance_h: l,
                winding_ohm: rw,
                capacitance_f: c,
                ..LcrInput::default()
            };
            (range.contains(&probe.resonant_hz()) && Q_RANGE.contains(&probe.q_factor()))
                .then_some((l, c, r, rw))
        })
        .unwrap_or_else(|| {
            FALLBACKS
                .iter()
                .find(|(s, _)| *s == span)
                .expect("both spans")
                .1
        })
}

pub fn setup(rng: &mut Rng) -> Setup {
    let span = rng.pick(&[Span::Octaves, Span::Decades]);
    let (inductance_h, capacitance_f, resistance_ohm, winding_ohm) = components(rng, span);
    let input = LcrInput {
        voltage_rms: source_voltage(rng),
        resistance_ohm,
        inductance_h,
        winding_ohm,
        capacitance_f,
        output: rng.pick(&LcrOutput::ALL),
    };
    let f0 = input.resonant_hz();
    // Stay off f0 itself: the band-stop's phase and a tiny gain are not worth asking there.
    let frequency_hz = (0..100)
        .map(|_| round_sig(rng.log_uniform(f0 / 4.0, f0 * 4.0), 3))
        .find(|f| (f / f0 - 1.0).abs() > 0.02)
        .unwrap_or_else(|| round_sig(f0 * 2.0, 3));
    Setup {
        input,
        frequency_hz,
        span,
    }
}

pub fn sheet(s: &Setup) -> Worksheet {
    let input = s.input;
    let f0 = input.resonant_hz();
    let at = |hz: f64| {
        input
            .operating_point(hz)
            .expect("generated problems are valid")
    };
    let xl = |hz: f64| inductor_reactance(input.inductance_h, hz);
    let xc = |hz: f64| capacitor_reactance(input.capacitance_f, hz);

    let mut ws = Worksheet::new(
        "RC FILTER LAB / PRACTICE / LCR",
        LcrPage::subtitle(input.output),
        vec![
            format!("Filter: {}", input.output),
            format!(
                "R = {}   ·   L = {}   ·   C = {}",
                si(input.resistance_ohm, "Ω"),
                si(input.inductance_h, "H"),
                si(input.capacitance_f, "F")
            ),
            format!(
                "Inductor winding resistance Rw = {}",
                si(input.winding_ohm, "Ω")
            ),
            format!("Vin = {} RMS", si(input.voltage_rms, "V")),
        ],
        Drawing {
            file: LcrPage::schematic_file(input.output),
            values: vec![
                ("frequency", format_prefixed(s.frequency_hz)),
                ("voltage", format_prefixed(input.voltage_rms)),
                ("resistance", format_prefixed(input.resistance_ohm)),
                ("inductance", format_prefixed(input.inductance_h)),
                ("winding", format_prefixed(input.winding_ohm)),
                ("capacitance", format_prefixed(input.capacitance_f)),
                ("voltage_kind", "RMS".into()),
            ],
        }
        .naming(LcrPage::part_keys(input.output)),
    );

    let here = at(s.frequency_hz);
    ws.rows(
        "RESONANCE",
        Some("Rw adds to R in the loop. Q has no unit; bandwidth is in hertz."),
        [
            Question::hz("Resonance f0", f0),
            Question::ohms("XL at f0", xl(f0)),
            Question::ratio("Q", here.q_factor),
            Question::hz("Bandwidth", here.bandwidth_hz),
        ],
    );
    ws.rows(
        format!("AT f = {}", si(s.frequency_hz, "Hz")),
        None,
        [
            Question::gain_db(here.gain_db),
            Question::phase_deg(here.phase_deg),
            Question::volts("Vout (RMS)", here.output_voltage_rms),
        ],
    );
    ws.grid(
        format!("{} FROM RESONANCE", s.span.label().to_uppercase()),
        s.span,
        ("f0", f0),
        Some("Xnet = XL − XC, in ohms; keep the sign."),
        |hz| {
            let op = at(hz);
            vec![
                Question::ohms("Xnet", xl(hz) - xc(hz)),
                Question::gain_db(op.gain_db),
                Question::phase_deg(op.phase_deg),
            ]
        },
    );
    ws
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
    fn setups_are_valid_with_a_real_winding_and_f0_and_q_in_range() {
        for s in many() {
            s.input.validate().unwrap();
            assert!(s.input.winding_ohm > 0.0);
            assert!(reference_range(s.span).contains(&s.input.resonant_hz()));
            assert!(
                Q_RANGE.contains(&s.input.q_factor()),
                "Q {}",
                s.input.q_factor()
            );
            let f0 = s.input.resonant_hz();
            assert!((s.frequency_hz / f0 - 1.0).abs() > 0.02);
            assert!(s.frequency_hz >= f0 / 4.1 && s.frequency_hz <= f0 * 4.1);
        }
    }

    #[test]
    fn the_fallbacks_meet_the_same_rules() {
        for (span, (l, c, r, rw)) in FALLBACKS {
            let input = LcrInput {
                resistance_ohm: r,
                inductance_h: l,
                winding_ohm: rw,
                capacitance_f: c,
                ..LcrInput::default()
            };
            assert!(reference_range(span).contains(&input.resonant_hz()));
            assert!(Q_RANGE.contains(&input.q_factor()));
        }
    }

    #[test]
    fn setups_actually_vary() {
        let all: Vec<_> = many().collect();
        for o in LcrOutput::ALL {
            assert!(all.iter().any(|s| s.input.output == o), "{o:?}");
        }
        assert!(all.iter().any(|p| p.span == Span::Octaves));
        assert!(all.iter().any(|p| p.span == Span::Decades));
        let ls: std::collections::HashSet<_> =
            all.iter().map(|p| p.input.inductance_h.to_bits()).collect();
        assert!(ls.len() >= 5, "only {} distinct inductors", ls.len());
    }

    #[test]
    fn resonance_questions_match_the_circuit() {
        for s in many() {
            let ws = sheet(&s);
            let i = s.input;
            let f0 = i.resonant_hz();
            assert_eq!(ws.questions[0].answer, f0);
            // At resonance XL = XC = √(L/C), and Q = XL / (R + Rw).
            let xl = ws.questions[1].answer;
            assert!((xl / (2.0 * PI * f0 * i.inductance_h) - 1.0).abs() < 1e-9);
            assert!((xl / i.total_resistance() / ws.questions[2].answer - 1.0).abs() < 1e-9);
            assert!((ws.questions[3].answer - f0 / ws.questions[2].answer).abs() < 1e-6 * f0);
        }
    }

    #[test]
    fn net_reactance_changes_sign_at_resonance() {
        for s in many() {
            for (steps, row) in GRID_STEPS.iter().zip(sheet(&s).grid_answers()) {
                // Below f0 the capacitor wins (negative), above it the inductor does.
                assert_eq!(row[0] < 0.0, *steps < 0, "step {steps}: {}", row[0]);
            }
        }
    }

    #[test]
    fn grid_gain_matches_each_filter_type() {
        for s in many() {
            let grid = sheet(&s).grid_answers();
            let far = |steps: i32| grid[GRID_STEPS.iter().position(|x| *x == steps).unwrap()][1];
            match s.input.output {
                // Far off resonance a band-pass is down, and a band-stop is back to 0 dB.
                LcrOutput::BandPass => assert!(far(3) < -1.0 && far(-3) < -1.0),
                LcrOutput::BandStop => assert!(far(3) > -0.5 && far(-3) > -0.5),
                LcrOutput::LowPass => assert!(far(-3) > -0.5 && far(3) < -1.0),
                LcrOutput::HighPass => assert!(far(3) > -0.5 && far(-3) < -1.0),
            }
        }
    }
}
