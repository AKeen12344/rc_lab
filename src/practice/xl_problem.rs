//! Inductive reactance practice (a real coil, with winding resistance Rw in series): XL, |Z|,
//! phase and current at one frequency, the frequency and inductance that give a target
//! reactance, where XL = Rw, and a grid stepping up and down in frequency from that frequency.
use super::*;
use crate::model::reactance::InductorInput;
use crate::model::units::format_prefixed;
use crate::pages::calc_page::{Circuit, Fixed};
use crate::pages::xl_page::XlPage;

#[derive(Debug, Clone, Copy)]
pub struct Setup {
    pub input: InductorInput,
    /// The frequency f0 of the "at f0" questions, and the grid's reference.
    pub frequency_hz: f64,
    pub span: Span,
    /// A reactance to find the frequency and the inductance for.
    pub target_ohm: f64,
}

/// XL at f0 stays here, so the grid stays between a few milliohms and a few tens of megohms.
fn reactance_range(span: Span) -> RangeInclusive<f64> {
    match span {
        Span::Octaves => 10.0..=100_000.0,
        Span::Decades => 100.0..=10_000.0,
    }
}

/// XL / Rw at f0: far enough from 1 either way to be interesting but not a pure reactance
/// (phase roughly 17° to 88°).
const RATIO: RangeInclusive<f64> = 0.3..=30.0;

