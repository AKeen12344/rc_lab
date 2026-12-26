//! AC+DC practice (the AC-coupled, DC-biased network): the DC bias, the band-pass corners, the
//! response at one frequency near a corner, and a grid of gain and phase around fMid.
use super::*;
use crate::model::coupled::CoupledInput;
use crate::model::units::format_prefixed;
use crate::pages::calc_page::{Circuit, Fixed};
use crate::pages::coupled_page::CoupledPage;

const SUPPLIES: [f64; 5] = [5.0, 9.0, 10.0, 12.0, 15.0];
const DESIGN_TRIES: usize = 20_000;

#[derive(Debug, Clone, Copy)]
pub struct Setup {
    pub input: CoupledInput,
    pub frequency_hz: f64,
    pub span: Span,
}

fn f_mid(input: &CoupledInput) -> f64 {
    (input.high_pass_hz() * input.low_pass_hz()).sqrt()
}

/// A random network that makes a clean band-pass: Vout sits mid-supply, the corners are well
/// apart, and fMid is where the grid needs it. `None` if no roll fits (it practically always does).
pub fn design(rng: &mut Rng, span: Span) -> Option<CoupledInput> {
    let range = reference_range(span);
    (0..DESIGN_TRIES).find_map(|_| {
        let input = CoupledInput::new(
            rng.pick(&SUPPLIES),
            [
                resistor(rng, 1..=2),
                resistor(rng, 1..=3),
                // Half the problems are the plain version (C2 on Vout, R3 = 0), half tap C2 lower down.
                if rng.below(2) == 0 {
                    0.0
                } else {
                    resistor(rng, 2..=3)
                },
                resistor(rng, 2..=3),
                resistor(rng, 2..=3),
            ],
            [
                rng.weighted_where(&COMMON_CAPS, |c| c >= 470.0e-9),
                rng.weighted_where(&COMMON_CAPS, |c| c <= 220.0e-9),
            ],
            source_voltage(rng),
        );
        let bias = input.vout_dc() / input.vdc();
        let ok = (0.25..=0.85).contains(&bias)
            && (10.0..=1_000.0).contains(&input.high_pass_hz())
            && (2_000.0..=500_000.0).contains(&input.low_pass_hz())
            && range.contains(&f_mid(&input))
            && input.passband_gain() >= 0.1
            // A tapped C2 must still roll the response off by at least 6 dB, or there is no
            // low-pass edge to find.
            && input.shelf_gain().is_none_or(|g| g <= 0.5 * input.passband_gain());
        ok.then_some(input)
    })
}

pub fn setup(rng: &mut Rng) -> Setup {
    let span = rng.pick(&[Span::Octaves, Span::Decades]);
    // The reference circuit's fMid (2.6 kHz) is inside both ranges.
    let input = design(rng, span).unwrap_or_default();
    // Ask "at f" near one of the corners, where the response is changing.
    let corner = if rng.below(2) == 0 {
        input.high_pass_hz()
    } else {
        input.low_pass_hz()
    };
    Setup {
        input,
        frequency_hz: round_sig(rng.log_uniform(corner / 5.0, corner * 5.0), 3),
        span,
    }
}

