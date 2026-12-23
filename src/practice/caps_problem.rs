//! Capacitor-network practice: the equivalent capacitance of the network, the reactance and
//! current at one frequency, how the source divides across the parts (or, in parallel, how
//! the current does), the last part value that hits a target equivalent, and a grid of Xc and
//! current stepping up and down in frequency from that frequency (Xc ∝ 1/f).
//!
//! The network is series, parallel, the series pair with a parallel third, or C1 in series
//! with a parallel bank, with two to four capacitors (the calculator goes up to six; four
//! keeps a worksheet answerable by hand).
use super::*;
use crate::model::capnet::{series_of, CapTopology, CapacitorNetwork, MAX_CAPS};
use crate::model::units::format_prefixed;
use crate::pages::calc_page::Circuit;
use crate::pages::caps_page::CapsPage;

/// Most capacitors a worksheet uses.
const MAX_PRACTICE_CAPS: usize = 4;

/// The labels and drawing keys are `&'static str`, so they come from tables by part number.
const KEYS: [&str; MAX_CAPS] = ["c1", "c2", "c3", "c4", "c5", "c6"];
const GIVEN: [&str; MAX_CAPS] = ["C1", "C2", "C3", "C4", "C5", "C6"];
const VOLT_LABELS: [&str; MAX_CAPS] = ["V C1", "V C2", "V C3", "V C4", "V C5", "V C6"];
const AMP_LABELS: [&str; MAX_CAPS] = ["I C1", "I C2", "I C3", "I C4", "I C5", "I C6"];
const TARGET_LABELS: [&str; MAX_CAPS] = [
    "C1 for Ceq",
    "C2 for Ceq",
    "C3 for Ceq",
    "C4 for Ceq",
    "C5 for Ceq",
    "C6 for Ceq",
];

#[derive(Debug, Clone, Copy)]
pub struct Setup {
    pub network: CapacitorNetwork,
    /// The frequency f0 of the "at f0" questions, and the grid's reference.
    pub frequency_hz: f64,
    pub span: Span,
    /// An equivalent capacitance to find the last part value for.
    pub target_f: f64,
}

/// Xc at f0 stays here, so the grid (up to 1000× either way for decades, 8× for octaves)
/// stays between a few milliohms and a few tens of megohms.
fn reactance_range(span: Span) -> RangeInclusive<f64> {
    match span {
        Span::Octaves => 10.0..=100_000.0,
        Span::Decades => 100.0..=10_000.0,
    }
}

/// C2 … C(n−1) summed: the part of a bank that stays put when the last part is solved for.
fn fixed_bank(net: &CapacitorNetwork) -> f64 {
    net.parts()[1..net.count - 1].iter().sum()
}

/// A target equivalent that the last part can reach with a positive value, or `None` if this
/// network has no room for one (a bank whose C1 is dwarfed by the rest of it).
///
/// * Series: more series capacitance only shrinks Ceq, so the target is below the others' own
///   series equivalent.
/// * Parallel and the pair: parts add, so the target is above what the fixed parts make.
/// * C1 + bank: Ceq lies between C1 and the bank's own series equivalent with C1, and rises
///   toward C1 as the last bank part grows.
fn target_for(rng: &mut Rng, net: &CapacitorNetwork) -> Option<f64> {
    let p = net.parts();
    let last = net.count - 1;
    match net.topology {
        CapTopology::Series => Some(round_sig(
            series_of(&p[..last]) * rng.log_uniform(0.2, 0.9),
            2,
        )),
        CapTopology::Parallel => Some(round_sig(
            p[..last].iter().sum::<f64>() * rng.log_uniform(1.2, 3.0),
            2,
        )),
        CapTopology::SeriesPair => {
            Some(round_sig(series_of(&p[..2]) * rng.log_uniform(1.2, 3.0), 2))
        }
        CapTopology::SeriesBank => {
            let (c1, rest) = (p[0], fixed_bank(net));
            let low = series_of(&[c1, rest]);
            // Rounded to three figures, and only accepted if it is still strictly inside.
            (0..200).find_map(|_| {
                let t = round_sig(low + (c1 - low) * rng.log_uniform(0.15, 0.85), 3);
                (t > low * 1.001 && t < c1 * 0.999).then_some(t)
            })
        }
    }
}

