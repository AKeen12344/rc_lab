//! Pure electrical model for a network of inductors whose number the user can change: in
//! series, in parallel, or in one of two series-parallel arrangements. No Iced or plotting
//! dependencies. It mirrors `capnet`, with the rules the other way round.
//!
//! * Series: Leq = ΣLᵢ. Every part carries the same current, so the source divides in
//!   proportion to inductance, Vᵢ = V · Lᵢ / Leq: the biggest coil drops the most.
//! * Parallel: 1/Leq = Σ 1/Lᵢ (the smallest part dominates). Every part sees the whole
//!   source voltage.
//! * Series pair + L3: L1 and L2 in series, that pair in parallel with L3.
//! * L1 + bank: L1 in series with a bank of parallel inductors L2 … Ln. The bank is one
//!   inductor of Lb = 1/Σ(1/Lⱼ), so Leq = L1 + Lb, and L1 and the bank divide the source as
//!   V1 = V · L1 / Leq and Vb = V · Lb / Leq.
//!
//! An ideal network is pure reactance, so the operating point is the same story the
//! reactance pages tell, plus the voltage across and the current through every part. Every
//! current in an inductor network lags the voltage by 90°, so the currents add as plain
//! numbers (KCL) and each part's is Iᵢ = Vᵢ / ωLᵢ.
use std::f64::consts::PI;
use uom::si::{
    electric_potential::volt,
    f64::{ElectricPotential, Inductance},
    inductance::henry,
};

/// The plot is centered on the frequency where the network's reactance is 1 kΩ, like the
/// single-part reactance pages.
pub const REFERENCE_OHM: f64 = 1_000.0;

/// Most inductors a network can hold. The schematics are drawn up to this many, so raising
/// it means adding layouts (`ind_series_N.qsch`, `ind_parallel_N.qsch`, `ind_bank_N.qsch`).
pub const MAX_INDS: usize = 6;

/// Starting values of L1 … L6 in henries: 1 mH, 2.2 mH and 4.7 mH first, so the first three
/// match the calculator's long-standing defaults.
pub const DEFAULT_INDS: [f64; MAX_INDS] = [1.0e-3, 2.2e-3, 4.7e-3, 3.3e-3, 6.8e-3, 10.0e-3];

/// How many inductors a new network starts with.
pub const DEFAULT_COUNT: usize = 3;

/// How the inductors are wired.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum IndTopology {
    /// 1 — 2 — … — n end to end.
    Series,
    /// All n across the same two terminals.
    Parallel,
    /// Parts 1 and 2 in series, that pair in parallel with part 3. Always three parts.
    SeriesPair,
    /// Part 1 in series with a bank of parallel inductors, parts 2 … n.
    SeriesBank,
}

impl IndTopology {
    pub const ALL: [IndTopology; 4] = [
        Self::Series,
        Self::Parallel,
        Self::SeriesPair,
        Self::SeriesBank,
    ];

    pub fn label(self) -> &'static str {
        match self {
            Self::Series => "Series",
            Self::Parallel => "Parallel",
            Self::SeriesPair => "Series-parallel (pair + L3)",
            Self::SeriesBank => "Series-parallel (L1 + bank)",
        }
    }

    /// The fewest and the most inductors this wiring can have. Equal when the count is fixed.
    /// A series or parallel network needs two; the bank needs L1 and a bank of at least two.
    pub fn limits(self) -> (usize, usize) {
        match self {
            Self::Series | Self::Parallel => (2, MAX_INDS),
            Self::SeriesPair => (3, 3),
            Self::SeriesBank => (3, MAX_INDS),
        }
    }

    /// Can the user add and remove inductors in this wiring?
    pub fn resizable(self) -> bool {
        let (min, max) = self.limits();
        min != max
    }
}

impl std::fmt::Display for IndTopology {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(self.label())
    }
}

/// Inductors in parallel: the reciprocal of the sum of reciprocals.
pub fn parallel_of(parts: &[f64]) -> f64 {
    1.0 / parts.iter().map(|l| 1.0 / l).sum::<f64>()
}

/// An inductor network: the source, the inductors L1 … Ln (the first `count` of `values`)
/// and how they are wired.
#[derive(Debug, Clone, Copy)]
pub struct InductorNetwork {
    voltage_rms: ElectricPotential,
    /// Henries. Only the first `count` are in the circuit; the rest are spare.
    values: [Inductance; MAX_INDS],
    pub count: usize,
    pub topology: IndTopology,
}

