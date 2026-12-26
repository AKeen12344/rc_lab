//! RL practice (a real inductor, with winding resistance Rw in series): the pole, zero and DC
//! gain, the response at one frequency, and a grid of reactance, gain and phase around the pole.
//!
//! Rw changes the picture: the low-pass no longer reaches 0 dB at DC (it stops at R / (R + Rw)),
//! and the high-pass no longer falls forever (it bottoms out at Rw / (R + Rw) below a zero).
use super::*;
use crate::model::rl::{RlInput, RlOutput};
use crate::model::units::format_prefixed;
use crate::pages::calc_page::Circuit;
use crate::pages::rl_page::RlPage;

#[derive(Debug, Clone, Copy)]
pub struct Setup {
    pub input: RlInput,
    pub frequency_hz: f64,
    pub span: Span,
}

pub fn setup(rng: &mut Rng) -> Setup {
    let output = rng.pick(&RlOutput::ALL);
    let span = rng.pick(&[Span::Octaves, Span::Decades]);
    let range = reference_range(span);
    let (resistance_ohm, inductance_h, winding_ohm) = (0..2000)
        .find_map(|_| {
            let r = resistor(rng, 1..=3); // 10 Ω .. 8.2 kΩ
            let l = inductor(rng);
            let rw = winding_resistance(rng, l);
            let fp = (r + rw) / (2.0 * PI * l);
            range.contains(&fp).then_some((r, l, rw))
        })
        // 1.62 kHz: inside both ranges.
        .unwrap_or((1_000.0, 100.0e-3, 16.0));

    let input = RlInput::new(
        source_voltage(rng),
        resistance_ohm,
        inductance_h,
        winding_ohm,
        output,
    );
    let fp = input.pole_hz();
    Setup {
        input,
        frequency_hz: round_sig(rng.log_uniform(fp / 10.0, fp * 10.0), 3),
        span,
    }
}