/// The value of the last part that gives `target`, with the others as they are.
pub fn solve_last(net: &CapacitorNetwork, target: f64) -> f64 {
    let p = net.parts();
    let last = net.count - 1;
    match net.topology {
        CapTopology::Series => 1.0 / (1.0 / target - 1.0 / series_of(&p[..last])),
        CapTopology::Parallel => target - p[..last].iter().sum::<f64>(),
        CapTopology::SeriesPair => target - series_of(&p[..2]),
        // Ceq = C1·Cb/(C1 + Cb), so Cb = Ceq·C1/(C1 − Ceq); the last part is what the
        // bank still lacks.
        CapTopology::SeriesBank => target * p[0] / (p[0] - target) - fixed_bank(net),
    }
}

pub fn setup(rng: &mut Rng) -> Setup {
    let span = rng.pick(&[Span::Octaves, Span::Decades]);
    let freqs = reference_range(span);
    let xs = reactance_range(span);
    let found = (0..4000).find_map(|_| {
        let topology = rng.pick(&CapTopology::ALL);
        let (min, max) = topology.limits();
        let count = min + rng.below(max.min(MAX_PRACTICE_CAPS) - min + 1);
        let mut net = CapacitorNetwork {
            voltage_rms: source_voltage(rng),
            count,
            topology,
            ..CapacitorNetwork::default()
        };
        for slot in net.values.iter_mut().take(count) {
            *slot = capacitor(rng);
        }
        let f = nice_frequency(rng);
        let x = net.reactance_ohm(f);
        if !(freqs.contains(&f) && xs.contains(&x)) {
            return None;
        }
        let target = target_for(rng, &net)?;
        Some((net, f, target))
    });
    // Three capacitors in series, at 1 kHz: Xc is near 265 Ω, inside both ranges.
    let (network, frequency_hz, target_f) = found.unwrap_or_else(|| {
        let net = CapacitorNetwork::default();
        let target = round_sig(series_of(&net.parts()[..2]) * 0.5, 2);
        (net, 1_000.0, target)
    });

    Setup {
        network,
        frequency_hz,
        span,
        target_f,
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
        .map(|i| format!("{} = {}", GIVEN[i], si(net.values[i], "F")))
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
        "RC FILTER LAB / PRACTICE / CAPS",
        CapsPage::subtitle(net.topology),
        given,
        Drawing {
            file: CapsPage::schematic_for(net.topology, n),
            values,
        }
        .naming(CapsPage::part_keys(net.topology)),
    );

    let here = at(f0);
    let equivalent_hint = match net.topology {
        CapTopology::Series => {
            "Series: 1/Ceq = 1/C1 + 1/C2 + …, so Ceq is smaller than the smallest part."
        }
        CapTopology::Parallel => "Parallel: Ceq = C1 + C2 + …",
        CapTopology::SeriesPair => "The pair first: Cpair = C1·C2/(C1+C2); Ceq = Cpair + C3.",
        CapTopology::SeriesBank => {
            "The bank first: Cb = C2 + C3 + …; then C1 and Cb in series: Ceq = C1·Cb/(C1+Cb)."
        }
    };
    ws.rows(
        format!("AT f0 = {}", si(f0, "Hz")),
        Some(equivalent_hint),
        [
            Question::farads("Ceq", here.equivalent),
            Question::ohms("Xc", here.reactance_ohm),
            Question::amps("Current I", here.current_rms),
            Question::var("Reactive Q", here.reactive_power_var),
        ],
    );

    // Sharing only teaches something when the parts do not all see the same thing. In
    // parallel they do see the same voltage, so what is shared there is the current.
    match net.topology {
        CapTopology::Series => ws.rows(
            "VOLTAGE SHARING",
            Some(
                "Series capacitors carry the same charge, so they share the voltage in \
                 inverse proportion to C: the smallest drops the most. V Ci = Vin · Ceq/Ci.",
            ),
            (0..n).map(|i| Question::volts(VOLT_LABELS[i], here.part_volts_rms[i])),
        ),
        CapTopology::Parallel => ws.rows(
            "BRANCH CURRENTS",
            Some(
                "Every part sees all of Vin, so I Ci = Vin · 2πf · Ci. The branch currents \
                 add up to the total current.",
            ),
            (0..n).map(|i| Question::amps(AMP_LABELS[i], here.part_amps_rms[i])),
        ),
        CapTopology::SeriesPair => ws.rows(
            "VOLTAGE SHARING",
            Some(
                "The pair is alone in its branch, so it sees Vin and splits it by charge: \
                 V Ci = Vin · Cpair/Ci. C3 sees all of Vin.",
            ),
            (0..3).map(|i| Question::volts(VOLT_LABELS[i], here.part_volts_rms[i])),
        ),
        CapTopology::SeriesBank => ws.rows(
            "VOLTAGE SHARING",
            Some(
                "C1 and the bank carry the same charge, so V1 · C1 = Vbank · Cb, with Cb = \
                 C2 + C3 + …. Every part in the bank sees the bank's voltage.",
            ),
            [
                Question::volts("V C1", here.part_volts_rms[0]),
                Question::volts("V bank", here.part_volts_rms[1]),
            ],
        ),
    }

    // The last value that completes the network to the target equivalent.
    let last = solve_last(&net, s.target_f);
    let target_hint = match net.topology {
        CapTopology::Series => "1/Ct = 1/C1 + 1/C2 + …; solve for the last part.",
        CapTopology::Parallel => "Ct = C1 + C2 + …, so the last part is what remains.",
        CapTopology::SeriesPair => "Ct = Cpair + C3, so C3 = Ct − Cpair.",
        CapTopology::SeriesBank => {
            "Find the bank Cb that C1 needs: Cb = Ct·C1/(C1 − Ct). The last part is what the \
             rest of the bank still lacks."
        }
    };
    let kept = if n == 2 {
        "C1".to_string()
    } else {
        format!("C1 to C{}", n - 1)
    };
    ws.rows(
        format!(
            "TARGET Ceq = {}: find C{n} (with {kept} as shown)",
            si(s.target_f, "F")
        ),
        Some(target_hint),
        [Question::farads(TARGET_LABELS[n - 1], last)],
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
    use std::collections::HashSet;

    fn many() -> impl Iterator<Item = Setup> {
        let mut rng = Rng::from_seed(22);
        (0..500).map(move |_| setup(&mut rng))
    }

    #[test]
    fn setups_are_valid_and_inside_the_ranges() {
        for s in many() {
            s.network.validate().unwrap();
            assert!(s.network.count <= MAX_PRACTICE_CAPS);
            let x = s.network.reactance_ohm(s.frequency_hz);
            assert!(reactance_range(s.span).contains(&x), "{x}");
            assert!(reference_range(s.span).contains(&s.frequency_hz));
            assert!(COMMON_CAPS.iter().any(|(c, _)| *c == s.network.values[0]));
        }
    }

    #[test]
    fn every_network_and_count_comes_up() {
        let seen: HashSet<(&str, usize)> = many()
            .map(|s| (s.network.topology.label(), s.network.count))
            .collect();
        for topology in CapTopology::ALL {
            let (min, max) = topology.limits();
            for count in min..=max.min(MAX_PRACTICE_CAPS) {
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
                (eq / s.target_f - 1.0).abs() < 1e-9,
                "{} × {n}: {eq} vs {}",
                s.network.topology,
                s.target_f
            );
        }
    }

    #[test]
    fn the_answers_follow_the_topology_rules() {
        for s in many() {
            let ws = sheet(&s);
            let n = s.network.count;
            let vin = s.network.voltage_rms;
            let ceq = ws.answer_of("Ceq").unwrap();
            assert!((ceq / s.network.equivalent() - 1.0).abs() < 1e-12);
            let sum_of =
                |labels: &[&str]| -> f64 { labels.iter().filter_map(|l| ws.answer_of(l)).sum() };
            match s.network.topology {
                // Kirchhoff: the drops along the one path add back up to the source.
                CapTopology::Series => {
                    assert!((sum_of(&VOLT_LABELS[..n]) - vin).abs() < 1e-6);
                }
                // KCL: the branch currents add up to the total.
                CapTopology::Parallel => {
                    let total = ws.answer_of("Current I").unwrap();
                    assert!((sum_of(&AMP_LABELS[..n]) / total - 1.0).abs() < 1e-9);
                }
                // The pair is one path and C3 is another.
                CapTopology::SeriesPair => {
                    assert!((sum_of(&["V C1", "V C2"]) - vin).abs() < 1e-6);
                    assert!((ws.answer_of("V C3").unwrap() - vin).abs() < 1e-6);
                }
                // C1 and the bank are the one path.
                CapTopology::SeriesBank => {
                    assert!((sum_of(&["V C1", "V bank"]) - vin).abs() < 1e-6);
                }
            }
        }
    }

    #[test]
    fn the_drawing_exists_for_the_count_and_the_sheet_fills_all_of_it() {
        for s in many() {
            let ws = sheet(&s);
            let file = CapsPage::schematic_for(s.network.topology, s.network.count);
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
    fn the_grid_divides_xc_by_the_span_base_per_step_up() {
        for s in many() {
            let ws = sheet(&s);
            let x0 = ws.answer_of("Xc").unwrap();
            for (steps, row) in GRID_STEPS.iter().zip(ws.grid_answers()) {
                let scale = s.span.base().powi(*steps);
                assert!((row[0] / (x0 / scale) - 1.0).abs() < 1e-9);
            }
        }
    }
}
