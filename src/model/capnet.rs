//! Pure electrical model for a network of capacitors whose number the user can change: in
//! series, in parallel, or in one of two series-parallel arrangements. No Iced or plotting
//! dependencies.
//!
//! * Series: 1/Ceq = Σ 1/Cᵢ (the smallest part dominates). Every part carries the same
//!   current, so the source voltage divides as Vᵢ = V · Ceq / Cᵢ.
//! * Parallel: Ceq = Σ Cᵢ. Every part sees the whole source voltage.
//! * Series pair + C3: C1 and C2 in series, that pair in parallel with C3.
//! * C1 + bank: C1 in series with a bank of parallel capacitors C2 … Cn. The bank is one
//!   capacitor of Cb = ΣC2…Cn, so Ceq = C1·Cb / (C1 + Cb), and C1 and the bank divide the
//!   source as V1 = V · Cb / (C1 + Cb) and Vb = V · C1 / (C1 + Cb).
//!
//! An ideal network is pure reactance, so the operating point is the same story the
//! reactance pages tell, plus the voltage across and the current through every part. Every
//! current in a capacitor network leads the voltage by 90°, so the currents add as plain
//! numbers (KCL) and each part's is Iᵢ = Vᵢ · ωCᵢ.
use std::f64::consts::PI;
use uom::si::{
    capacitance::farad,
    electric_potential::volt,
    f64::{Capacitance, ElectricPotential},
};

/// The plot is centered on the frequency where the network's reactance is 1 kΩ, like the
/// single-part reactance pages.
pub const REFERENCE_OHM: f64 = 1_000.0;

/// Most capacitors a network can hold. The schematics are drawn up to this many, so raising
/// it means adding layouts (`cap_series_N.qsch`, `cap_parallel_N.qsch`, `cap_bank_N.qsch`).
pub const MAX_CAPS: usize = 6;

/// Starting values of C1 … C6 in farads: 1 µF, 2.2 µF and 4.7 µF first, so the first three
/// match the calculator's long-standing defaults.
pub const DEFAULT_CAPS: [f64; MAX_CAPS] = [1.0e-6, 2.2e-6, 4.7e-6, 3.3e-6, 6.8e-6, 10.0e-6];

/// How many capacitors a new network starts with.
pub const DEFAULT_COUNT: usize = 3;

/// How the capacitors are wired.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum CapTopology {
    /// 1 — 2 — … — n end to end.
    Series,
    /// All n across the same two terminals.
    Parallel,
    /// Parts 1 and 2 in series, that pair in parallel with part 3. Always three parts.
    SeriesPair,
    /// Part 1 in series with a bank of parallel capacitors, parts 2 … n.
    SeriesBank,
}

impl CapTopology {
    pub const ALL: [CapTopology; 4] = [
        Self::Series,
        Self::Parallel,
        Self::SeriesPair,
        Self::SeriesBank,
    ];

    pub fn label(self) -> &'static str {
        match self {
            Self::Series => "Series",
            Self::Parallel => "Parallel",
            Self::SeriesPair => "Series-parallel (pair + C3)",
            Self::SeriesBank => "Series-parallel (C1 + bank)",
        }
    }

    /// The fewest and the most capacitors this wiring can have. Equal when the count is fixed.
    /// A series or parallel network needs two; the bank needs C1 and a bank of at least two.
    pub fn limits(self) -> (usize, usize) {
        match self {
            Self::Series | Self::Parallel => (2, MAX_CAPS),
            Self::SeriesPair => (3, 3),
            Self::SeriesBank => (3, MAX_CAPS),
        }
    }

    /// Can the user add and remove capacitors in this wiring?
    pub fn resizable(self) -> bool {
        let (min, max) = self.limits();
        min != max
    }
}

impl std::fmt::Display for CapTopology {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(self.label())
    }
}

/// Capacitors in series: the reciprocal of the sum of reciprocals.
pub fn series_of(parts: &[f64]) -> f64 {
    1.0 / parts.iter().map(|c| 1.0 / c).sum::<f64>()
}

/// A capacitor network: the source, the capacitors C1 … Cn (the first `count` of `values`)
/// and how they are wired.
#[derive(Debug, Clone, Copy)]
pub struct CapacitorNetwork {
    voltage_rms: ElectricPotential,
    /// Farads. Only the first `count` are in the circuit; the rest are spare.
    values: [Capacitance; MAX_CAPS],
    pub count: usize,
    pub topology: CapTopology,
}

