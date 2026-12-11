//! Capacitor-network practice: the equivalent capacitance of the three parts, the reactance
//! and current at one frequency, how the source divides across the parts, the third value
//! that hits a target equivalent, and a grid of Xc and current stepping up and down in
//! frequency from that frequency (Xc ∝ 1/f).
use super::*;
use crate::model::combo::{CapacitorNetwork, ComboInput, Topology};
use crate::model::units::format_prefixed;
use crate::pages::calc_page::Circuit;
use crate::pages::caps_page::CapsPage;

#[derive(Debug, Clone, Copy)]
pub struct Setup {
    pub network: CapacitorNetwork,
    /// The frequency f0 of the "at f0" questions, and the grid's reference.
    pub frequency_hz: f64,
    pub span: Span,
    /// An equivalent capacitance to find the third part value for.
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

pub fn setup(rng: &mut Rng) -> Setup {
    let span = rng.pick(&[Span::Octaves, Span::Decades]);
    let freqs = reference_range(span);
    let xs = reactance_range(span);
    let (network, frequency_hz) = (0..2000)
        .find_map(|_| {
            let topology = rng.pick(&Topology::ALL);
            let input = ComboInput {
                voltage_rms: source_voltage(rng),
                part1: capacitor(rng),
                part2: capacitor(rng),
                part3: capacitor(rng),
            };
            let net = CapacitorNetwork { input, topology };
            let f = nice_frequency(rng);
            let x = net.reactance_ohm(f);
            (freqs.contains(&f) && xs.contains(&x)).then_some((net, f))
        })
        // The default network at 1 kHz lands near 265 Ω: inside both ranges.
        .unwrap_or((CapacitorNetwork::default(), 1_000.0));

    // A target the third part can actually reach with a positive value: below the pair's
    // own series equivalent in series (more series capacitance only shrinks Ceq), above
    // the fixed parts in the two topologies where parts add.
    let (c1, c2) = (network.input.part1, network.input.part2);
    let pair = 1.0 / (1.0 / c1 + 1.0 / c2);
    let target_f = match network.topology {
        Topology::Series => round_sig(pair * rng.log_uniform(0.2, 0.9), 2),
        Topology::Parallel => round_sig((c1 + c2) * rng.log_uniform(1.2, 3.0), 2),
        Topology::SeriesParallel => round_sig(pair * rng.log_uniform(1.2, 3.0), 2),
    };

    Setup {
        network,
        frequency_hz,
        span,
        target_f,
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
        "RC FILTER LAB / PRACTICE / CAPS",
        CapsPage::subtitle(net.topology),
        vec![
            format!("C1 = {}", si(input.part1, "F")),
            format!("C2 = {}", si(input.part2, "F")),
            format!("C3 = {}", si(input.part3, "F")),
            format!("Topology: {}", net.topology),
            format!("Vin = {} RMS", si(input.voltage_rms, "V")),
            format!("Frequency f0 = {}", si(f0, "Hz")),
        ],
        Drawing {
            file: CapsPage::schematic_file(net.topology),
            values: vec![
                ("frequency", format_prefixed(f0)),
                ("voltage", format_prefixed(input.voltage_rms)),
                ("voltage_kind", "RMS".into()),
                ("c1", format_prefixed(input.part1)),
                ("c2", format_prefixed(input.part2)),
                ("c3", format_prefixed(input.part3)),
            ],
        },
    );

    let here = at(f0);
    let equivalent_hint = match net.topology {
        Topology::Series => {
            "Series: 1/Ceq = 1/C1 + 1/C2 + 1/C3, so Ceq is smaller than the \
             smallest part."
        }
        Topology::Parallel => "Parallel: Ceq = C1 + C2 + C3.",
        Topology::SeriesParallel => "The pair first: Cpair = C1·C2/(C1+C2); Ceq = Cpair + C3.",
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

    // Voltage sharing only teaches something when the parts do not all see the same thing.
    if net.topology != Topology::Parallel {
        let sharing_hint = match net.topology {
            Topology::Series => {
                "Series capacitors share in inverse proportion to C: the \
                 smallest drops the most. V Ci = Vin · Ceq/Ci."
            }
            _ => {
                "The pair is alone in its branch, so it sees Vin and splits it by charge: \
                 V Ci = Vin · Cpair/Ci. C3 sees all of Vin."
            }
        };
        ws.rows(
            "VOLTAGE SHARING",
            Some(sharing_hint),
            [
                Question::volts("V C1", here.part_volts_rms[0]),
                Question::volts("V C2", here.part_volts_rms[1]),
                Question::volts("V C3", here.part_volts_rms[2]),
            ],
        );
    }

    // The third value that completes the network to the target equivalent.
    let third = match net.topology {
        Topology::Series => 1.0 / (1.0 / s.target_f - 1.0 / input.part1 - 1.0 / input.part2),
        Topology::Parallel => s.target_f - input.part1 - input.part2,
        Topology::SeriesParallel => {
            let pair = 1.0 / (1.0 / input.part1 + 1.0 / input.part2);
            s.target_f - pair
        }
    };
    let target_hint = match net.topology {
        Topology::Series => "1/Ct = 1/C1 + 1/C2 + 1/C3, solved for C3.",
        Topology::Parallel => "Ct = C1 + C2 + C3, so C3 is what remains.",
        Topology::SeriesParallel => "Ct = Cpair + C3, so C3 = Ct − Cpair.",
    };
    ws.rows(
        format!("TARGET Ceq = {}", si(s.target_f, "F")),
        Some(target_hint),
        [Question::farads("C3 for Ceq", third)],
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
        let mut rng = Rng::from_seed(22);
        (0..500).map(move |_| setup(&mut rng))
    }

    #[test]
    fn setups_are_valid_and_inside_the_ranges() {
        for s in many() {
            s.network.input.validate().unwrap();
            let x = s.network.reactance_ohm(s.frequency_hz);
            assert!(reactance_range(s.span).contains(&x), "{x}");
            assert!(reference_range(s.span).contains(&s.frequency_hz));
            assert!(COMMON_CAPS.iter().any(|(c, _)| *c == s.network.input.part1));
        }
    }

    #[test]
    fn the_target_third_value_really_hits_the_target() {
        for s in many() {
            let ws = sheet(&s);
            let c3 = ws.answer_of("C3 for Ceq").unwrap();
            assert!(c3.is_finite() && c3 > 0.0, "{c3}");
            let input = ComboInput {
                part3: c3,
                ..s.network.input
            };
            let eq = CapacitorNetwork {
                input,
                topology: s.network.topology,
            }
            .equivalent();
            assert!(
                (eq / s.target_f - 1.0).abs() < 1e-9,
                "{eq} vs {}",
                s.target_f
            );
        }
    }

    #[test]
    fn the_answers_follow_the_topology_rules() {
        for s in many() {
            let ws = sheet(&s);
            let ceq = ws.answer_of("Ceq").unwrap();
            assert!((ceq / s.network.equivalent() - 1.0).abs() < 1e-12);
            // Kirchhoff: the drops along any series path add back up to the source. In the
            // series-parallel layout the pair is one path and C3 is another, so it is the
            // pair that must sum to Vin, while C3 sees Vin on its own.
            if s.network.topology == Topology::Series {
                let v: f64 = ["V C1", "V C2", "V C3"]
                    .iter()
                    .filter_map(|l| ws.answer_of(l))
                    .sum();
                assert!((v - s.network.input.voltage_rms).abs() < 1e-6);
            }
            if s.network.topology == Topology::SeriesParallel {
                let pair: f64 = ["V C1", "V C2"]
                    .iter()
                    .filter_map(|l| ws.answer_of(l))
                    .sum();
                assert!((pair - s.network.input.voltage_rms).abs() < 1e-6);
                assert!((ws.answer_of("V C3").unwrap() - s.network.input.voltage_rms).abs() < 1e-6);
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
