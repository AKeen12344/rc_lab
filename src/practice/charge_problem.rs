//! Capacitor charge practice: the time constant, the voltage and current at a moment, the time
//! to reach a voltage and the energy. One problem in three is a discharge.
use super::*;
use crate::model::charge::{ChargeInput, SETTLED_TAUS};
use crate::pages::calc_page::Circuit;
use crate::pages::charge_page::{drawing_timing, ChargePage, Mode};

const SUPPLIES: [f64; 4] = [5.0, 9.0, 12.0, 24.0];
/// The moment asked about, in time constants.
const TAUS: [f64; 5] = [0.5, 1.0, 1.5, 2.0, 3.0];
/// How far through the swing the voltage to time is.
const SHARES: [f64; 4] = [0.25, 0.5, 0.75, 0.9];

pub fn setup(rng: &mut Rng) -> ChargeInput {
    let volts = rng.pick(&SUPPLIES);
    let (supply_v, start_v) = if rng.below(3) == 0 {
        (0.0, volts)
    } else {
        (volts, 0.0)
    };
    let mut input = ChargeInput {
        supply_v,
        start_v,
        // 1 kΩ to 820 kΩ.
        resistance_ohm: resistor(rng, 3..=5),
        capacitance_f: rng.weighted_where(&COMMON_CAPS, |c| c >= 100e-9),
        time_s: 0.0,
        target_v: 0.0,
    };
    input.time_s = round_sig(rng.pick(&TAUS) * input.tau_s(), 2);
    input.target_v = round_sig(start_v + (supply_v - start_v) * rng.pick(&SHARES), 3);
    input
}

pub fn sheet(s: &ChargeInput) -> Worksheet {
    let p = s.point().expect("generated problems are valid");
    let charging = s.supply_v > s.start_v;
    let mode = if charging {
        Mode::Charge
    } else {
        Mode::Discharge
    };
    let source = if charging {
        format!("V1 = {} DC, connected at t = 0", si(s.supply_v, "V"))
    } else {
        "No source: C1 discharges through R1 from t = 0".to_string()
    };
    let mut values = vec![
        ("vin", format_prefixed(s.supply_v)),
        ("v0", format_prefixed(s.start_v)),
        ("vc0", format_prefixed(s.start_v)),
        ("resistance", format_prefixed(s.resistance_ohm)),
        ("capacitance", format_prefixed(s.capacitance_f)),
    ];
    values.extend(drawing_timing(Some(SETTLED_TAUS * s.tau_s())));
    let mut ws = Worksheet::new(
        "RC FILTER LAB / PRACTICE / CHARGE",
        ChargePage::subtitle(mode),
        vec![
            source,
            format!("C1 starts at {}", si(s.start_v, "V")),
            format!("R1 = {}", si(s.resistance_ohm, "Ω")),
            format!("C1 = {}", si(s.capacitance_f, "F")),
        ],
        Drawing {
            file: ChargePage::schematic_file(mode),
            values,
        },
    );
    ws.rows(
        "TIME CONSTANT",
        Some("τ = R × C. The capacitor counts as settled after 5τ."),
        [
            Question::seconds("Tau", p.tau_s),
            Question::seconds("Settled", SETTLED_TAUS * p.tau_s),
        ],
    );
    ws.rows(
        format!("AT t = {}", si(s.time_s, "s")),
        Some(if charging {
            "VC = V1 + (V0 − V1) × e^(−t / τ). The current is (V1 − VC) / R1."
        } else {
            "VC = V0 × e^(−t / τ). The current is VC / R1."
        }),
        [
            Question::volts("VC", p.capacitor_v),
            // Its size: which way it flows follows from charging or discharging.
            Question::amps("Current", p.current_a.abs()),
        ],
    );
    ws.rows(
        format!(
            "TIME TO {} TO {}",
            if charging { "CHARGE" } else { "DISCHARGE" },
            si(s.target_v, "V")
        ),
        Some(if charging {
            "t = τ × ln((V1 − V0) / (V1 − VC))."
        } else {
            "t = τ × ln(V0 / VC)."
        }),
        p.to_target_s.map(|t| Question::seconds("Time", t)),
    );
    let most = s.supply_v.max(s.start_v);
    ws.rows(
        if charging {
            "FULLY CHARGED"
        } else {
            "AT THE START"
        },
        Some("The starting current is the largest. Energy = ½ × C × V²."),
        [
            Question::amps("Peak current", p.start_current_a.abs()),
            Question::joules("Energy", 0.5 * s.capacitance_f * most * most),
        ],
    );
    ws
}

pub fn generate(rng: &mut Rng) -> Worksheet {
    sheet(&setup(rng))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_problem_is_solvable_and_both_directions_come_up() {
        let mut rng = Rng::from_seed(7);
        let mut discharges = 0;
        for _ in 0..500 {
            let s = setup(&mut rng);
            discharges += usize::from(s.start_v > s.supply_v);
            let ws = sheet(&s);
            assert_eq!(ws.questions.len(), 7, "{s:?}");
            for (i, q) in ws.questions.iter().enumerate() {
                assert!(q.answer.is_finite() && q.answer > 0.0, "{s:?} {}", q.label);
                assert_eq!(ws.grade(i, &format!("{}", q.answer)), Verdict::Correct);
            }
        }
        assert!((100..250).contains(&discharges), "{discharges}");
    }
}