impl Default for CapacitorNetwork {
    fn default() -> Self {
        Self::new(1.0, DEFAULT_CAPS, DEFAULT_COUNT, CapTopology::Series)
    }
}

/// The network at one frequency.
#[derive(Debug, Clone, Copy)]
pub struct CapOperatingPoint {
    /// The one capacitance the network behaves as, in farads.
    pub equivalent: f64,
    /// |Z| of the network, in ohms.
    pub reactance_ohm: f64,
    pub current_rms: f64,
    /// Q = V × I, in var.
    pub reactive_power_var: f64,
    /// How many of the arrays below are in use.
    pub count: usize,
    /// Voltage across each part, C1 first.
    pub part_volts_rms: [f64; MAX_CAPS],
    /// Current through each part, C1 first.
    pub part_amps_rms: [f64; MAX_CAPS],
}

impl CapacitorNetwork {
    /// Builds a network from base-SI numbers.
    pub fn new(
        voltage_rms: f64,
        values: [f64; MAX_CAPS],
        count: usize,
        topology: CapTopology,
    ) -> Self {
        Self {
            voltage_rms: ElectricPotential::new::<volt>(voltage_rms),
            values: core::array::from_fn(|i| Capacitance::new::<farad>(values[i])),
            count,
            topology,
        }
    }

    pub fn with_voltage_rms(mut self, voltage_rms: f64) -> Self {
        self.voltage_rms = ElectricPotential::new::<volt>(voltage_rms);
        self
    }

    pub fn with_values(mut self, values: [f64; MAX_CAPS]) -> Self {
        self.values = core::array::from_fn(|i| Capacitance::new::<farad>(values[i]));
        self
    }

    pub fn with_count(mut self, count: usize) -> Self {
        self.count = count;
        self
    }

    pub fn with_topology(mut self, topology: CapTopology) -> Self {
        self.topology = topology;
        self
    }

    pub fn voltage_rms(&self) -> f64 {
        self.voltage_rms.get::<volt>()
    }

    pub fn set_voltage_rms(&mut self, voltage_rms: f64) {
        self.voltage_rms = ElectricPotential::new::<volt>(voltage_rms);
    }

    /// One capacitance in farads.
    pub fn value(&self, index: usize) -> f64 {
        self.values[index].get::<farad>()
    }

    /// All slots in farads, including the spares.
    pub fn values(&self) -> [f64; MAX_CAPS] {
        core::array::from_fn(|i| self.value(i))
    }

    pub fn set_value(&mut self, index: usize, farads: f64) {
        self.values[index] = Capacitance::new::<farad>(farads);
    }