impl Default for InductorNetwork {
    fn default() -> Self {
        Self::new(1.0, DEFAULT_INDS, DEFAULT_COUNT, IndTopology::Series)
    }
}

/// The network at one frequency.
#[derive(Debug, Clone, Copy)]
pub struct IndOperatingPoint {
    /// The one inductance the network behaves as, in henries.
    pub equivalent: f64,
    /// |Z| of the network, in ohms.
    pub reactance_ohm: f64,
    pub current_rms: f64,
    /// Q = V × I, in var.
    pub reactive_power_var: f64,
    /// How many of the arrays below are in use.
    pub count: usize,
    /// Voltage across each part, L1 first.
    pub part_volts_rms: [f64; MAX_INDS],
    /// Current through each part, L1 first.
    pub part_amps_rms: [f64; MAX_INDS],
}

impl InductorNetwork {
    /// Builds a network from base-SI numbers.
    pub fn new(
        voltage_rms: f64,
        values: [f64; MAX_INDS],
        count: usize,
        topology: IndTopology,
    ) -> Self {
        Self {
            voltage_rms: ElectricPotential::new::<volt>(voltage_rms),
            values: core::array::from_fn(|i| Inductance::new::<henry>(values[i])),
            count,
            topology,
        }
    }

    pub fn with_voltage_rms(mut self, voltage_rms: f64) -> Self {
        self.voltage_rms = ElectricPotential::new::<volt>(voltage_rms);
        self
    }

    pub fn with_values(mut self, values: [f64; MAX_INDS]) -> Self {
        self.values = core::array::from_fn(|i| Inductance::new::<henry>(values[i]));
        self
    }

    pub fn with_count(mut self, count: usize) -> Self {
        self.count = count;
        self
    }

    pub fn with_topology(mut self, topology: IndTopology) -> Self {
        self.topology = topology;
        self
    }

    pub fn voltage_rms(&self) -> f64 {
        self.voltage_rms.get::<volt>()
    }

    pub fn set_voltage_rms(&mut self, voltage_rms: f64) {
        self.voltage_rms = ElectricPotential::new::<volt>(voltage_rms);
    }

    /// One inductance in henries.
    pub fn value(&self, index: usize) -> f64 {
        self.values[index].get::<henry>()
    }

    /// All slots in henries, including the spares.
    pub fn values(&self) -> [f64; MAX_INDS] {
        core::array::from_fn(|i| self.value(i))
    }

    pub fn set_value(&mut self, index: usize, henries: f64) {
        self.values[index] = Inductance::new::<henry>(henries);
    }

    /// The inductors in the circuit, in henries.
    pub fn parts(&self) -> Vec<f64> {
        (0..self.count.min(MAX_INDS))
            .map(|i| self.value(i))
            .collect()
    }

    pub fn validate(&self) -> Result<(), String> {
        if !self.voltage_rms().is_finite() || self.voltage_rms() < 0.0 {
            return Err("Voltage must be finite and non-negative.".into());
        }
        let (min, max) = self.topology.limits();
        if self.count < min || self.count > max {
            return Err(format!(
                "{} needs {min} to {max} inductors, not {}.",
                self.topology, self.count
            ));
        }
        for (i, l) in self.parts().iter().enumerate() {
            if !l.is_finite() || *l <= 0.0 {
                return Err(format!("L{} must be finite and greater than zero.", i + 1));
            }
        }
        Ok(())
    }

    /// The bank of a [`IndTopology::SeriesBank`] network: L2 … Ln in parallel.
    fn bank(&self) -> f64 {
        parallel_of(&self.parts()[1..])
    }

    /// The one inductance the network behaves as.
    pub fn equivalent(&self) -> f64 {
        let p = self.parts();
        match self.topology {
            IndTopology::Series => p.iter().sum(),
            IndTopology::Parallel => parallel_of(&p),
            IndTopology::SeriesPair => parallel_of(&[p[0] + p[1], p[2]]),
            IndTopology::SeriesBank => p[0] + self.bank(),
        }
    }

    /// XL = 2πfL_eq.
    pub fn reactance_ohm(&self, frequency_hz: f64) -> f64 {
        2.0 * PI * frequency_hz * self.equivalent()
    }