pub fn sheet(s: &Setup) -> Worksheet {
    let input = s.input;
    let mid = f_mid(&input);
    let at = |hz: f64| {
        input
            .operating_point(hz)
            .expect("generated problems are valid")
    };
    let dc = at(s.frequency_hz); // the DC and corner answers do not depend on f

    let mut ws = Worksheet::new(
        "RC FILTER LAB / PRACTICE / AC+DC",
        CoupledPage::subtitle(Fixed::Only),
        vec![
            format!(
                "Source: {} RMS AC on a {} DC supply (V2)",
                si(input.ac_rms(), "V"),
                si(input.vdc(), "V")
            ),
            format!(
                "R1 = {}  ·  R2 = {}  ·  R3 = {}",
                si(input.r1_ohm(), "Ω"),
                si(input.r2_ohm(), "Ω"),
                si(input.r3_ohm(), "Ω")
            ),
            format!(
                "R4 = {}  ·  R5 = {}",
                si(input.r4_ohm(), "Ω"),
                si(input.r5_ohm(), "Ω")
            ),
            format!(
                "C1 = {} (coupling)  ·  C2 = {} (shunt, {})",
                si(input.c1_f(), "F"),
                si(input.c2_f(), "F"),
                if input.r3_ohm() > 0.0 {
                    "joins R3 and R4"
                } else {
                    "on Vout"
                }
            ),
        ],
        Drawing {
            file: CoupledPage::schematic_file(Fixed::Only),
            values: vec![
                ("frequency", format_prefixed(s.frequency_hz)),
                ("voltage", format_prefixed(input.ac_rms())),
                ("vdc", format_prefixed(input.vdc())),
                ("r1", format_prefixed(input.r1_ohm())),
                ("r2", format_prefixed(input.r2_ohm())),
                ("r3", format_prefixed(input.r3_ohm())),
                ("r4", format_prefixed(input.r4_ohm())),
                ("r5", format_prefixed(input.r5_ohm())),
                ("c1", format_prefixed(input.c1_f())),
                ("c2", format_prefixed(input.c2_f())),
                ("voltage_kind", "RMS".into()),
            ],
        }
        .naming(CoupledPage::part_keys(Fixed::Only)),
    );

    ws.rows(
        "DC BIAS",
        Some("Capacitors are open circuits at DC."),
        [
            Question::volts("Vout DC", dc.vout_dc),
            Question::amps("R5 current", dc.r5_current_a),
        ],
    );
    ws.rows(
        "AC RESPONSE",
        Some("Rp = R5 ∥ (R3 + R4). fLP is the pole C2 adds. fMid = √(fHP · fLP)."),
        [
            Question::ohms("Rp", dc.rp_ohm),
            Question::db("Passband gain", dc.passband_gain_db),
            Question::hz("fHP", dc.high_pass_hz),
            Question::hz("fLP", dc.low_pass_hz),
            Question::hz("fMid", mid),
        ],
    );
    let here = at(s.frequency_hz);
    ws.rows(
        format!("AT f = {}", si(s.frequency_hz, "Hz")),
        Some("Vout max is the DC level plus the AC peak."),
        [
            Question::gain_db(here.gain_db),
            Question::phase_deg(here.phase_deg),
            Question::volts("Vout AC (RMS)", here.vout_ac_rms),
            Question::volts("Vout max", here.vout_max),
        ],
    );
    ws.grid(
        format!("{} FROM fMID", s.span.label().to_uppercase()),
        s.span,
        ("fMid", mid),
        None,
        |hz| {
            let op = at(hz);
            vec![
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
        let mut rng = Rng::from_seed(5150);
        (0..300).map(move |_| setup(&mut rng))
    }

    #[test]
    fn a_design_is_found_every_time_for_both_spans() {
        let mut rng = Rng::from_seed(1);
        for span in [Span::Octaves, Span::Decades] {
            for _ in 0..100 {
                assert!(design(&mut rng, span).is_some(), "{span:?}");
            }
        }
    }

    #[test]
    fn designs_are_clean_band_passes() {
        for s in many() {
            let i = s.input;
            i.validate().unwrap();
            assert!(
                reference_range(s.span).contains(&f_mid(&i)),
                "{}",
                f_mid(&i)
            );
            assert!((0.25..=0.85).contains(&(i.vout_dc() / i.vdc())));
            assert!(i.high_pass_hz() * 5.0 < i.low_pass_hz());
            assert!(i.passband_gain() >= 0.1);
            assert!(i.c1_f() >= 470.0e-9 && i.c2_f() <= 220.0e-9);
            let near = |c: f64| s.frequency_hz >= c / 5.1 && s.frequency_hz <= c * 5.1;
            assert!(near(i.high_pass_hz()) || near(i.low_pass_hz()));
        }
    }

    #[test]
    fn the_fallback_circuit_is_inside_both_ranges() {
        let mid = f_mid(&CoupledInput::default());
        for span in [Span::Octaves, Span::Decades] {
            assert!(reference_range(span).contains(&mid), "{mid}");
        }
    }

    #[test]
    fn setups_actually_vary() {
        let all: Vec<_> = many().collect();
        assert!(all.iter().any(|s| s.span == Span::Octaves));
        assert!(all.iter().any(|s| s.span == Span::Decades));
        let vdc: std::collections::HashSet<_> =
            all.iter().map(|s| s.input.vdc().to_bits()).collect();
        assert!(vdc.len() >= 3);
        let c1: std::collections::HashSet<_> =
            all.iter().map(|s| s.input.c1_f().to_bits()).collect();
        assert!(c1.len() >= 4);
    }

    #[test]
    fn answers_match_the_model() {
        for s in many().take(100) {
            let ws = sheet(&s);
            let i = s.input;
            let a = |n: usize| ws.questions[n].answer;
            assert!((a(0) - i.vout_dc()).abs() < 1e-12);
            // R5 carries the bias current: (V2 - Vout) / R5.
            assert!((a(1) - (i.vdc() - i.vout_dc()) / i.r5_ohm()).abs() < 1e-12);
            assert!((a(2) - i.rp_ohm()).abs() < 1e-9);
            assert!((a(4) - i.high_pass_hz()).abs() < 1e-9);
            assert!((a(6) - (a(4) * a(5)).sqrt()).abs() < 1e-6 * a(6));
            // Vout max = DC + AC peak, and the AC part is gain × source.
            let ac_peak = a(9) * std::f64::consts::SQRT_2;
            assert!((a(10) - (a(0) + ac_peak)).abs() < 1e-9);
        }
    }

    #[test]
    fn grid_is_band_pass_shaped_around_fmid() {
        for s in many() {
            let grid = sheet(&s).grid_answers();
            // Gain is highest nearest fMid; phase falls from lead (+) to lag (−) with frequency.
            assert!(grid[0][0] < grid[2][0] + 1e-9 && grid[5][0] < grid[3][0] + 1e-9);
            assert!(grid[0][1] > grid[5][1]);
            // With R3 > 0 a zero above the pole brings the phase back up, so only the plain
            // version falls steadily.
            if s.input.r3_ohm() == 0.0 {
                for w in grid.windows(2) {
                    assert!(w[1][1] <= w[0][1] + 1e-9);
                }
            }
        }
    }
}
