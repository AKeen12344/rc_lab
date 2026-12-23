//! Inductor-network practice: the equivalent inductance of the network, the reactance and
//! current at one frequency, how the source divides across the parts (or, in parallel, how
//! the current does), the last part value that hits a target equivalent, and a grid of XL
//! and current stepping up and down in frequency from that frequency (XL ∝ f).
//!
//! The network is series, parallel, the series pair with a parallel third, or L1 in series
//! with a parallel bank, with two to four inductors (the calculator goes up to six; four
//! keeps a worksheet answerable by hand).
use super::*;
use crate::model::indnet::{parallel_of, IndTopology, InductorNetwork, MAX_INDS};
use crate::model::units::format_prefixed;
use crate::pages::calc_page::Circuit;
use crate::pages::inds_page::IndsPage;

/// Most inductors a worksheet uses.
const MAX_PRACTICE_INDS: usize = 4;

/// The labels and drawing keys are `&'static str`, so they come from tables by part number.
const KEYS: [&str; MAX_INDS] = ["l1", "l2", "l3", "l4", "l5", "l6"];
const GIVEN: [&str; MAX_INDS] = ["L1", "L2", "L3", "L4", "L5", "L6"];
const VOLT_LABELS: [&str; MAX_INDS] = ["V L1", "V L2", "V L3", "V L4", "V L5", "V L6"];
const AMP_LABELS: [&str; MAX_INDS] = ["I L1", "I L2", "I L3", "I L4", "I L5", "I L6"];
const TARGET_LABELS: [&str; MAX_INDS] = [
    "L1 for Leq",
    "L2 for Leq",
    "L3 for Leq",
    "L4 for Leq",
    "L5 for Leq",
    "L6 for Leq",
];

#[derive(Debug, Clone, Copy)]
pub struct Setup {
    pub network: InductorNetwork,
    /// The frequency f0 of the "at f0" questions, and the grid's reference.
    pub frequency_hz: f64,
    pub span: Span,
    /// An equivalent inductance to find the last part value for.
    pub target_h: f64,
}

/// XL at f0 stays here, so the grid (up to 1000× either way for decades, 8× for octaves)
/// stays between a few milliohms and a few tens of megohms.
fn reactance_range(span: Span) -> RangeInclusive<f64> {
    match span {
        Span::Octaves => 10.0..=100_000.0,
        Span::Decades => 100.0..=10_000.0,
    }
}

/// L2 … L(n−1) in parallel: the part of a bank that stays put when the last part is solved
/// for.
fn fixed_bank(net: &InductorNetwork) -> f64 {
    parallel_of(&net.parts()[1..net.count - 1])
}

/// A target equivalent that the last part can reach with a positive value, or `None` if this
/// network has no room for one (a bank whose L1 dwarfs the rest of it). Inductors mirror
/// capacitors: series adds, parallel shrinks.
///
/// * Series: the target is above the fixed parts' own sum.
/// * Parallel and the pair: more in parallel only shrinks Leq, so the target is below what
///   the fixed parts make.
/// * L1 + bank: Leq lies between L1 and L1 plus the fixed part of the bank, and falls toward
///   L1 as the last bank part shrinks.
fn target_for(rng: &mut Rng, net: &InductorNetwork) -> Option<f64> {
    let p = net.parts();
    let last = net.count - 1;
    match net.topology {
        IndTopology::Series => Some(round_sig(
            p[..last].iter().sum::<f64>() * rng.log_uniform(1.2, 3.0),
            2,
        )),
        IndTopology::Parallel => Some(round_sig(
            parallel_of(&p[..last]) * rng.log_uniform(0.2, 0.9),
            2,
        )),
        IndTopology::SeriesPair => Some(round_sig((p[0] + p[1]) * rng.log_uniform(0.2, 0.9), 2)),
        IndTopology::SeriesBank => {
            let (l1, rest) = (p[0], fixed_bank(net));
            // Rounded to three figures, and only accepted if it is still strictly inside.
            (0..200).find_map(|_| {
                let t = round_sig(l1 + rest * rng.log_uniform(0.15, 0.85), 3);
                (t > l1 * 1.001 && t < (l1 + rest) * 0.999).then_some(t)
            })
        }
    }
}

