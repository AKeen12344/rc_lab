//! Power supply practice: a transformer feeding a half wave, center-tap or bridge rectifier
//! and a capacitor, inductor, Pi (C-L-C or C-R-C) or Zener filter. The transformer's secondary, the rectified
//! peak and average, what the filter leaves at the load, the diode and primary ratings, and
//! for the capacitor and inductor the part that gives a target ripple. The numbers are the textbook estimates of
//! `model::supply`, which the calculator page uses too.
use super::*;
use crate::model::supply::{
    DiodeKind, Filter, PowerSupply, Rectifier, SupplyInput, SupplyOperatingPoint,
};
use crate::model::units::format_prefixed;
use crate::pages::calc_page::Circuit;
use crate::pages::supply_page::{SupplyKind, SupplyPage};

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

/// Ripple factor targets for the inductor's design question.
const FACTOR_TARGETS: [f64; 4] = [0.02, 0.05, 0.1, 0.2];

/// Zener voltages people can buy.
const ZENERS: [f64; 7] = [3.3, 4.7, 5.1, 6.2, 9.1, 12.0, 15.0];

#[derive(Debug, Clone, Copy)]
pub struct Setup {
    pub supply: PowerSupply,
    /// A ripple, peak to peak, to find the capacitor for.
    pub target_ripple_v: f64,
    /// A ripple factor to find the inductor for.
    pub target_factor: f64,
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
    let filter = rng.pick(&[
        Filter::Capacitor,
        Filter::Inductor,
        Filter::Pi,
        Filter::PiRc,
        Filter::Zener,
    ]);
    // A few draws cannot take a Zener (a center tap on a small secondary), so draw again.
    let supply = (0..200)
        .find_map(|_| draw(rng, filter))
        .unwrap_or_else(|| PowerSupply {
            input: SupplyInput::default(),
            rectifier: Rectifier::Bridge,
            filter,
        });

    let peak = supply.peak_out();
    let own = supply
        .operating_point()
        .ok()
        .and_then(|op| op.ripple)
        .map_or(0.0, |r| r.peak_to_peak);
    // A target that is a sensible ripple for this supply, and not the one it already has.
    let target_ripple_v = (0..200)
        .map(|_| rng.pick(&RIPPLE_TARGETS))
        .find(|t| (0.02 * peak..=0.2 * peak).contains(t) && (t / own - 1.0).abs() > 0.1)
        .unwrap_or_else(|| round_sig(peak * 0.1, 1));
    let target_factor = rng.pick(&FACTOR_TARGETS);
    Setup {
        supply,
        target_ripple_v,
        target_factor,
    }
}

/// One random supply with the filter given, or `None` if the draw cannot work with it.
fn draw(rng: &mut Rng, filter: Filter) -> Option<PowerSupply> {
    let (primary_rms, frequency_hz) = rng.pick(&MAINS);
    // The inductor's formula is the full wave one.
    let rectifier = if filter == Filter::Inductor {
        rng.pick(&[Rectifier::CenterTap, Rectifier::Bridge])
    } else {
        rng.pick(&Rectifier::ALL)
    };
    let ratio = (0..200)
        .map(|_| rng.pick(&RATIOS))
        .find(|r| SECONDARY_RANGE.contains(&(primary_rms / r)))
        // 120 V and 230 V / 240 V all give a secondary in range at 10:1 or 20:1.
        .unwrap_or(10.0);
    let input = SupplyInput::default()
        .with_primary_rms(primary_rms)
        .with_ratio(ratio)
        .with_frequency_hz(frequency_hz)
        .with_diode_drop_v(rng.pick(&DIODE_DROPS))
        .with_load_ohm(resistor(rng, 2..=3));
    let mut supply = PowerSupply {
        input,
        rectifier,
        filter,
    };
    match filter {
        Filter::None => {}
        Filter::Capacitor => {
            supply
                .input
                .set_filter_f(capacitor_for_droop(rng, &supply, input.load_ohm()));
        }
        Filter::Inductor => {
            // wL / R between 1 and 8, so the choke makes a real difference.
            let w = 2.0 * PI * supply.ripple_hz();
            let x = rng.log_uniform(1.0, 8.0);
            supply
                .input
                .set_inductance_h(standard_value(x * input.load_ohm() / w));
        }
        Filter::Pi => {
            let c = capacitor_for_droop(rng, &supply, input.load_ohm());
            supply.input.set_filter_f(c);
            supply.input.set_filter2_f(c);
            // w²LC2 between 8 and 40: well past resonance, so the filter does its job.
            let w = 2.0 * PI * supply.ripple_hz();
            let k = rng.log_uniform(8.0, 40.0);
            supply
                .input
                .set_inductance_h(standard_value(k / (w * w * c)));
        }
        Filter::PiRc => {
            // Rs costs between a twentieth and a fifth of the load voltage.
            let rs = standard_value(input.load_ohm() * rng.log_uniform(0.05, 0.2));
            let c = capacitor_for_droop(rng, &supply, input.load_ohm() + rs);
            supply.input.set_series_ohm(rs);
            supply.input.set_filter_f(c);
            supply.input.set_filter2_f(c);
        }
        Filter::Zener => {
            let peak = supply.peak_out();
            let vz = rng.pick(&ZENERS);
            if vz > 0.7 * peak {
                return None;
            }
            // Rs passes a few times the load current, so there is some left for the Zener.
            let load_a = vz / input.load_ohm();
            let spare = rng.log_uniform(1.8, 4.0);
            supply.input.set_zener_v(vz);
            supply
                .input
                .set_series_ohm(standard_value((peak - vz) / (load_a * spare)));
            supply
                .input
                .set_filter_f(capacitor_for_droop(rng, &supply, supply.input.series_ohm()));
        }
    }
    let op = supply.operating_point().ok()?;
    op.regulator.is_none_or(|z| z.regulating).then_some(supply)
}

