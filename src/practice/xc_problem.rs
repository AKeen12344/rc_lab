//! Capacitive reactance practice: Xc, the current and reactive power at one frequency, the
//! frequency and capacitance that give a target reactance, and a grid of Xc and current stepping
//! up and down in frequency from that frequency (Xc ∝ 1/f).
use super::*;
use crate::model::reactance::CapacitorInput;
use crate::model::units::format_prefixed;
use crate::pages::calc_page::Circuit;
use crate::pages::xc_page::XcPage;

#[derive(Debug, Clone, Copy)]
pub struct Setup {
    pub input: CapacitorInput,
    /// The frequency f0 of the "at f0" questions, and the grid's reference.
    pub frequency_hz: f64,
    pub span: Span,
    /// A reactance to find the frequency and the capacitance for.
    pub target_ohm: f64,
}

/// Xc at f0 stays here, so the grid (up to 1000× either way for decades, 8× for octaves) stays
/// between a few milliohms and a few tens of megohms.
fn reactance_range(span: Span) -> RangeInclusive<f64> {
    match span {
        Span::Octaves => 10.0..=100_000.0,
        Span::Decades => 100.0..=10_000.0,
    }
}

pub fn setup(rng: &mut Rng) -> Setup {
    let span = rng.pick(&[Span::Octaves, Span::Decades]);
    let freqs = reference_range(span);
    let xs = reactance_range(span);
    let (frequency_hz, capacitance_f) = (0..2000)
        .find_map(|_| {
            let f = nice_frequency(rng);
            let c = capacitor(rng);
            (freqs.contains(&f) && xs.contains(&capacitor_reactance(c, f))).then_some((f, c))
        })
        // 159 Ω at 1 kHz: inside both ranges.
        .unwrap_or((1_000.0, 1.0e-6));

    let input = CapacitorInput::new(source_voltage(rng), capacitance_f, 0.0);
    // A round reactance whose frequency is still a sensible one for the bench.
    let x0 = capacitor_reactance(capacitance_f, frequency_hz);
    let target_ohm = (0..500)
        .find_map(|_| {
            let x = resistor(rng, 1..=4);
            let f = 1.0 / (2.0 * PI * capacitance_f * x);
            (x != round_sig(x0, 3) && (10.0..=1.0e6).contains(&f)).then_some(x)
        })
        .unwrap_or_else(|| round_sig(x0 * 2.0, 2));
    Setup {
        input,
        frequency_hz,
        span,
        target_ohm,
    }
}