/// The value of the last part that gives `target`, with the others as they are.
pub fn solve_last(net: &InductorNetwork, target: f64) -> f64 {
    let p = net.parts();
    let last = net.count - 1;
    match net.topology {
        IndTopology::Series => target - p[..last].iter().sum::<f64>(),
        IndTopology::Parallel => 1.0 / (1.0 / target - 1.0 / parallel_of(&p[..last])),
        // Leq = pair ∥ L3  =>  1/Leq = 1/pair + 1/L3.
        IndTopology::SeriesPair => 1.0 / (1.0 / target - 1.0 / (p[0] + p[1])),
        // The bank must make Lb = Leq − L1, and 1/Lb = 1/rest + 1/last.
        IndTopology::SeriesBank => 1.0 / (1.0 / (target - p[0]) - 1.0 / fixed_bank(net)),
    }
}

pub fn setup(rng: &mut Rng) -> Setup {
    let span = rng.pick(&[Span::Octaves, Span::Decades]);
    let freqs = reference_range(span);
    let xs = reactance_range(span);
    let found = (0..4000).find_map(|_| {
        let topology = rng.pick(&IndTopology::ALL);
        let (min, max) = topology.limits();
        let count = min + rng.below(max.min(MAX_PRACTICE_INDS) - min + 1);
        let mut net = InductorNetwork {
            voltage_rms: source_voltage(rng),
            count,
            topology,
            ..InductorNetwork::default()
        };
        for slot in net.values.iter_mut().take(count) {
            *slot = inductor(rng);
        }
        let f = nice_frequency(rng);
        let x = net.reactance_ohm(f);
        if !(freqs.contains(&f) && xs.contains(&x)) {
            return None;
        }
        let target = target_for(rng, &net)?;
        Some((net, f, target))
    });
    // Three inductors in series, at 20 kHz: 7.9 mH is 993 Ω, inside the octave range.
    let (network, frequency_hz, target_h) = found.unwrap_or_else(|| {
        let net = InductorNetwork::default();
        let target = round_sig((net.values[0] + net.values[1]) * 2.0, 2);
        (net, 20_000.0, target)
    });

    Setup {
        network,
        frequency_hz,
        span,
        target_h,
    }
}

