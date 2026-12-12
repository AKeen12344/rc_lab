//! Inductor-network practice: the equivalent inductance of the three parts, the reactance
//! and current at one frequency, how the source divides across the parts, the third value
//! that hits a target equivalent, and a grid of XL and current stepping up and down in
//! frequency from that frequency (XL ∝ f).
use super::*;
use crate::model::combo::{ComboInput, InductorNetwork, Topology};
use crate::model::units::format_prefixed;
use crate::pages::calc_page::Circuit;
use crate::pages::inds_page::IndsPage;

#[derive(Debug, Clone, Copy)]
pub struct Setup {
    pub network: InductorNetwork,
    /// The frequency f0 of the "at f0" questions, and the grid's reference.
    pub frequency_hz: f64,
    pub span: Span,
    /// An equivalent inductance to find the third part value for.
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

/// A target equivalent that L3 can reach with a positive value, or `None` if this network has
/// no room for one (an L1 dwarfing L2 in the bank network). Inductors mirror capacitors:
/// series adds, parallel shrinks.
fn target_for(rng: &mut Rng, net: &InductorNetwork) -> Option<f64> {
    let (l1, l2) = (net.input.part1, net.input.part2);
    match net.topology {
        Topology::Series => Some(round_sig((l1 + l2) * rng.log_uniform(1.2, 3.0), 2)),
        Topology::Parallel => {
            let floor = 1.0 / (1.0 / l1 + 1.0 / l2);
            Some(round_sig(floor * rng.log_uniform(0.2, 0.9), 2))
        }
        // Leq = (l1 + l2) ∥ l3, which sits below the pair.
        Topology::SeriesParallel => Some(round_sig((l1 + l2) * rng.log_uniform(0.2, 0.9), 2)),
        // Leq = l1 + l2 ∥ l3 lies between L1 (L3 tiny) and L1 + L2 (L3 huge).
        Topology::SeriesBank => (0..200).find_map(|_| {
            let t = round_sig(l1 + l2 * rng.log_uniform(0.15, 0.85), 3);
            (t > l1 * 1.001 && t < (l1 + l2) * 0.999).then_some(t)
        }),
    }
}

/// The value of L3 that gives `target`, with L1 and L2 as they are.
pub fn solve_third(net: &InductorNetwork, target: f64) -> f64 {
    let (l1, l2) = (net.input.part1, net.input.part2);
    match net.topology {
        Topology::Series => target - l1 - l2,
        Topology::Parallel => 1.0 / (1.0 / target - 1.0 / l1 - 1.0 / l2),
        // Leq = pair ∥ L3  =>  1/Leq = 1/pair + 1/L3.
        Topology::SeriesParallel => 1.0 / (1.0 / target - 1.0 / (l1 + l2)),
        // The bank must supply x = Leq − L1, and x = L2·L3/(L2+L3), so L3 = x·L2/(L2 − x).
        Topology::SeriesBank => {
            let x = target - l1;
            x * l2 / (l2 - x)
        }
    }
}

pub fn setup(rng: &mut Rng) -> Setup {
    let span = rng.pick(&[Span::Octaves, Span::Decades]);
    let freqs = reference_range(span);
    let xs = reactance_range(span);
    let (network, frequency_hz, target_h) = (0..4000)
        .find_map(|_| {
            let topology = rng.pick(&Topology::ALL);
            let input = ComboInput {
                voltage_rms: source_voltage(rng),
                part1: inductor(rng),
                part2: inductor(rng),
                part3: inductor(rng),
            };
            let net = InductorNetwork { input, topology };
            let f = nice_frequency(rng);
            let x = net.reactance_ohm(f);
            if !(freqs.contains(&f) && xs.contains(&x)) {
                return None;
            }
            let target = target_for(rng, &net)?;
            Some((net, f, target))
        })
        // The default network at 20 kHz: 7.9 mH total is 993 Ω, inside the octave range.
        .unwrap_or_else(|| {
            let net = InductorNetwork::default();
            let target = round_sig((net.input.part1 + net.input.part2) * 2.0, 2);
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
    let f0 = s.frequency_hz;
    let at = |hz: f64| {
        net.operating_point(hz)
            .expect("generated problems are valid")
    };
    let input = net.input;

    let mut ws = Worksheet::new(
        "RC FILTER LAB / PRACTICE / INDS",
        IndsPage::subtitle(net.topology),
        vec![
            format!("L1 = {}", si(input.part1, "H")),
            format!("L2 = {}", si(input.part2, "H")),
            format!("L3 = {}", si(input.part3, "H")),
            format!("Topology: {}", net.topology),
            format!("Vin = {} RMS", si(input.voltage_rms, "V")),
            format!("Frequency f0 = {}", si(f0, "Hz")),
        ],
        Drawing {
            file: IndsPage::schematic_file(net.topology),
            values: vec![
                ("frequency", format_prefixed(f0)),
                ("voltage", format_prefixed(input.voltage_rms)),
                ("voltage_kind", "RMS".into()),
                ("l1", format_prefixed(input.part1)),
                ("l2", format_prefixed(input.part2)),
                ("l3", format_prefixed(input.part3)),
            ],
        },
    );

    let here = at(f0);
    let equivalent_hint = match net.topology {
        Topology::Series => "Series: Leq = L1 + L2 + L3.",
        Topology::Parallel => {
            "Parallel: 1/Leq = 1/L1 + 1/L2 + 1/L3, so Leq is smaller than \
             the smallest part."
        }
        Topology::SeriesParallel => {
            "The pair first: Lpair = L1 + L2; then Leq is Lpair in \
             parallel with L3."
        }
        Topology::SeriesBank => "The bank first: Lb = L2·L3/(L2+L3); then Leq = L1 + Lb.",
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

    // Voltage sharing only teaches something when the parts do not all see the same thing.
    if net.topology != Topology::Parallel {
        let sharing_hint = match net.topology {
            Topology::Series => {
                "Series inductors share in proportion to L: the biggest coil \
                 drops the most. V Li = Vin · Li/Leq."
            }
            Topology::SeriesBank => {
                "L1 and the bank share Vin in proportion to inductance: V1 = Vin · L1/Leq, \
                 Vbank = Vin · Lb/Leq. L2 and L3 both see the bank's voltage."
            }
            _ => {
                "The pair is alone in its branch, so it sees Vin and splits it in \
                 proportion to L. L3 sees all of Vin."
            }
        };
        let questions = if net.topology == Topology::SeriesBank {
            vec![
                Question::volts("V L1", here.part_volts_rms[0]),
                Question::volts("V bank", here.part_volts_rms[1]),
            ]
        } else {
            vec![
                Question::volts("V L1", here.part_volts_rms[0]),
                Question::volts("V L2", here.part_volts_rms[1]),
                Question::volts("V L3", here.part_volts_rms[2]),
            ]
        };
        ws.rows("VOLTAGE SHARING", Some(sharing_hint), questions);
    }

    // The third value that completes the network to the target equivalent.
    let third = solve_third(&net, s.target_h);
    let target_hint = match net.topology {
        Topology::Series => "Lt = L1 + L2 + L3, so L3 is what remains.",
        Topology::Parallel => "1/Lt = 1/L1 + 1/L2 + 1/L3, solved for L3.",
        Topology::SeriesParallel => "1/Lt = 1/Lpair + 1/L3, solved for L3.",
        Topology::SeriesBank => "Lt − L1 is what the bank must make: L2·L3/(L2+L3), solved for L3.",
    };
    ws.rows(
        format!("TARGET Leq = {}", si(s.target_h, "H")),
        Some(target_hint),
        [Question::henries("L3 for Leq", third)],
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

    fn many() -> impl Iterator<Item = Setup> {
        let mut rng = Rng::from_seed(23);
        (0..500).map(move |_| setup(&mut rng))
    }

    #[test]
    fn setups_are_valid_and_inside_the_ranges() {
        for s in many() {
            s.network.input.validate().unwrap();
            let x = s.network.reactance_ohm(s.frequency_hz);
            assert!(reactance_range(s.span).contains(&x), "{x}");
            assert!(reference_range(s.span).contains(&s.frequency_hz));
            assert!(COMMON_INDUCTORS
                .iter()
                .any(|(l, _)| *l == s.network.input.part1));
        }
    }

    #[test]
    fn every_topology_comes_up() {
        let seen: std::collections::HashSet<&str> =
            many().map(|s| s.network.topology.label()).collect();
        for t in Topology::ALL {
            assert!(seen.contains(t.label()), "{t} never generated");
        }
    }

    #[test]
    fn the_target_third_value_really_hits_the_target() {
        for s in many() {
            let ws = sheet(&s);
            let l3 = ws.answer_of("L3 for Leq").unwrap();
            assert!(l3.is_finite() && l3 > 0.0, "{l3}");
            let input = ComboInput {
                part3: l3,
                ..s.network.input
            };
            let eq = InductorNetwork {
                input,
                topology: s.network.topology,
            }
            .equivalent();
            assert!(
                (eq / s.target_h - 1.0).abs() < 1e-9,
                "{eq} vs {}",
                s.target_h
            );
        }
    }

    #[test]
    fn the_answers_follow_the_topology_rules() {
        for s in many() {
            let ws = sheet(&s);
            let leq = ws.answer_of("Leq").unwrap();
            assert!((leq / s.network.equivalent() - 1.0).abs() < 1e-12);
            // Kirchhoff: the drops along any series path add back up to the source. In the
            // series-parallel layout the pair is one path and L3 is another, so it is the
            // pair that must sum to Vin, while L3 sees Vin on its own.
            if s.network.topology == Topology::Series {
                let v: f64 = ["V L1", "V L2", "V L3"]
                    .iter()
                    .filter_map(|l| ws.answer_of(l))
                    .sum();
                assert!((v - s.network.input.voltage_rms).abs() < 1e-6);
            }
            if s.network.topology == Topology::SeriesBank {
                let v: f64 = ["V L1", "V bank"]
                    .iter()
                    .filter_map(|l| ws.answer_of(l))
                    .sum();
                assert!((v - s.network.input.voltage_rms).abs() < 1e-6);
            }
            if s.network.topology == Topology::SeriesParallel {
                let pair: f64 = ["V L1", "V L2"]
                    .iter()
                    .filter_map(|l| ws.answer_of(l))
                    .sum();
                assert!((pair - s.network.input.voltage_rms).abs() < 1e-6);
                assert!((ws.answer_of("V L3").unwrap() - s.network.input.voltage_rms).abs() < 1e-6);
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