/// A standard C1 that leaves a modest droop when `ohm` discharges it: C = 1 / (fr R droop).
fn capacitor_for_droop(rng: &mut Rng, supply: &PowerSupply, ohm: f64) -> f64 {
    let droop = rng.log_uniform(*DROOP_RANGE.start(), *DROOP_RANGE.end());
    standard_value(1.0 / (supply.ripple_hz() * ohm * droop))
}

/// The lines above the questions.
fn givens(supply: &PowerSupply) -> Vec<String> {
    let input = supply.input;
    let mut given = vec![
        format!(
            "Primary: {} RMS at {}",
            si(input.primary_rms(), "V"),
            si(input.frequency_hz(), "Hz")
        ),
        format!("Turns ratio Np:Ns = {}:1", format_prefixed(input.ratio())),
        format!("Each diode drops {}", si(input.diode_drop_v(), "V")),
        format!("Filter: {}", supply.filter),
        format!("Load R = {}", si(input.load_ohm(), "Ω")),
    ];
    if supply.rectifier == Rectifier::CenterTap {
        given.insert(
            2,
            "The center tap splits the secondary in two equal halves".into(),
        );
    }
    if supply.filter.has_input_capacitor() {
        given.push(format!("C1 = {}", si(input.filter_f(), "F")));
    }
    if supply.filter.has_inductor() {
        given.push(format!("L = {}", si(input.inductance_h(), "H")));
    }
    match supply.filter {
        Filter::Pi => given.push(format!("C2 = {}", si(input.filter2_f(), "F"))),
        Filter::PiRc => {
            given.push(format!(
                "Series resistor Rs = {}",
                si(input.series_ohm(), "Ω")
            ));
            given.push(format!("C2 = {}", si(input.filter2_f(), "F")));
        }
        Filter::Zener => {
            given.push(format!(
                "Series resistor Rs = {}",
                si(input.series_ohm(), "Ω")
            ));
            given.push(format!("Zener Vz = {}", si(input.zener_v(), "V")));
        }
        Filter::None | Filter::Capacitor | Filter::Inductor => {}
    }
    given
}

fn drawing(supply: &PowerSupply) -> Drawing {
    let input = supply.input;
    let shown = SupplyKind {
        rectifier: supply.rectifier,
        filter: supply.filter,
    };
    let frequency = format_prefixed(input.frequency_hz());
    Drawing {
        file: SupplyPage::schematic_file(shown),
        values: vec![
            (
                "source",
                crate::practice::source_value(input.primary_rms(), &frequency),
            ),
            ("frequency", frequency),
            ("voltage", format_prefixed(input.primary_rms())),
            ("ratio", format_prefixed(input.ratio())),
            ("diode", format_prefixed(input.diode_drop_v())),
            ("diode_type", diode_type(input.diode_drop_v()).into()),
            ("load", format_prefixed(input.load_ohm())),
            ("filter", format_prefixed(input.filter_f())),
            ("inductance", format_prefixed(input.inductance_h())),
            ("filter2", format_prefixed(input.filter2_f())),
            ("series", format_prefixed(input.series_ohm())),
            ("zener", format_prefixed(input.zener_v())),
            ("voltage_kind", "RMS".into()),
        ],
    }
}