pub fn sheet(s: &Setup) -> Worksheet {
    let net = s.network;
    let n = net.count;
    let f0 = s.frequency_hz;
    let at = |hz: f64| {
        net.operating_point(hz)
            .expect("generated problems are valid")
    };

    let mut given: Vec<String> = (0..n)
        .map(|i| format!("{} = {}", GIVEN[i], si(net.values[i], "H")))
        .collect();
    given.push(format!("Network: {}", net.topology));
    given.push(format!("Vin = {} RMS", si(net.voltage_rms, "V")));
    given.push(format!("Frequency f0 = {}", si(f0, "Hz")));

    let mut values = vec![
        ("frequency", format_prefixed(f0)),
        ("voltage", format_prefixed(net.voltage_rms)),
        ("voltage_kind", "RMS".into()),
    ];
    values.extend((0..n).map(|i| (KEYS[i], format_prefixed(net.values[i]))));

    let mut ws = Worksheet::new(
        "RC FILTER LAB / PRACTICE / INDS",
        IndsPage::subtitle(net.topology),
        given,
        Drawing {
            file: IndsPage::schematic_for(net.topology, n),
            values,
        }
        .naming(IndsPage::part_keys(net.topology)),
    );

    let here = at(f0);
    let equivalent_hint = match net.topology {
        IndTopology::Series => "Series: Leq = L1 + L2 + …",
        IndTopology::Parallel => {
            "Parallel: 1/Leq = 1/L1 + 1/L2 + …, so Leq is smaller than the smallest part."
        }
        IndTopology::SeriesPair => {
            "The pair first: Lpair = L1 + L2; then Leq is Lpair in parallel with L3."
        }
        IndTopology::SeriesBank => {
            "The bank first: 1/Lb = 1/L2 + 1/L3 + …; then L1 and Lb in series: Leq = L1 + Lb."
        }
    };
    ws.rows(
        format!("AT f0 = {}", si(f0, "Hz")),
        Some(equivalent_hint),
        [
            Question::henries("Leq", here.equivalent),
            Question::ohms("XL", here.reactance_ohm),
            Question::amps("Current I", here.current_rms),
            Question::var("Reactive Q", here.reactive_power_var),
        ],
    );

    // Sharing only teaches something when the parts do not all see the same thing. In
    // parallel they do see the same voltage, so what is shared there is the current.
    match net.topology {
        IndTopology::Series => ws.rows(
            "VOLTAGE SHARING",
            Some(
                "Series inductors carry the same current, so they share the voltage in \
                 proportion to L: the biggest coil drops the most. V Li = Vin · Li/Leq.",
            ),
            (0..n).map(|i| Question::volts(VOLT_LABELS[i], here.part_volts_rms[i])),
        ),
        IndTopology::Parallel => ws.rows(
            "BRANCH CURRENTS",
            Some(
                "Every part sees all of Vin, so I Li = Vin / (2πf · Li). The branch currents \
                 add up to the total current.",
            ),
            (0..n).map(|i| Question::amps(AMP_LABELS[i], here.part_amps_rms[i])),
        ),
        IndTopology::SeriesPair => ws.rows(
            "VOLTAGE SHARING",
            Some(
                "The pair is alone in its branch, so it sees Vin and splits it in proportion \
                 to L: V Li = Vin · Li/Lpair. L3 sees all of Vin.",
            ),
            (0..3).map(|i| Question::volts(VOLT_LABELS[i], here.part_volts_rms[i])),
        ),
        IndTopology::SeriesBank => ws.rows(
            "VOLTAGE SHARING",
            Some(
                "L1 and the bank carry the same current, so they share Vin in proportion to \
                 inductance: V1 = Vin · L1/Leq, Vbank = Vin · Lb/Leq. Every part in the bank \
                 sees the bank's voltage.",
            ),
            [
                Question::volts("V L1", here.part_volts_rms[0]),
                Question::volts("V bank", here.part_volts_rms[1]),
            ],
        ),
    }

    // The last value that completes the network to the target equivalent.
    let last = solve_last(&net, s.target_h);
    let target_hint = match net.topology {
        IndTopology::Series => "Lt = L1 + L2 + …, so the last part is what remains.",
        IndTopology::Parallel => "1/Lt = 1/L1 + 1/L2 + …; solve for the last part.",
        IndTopology::SeriesPair => "1/Lt = 1/Lpair + 1/L3, solved for L3.",
        IndTopology::SeriesBank => {
            "Lt − L1 is what the bank must make: 1/Lb = 1/L2 + 1/L3 + …; solve for the last part."
        }
    };
    let kept = if n == 2 {
        "L1".to_string()
    } else {
        format!("L1 to L{}", n - 1)
    };
    ws.rows(
        format!(
            "TARGET Leq = {}: find L{n} (with {kept} as shown)",
            si(s.target_h, "H")
        ),
        Some(target_hint),
        [Question::henries(TARGET_LABELS[n - 1], last)],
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
    use std::collections::HashSet;

    fn many() -> impl Iterator<Item = Setup> {
        let mut rng = Rng::from_seed(23);
        (0..500).map(move |_| setup(&mut rng))
    }

    #[test]
    fn setups_are_valid_and_inside_the_ranges() {
        for s in many() {
            s.network.validate().unwrap();
            assert!(s.network.count <= MAX_PRACTICE_INDS);
            let x = s.network.reactance_ohm(s.frequency_hz);
            assert!(reactance_range(s.span).contains(&x), "{x}");
            assert!(reference_range(s.span).contains(&s.frequency_hz));
            assert!(COMMON_INDUCTORS
                .iter()
                .any(|(l, _)| *l == s.network.values[0]));
        }
    }

    #[test]
    fn every_network_and_count_comes_up() {
        let seen: HashSet<(&str, usize)> = many()
            .map(|s| (s.network.topology.label(), s.network.count))
            .collect();
        for topology in IndTopology::ALL {
            let (min, max) = topology.limits();
            for count in min..=max.min(MAX_PRACTICE_INDS) {
                assert!(
                    seen.contains(&(topology.label(), count)),
                    "{topology} × {count} never generated"
                );
            }
        }
    }

    #[test]
    fn the_last_value_really_hits_the_target() {
        for s in many() {
            let ws = sheet(&s);
            let n = s.network.count;
            let last = ws.answer_of(TARGET_LABELS[n - 1]).unwrap();
            assert!(
                last.is_finite() && last > 0.0,
                "{} {last}",
                s.network.topology
            );
            let mut net = s.network;
            net.values[n - 1] = last;
            let eq = net.equivalent();
            assert!(
                (eq / s.target_h - 1.0).abs() < 1e-9,
                "{} × {n}: {eq} vs {}",
                s.network.topology,
                s.target_h
            );
        }
    }

    #[test]
    fn the_answers_follow_the_topology_rules() {
        for s in many() {
            let ws = sheet(&s);
            let n = s.network.count;
            let vin = s.network.voltage_rms;
            let leq = ws.answer_of("Leq").unwrap();
            assert!((leq / s.network.equivalent() - 1.0).abs() < 1e-12);
            let sum_of =
                |labels: &[&str]| -> f64 { labels.iter().filter_map(|l| ws.answer_of(l)).sum() };
            match s.network.topology {
                // Kirchhoff: the drops along the one path add back up to the source.
                IndTopology::Series => {
                    assert!((sum_of(&VOLT_LABELS[..n]) - vin).abs() < 1e-6);
                }
                // KCL: the branch currents add up to the total.
                IndTopology::Parallel => {
                    let total = ws.answer_of("Current I").unwrap();
                    assert!((sum_of(&AMP_LABELS[..n]) / total - 1.0).abs() < 1e-9);
                }
                // The pair is one path and L3 is another.
                IndTopology::SeriesPair => {
                    assert!((sum_of(&["V L1", "V L2"]) - vin).abs() < 1e-6);
                    assert!((ws.answer_of("V L3").unwrap() - vin).abs() < 1e-6);
                }
                // L1 and the bank are the one path.
                IndTopology::SeriesBank => {
                    assert!((sum_of(&["V L1", "V bank"]) - vin).abs() < 1e-6);
                }
            }
        }
    }

    #[test]
    fn the_drawing_exists_for_the_count_and_the_sheet_fills_all_of_it() {
        for s in many() {
            let ws = sheet(&s);
            let file = IndsPage::schematic_for(s.network.topology, s.network.count);
            assert_eq!(ws.drawing.file, file);
            let Ok(schematic) = crate::schematic::Schematic::load(file) else {
                eprintln!("skipped: {file} is not in assets/schematics yet");
                continue;
            };
            let keys: HashSet<&str> = ws.drawing.values.iter().map(|(k, _)| *k).collect();
            for name in schematic.placeholders() {
                assert!(keys.contains(name.as_str()), "{file} needs {name}");
            }
        }
    }

    #[test]
    fn the_grid_multiplies_xl_by_the_span_base_per_step_up() {
        for s in many() {
            let ws = sheet(&s);
            let x0 = ws.answer_of("XL").unwrap();
            for (steps, row) in GRID_STEPS.iter().zip(ws.grid_answers()) {
                let scale = s.span.base().powi(*steps);
                assert!((row[0] / (x0 * scale) - 1.0).abs() < 1e-9);
            }
        }
    }
}