pub fn setup(rng: &mut Rng) -> Setup {
    let span = rng.pick(&[Span::Octaves, Span::Decades]);
    let freqs = reference_range(span);
    let xs = reactance_range(span);
    let (frequency_hz, inductance_h, winding_ohm) = (0..4000)
        .find_map(|_| {
            let f = nice_frequency(rng);
            let l = inductor(rng);
            let rw = winding_resistance(rng, l);
            let x = inductor_reactance(l, f);
            (freqs.contains(&f) && xs.contains(&x) && RATIO.contains(&(x / rw)))
                .then_some((f, l, rw))
        })
        // 628 Ω at 1 kHz, XL / Rw = 28.6: inside both ranges.
        .unwrap_or((1_000.0, 100.0e-3, 22.0));

    let input = InductorInput::new(source_voltage(rng), inductance_h, winding_ohm);
    let x0 = inductor_reactance(inductance_h, frequency_hz);
    let target_ohm = (0..500)
        .find_map(|_| {
            let x = resistor(rng, 1..=4);
            let f = x / (2.0 * PI * inductance_h);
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
    let corner = input
        .corner_hz()
        .expect("generated coils have winding resistance");

    let mut ws = Worksheet::new(
        "RC FILTER LAB / PRACTICE / XL",
        XlPage::subtitle(Fixed::Only),
        vec![
            format!("L = {}", si(input.inductance_h(), "H")),
            format!(
                "Inductor winding resistance Rw = {}",
                si(input.winding_ohm(), "Ω")
            ),
            format!("Vin = {} RMS", si(input.voltage_rms(), "V")),
            format!("Frequency f0 = {}", si(f0, "Hz")),
        ],
        Drawing {
            file: XlPage::schematic_file(Fixed::Only),
            values: vec![
                ("frequency", format_prefixed(f0)),
                ("voltage", format_prefixed(input.voltage_rms())),
                ("inductance", format_prefixed(input.inductance_h())),
                ("winding", format_prefixed(input.winding_ohm())),
                ("voltage_kind", "RMS".into()),
            ],
        }
        .naming(XlPage::part_keys(Fixed::Only)),
    );

    let here = at(f0);
    ws.rows(
        format!("AT f0 = {}", si(f0, "Hz")),
        Some(
            "XL = 2πfL, a magnitude in ohms. Rw is in series, so Z = Rw + jXL. \
             Phase is the angle of Z: how far the voltage leads the current.",
        ),
        [
            Question::ohms("XL", here.reactance_ohm),
            Question::ohms("|Z|", here.impedance_ohm),
            Question::phase_deg(here.phase_deg),
            Question::amps("Current I", here.current_rms),
        ],
    );
    ws.rows(
        format!("TARGET REACTANCE Xt = {}", si(s.target_ohm, "Ω")),
        Some(
            "f: where this inductor has reactance Xt. \
             L: the inductor that has reactance Xt at f0.",
        ),
        [
            Question::hz("f for Xt", s.target_ohm / (2.0 * PI * input.inductance_h())),
            Question::henries("L for Xt", s.target_ohm / (2.0 * PI * f0)),
        ],
    );
    ws.rows(
        "WHERE XL = Rw",
        Some("The reactance equals the winding resistance. Z is the sum in quadrature."),
        [
            Question::hz("f (XL = Rw)", corner),
            Question::ohms("|Z| there", at(corner).impedance_ohm),
        ],
    );
    ws.grid(
        format!("{} FROM f0", s.span.label().to_uppercase()),
        s.span,
        ("f0", f0),
        Some("XL is proportional to f, so start from XL at f0."),
        |hz| {
            let op = at(hz);
            vec![
                Question::ohms("XL", op.reactance_ohm),
                Question::ohms("|Z|", op.impedance_ohm),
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
        let mut rng = Rng::from_seed(31);
        (0..500).map(move |_| setup(&mut rng))
    }

    #[test]
    fn setups_are_valid_with_a_real_winding_and_in_range() {
        for s in many() {
            s.input.validate().unwrap();
            assert!(s.input.winding_ohm() > 0.0);
            assert!(reference_range(s.span).contains(&s.frequency_hz));
            let x0 = inductor_reactance(s.input.inductance_h(), s.frequency_hz);
            assert!(reactance_range(s.span).contains(&x0), "{x0}");
            assert!(RATIO.contains(&(x0 / s.input.winding_ohm())));
            assert!(COMMON_INDUCTORS
                .iter()
                .any(|(l, _)| *l == s.input.inductance_h()));
            let ft = s.target_ohm / (2.0 * PI * s.input.inductance_h());
            assert!((10.0..=1.0e6).contains(&ft), "{ft}");
        }
    }

    #[test]
    fn the_fallback_meets_the_same_rules() {
        let x0 = inductor_reactance(100.0e-3, 1_000.0);
        for span in [Span::Octaves, Span::Decades] {
            assert!(reference_range(span).contains(&1_000.0));
            assert!(reactance_range(span).contains(&x0));
        }
        assert!(RATIO.contains(&(x0 / 22.0)));
    }

    #[test]
    fn setups_actually_vary() {
        let all: Vec<_> = many().collect();
        let ls: std::collections::HashSet<_> = all
            .iter()
            .map(|p| p.input.inductance_h().to_bits())
            .collect();
        assert!(ls.len() >= 5, "only {} distinct inductors", ls.len());
        assert!(all.iter().any(|p| p.span == Span::Octaves));
        assert!(all.iter().any(|p| p.span == Span::Decades));
    }

    #[test]
    fn the_answers_follow_the_inductor_equations() {
        for s in many() {
            let ws = sheet(&s);
            let (l, rw, f0) = (
                s.input.inductance_h(),
                s.input.winding_ohm(),
                s.frequency_hz,
            );
            let x = ws.answer_of("XL").unwrap();
            assert!((x / (2.0 * PI * f0 * l) - 1.0).abs() < 1e-9);
            let z = ws.answer_of("|Z|").unwrap();
            assert!((z / x.hypot(rw) - 1.0).abs() < 1e-9);
            let phase = ws.answer_of("Phase").unwrap();
            assert!((phase - (x / rw).atan().to_degrees()).abs() < 1e-9);
            assert!(phase > 0.0 && phase < 90.0);
            let i = ws.answer_of("Current I").unwrap();
            assert!((i * z / s.input.voltage_rms() - 1.0).abs() < 1e-9);
            let ft = ws.answer_of("f for Xt").unwrap();
            assert!((inductor_reactance(l, ft) / s.target_ohm - 1.0).abs() < 1e-9);
            let lt = ws.answer_of("L for Xt").unwrap();
            assert!((inductor_reactance(lt, f0) / s.target_ohm - 1.0).abs() < 1e-9);
        }
    }

    #[test]
    fn at_the_corner_xl_equals_rw_and_z_is_root_two_rw() {
        for s in many() {
            let ws = sheet(&s);
            let fc = ws.answer_of("f (XL = Rw)").unwrap();
            assert!(
                (inductor_reactance(s.input.inductance_h(), fc) / s.input.winding_ohm() - 1.0)
                    .abs()
                    < 1e-9
            );
            let z = ws.answer_of("|Z| there").unwrap();
            assert!((z / (s.input.winding_ohm() * 2f64.sqrt()) - 1.0).abs() < 1e-9);
        }
    }

    #[test]
    fn the_grid_scales_xl_and_keeps_z_and_phase_consistent() {
        for s in many() {
            let ws = sheet(&s);
            let x0 = ws.answer_of("XL").unwrap();
            let rw = s.input.winding_ohm();
            let mut last_phase = 0.0;
            for (steps, row) in GRID_STEPS.iter().zip(ws.grid_answers()) {
                let xl = x0 * s.span.base().powi(*steps);
                assert!((row[0] / xl - 1.0).abs() < 1e-9);
                assert!((row[1] / xl.hypot(rw) - 1.0).abs() < 1e-9);
                // The voltage leads more and more as the frequency rises, but never by 90°.
                assert!(row[2] > last_phase && row[2] < 90.0);
                last_phase = row[2];
            }
        }
    }

    #[test]
    fn the_first_questions_are_xl_z_phase_and_current() {
        let ws = generate(&mut Rng::from_seed(3));
        let labels: Vec<_> = ws.questions.iter().map(|q| q.label).collect();
        assert_eq!(&labels[..4], ["XL", "|Z|", "Phase", "Current I"]);
        assert_eq!(ws.questions.len(), 8 + 3 * GRID_STEPS.len());
    }
}