pub fn sheet(s: &Setup) -> Worksheet {
    let input = s.input;
    let f0 = s.frequency_hz;
    let at = |hz: f64| {
        input
            .operating_point(hz)
            .expect("generated problems are valid")
    };

    let mut ws = Worksheet::new(
        "RC FILTER LAB / PRACTICE / XC",
        XcPage::subtitle(crate::pages::calc_page::Fixed::Only),
        vec![
            format!("C = {}", si(input.capacitance_f(), "F")),
            format!("Vin = {} RMS", si(input.voltage_rms(), "V")),
            format!("Frequency f0 = {}", si(f0, "Hz")),
        ],
        Drawing {
            file: XcPage::schematic_file(crate::pages::calc_page::Fixed::Only),
            values: vec![
                ("frequency", format_prefixed(f0)),
                ("voltage", format_prefixed(input.voltage_rms())),
                ("capacitance", format_prefixed(input.capacitance_f())),
                ("esr", format_prefixed(input.esr_ohm())),
                ("voltage_kind", "RMS".into()),
            ],
        }
        .naming(XcPage::part_keys(crate::pages::calc_page::Fixed::Only)),
    );

    let here = at(f0);
    ws.rows(
        format!("AT f0 = {}", si(f0, "Hz")),
        Some("Xc = 1 / 2πfC, a magnitude in ohms. I = V / Xc. Q = V × I."),
        [
            Question::ohms("Xc", here.reactance_ohm),
            Question::amps("Current I", here.current_rms),
            Question::var("Reactive Q", here.reactive_power_var),
        ],
    );
    ws.rows(
        format!("TARGET REACTANCE Xt = {}", si(s.target_ohm, "Ω")),
        Some(
            "f: where this capacitor has reactance Xt. \
             C: the capacitor that has reactance Xt at f0.",
        ),
        [
            Question::hz(
                "f for Xt",
                1.0 / (2.0 * PI * input.capacitance_f() * s.target_ohm),
            ),
            Question::farads("C for Xt", 1.0 / (2.0 * PI * f0 * s.target_ohm)),
        ],
    );
    ws.grid(
        format!("{} FROM f0", s.span.label().to_uppercase()),
        s.span,
        ("f0", f0),
        Some("Xc is proportional to 1/f, so start from Xc at f0."),
        |hz| {
            let op = at(hz);
            vec![
                Question::ohms("Xc", op.reactance_ohm),
                Question::amps("I", op.current_rms),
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
        let mut rng = Rng::from_seed(21);
        (0..500).map(move |_| setup(&mut rng))
    }

    #[test]
    fn setups_are_valid_and_inside_the_ranges() {
        for s in many() {
            s.input.validate().unwrap();
            assert!(reference_range(s.span).contains(&s.frequency_hz));
            let x0 = capacitor_reactance(s.input.capacitance_f(), s.frequency_hz);
            assert!(reactance_range(s.span).contains(&x0), "{x0}");
            assert!(COMMON_CAPS
                .iter()
                .any(|(c, _)| *c == s.input.capacitance_f()));
            let ft = 1.0 / (2.0 * PI * s.input.capacitance_f() * s.target_ohm);
            assert!((10.0..=1.0e6).contains(&ft), "{ft}");
        }
    }

    #[test]
    fn the_fallback_meets_the_same_rules() {
        let x0 = capacitor_reactance(1.0e-6, 1_000.0);
        for span in [Span::Octaves, Span::Decades] {
            assert!(reference_range(span).contains(&1_000.0));
            assert!(reactance_range(span).contains(&x0));
        }
    }

    #[test]
    fn setups_actually_vary() {
        let all: Vec<_> = many().collect();
        let caps: std::collections::HashSet<_> = all
            .iter()
            .map(|p| p.input.capacitance_f().to_bits())
            .collect();
        assert!(caps.len() >= 6, "only {} distinct capacitors", caps.len());
        assert!(all.iter().any(|p| p.span == Span::Octaves));
        assert!(all.iter().any(|p| p.span == Span::Decades));
    }

    #[test]
    fn the_answers_follow_xc_equals_one_over_two_pi_f_c() {
        for s in many() {
            let ws = sheet(&s);
            let (c, f0) = (s.input.capacitance_f(), s.frequency_hz);
            let x = ws.answer_of("Xc").unwrap();
            assert!((x * 2.0 * PI * f0 * c - 1.0).abs() < 1e-9);
            let i = ws.answer_of("Current I").unwrap();
            assert!((i * x / s.input.voltage_rms() - 1.0).abs() < 1e-9);
            let q = ws.answer_of("Reactive Q").unwrap();
            assert!((q / (s.input.voltage_rms() * i) - 1.0).abs() < 1e-9);
            // Feeding the answers back in gives the givens: the target ones are consistent.
            let ft = ws.answer_of("f for Xt").unwrap();
            assert!((capacitor_reactance(c, ft) / s.target_ohm - 1.0).abs() < 1e-9);
            let ct = ws.answer_of("C for Xt").unwrap();
            assert!((capacitor_reactance(ct, f0) / s.target_ohm - 1.0).abs() < 1e-9);
        }
    }

    #[test]
    fn the_grid_divides_xc_by_two_or_ten_per_step_up() {
        for s in many() {
            let ws = sheet(&s);
            let x0 = ws.answer_of("Xc").unwrap();
            let i0 = ws.answer_of("Current I").unwrap();
            for (steps, row) in GRID_STEPS.iter().zip(ws.grid_answers()) {
                let scale = s.span.base().powi(*steps);
                assert!((row[0] / (x0 / scale) - 1.0).abs() < 1e-9);
                // Current is V / Xc, so it grows as the frequency does.
                assert!((row[1] / (i0 * scale) - 1.0).abs() < 1e-9);
            }
        }
    }

    #[test]
    fn the_first_questions_are_the_reactance_current_and_power() {
        let ws = generate(&mut Rng::from_seed(3));
        let labels: Vec<_> = ws.questions.iter().map(|q| q.label).collect();
        assert_eq!(&labels[..3], ["Xc", "Current I", "Reactive Q"]);
        assert_eq!(ws.questions.len(), 5 + 2 * GRID_STEPS.len());
    }
}