pub fn sheet(s: &Setup) -> Worksheet {
    let supply = s.supply;
    let op = supply
        .operating_point()
        .expect("generated problems are valid");

    let kind = SupplyKind {
        rectifier: supply.rectifier,
        filter: supply.filter,
    };
    let mut ws = Worksheet::new(
        "RC FILTER LAB / PRACTICE / SUPPLY",
        format!("{}, {}", SupplyPage::subtitle(kind), supply.filter),
        givens(&supply),
        drawing(&supply),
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
        "RECTIFIED OUTPUT, BEFORE THE FILTER",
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
    filter_rows(&mut ws, &op);
    ws.rows(
        "RATINGS",
        Some(piv_hint(supply.rectifier, supply.filter)),
        [
            Question::volts("PIV", op.piv),
            Question::amps("I primary", op.primary_current_rms),
        ],
    );
    design_rows(&mut ws, s);
    ws
}

/// What the filter leaves at the load.
fn filter_rows(ws: &mut Worksheet, op: &SupplyOperatingPoint) {
    let ripple = op.ripple.expect("generated problems have a filter");
    let c1_ripple = op.input_ripple_pp.unwrap_or(0.0);
    let dc = Question::volts("Vdc", op.dc_out);
    let load = Question::amps("I load", op.load_current);
    let factor = Question::ratio("Ripple factor", ripple.factor);
    match op.filter {
        Filter::None => {}
        Filter::Capacitor => ws.rows(
            "WITH THE FILTER CAPACITOR",
            Some(
                "Vr(pp) = Vp(out) / (fr × R × C), with fr the ripple frequency. \
                 Vdc = Vp(out) − Vr / 2. I = Vdc / R. \
                 Ripple factor = Vr(rms) / Vdc, a plain ratio, where Vr(rms) = Vr(pp) / (2√3).",
            ),
            [Question::volts("Vr pp", c1_ripple), dc, load, factor],
        ),
        Filter::Inductor => ws.rows(
            "WITH THE SERIES INDUCTOR",
            Some(
                "Vdc = 2 × Vp(out) / π: an ideal inductor drops no DC. The ripple at fr has \
                 amplitude 4 × Vp(out) / (3π) × R / √(R² + (2π × fr × L)²). Vr(rms) = \
                 amplitude / √2. Ripple factor = Vr(rms) / Vdc.",
            ),
            [dc, Question::volts("Vr rms", ripple.rms), factor, load],
        ),
        Filter::Pi => ws.rows(
            "WITH THE PI FILTER",
            Some(
                "Vr on C1 = Vp(out) / (fr × R × C1) and Vdc = Vp(out) − Vr / 2. Its ripple at \
                 fr has amplitude Vr / π, and L with C2 ∥ R divides it by \
                 |1 − ω²LC2 + jωL/R|, ω = 2π × fr. Vr out(rms) = that amplitude / √2.",
            ),
            [
                Question::volts("Vr C1 pp", c1_ripple),
                dc,
                Question::volts("Vr out rms", ripple.rms),
                factor,
                load,
            ],
        ),
        Filter::PiRc => {
            let drop = op.series_drop_v.unwrap_or(0.0);
            ws.rows(
                "WITH THE C-R-C PI FILTER",
                Some(
                    "Vr on C1 = Vp(out) / (fr × (Rs + R) × C1) and Vdc on C1 = Vp(out) − Vr / 2. \
                     Vdc at the load is that × R / (R + Rs). The ripple at fr has amplitude \
                     Vr / π, divided by |1 + Rs/R + jω × Rs × C2|. Vr out(rms) = amplitude / √2.",
                ),
                [
                    Question::volts("Vr C1 pp", c1_ripple),
                    Question::volts("Vdc on C1", op.dc_out + drop),
                    dc,
                    Question::volts("Vr out rms", ripple.rms),
                    factor,
                    load,
                    Question::watts("P Rs", drop * op.load_current),
                ],
            );
        }
        Filter::Zener => {
            let z = op.regulator.expect("a Zener supply has a regulator");
            ws.rows(
                "WITH THE ZENER REGULATOR",
                Some(
                    "Vr on C1 = (Vp(out) − Vz) / (fr × Rs × C1) and its average is \
                     Vp(out) − Vr / 2. The output holds at Vz. I(Rs) = (V(C1) − Vz) / Rs, \
                     I load = Vz / R, and the Zener takes the difference. P = Vz × Iz.",
                ),
                [
                    Question::volts("Vr C1 pp", c1_ripple),
                    Question::volts("Vdc on C1", z.input_dc),
                    Question::volts("V out", op.dc_out),
                    Question::amps("I Rs", z.series_current),
                    load,
                    Question::amps("I Zener", z.zener_current),
                    Question::watts("P Zener", z.zener_power),
                ],
            );
        }
    }
}

/// The part that gives a target ripple, where one formula finds it.
fn design_rows(ws: &mut Worksheet, s: &Setup) {
    match s.supply.filter {
        Filter::Capacitor => ws.rows(
            format!("DESIGN: RIPPLE OF {}", si(s.target_ripple_v, "V")),
            Some("C = Vp(out) / (fr × R × Vr), for the ripple Vr you want."),
            [Question::farads(
                "C for Vr",
                s.supply.capacitor_for_ripple(s.target_ripple_v),
            )],
        ),
        Filter::Inductor => {
            if let Some(l) = s.supply.inductance_for_ripple_factor(s.target_factor) {
                ws.rows(
                    format!("DESIGN: RIPPLE FACTOR OF {}", s.target_factor),
                    Some("Ripple factor = (√2 / 3) / √(1 + (2π × fr × L / R)²). Solve for L."),
                    [Question::henries("L for factor", l)],
                );
            }
        }
        Filter::None | Filter::Pi | Filter::PiRc | Filter::Zener => {}
    }
}

/// How to find the peak inverse voltage, which depends on the wiring, and the primary current.
fn piv_hint(rectifier: Rectifier, filter: Filter) -> &'static str {
    match rectifier {
        Rectifier::HalfWave if filter.has_input_capacitor() => {
            "PIV with a capacitor at the diode = 2 × the peak into it: the capacitor holds the \
             cathode at the peak while the secondary swings the other way. \
             I primary = power in / primary voltage, for an ideal transformer."
        }
        Rectifier::HalfWave => {
            "PIV = the peak into the diode. \
             I primary = power out / primary voltage, for an ideal transformer."
        }
        Rectifier::CenterTap => {
            "PIV = 2 × the peak of one half − Vf. \
             I primary = power in / primary voltage, for an ideal transformer."
        }
        Rectifier::Bridge => {
            "PIV = the secondary's peak − Vf. \
             I primary = power in / primary voltage, for an ideal transformer."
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
    fn setups_are_valid_and_every_filter_and_rectifier_comes_up() {
        for s in many() {
            s.supply.validate().unwrap();
            assert!(SECONDARY_RANGE.contains(&s.supply.secondary_rms()));
            let op = s.supply.operating_point().unwrap();
            assert!(!op.ripple.unwrap().sags_to_zero, "{:?}", s.supply);
            assert!(op.dc_out > 0.0 && op.load_current > 0.0);
            if let Some(z) = op.regulator {
                assert!(z.regulating && z.zener_current > 0.0, "{:?}", s.supply);
            }
            if s.supply.filter == Filter::Inductor {
                assert!(s.supply.rectifier.is_full_wave());
            }
        }
        for filter in &Filter::ALL[1..] {
            assert!(many().any(|s| s.supply.filter == *filter), "{filter}");
        }
        for rect in Rectifier::ALL {
            assert!(many().any(|s| s.supply.rectifier == rect), "{rect}");
        }
    }

    #[test]
    fn each_filter_asks_its_own_questions() {
        for s in many() {
            let ws = sheet(&s);
            let has = |label| ws.answer_of(label).is_some();
            assert_eq!(has("Vr pp"), s.supply.filter == Filter::Capacitor);
            let pi = matches!(s.supply.filter, Filter::Pi | Filter::PiRc);
            assert_eq!(has("Vr out rms"), pi);
            assert_eq!(has("P Rs"), s.supply.filter == Filter::PiRc);
            assert_eq!(has("I Zener"), s.supply.filter == Filter::Zener);
            assert_eq!(has("Vr rms"), s.supply.filter == Filter::Inductor);
        }
    }

    #[test]
    fn the_design_answers_give_the_ripple_asked_for() {
        for s in many() {
            let ws = sheet(&s);
            let mut back = s.supply;
            if let Some(c) = ws.answer_of("C for Vr") {
                back.input.set_filter_f(c);
                let got = back.operating_point().unwrap().ripple.unwrap().peak_to_peak;
                assert!((got / s.target_ripple_v - 1.0).abs() < 1e-9);
            }
            if let Some(l) = ws.answer_of("L for factor") {
                back.input.set_inductance_h(l);
                let got = back.operating_point().unwrap().ripple.unwrap().factor;
                assert!((got / s.target_factor - 1.0).abs() < 1e-9);
            }
        }
    }

    #[test]
    fn a_perfect_answer_grades_correct_and_one_far_off_does_not() {
        for s in many().take(40) {
            let ws = sheet(&s);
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