    /// The capacitors in the circuit, in farads.
    pub fn parts(&self) -> Vec<f64> {
        (0..self.count.min(MAX_CAPS))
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
                "{} needs {min} to {max} capacitors, not {}.",
                self.topology, self.count
            ));
        }
        for (i, c) in self.parts().iter().enumerate() {
            if !c.is_finite() || *c <= 0.0 {
                return Err(format!("C{} must be finite and greater than zero.", i + 1));
            }
        }
        Ok(())
    }

    /// The bank of a [`CapTopology::SeriesBank`] network: C2 … Cn in parallel.
    fn bank(&self) -> f64 {
        self.parts()[1..].iter().sum()
    }

    /// The one capacitance the network behaves as.
    pub fn equivalent(&self) -> f64 {
        let p = self.parts();
        match self.topology {
            CapTopology::Series => series_of(&p),
            CapTopology::Parallel => p.iter().sum(),
            CapTopology::SeriesPair => series_of(&p[..2]) + p[2],
            CapTopology::SeriesBank => series_of(&[p[0], self.bank()]),
        }
    }

    /// Xc = 1 / 2πfC_eq.
    pub fn reactance_ohm(&self, frequency_hz: f64) -> f64 {
        1.0 / (2.0 * PI * frequency_hz * self.equivalent())
    }

    /// |Z|, which for an ideal network is Xc.
    pub fn magnitude(&self, frequency_hz: f64) -> f64 {
        self.reactance_ohm(frequency_hz)
    }

    /// The angle of Z = -jXc, at every frequency.
    pub fn phase_deg(&self, _frequency_hz: f64) -> f64 {
        -90.0
    }

    /// Frequency at which Xc is [`REFERENCE_OHM`]: f = 1 / 2πC·REF.
    pub fn reference_hz(&self) -> f64 {
        1.0 / (2.0 * PI * self.equivalent() * REFERENCE_OHM)
    }

    /// The RMS voltage across each part, C1 first (the rest of the array is zero).
    pub fn part_volts_rms(&self) -> [f64; MAX_CAPS] {
        let p = self.parts();
        let v = self.voltage_rms();
        let mut out = [0.0; MAX_CAPS];
        match self.topology {
            CapTopology::Series => {
                let e = series_of(&p);
                for (slot, c) in out.iter_mut().zip(p) {
                    *slot = v * e / c;
                }
            }
            CapTopology::Parallel => out[..p.len()].fill(v),
            // The pair is alone in its branch, so it sees the whole voltage and divides it
            // internally; part 3 is in parallel with the pair and also sees the whole.
            CapTopology::SeriesPair => {
                let pair = series_of(&p[..2]);
                out[0] = v * pair / p[0];
                out[1] = v * pair / p[1];
                out[2] = v;
            }
            // C1 and the bank share the source by charge; every bank part sees the bank's.
            CapTopology::SeriesBank => {
                let bank = self.bank();
                out[0] = v * bank / (p[0] + bank);
                out[1..p.len()].fill(v * p[0] / (p[0] + bank));
            }
        }
        out
    }

    pub fn operating_point(&self, frequency_hz: f64) -> Result<CapOperatingPoint, String> {
        self.validate()?;
        if !frequency_hz.is_finite() || frequency_hz <= 0.0 {
            return Err("Frequency must be finite and greater than zero.".into());
        }
        let reactance_ohm = self.reactance_ohm(frequency_hz);
        let current_rms = self.voltage_rms() / reactance_ohm;
        let part_volts_rms = self.part_volts_rms();
        // Each ideal capacitor: I = V · ωC.
        let w = 2.0 * PI * frequency_hz;
        let mut part_amps_rms = [0.0; MAX_CAPS];
        for ((amps, volts), c) in part_amps_rms
            .iter_mut()
            .zip(part_volts_rms)
            .zip(self.parts())
        {
            *amps = volts * w * c;
        }
        Ok(CapOperatingPoint {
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

    fn net(topology: CapTopology, count: usize) -> CapacitorNetwork {
        CapacitorNetwork::new(
            10.0,
            [1.0e-6, 2.2e-6, 4.7e-6, 3.3e-6, 6.8e-6, 10.0e-6],
            count,
            topology,
        )
    }

    fn every_valid_network() -> Vec<CapacitorNetwork> {
        CapTopology::ALL
            .into_iter()
            .flat_map(|t| {
                let (min, max) = t.limits();
                (min..=max).map(move |n| net(t, n))
            })
            .collect()
    }

    #[test]
    fn the_defaults_are_the_long_standing_three() {
        let c = CapacitorNetwork::default();
        assert_eq!(c.count, 3);
        assert_eq!(&c.values()[..3], &[1.0e-6, 2.2e-6, 4.7e-6]);
        let want = 1.0 / (1.0 / 1e-6 + 1.0 / 2.2e-6 + 1.0 / 4.7e-6);
        assert!((c.equivalent() - want).abs() < 1e-18);
        c.validate().unwrap();
    }

    #[test]
    fn series_of_any_count_is_the_reciprocal_of_the_reciprocal_sum() {
        for n in 2..=MAX_CAPS {
            let c = net(CapTopology::Series, n);
            let want = 1.0 / c.parts().iter().map(|x| 1.0 / x).sum::<f64>();
            assert!((c.equivalent() - want).abs() < 1e-18, "{n}");
            // Smaller than the smallest part.
            assert!(c.equivalent() < c.parts().iter().cloned().fold(f64::MAX, f64::min));
        }
        // Two equal capacitors in series are half of one.
        let two = net(CapTopology::Series, 2).with_values([2.0e-6, 2.0e-6, 0.0, 0.0, 0.0, 0.0]);
        assert!((two.equivalent() - 1.0e-6).abs() < 1e-18);
    }

    #[test]
    fn parallel_of_any_count_adds() {
        for n in 2..=MAX_CAPS {
            let c = net(CapTopology::Parallel, n);
            let want: f64 = c.parts().iter().sum();
            assert!((c.equivalent() - want).abs() < 1e-18, "{n}");
        }
        assert!((net(CapTopology::Parallel, 3).equivalent() - 7.9e-6).abs() < 1e-18);
    }

    #[test]
    fn the_pair_plus_c3_adds_the_pair_to_the_third() {
        let c = net(CapTopology::SeriesPair, 3);
        let pair = 1.0 / (1.0 / 1e-6 + 1.0 / 2.2e-6);
        assert!((c.equivalent() - (pair + 4.7e-6)).abs() < 1e-18);
    }

    #[test]
    fn c1_in_series_with_a_bank_is_c1_and_the_summed_bank_in_series() {
        for n in 3..=MAX_CAPS {
            let c = net(CapTopology::SeriesBank, n);
            let bank: f64 = c.parts()[1..].iter().sum();
            let want = 1.0e-6 * bank / (1.0e-6 + bank);
            assert!((c.equivalent() - want).abs() < 1e-18, "{n}");
            // Never more than C1 alone: the series path can only lose capacitance.
            assert!(c.equivalent() < 1.0e-6);
        }
        // A 2-part bank of 1 µF + 1 µF is 2 µF, in series with a 2 µF C1: 1 µF.
        let c =
            net(CapTopology::SeriesBank, 3).with_values([2.0e-6, 1.0e-6, 1.0e-6, 0.0, 0.0, 0.0]);
        assert!((c.equivalent() - 1.0e-6).abs() < 1e-18);
    }

    #[test]
    fn the_counts_each_wiring_accepts() {
        assert_eq!(CapTopology::Series.limits(), (2, MAX_CAPS));
        assert_eq!(CapTopology::Parallel.limits(), (2, MAX_CAPS));
        assert_eq!(CapTopology::SeriesBank.limits(), (3, MAX_CAPS));
        assert!(!CapTopology::SeriesPair.resizable());
        for t in CapTopology::ALL {
            let (min, max) = t.limits();
            net(t, min).validate().unwrap();
            net(t, max).validate().unwrap();
            assert!(net(t, min - 1).validate().is_err(), "{t} below its minimum");
            if max < MAX_CAPS + 1 {
                assert!(net(t, max + 1).validate().is_err(), "{t} above its maximum");
            }
        }
        // A series network of one part is not a network.
        assert!(net(CapTopology::Series, 1).validate().is_err());
        assert!(net(CapTopology::Parallel, 1).validate().is_err());
        assert!(net(CapTopology::SeriesBank, 2).validate().is_err());
    }

    #[test]
    fn parts_beyond_the_count_are_ignored() {
        // A bad value in a spare slot (the user removed that capacitor) does not matter.
        let mut c = net(CapTopology::Series, 3);
        c.set_value(5, f64::NAN);
        c.set_value(4, -1.0);
        c.validate().unwrap();
        assert!(c.operating_point(1000.0).is_ok());
        assert_eq!(c.part_volts_rms()[4], 0.0);
    }

    #[test]
    fn series_parts_share_voltage_in_inverse_proportion_to_value() {
        for n in 2..=MAX_CAPS {
            let c = net(CapTopology::Series, n);
            let op = c.operating_point(1000.0).unwrap();
            let e = c.equivalent();
            for (i, part) in c.parts().iter().enumerate() {
                assert!((op.part_volts_rms[i] - 10.0 * e / part).abs() < 1e-12);
            }
            // Kirchhoff: the drops add back up to the source.
            let sum: f64 = op.part_volts_rms[..n].iter().sum();
            assert!((sum - 10.0).abs() < 1e-9, "{n}");
        }
    }

    #[test]
    fn parallel_parts_each_see_the_whole_voltage() {
        for n in 2..=MAX_CAPS {
            let op = net(CapTopology::Parallel, n)
                .operating_point(1000.0)
                .unwrap();
            assert!(op.part_volts_rms[..n]
                .iter()
                .all(|v| (v - 10.0).abs() < 1e-12));
            assert!(op.part_volts_rms[n..].iter().all(|v| *v == 0.0));
        }
    }

    #[test]
    fn the_pair_shares_within_itself_and_c3_sees_everything() {
        let c = net(CapTopology::SeriesPair, 3);
        let op = c.operating_point(1000.0).unwrap();
        let pair = 1.0 / (1.0 / 1e-6 + 1.0 / 2.2e-6);
        assert!((op.part_volts_rms[0] - 10.0 * pair / 1e-6).abs() < 1e-12);
        assert!((op.part_volts_rms[1] - 10.0 * pair / 2.2e-6).abs() < 1e-12);
        assert!((op.part_volts_rms[2] - 10.0).abs() < 1e-12);
        assert!((op.part_volts_rms[0] + op.part_volts_rms[1] - 10.0).abs() < 1e-9);
    }

    #[test]
    fn c1_and_the_bank_split_the_source_and_every_bank_part_sees_the_bank_voltage() {
        for n in 3..=MAX_CAPS {
            let c = net(CapTopology::SeriesBank, n);
            let op = c.operating_point(1000.0).unwrap();
            let bank: f64 = c.parts()[1..].iter().sum();
            // Charge is shared: V1 · C1 = Vbank · Cbank.
            assert!((op.part_volts_rms[0] * 1.0e-6 - op.part_volts_rms[1] * bank).abs() < 1e-12);
            // Kirchhoff: C1's drop plus the bank's drop is the source.
            assert!((op.part_volts_rms[0] + op.part_volts_rms[1] - 10.0).abs() < 1e-9);
            for v in &op.part_volts_rms[1..n] {
                assert!((v - op.part_volts_rms[1]).abs() < 1e-12);
            }
        }
    }

    #[test]
    fn the_part_currents_obey_kcl_in_every_wiring() {
        // All the currents lead the voltage by 90°, so they add as plain numbers.
        for c in every_valid_network() {
            let op = c.operating_point(1234.0).unwrap();
            let a = &op.part_amps_rms;
            let want = match c.topology {
                CapTopology::Series => {
                    // The same current through every part, and it is the total.
                    for x in &a[..c.count] {
                        assert!((x / op.current_rms - 1.0).abs() < 1e-9);
                    }
                    op.current_rms
                }
                CapTopology::Parallel => a[..c.count].iter().sum(),
                CapTopology::SeriesPair => {
                    assert!(
                        (a[0] / a[1] - 1.0).abs() < 1e-9,
                        "the pair shares a current"
                    );
                    a[0] + a[2]
                }
                CapTopology::SeriesBank => {
                    // C1 carries the total, and the bank splits it between its parts.
                    let bank: f64 = a[1..c.count].iter().sum();
                    assert!((a[0] / bank - 1.0).abs() < 1e-9);
                    a[0]
                }
            };
            assert!(
                (want / op.current_rms - 1.0).abs() < 1e-9,
                "{} × {}: {want} vs {}",
                c.topology,
                c.count,
                op.current_rms
            );
        }
    }

    #[test]
    fn the_operating_point_tells_the_reactance_story() {
        for c in every_valid_network() {
            let f = 1000.0;
            let op = c.operating_point(f).unwrap();
            let x = 1.0 / (2.0 * PI * f * c.equivalent());
            assert!((op.reactance_ohm - x).abs() < 1e-9);
            assert!((op.current_rms - 10.0 / x).abs() < 1e-9);
            assert!((op.reactive_power_var - 10.0 * op.current_rms).abs() < 1e-9);
            assert_eq!(op.count, c.count);
            assert_eq!(c.phase_deg(f), -90.0);
        }
    }

    #[test]
    fn the_reference_frequency_is_where_the_reactance_is_one_kilohm() {
        for c in every_valid_network() {
            assert!((c.reactance_ohm(c.reference_hz()) - REFERENCE_OHM).abs() < 1e-6);
        }
    }

    #[test]
    fn bad_values_are_rejected() {
        let c = net(CapTopology::Series, 3);
        let bad = |f: &dyn Fn(&mut CapacitorNetwork)| {
            let mut n = c;
            f(&mut n);
            n.operating_point(1000.0).is_err()
        };
        assert!(bad(&|n| n.set_value(1, 0.0)));
        assert!(bad(&|n| n.set_value(2, -1.0e-6)));
        assert!(bad(&|n| n.set_voltage_rms(-1.0)));
        assert!(c.operating_point(0.0).is_err());
        assert!(c.operating_point(f64::NAN).is_err());
    }
}