pub fn sheet(s: &Setup) -> Worksheet {
    let input = s.input;
    let fp = input.pole_hz();
    let at = |hz: f64| {
        input
            .operating_point(hz)
            .expect("generated problems are valid")
    };
    let xl = |hz: f64| inductor_reactance(input.inductance_h(), hz);
    let dc_gain_db = input
        .dc_gain_db()
        .expect("Rw > 0 keeps the DC gain above zero");

    let mut ws = Worksheet::new(
        "RC FILTER LAB / PRACTICE / RL",
        RlPage::subtitle(input.output),
        vec![
            format!("Filter: {}", input.output),
            format!(
                "R = {}   ·   L = {}",
                si(input.resistance_ohm(), "Ω"),
                si(input.inductance_h(), "H")
            ),
            format!(
                "Inductor winding resistance Rw = {}",
                si(input.winding_ohm(), "Ω")
            ),
            format!("Vin = {} RMS", si(input.voltage_rms(), "V")),
        ],
        Drawing {
            file: RlPage::schematic_file(input.output),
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
                ("inductance", format_prefixed(input.inductance_h())),
                ("winding", format_prefixed(input.winding_ohm())),
                ("voltage_kind", "RMS".into()),
            ],
        }
        .naming(RlPage::part_keys(input.output)),
    );

    // The pole (and, for the high-pass, the zero), the DC gain, and XL at the pole.
    let mut first = vec![Question::hz("Pole fp", fp)];
    let title = match input.zero_hz() {
        Some(fz) => {
            first.push(Question::hz("Zero fz", fz));
            "POLE, ZERO AND DC GAIN"
        }
        None => "POLE AND DC GAIN",
    };
    first.push(Question::ohms("XL at fp", xl(fp)));
    first.push(Question::db("DC gain", dc_gain_db));
    ws.rows(
        title,
        Some("Rw is in series with the inductor. XL is a magnitude in ohms."),
        first,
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
        format!("{} FROM THE POLE", s.span.label().to_uppercase()),
        s.span,
        ("fp", fp),
        None,
        |hz| {
            let op = at(hz);
            vec![
                Question::ohms("XL", xl(hz)),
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
        let mut rng = Rng::from_seed(11);
        (0..500).map(move |_| setup(&mut rng))
    }

    fn lowpass(s: &Setup) -> bool {
        s.input.output == RlOutput::LowPass
    }

    #[test]
    fn setups_are_valid_with_a_real_winding_and_the_pole_in_range() {
        for s in many() {
            s.input.validate().unwrap();
            assert!(s.input.winding_ohm() > 0.0);
            assert!(reference_range(s.span).contains(&s.input.pole_hz()));
            assert!(COMMON_INDUCTORS
                .iter()
                .any(|(l, _)| *l == s.input.inductance_h()));
        }
    }

    #[test]
    fn the_fallback_meets_the_same_rules() {
        let input = RlInput::default()
            .with_resistance_ohm(1_000.0)
            .with_inductance_h(100.0e-3)
            .with_winding_ohm(16.0);
        for span in [Span::Octaves, Span::Decades] {
            assert!(reference_range(span).contains(&input.pole_hz()));
        }
    }

    #[test]
    fn setups_actually_vary_and_favor_common_inductors() {
        let all: Vec<_> = many().collect();
        let ls: std::collections::HashSet<_> = all
            .iter()
            .map(|p| p.input.inductance_h().to_bits())
            .collect();
        assert!(ls.len() >= 6, "only {} distinct inductors", ls.len());
        assert!(all.iter().any(|p| !lowpass(p)));
        assert!(all.iter().any(lowpass));
        assert!(all.iter().any(|p| p.span == Span::Octaves));
        assert!(all.iter().any(|p| p.span == Span::Decades));
        let common = [1.0e-3, 10.0e-3, 100.0e-3];
        let n = all
            .iter()
            .filter(|p| common.contains(&p.input.inductance_h()))
            .count();
        assert!(
            n > 500 * 25 / 100,
            "only {n}/500 used 1 mH, 10 mH or 100 mH"
        );
    }

    #[test]
    fn only_the_high_pass_is_asked_for_a_zero() {
        for s in many() {
            let ws = sheet(&s);
            assert_eq!(ws.answer_of("Zero fz").is_some(), !lowpass(&s));
            if let Some(fz) = ws.answer_of("Zero fz") {
                assert!(fz < ws.answer_of("Pole fp").unwrap());
            }
        }
    }

    #[test]
    fn pole_dc_gain_and_reactance_match_the_circuit() {
        for s in many() {
            let ws = sheet(&s);
            let i = s.input;
            let rt = i.resistance_ohm() + i.winding_ohm();
            assert!(
                (ws.answer_of("Pole fp").unwrap() * 2.0 * PI * i.inductance_h() / rt - 1.0).abs()
                    < 1e-9
            );
            // At the pole the inductor's reactance equals the total loop resistance, R + Rw.
            assert!((ws.answer_of("XL at fp").unwrap() / rt - 1.0).abs() < 1e-9);
            let dc = if lowpass(&s) {
                i.resistance_ohm() / rt
            } else {
                i.winding_ohm() / rt
            };
            assert!((ws.answer_of("DC gain").unwrap() - 20.0 * dc.log10()).abs() < 1e-9);
        }
    }

    #[test]
    fn reactance_scales_with_the_grid() {
        for s in many() {
            let ws = sheet(&s);
            let rt = s.input.resistance_ohm() + s.input.winding_ohm();
            for (steps, row) in GRID_STEPS.iter().zip(ws.grid_answers()) {
                // One step up in frequency multiplies XL by 2 (octave) or 10 (decade).
                let expect = rt * s.span.base().powi(*steps);
                assert!((row[0] / expect - 1.0).abs() < 1e-9);
            }
        }
    }

    #[test]
    fn low_pass_grid_follows_the_slope_down_from_the_dc_gain() {
        for s in many().filter(lowpass) {
            let ws = sheet(&s);
            let dc = ws.answer_of("DC gain").unwrap();
            let grid = ws.grid_answers();
            let step_db = if s.span == Span::Octaves { 6.02 } else { 20.0 };
            // Well below the pole the gain sits just under the DC gain...
            assert!(
                grid[0][1] <= dc + 1e-9 && grid[0][1] > dc - 0.2,
                "{} vs {dc}",
                grid[0][1]
            );
            // ...and far above it falls 6 dB/octave or 20 dB/decade from there.
            assert!(
                (grid[5][1] - (dc - 3.0 * step_db)).abs() < 0.5,
                "{}",
                grid[5][1]
            );
            for w in grid.windows(2) {
                assert!(w[1][1] <= w[0][1]);
                assert!(w[1][2] <= w[0][2]); // phase runs 0° down toward -90°
            }
            assert!(grid.iter().all(|r| r[2] <= 0.0));
        }
    }

    #[test]
    fn high_pass_grid_rises_from_the_winding_floor_to_unity() {
        for s in many().filter(|s| !lowpass(s)) {
            let ws = sheet(&s);
            let dc = ws.answer_of("DC gain").unwrap();
            let grid = ws.grid_answers();
            for w in grid.windows(2) {
                assert!(w[1][1] >= w[0][1]);
            }
            // Never below the floor, and back to (almost) 0 dB three steps above the pole.
            assert!(grid.iter().all(|r| r[1] >= dc - 1e-9));
            assert!(grid[5][1] > -0.2 && grid[5][1] <= 0.0);
            // Rw makes the phase a lead that peaks and returns toward 0°.
            assert!(grid.iter().all(|r| r[2] >= -1e-9 && r[2] < 90.0));
        }
    }

    #[test]
    fn low_pass_phase_is_minus_45_at_the_pole() {
        for s in many().filter(lowpass).take(50) {
            assert!((s.input.phase_deg(s.input.pole_hz()) + 45.0).abs() < 1e-6);
        }
    }
}
