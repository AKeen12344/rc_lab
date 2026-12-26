//! RC practice: cutoff and the capacitor's reactance there, the response at one frequency, and
//! a grid of reactance, gain and phase around the cutoff.
use super::*;
use crate::model::rc::{FilterInput, RcOutput};
use crate::model::units::format_prefixed;
use crate::pages::calc_page::Circuit;
use crate::pages::rc_page::RcPage;

#[derive(Debug, Clone, Copy)]
pub struct Setup {
    pub input: FilterInput,
    /// Frequency for the "at f" questions.
    pub frequency_hz: f64,
    pub span: Span,
}

pub fn setup(rng: &mut Rng) -> Setup {
    let output = rng.pick(&RcOutput::ALL);
    let span = rng.pick(&[Span::Octaves, Span::Decades]);
    let range = reference_range(span);
    let (resistance_ohm, capacitance_f) = (0..1000)
        .find_map(|_| {
            let r = resistor(rng, 2..=4); // 100 Ω .. 82 kΩ
            let c = capacitor(rng);
            let fc = 1.0 / (2.0 * PI * r * c);
            range.contains(&fc).then_some((r, c))
        })
        // 3.39 kHz: inside both ranges.
        .unwrap_or((1_000.0, 47.0e-9));

    let input = FilterInput::new(source_voltage(rng), resistance_ohm, capacitance_f, output);
    let fc = input.cutoff_hz();
    Setup {
        input,
        frequency_hz: round_sig(rng.log_uniform(fc / 10.0, fc * 10.0), 3),
        span,
    }
}

pub fn sheet(s: &Setup) -> Worksheet {
    let input = s.input;
    let fc = input.cutoff_hz();
    // Generated inputs always validate (covered by a test).
    let at = |hz: f64| {
        input
            .operating_point(hz)
            .expect("generated problems are valid")
    };
    let xc = |hz: f64| capacitor_reactance(input.capacitance_f(), hz);

    let mut ws = Worksheet::new(
        "RC FILTER LAB / PRACTICE / RC",
        RcPage::subtitle(input.output),
        vec![
            format!("Filter: {}", input.output),
            format!(
                "R = {}   ·   C = {}",
                si(input.resistance_ohm(), "Ω"),
                si(input.capacitance_f(), "F")
            ),
            format!("Vin = {} RMS", si(input.voltage_rms(), "V")),
        ],
        Drawing {
            file: RcPage::schematic_file(input.output),
            values: vec![
                ("frequency", format_prefixed(s.frequency_hz)),
                ("voltage", format_prefixed(input.voltage_rms())),
                (
                    "source",
                    crate::practice::source_value(
                        input.voltage_rms(),
                        &format_prefixed(s.frequency_hz),
                    ),
                ),
                ("resistance", format_prefixed(input.resistance_ohm())),
                ("capacitance", format_prefixed(input.capacitance_f())),
                ("voltage_kind", "RMS".into()),
            ],
        },
    );

    ws.rows(
        "CUTOFF",
        Some("Xc is the capacitor's reactance, as a magnitude in ohms."),
        [
            Question::hz("Cutoff fc", fc),
            Question::ohms("Xc at fc", xc(fc)),
        ],
    );
    let here = at(s.frequency_hz);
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
        format!("{} FROM CUTOFF", s.span.label().to_uppercase()),
        s.span,
        ("fc", fc),
        None,
        |hz| {
            let op = at(hz);
            vec![
                Question::ohms("Xc", xc(hz)),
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
        let mut rng = Rng::from_seed(42);
        (0..500).map(move |_| setup(&mut rng))
    }

    #[test]
    fn setups_are_valid_and_inside_the_reference_range() {
        for s in many() {
            s.input.validate().unwrap();
            assert!(reference_range(s.span).contains(&s.input.cutoff_hz()));
            assert!(COMMON_CAPS
                .iter()
                .any(|(c, _)| *c == s.input.capacitance_f()));
            let fc = s.input.cutoff_hz();
            assert!(s.frequency_hz >= fc / 10.5 && s.frequency_hz <= fc * 10.5);
        }
    }

    #[test]
    fn setups_actually_vary() {
        let all: Vec<_> = many().collect();
        let caps: std::collections::HashSet<_> = all
            .iter()
            .map(|p| p.input.capacitance_f().to_bits())
            .collect();
        assert!(caps.len() >= 8, "only {} distinct capacitors", caps.len());
        assert!(all.iter().any(|p| p.input.output == RcOutput::HighPass));
        assert!(all.iter().any(|p| p.input.output == RcOutput::LowPass));
        assert!(all.iter().any(|p| p.span == Span::Octaves));
        assert!(all.iter().any(|p| p.span == Span::Decades));
    }

    #[test]
    fn common_capacitors_dominate() {
        let common = [100.0e-9, 1.0e-6, 10.0e-6];
        let n = many()
            .filter(|p| common.contains(&p.input.capacitance_f()))
            .count();
        assert!(
            n > 500 * 25 / 100,
            "only {n}/500 used 100 nF, 1 µF or 10 µF"
        );
    }

    #[test]
    fn reactance_equals_r_at_cutoff_and_scales_with_the_grid() {
        for s in many() {
            let ws = sheet(&s);
            let r = s.input.resistance_ohm();
            assert!((ws.questions[1].answer / r - 1.0).abs() < 1e-9);
            for (steps, row) in GRID_STEPS.iter().zip(ws.grid_answers()) {
                // One step up in frequency divides Xc by 2 (octave) or 10 (decade).
                let expect = r / s.span.base().powi(*steps);
                assert!((row[0] / expect - 1.0).abs() < 1e-9);
            }
        }
    }

    #[test]
    fn grid_responses_follow_the_filter_shape() {
        for s in many() {
            let grid = sheet(&s).grid_answers();
            let high_pass = s.input.output == RcOutput::HighPass;
            let step_db = match s.span {
                Span::Octaves => 6.02,
                Span::Decades => 20.0,
            };
            for (steps, row) in GRID_STEPS.iter().zip(&grid) {
                let stopband = (*steps < 0) == high_pass;
                if stopband && steps.abs() == 3 {
                    // Far into the stopband the slope is 6 dB/octave or 20 dB/decade.
                    assert!((row[1] + step_db * 3.0).abs() < 0.5, "{}", row[1]);
                }
                if !stopband && steps.abs() == 3 {
                    assert!(row[1] > -0.2 && row[1] <= 0.0);
                }
            }
            // Walking up in frequency: high-pass gain rises, low-pass gain falls; phase falls.
            for w in grid.windows(2) {
                if high_pass {
                    assert!(w[1][1] >= w[0][1]);
                } else {
                    assert!(w[1][1] <= w[0][1]);
                }
                assert!(w[1][2] <= w[0][2]);
            }
        }
    }

    #[test]
    fn first_questions_are_the_cutoff_and_its_reactance() {
        let ws = generate(&mut Rng::from_seed(3));
        assert_eq!(ws.questions[0].label, "Cutoff fc");
        assert_eq!(ws.questions[1].label, "Xc at fc");
        assert_eq!(ws.questions.len(), 5 + 3 * GRID_STEPS.len());
    }
}
