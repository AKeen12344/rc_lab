//! Transistor switch practice: the base current, where the transistor ends up, the power, and
//! the base resistor for a given overdrive. Most problems are saturated switches, and some are
//! driven too weakly on purpose, so IC has to be compared with IC(sat) every time.
use super::*;
use crate::model::transistor::{PwmTiming, SwitchInput, VBE, VCE_SAT};
use crate::pages::bjt_page::{BjtPage, Timing};
use crate::pages::calc_page::Circuit;

const PWM_HZ: f64 = 1000.0;
const SUPPLIES: [f64; 4] = [5.0, 9.0, 12.0, 24.0];
/// Logic levels.
const DRIVES: [f64; 2] = [3.3, 5.0];
const BETAS: [f64; 4] = [50.0, 100.0, 150.0, 200.0];
const OVERDRIVES: [f64; 3] = [3.0, 5.0, 10.0];

#[derive(Debug, Clone, Copy)]
pub struct Setup {
    pub input: SwitchInput,
    /// The overdrive to design a base resistor for.
    pub target_overdrive: f64,
}

/// The nearest E12 value in any decade.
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
    let mut input = SwitchInput {
        supply_v: rng.pick(&SUPPLIES),
        drive_v: rng.pick(&DRIVES),
        drive_low_v: 0.0,
        // 47 Ω to 820 Ω: a relay coil, small motor or LED string.
        load_ohm: resistor(rng, 2..=2),
        base_ohm: 1000.0,
        beta: rng.pick(&BETAS),
    };
    // Aim the overdrive well clear of 1 on either side, so the region is never a close call
    // after the resistor is rounded to a standard value.
    let aim = if rng.below(3) == 0 {
        rng.log_uniform(0.25, 0.6)
    } else {
        rng.log_uniform(2.0, 8.0)
    };
    if let Some(ohm) = input.base_ohm_for(aim) {
        input.base_ohm = standard_value(ohm);
    }
    Setup {
        input,
        target_overdrive: rng.pick(&OVERDRIVES),
    }
}

pub fn sheet(s: &Setup) -> Worksheet {
    let input = s.input;
    let op = input
        .operating_point()
        .expect("generated problems are valid");
    let mut ws = Worksheet::new(
        "RC FILTER LAB / PRACTICE / BJT",
        BjtPage::subtitle(Timing::FrequencyDuty),
        vec![
            format!("V2 Supply Vcc = {}", si(input.supply_v, "V")),
            format!(
                "V1 Drive: square wave, {} to Vin = {}, {}",
                si(input.drive_low_v, "V"),
                si(input.drive_v, "V"),
                si(PWM_HZ, "Hz")
            ),
            format!("RL Load = {}", si(input.load_ohm, "Ω")),
            format!("RB Base resistor = {}", si(input.base_ohm, "Ω")),
            format!("Q1 Current gain β = {}", format_prefixed(input.beta)),
            format!("Take VBE = {VBE} V and VCE(sat) = {VCE_SAT} V"),
        ],
        Drawing {
            file: BjtPage::schematic_file(Timing::FrequencyDuty),
            values: [
                ("frequency", format_prefixed(PWM_HZ)),
                ("vcc", format_prefixed(input.supply_v)),
                ("vin", format_prefixed(input.drive_v)),
                ("vlow", format_prefixed(input.drive_low_v)),
                ("load", format_prefixed(input.load_ohm)),
                ("base", format_prefixed(input.base_ohm)),
                ("beta", format_prefixed(input.beta)),
            ]
            .into_iter()
            .chain(PwmTiming::square(PWM_HZ).drawing_values())
            .collect(),
        },
    );
    ws.rows(
        "BASE DRIVE, WITH THE INPUT HIGH",
        Some("IB = (Vin − VBE) / RB. IC(sat) = (Vcc − VCE(sat)) / RL."),
        [
            Question::amps("IB", op.base_a),
            Question::amps("IC(sat)", op.saturation_a),
        ],
    );
    ws.rows(
        "WHERE THE TRANSISTOR SITS",
        Some(
            "IC is the smaller of β × IB and IC(sat). VCE = Vcc − IC × RL. \
             Forced β = IC / IB: below β means it is saturated.",
        ),
        [
            Question::amps("IC", op.collector_a),
            Question::volts("VCE", op.vce),
            Question::ratio("Forced beta", op.forced_beta),
        ],
    );
    ws.rows(
        "POWER, WITH THE INPUT HIGH",
        Some("P load = IC² × RL. P collector = VCE × IC."),
        [
            Question::watts("P load", op.load_w),
            Question::watts("P collector", op.collector_w),
        ],
    );
    ws.rows(
        format!("DESIGN: OVERDRIVE OF {} TIMES", s.target_overdrive),
        Some("IB needed = overdrive × IC(sat) / β, then RB = (Vin − VBE) / IB."),
        input
            .base_ohm_for(s.target_overdrive)
            .map(|ohm| Question::ohms("RB needed", ohm)),
    );
    ws
}

pub fn generate(rng: &mut Rng) -> Worksheet {
    sheet(&setup(rng))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::model::transistor::Region;

    fn many() -> impl Iterator<Item = Setup> {
        let mut rng = Rng::from_seed(21);
        (0..500).map(move |_| setup(&mut rng))
    }

    #[test]
    fn both_saturated_and_active_problems_come_up_and_neither_is_a_close_call() {
        for s in many() {
            let op = s.input.operating_point().unwrap();
            match op.region {
                Region::Saturated => assert!(op.overdrive > 1.5, "{s:?}"),
                Region::Active => assert!(op.overdrive < 0.75 && op.vce > 1.0, "{s:?}"),
                Region::Cutoff => panic!("{s:?}"),
            }
        }
        for region in [Region::Saturated, Region::Active] {
            assert!(many().any(|s| s.input.operating_point().unwrap().region == region));
        }
    }

    #[test]
    fn a_perfect_answer_grades_correct_and_one_far_off_does_not() {
        for s in many().take(50) {
            let ws = sheet(&s);
            assert_eq!(ws.questions.len(), 8);
            for (i, q) in ws.questions.iter().enumerate() {
                assert_eq!(ws.grade(i, &format!("{}", q.answer)), Verdict::Correct);
                assert_eq!(
                    ws.grade(i, &format!("{}", q.answer * 1.5)),
                    Verdict::Incorrect,
                    "{}",
                    q.label
                );
            }
        }
    }
}