    /// |Z|, which for an ideal network is XL.
    pub fn magnitude(&self, frequency_hz: f64) -> f64 {
        self.reactance_ohm(frequency_hz)
    }

    /// The angle of Z = +jXL, at every frequency.
    pub fn phase_deg(&self, _frequency_hz: f64) -> f64 {
        90.0
    }

    /// Frequency at which XL is [`REFERENCE_OHM`]: f = REF / 2πL.
    pub fn reference_hz(&self) -> f64 {
        REFERENCE_OHM / (2.0 * PI * self.equivalent())
    }

    /// The RMS voltage across each part, L1 first (the rest of the array is zero).
    pub fn part_volts_rms(&self) -> [f64; MAX_INDS] {
        let p = self.parts();
        let v = self.voltage_rms();
        let mut out = [0.0; MAX_INDS];
        match self.topology {
            // The same current through all of them, so the drops go with inductance.
            IndTopology::Series => {
                let e = self.equivalent();
                for (slot, l) in out.iter_mut().zip(p) {
                    *slot = v * l / e;
                }
            }
            IndTopology::Parallel => out[..p.len()].fill(v),
            // The pair is alone in its branch, so it sees the whole voltage and divides it
            // internally; part 3 is in parallel with the pair and also sees the whole.
            IndTopology::SeriesPair => {
                out[0] = v * p[0] / (p[0] + p[1]);
                out[1] = v * p[1] / (p[0] + p[1]);
                out[2] = v;
            }
            // L1 and the bank divide the source in proportion to inductance; every bank part
            // sees the bank's voltage.
            IndTopology::SeriesBank => {
                let e = self.equivalent();
                out[0] = v * p[0] / e;
                out[1..p.len()].fill(v * self.bank() / e);
            }
        }
        out
    }

    pub fn operating_point(&self, frequency_hz: f64) -> Result<IndOperatingPoint, String> {
        self.validate()?;
        if !frequency_hz.is_finite() || frequency_hz <= 0.0 {
            return Err("Frequency must be finite and greater than zero.".into());
        }
        let reactance_ohm = self.reactance_ohm(frequency_hz);
        let current_rms = self.voltage_rms() / reactance_ohm;
        let part_volts_rms = self.part_volts_rms();
        // Each ideal inductor: I = V / ωL.
        let w = 2.0 * PI * frequency_hz;
        let mut part_amps_rms = [0.0; MAX_INDS];
        for ((amps, volts), l) in part_amps_rms
            .iter_mut()
            .zip(part_volts_rms)
            .zip(self.parts())
        {
            *amps = volts / (w * l);
        }
        Ok(IndOperatingPoint {
            equivalent: self.equivalent(),
            reactance_ohm,
            current_rms,
            reactive_power_var: self.voltage_rms() * current_rms,
            count: self.count,
            part_volts_rms,
            part_amps_rms,
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn net(topology: IndTopology, count: usize) -> InductorNetwork {
        InductorNetwork::new(
            10.0,
            [1.0e-3, 2.2e-3, 4.7e-3, 3.3e-3, 6.8e-3, 10.0e-3],
            count,
            topology,
        )
    }

    fn every_valid_network() -> Vec<InductorNetwork> {
        IndTopology::ALL
            .into_iter()
            .flat_map(|t| {
                let (min, max) = t.limits();
                (min..=max).map(move |n| net(t, n))
            })
            .collect()
    }

    #[test]
    fn the_defaults_are_the_long_standing_three_in_series() {
        let l = InductorNetwork::default();
        assert_eq!(l.count, 3);
        assert_eq!(&l.values()[..3], &[1.0e-3, 2.2e-3, 4.7e-3]);
        assert!((l.equivalent() - 7.9e-3).abs() < 1e-18);
        l.validate().unwrap();
    }

    #[test]
    fn series_of_any_count_adds() {
        for n in 2..=MAX_INDS {
            let l = net(IndTopology::Series, n);
            let want: f64 = l.parts().iter().sum();
            assert!((l.equivalent() - want).abs() < 1e-18, "{n}");
        }
    }

    #[test]
    fn parallel_of_any_count_is_the_reciprocal_of_the_reciprocal_sum() {
        for n in 2..=MAX_INDS {
            let l = net(IndTopology::Parallel, n);
            let want = 1.0 / l.parts().iter().map(|x| 1.0 / x).sum::<f64>();
            assert!((l.equivalent() - want).abs() < 1e-18, "{n}");
            // Smaller than the smallest part.
            assert!(l.equivalent() < l.parts().iter().cloned().fold(f64::MAX, f64::min));
        }
        // Two equal inductors in parallel are half of one.
        let two = net(IndTopology::Parallel, 2).with_values([2.0e-3, 2.0e-3, 0.0, 0.0, 0.0, 0.0]);
        assert!((two.equivalent() - 1.0e-3).abs() < 1e-18);
    }

    #[test]
    fn the_pair_in_parallel_with_l3() {
        let l = net(IndTopology::SeriesPair, 3);
        let want = 1.0 / (1.0 / 3.2e-3 + 1.0 / 4.7e-3);
        assert!((l.equivalent() - want).abs() < 1e-18);
    }

    #[test]
    fn l1_in_series_with_a_bank_is_l1_plus_the_bank_in_parallel() {
        for n in 3..=MAX_INDS {
            let l = net(IndTopology::SeriesBank, n);
            let bank = 1.0 / l.parts()[1..].iter().map(|x| 1.0 / x).sum::<f64>();
            assert!((l.equivalent() - (1.0e-3 + bank)).abs() < 1e-18, "{n}");
            // More than L1 alone, and the bank is smaller than its smallest coil.
            assert!(l.equivalent() > 1.0e-3);
            assert!(bank < l.parts()[1..].iter().cloned().fold(f64::MAX, f64::min));
        }
        // A bank of two equal 2 mH coils is 1 mH, so with a 1 mH L1 the total is 2 mH.
        let l =
            net(IndTopology::SeriesBank, 3).with_values([1.0e-3, 2.0e-3, 2.0e-3, 0.0, 0.0, 0.0]);
        assert!((l.equivalent() - 2.0e-3).abs() < 1e-18);
    }

    #[test]
    fn the_counts_each_wiring_accepts() {
        assert_eq!(IndTopology::Series.limits(), (2, MAX_INDS));
        assert_eq!(IndTopology::Parallel.limits(), (2, MAX_INDS));
        assert_eq!(IndTopology::SeriesBank.limits(), (3, MAX_INDS));
        assert!(!IndTopology::SeriesPair.resizable());
        for t in IndTopology::ALL {
            let (min, max) = t.limits();
            net(t, min).validate().unwrap();
            net(t, max).validate().unwrap();
            assert!(net(t, min - 1).validate().is_err(), "{t} below its minimum");
            assert!(net(t, max + 1).validate().is_err(), "{t} above its maximum");
        }
    }

    #[test]
    fn parts_beyond_the_count_are_ignored() {
        // A bad value in a spare slot (the user removed that inductor) does not matter.
        let mut l = net(IndTopology::Series, 3);
        l.set_value(5, f64::NAN);
        l.set_value(4, -1.0);
        l.validate().unwrap();
        assert!(l.operating_point(1000.0).is_ok());
        assert_eq!(l.part_volts_rms()[4], 0.0);
    }

    #[test]
    fn series_parts_share_voltage_in_proportion_to_inductance() {
        for n in 2..=MAX_INDS {
            let l = net(IndTopology::Series, n);
            let op = l.operating_point(1000.0).unwrap();
            let e = l.equivalent();
            for (i, part) in l.parts().iter().enumerate() {
                assert!((op.part_volts_rms[i] - 10.0 * part / e).abs() < 1e-12);
            }
            // Kirchhoff: the drops add back up to the source.
            let sum: f64 = op.part_volts_rms[..n].iter().sum();
            assert!((sum - 10.0).abs() < 1e-9, "{n}");
        }
    }

    #[test]
    fn parallel_parts_each_see_the_whole_voltage() {
        for n in 2..=MAX_INDS {
            let op = net(IndTopology::Parallel, n)
                .operating_point(1000.0)
                .unwrap();
            assert!(op.part_volts_rms[..n]
                .iter()
                .all(|v| (v - 10.0).abs() < 1e-12));
            assert!(op.part_volts_rms[n..].iter().all(|v| *v == 0.0));
        }
    }

    #[test]
    fn the_pair_shares_within_itself_and_l3_sees_everything() {
        let op = net(IndTopology::SeriesPair, 3)
            .operating_point(1000.0)
            .unwrap();
        assert!((op.part_volts_rms[0] - 10.0 * 1.0 / 3.2).abs() < 1e-12);
        assert!((op.part_volts_rms[1] - 10.0 * 2.2 / 3.2).abs() < 1e-12);
        assert!((op.part_volts_rms[2] - 10.0).abs() < 1e-12);
        assert!((op.part_volts_rms[0] + op.part_volts_rms[1] - 10.0).abs() < 1e-9);
    }

    #[test]
    fn l1_and_the_bank_split_the_source_and_every_bank_part_sees_the_bank_voltage() {
        for n in 3..=MAX_INDS {
            let l = net(IndTopology::SeriesBank, n);
            let op = l.operating_point(1000.0).unwrap();
            let bank = 1.0 / l.parts()[1..].iter().map(|x| 1.0 / x).sum::<f64>();
            // The drops go with inductance: V1 / Vbank = L1 / Lb.
            assert!((op.part_volts_rms[0] / op.part_volts_rms[1] - 1.0e-3 / bank).abs() < 1e-9);
            // Kirchhoff: L1's drop plus the bank's drop is the source.
            assert!((op.part_volts_rms[0] + op.part_volts_rms[1] - 10.0).abs() < 1e-9);
            for v in &op.part_volts_rms[1..n] {
                assert!((v - op.part_volts_rms[1]).abs() < 1e-12);
            }
        }
    }

    #[test]
    fn the_part_currents_obey_kcl_in_every_wiring() {
        // All the currents lag the voltage by 90°, so they add as plain numbers.
        for l in every_valid_network() {
            let op = l.operating_point(1234.0).unwrap();
            let a = &op.part_amps_rms;
            let want = match l.topology {
                IndTopology::Series => {
                    // The same current through every part, and it is the total.
                    for x in &a[..l.count] {
                        assert!((x / op.current_rms - 1.0).abs() < 1e-9);
                    }
                    op.current_rms
                }
                IndTopology::Parallel => a[..l.count].iter().sum(),
                IndTopology::SeriesPair => {
                    assert!(
                        (a[0] / a[1] - 1.0).abs() < 1e-9,
                        "the pair shares a current"
                    );
                    a[0] + a[2]
                }
                IndTopology::SeriesBank => {
                    // L1 carries the total, and the bank splits it between its parts.
                    let bank: f64 = a[1..l.count].iter().sum();
                    assert!((a[0] / bank - 1.0).abs() < 1e-9);
                    a[0]
                }
            };
            assert!(
                (want / op.current_rms - 1.0).abs() < 1e-9,
                "{} × {}: {want} vs {}",
                l.topology,
                l.count,
                op.current_rms
            );
        }
    }

    #[test]
    fn the_operating_point_tells_the_reactance_story() {
        for l in every_valid_network() {
            let f = 1000.0;
            let op = l.operating_point(f).unwrap();
            let x = 2.0 * PI * f * l.equivalent();
            assert!((op.reactance_ohm - x).abs() < 1e-9);
            assert!((op.current_rms - 10.0 / x).abs() < 1e-9);
            assert!((op.reactive_power_var - 10.0 * op.current_rms).abs() < 1e-9);
            assert_eq!(op.count, l.count);
            assert_eq!(l.phase_deg(f), 90.0);
        }
    }

    #[test]
    fn the_reference_frequency_is_where_the_reactance_is_one_kilohm() {
        for l in every_valid_network() {
            assert!((l.reactance_ohm(l.reference_hz()) - REFERENCE_OHM).abs() < 1e-6);
        }
    }

    #[test]
    fn bad_values_are_rejected() {
        let l = net(IndTopology::Series, 3);
        let bad = |f: &dyn Fn(&mut InductorNetwork)| {
            let mut n = l;
            f(&mut n);
            n.operating_point(1000.0).is_err()
        };
        assert!(bad(&|n| n.set_value(1, 0.0)));
        assert!(bad(&|n| n.set_value(2, -1.0e-3)));
        assert!(bad(&|n| n.set_voltage_rms(-1.0)));
        assert!(l.operating_point(0.0).is_err());
        assert!(l.operating_point(f64::NAN).is_err());
    }
}
