//! Pure electrical model for networks of three equal-kind parts — three capacitors or three
//! inductors — in series, in parallel, or series-parallel: one series pair in parallel with
//! the third. No Iced or plotting dependencies.
//!
//! * Capacitors: series adds reciprocal values (1/C = Σ1/Cᵢ, the smallest part dominates),
//!   parallel adds values. Inductors mirror that: series adds, parallel adds reciprocals.
//! * Series-parallel: the series pair (parts 1 and 2) in parallel with part 3.
//! * An ideal network is pure reactance, so the operating point is the same story the
//!   reactance pages tell, plus how the source voltage divides across the parts.
use std::f64::consts::PI;

/// The plot is centred on the frequency where the network's reactance is 1 kΩ, like the
/// single-part reactance pages.
pub const REFERENCE_OHM: f64 = 1_000.0;

/// Which arrangement the three parts are in.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Topology {
    /// 1 — 2 — 3 end to end.
    Series,
    /// All three across the same two terminals.
    Parallel,
    /// Parts 1 and 2 in series, that pair in parallel with part 3.
    SeriesParallel,
}

impl Topology {
    pub const ALL: [Topology; 3] = [Self::Series, Self::Parallel, Self::SeriesParallel];

    pub fn label(self) -> &'static str {
        match self {
            Self::Series => "Series",
            Self::Parallel => "Parallel",
            Self::SeriesParallel => "Series-parallel",
        }
    }
}

impl std::fmt::Display for Topology {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(self.label())
    }
}

/// The three part values (farads or henries, depending on the page) and the source. The
/// topology lives in the page's [`CapacitorNetwork`] / [`InductorNetwork`] wrapper, because
/// which combining rule a topology uses depends on the kind of part.
#[derive(Debug, Clone, Copy)]
pub struct ComboInput {
    pub voltage_rms: f64,
    /// Part 1, in the page's unit (farads for the capacitor page, henries for the inductor).
    pub part1: f64,
    pub part2: f64,
    pub part3: f64,
}

impl Default for ComboInput {
    fn default() -> Self {
        Self {
            voltage_rms: 1.0,
            part1: 1.0e-6,
            part2: 2.2e-6,
            part3: 4.7e-6,
        }
    }
}

/// Capacitors in series: the reciprocal of the sum of reciprocals.
fn series_c(a: f64, b: f64) -> f64 {
    1.0 / (1.0 / a + 1.0 / b)
}

/// Inductors in parallel: the reciprocal of the sum of reciprocals.
fn parallel_l(a: f64, b: f64) -> f64 {
    1.0 / (1.0 / a + 1.0 / b)
}

impl ComboInput {
    pub fn validate(&self) -> Result<(), String> {
        if !self.voltage_rms.is_finite() || self.voltage_rms < 0.0 {
            return Err("Voltage must be finite and non-negative.".into());
        }
        for (name, value) in [("1", self.part1), ("2", self.part2), ("3", self.part3)] {
            if !value.is_finite() || value <= 0.0 {
                return Err(format!("Part {name} must be finite and greater than zero."));
            }
        }
        Ok(())
    }
}

/// How a series chain divides the source voltage across its parts. The two kinds share the
/// opposite way: a smaller capacitor drops more (Vᵢ = V · C_eq/Cᵢ), a smaller inductor drops
/// less (Vᵢ = V · Lᵢ/L_eq). `series_equivalent` is the chain's own series equivalent, and
/// `share(part, equivalent)` returns the fraction of V that `part` sees.
fn series_shares(
    input: &ComboInput,
    series_equivalent: f64,
    share: impl Fn(f64, f64) -> f64,
) -> [f64; 3] {
    let v = input.voltage_rms;
    [
        v * share(input.part1, series_equivalent),
        v * share(input.part2, series_equivalent),
        v * share(input.part3, series_equivalent),
    ]
}

/// The network at one frequency. One shape serves both pages: `reactance_ohm` is the
/// magnitude of Z either way, and the voltage sharing is shared.
#[derive(Debug, Clone, Copy)]
pub struct ComboOperatingPoint {
    /// The equivalent part value, in the page's unit.
    pub equivalent: f64,
    /// |Z| of the network at the operating frequency, in ohms.
    pub reactance_ohm: f64,
    pub current_rms: f64,
    /// Q = V × I, in var.
    pub reactive_power_var: f64,
    /// Voltage across each part, in FIELDS order.
    pub part_volts_rms: [f64; 3],
}

fn operating_point(
    network: &ComboInput,
    frequency_hz: f64,
    equivalent: f64,
    part_volts: [f64; 3],
    reactance: impl Fn(f64) -> f64,
) -> Result<ComboOperatingPoint, String> {
    network.validate()?;
    if !frequency_hz.is_finite() || frequency_hz <= 0.0 {
        return Err("Frequency must be finite and greater than zero.".into());
    }
    let reactance_ohm = reactance(frequency_hz);
    let current_rms = network.voltage_rms / reactance_ohm;
    Ok(ComboOperatingPoint {
        equivalent,
        reactance_ohm,
        current_rms,
        reactive_power_var: network.voltage_rms * current_rms,
        part_volts_rms: part_volts,
    })
}

// ---------------------------------------------------------------------------
// Capacitor network
// ---------------------------------------------------------------------------

/// Three capacitors and how they are wired.
#[derive(Debug, Clone, Copy)]
pub struct CapacitorNetwork {
    pub input: ComboInput,
    pub topology: Topology,
}

impl Default for CapacitorNetwork {
    fn default() -> Self {
        Self {
            input: ComboInput::default(),
            topology: Topology::Series,
        }
    }
}

impl CapacitorNetwork {
    /// The one capacitance the network behaves as.
    pub fn equivalent(&self) -> f64 {
        let c = &self.input;
        match self.topology {
            Topology::Series => series_c(series_c(c.part1, c.part2), c.part3),
            Topology::Parallel => c.part1 + c.part2 + c.part3,
            Topology::SeriesParallel => series_c(c.part1, c.part2) + c.part3,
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

    /// The RMS voltage across each part. Parallel parts see the full voltage; series parts
    /// share it in inverse proportion to capacitance, so the smallest part drops the most.
    pub fn part_volts_rms(&self) -> [f64; 3] {
        let e = self.equivalent();
        match self.topology {
            Topology::Parallel => {
                let v = self.input.voltage_rms;
                [v, v, v]
            }
            Topology::Series => series_shares(&self.input, e, |c, eq| eq / c),
            // The pair is alone in its branch, so it sees the whole voltage and divides it
            // internally; part 3 is in parallel with the pair and also sees the whole.
            Topology::SeriesParallel => {
                let pair = series_c(self.input.part1, self.input.part2);
                let v = self.input.voltage_rms;
                [v * pair / self.input.part1, v * pair / self.input.part2, v]
            }
        }
    }

    pub fn operating_point(&self, frequency_hz: f64) -> Result<ComboOperatingPoint, String> {
        let part_volts = self.part_volts_rms();
        operating_point(
            &self.input,
            frequency_hz,
            self.equivalent(),
            part_volts,
            |f| self.reactance_ohm(f),
        )
    }
}

// ---------------------------------------------------------------------------
// Inductor network
// ---------------------------------------------------------------------------

/// Three inductors and how they are wired.
#[derive(Debug, Clone, Copy)]
pub struct InductorNetwork {
    pub input: ComboInput,
    pub topology: Topology,
}

impl Default for InductorNetwork {
    fn default() -> Self {
        Self {
            input: ComboInput {
                part1: 1.0e-3,
                part2: 2.2e-3,
                part3: 4.7e-3,
                ..ComboInput::default()
            },
            topology: Topology::Series,
        }
    }
}

impl InductorNetwork {
    /// The one inductance the network behaves as.
    pub fn equivalent(&self) -> f64 {
        let l = &self.input;
        match self.topology {
            Topology::Series => l.part1 + l.part2 + l.part3,
            Topology::Parallel => parallel_l(parallel_l(l.part1, l.part2), l.part3),
            Topology::SeriesParallel => parallel_l(l.part1 + l.part2, l.part3),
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

    /// The RMS voltage across each part. Parallel parts see the full voltage; series parts
    /// share it in proportion to inductance, so the biggest coil drops the most.
    pub fn part_volts_rms(&self) -> [f64; 3] {
        let e = self.equivalent();
        match self.topology {
            Topology::Parallel => {
                let v = self.input.voltage_rms;
                [v, v, v]
            }
            Topology::Series => series_shares(&self.input, e, |l, eq| l / eq),
            Topology::SeriesParallel => {
                let pair = self.input.part1 + self.input.part2;
                let v = self.input.voltage_rms;
                [v * self.input.part1 / pair, v * self.input.part2 / pair, v]
            }
        }
    }

    pub fn operating_point(&self, frequency_hz: f64) -> Result<ComboOperatingPoint, String> {
        let part_volts = self.part_volts_rms();
        operating_point(
            &self.input,
            frequency_hz,
            self.equivalent(),
            part_volts,
            |f| self.reactance_ohm(f),
        )
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// 1 µF, 2.2 µF, 4.7 µF.
    fn caps() -> CapacitorNetwork {
        CapacitorNetwork::default()
    }

    /// 1 mH, 2.2 mH, 4.7 mH.
    fn coils() -> InductorNetwork {
        InductorNetwork::default()
    }

    #[test]
    fn series_capacitance_is_the_reciprocal_of_the_reciprocal_sum() {
        let c = caps();
        let want = 1.0 / (1.0 / 1e-6 + 1.0 / 2.2e-6 + 1.0 / 4.7e-6);
        assert!((c.equivalent() - want).abs() < 1e-18);
    }

    #[test]
    fn parallel_capacitance_adds() {
        let c = CapacitorNetwork {
            topology: Topology::Parallel,
            ..caps()
        };
        assert!((c.equivalent() - 7.9e-6).abs() < 1e-18);
    }

    #[test]
    fn series_parallel_adds_the_pair_to_part_three() {
        let c = caps();
        let pair = 1.0 / (1.0 / 1e-6 + 1.0 / 2.2e-6);
        let sp = CapacitorNetwork {
            topology: Topology::SeriesParallel,
            ..c
        };
        assert!((sp.equivalent() - (pair + 4.7e-6)).abs() < 1e-18);
    }

    #[test]
    fn inductors_mirror_capacitors() {
        let series = coils();
        assert!((series.equivalent() - 7.9e-3).abs() < 1e-18);

        let parallel = InductorNetwork {
            topology: Topology::Parallel,
            ..coils()
        };
        let want = 1.0 / (1.0 / 1e-3 + 1.0 / 2.2e-3 + 1.0 / 4.7e-3);
        assert!((parallel.equivalent() - want).abs() < 1e-18);

        let sp = InductorNetwork {
            topology: Topology::SeriesParallel,
            ..coils()
        };
        let want = 1.0 / (1.0 / 3.2e-3 + 1.0 / 4.7e-3);
        assert!((sp.equivalent() - want).abs() < 1e-18);
    }

    #[test]
    fn series_parts_share_voltage_in_inverse_proportion_to_value() {
        let c = CapacitorNetwork {
            input: ComboInput {
                voltage_rms: 10.0,
                ..ComboInput::default()
            },
            topology: Topology::Series,
        };
        let op = c.operating_point(1000.0).unwrap();
        let e = c.equivalent();
        for (i, part) in [1e-6, 2.2e-6, 4.7e-6].into_iter().enumerate() {
            assert!((op.part_volts_rms[i] - 10.0 * e / part).abs() < 1e-12);
            assert!(op.part_volts_rms[i] > 0.0);
        }
        // Kirchhoff: the drops add back up to the source.
        let sum: f64 = op.part_volts_rms.into_iter().sum();
        assert!((sum - 10.0).abs() < 1e-9);
    }

    #[test]
    fn inductors_in_series_share_by_inductance() {
        let l = InductorNetwork {
            input: ComboInput {
                voltage_rms: 10.0,
                part1: 1.0e-3,
                part2: 2.2e-3,
                part3: 4.7e-3,
            },
            topology: Topology::Series,
        };
        let op = l.operating_point(1000.0).unwrap();
        let e = l.equivalent();
        for (i, part) in [1e-3, 2.2e-3, 4.7e-3].into_iter().enumerate() {
            assert!((op.part_volts_rms[i] - 10.0 * part / e).abs() < 1e-12);
        }
        let sum: f64 = op.part_volts_rms.into_iter().sum();
        assert!((sum - 10.0).abs() < 1e-9);
    }

    #[test]
    fn parallel_parts_each_see_the_whole_voltage() {
        let c = CapacitorNetwork {
            input: ComboInput {
                voltage_rms: 10.0,
                ..ComboInput::default()
            },
            topology: Topology::Parallel,
        };
        let op = c.operating_point(1000.0).unwrap();
        assert!(op
            .part_volts_rms
            .into_iter()
            .all(|v| (v - 10.0).abs() < 1e-12));
    }

    #[test]
    fn series_parallel_shares_within_the_pair_and_across_part_three() {
        let c = CapacitorNetwork {
            input: ComboInput {
                voltage_rms: 10.0,
                ..ComboInput::default()
            },
            topology: Topology::SeriesParallel,
        };
        let op = c.operating_point(1000.0).unwrap();
        let pair = 1.0 / (1.0 / 1e-6 + 1.0 / 2.2e-6);
        assert!((op.part_volts_rms[0] - 10.0 * pair / 1e-6).abs() < 1e-12);
        assert!((op.part_volts_rms[1] - 10.0 * pair / 2.2e-6).abs() < 1e-12);
        assert!((op.part_volts_rms[2] - 10.0).abs() < 1e-12);
        // The pair's drops add to the pair's voltage, which is the source voltage here.
        assert!((op.part_volts_rms[0] + op.part_volts_rms[1] - 10.0).abs() < 1e-9);
    }

    #[test]
    fn the_operating_point_tells_the_reactance_story() {
        let c = caps();
        let f = 1000.0;
        let op = c.operating_point(f).unwrap();
        let x = 1.0 / (2.0 * PI * f * c.equivalent());
        assert!((op.reactance_ohm - x).abs() < 1e-9);
        assert!((op.current_rms - 1.0 / x).abs() < 1e-12);
        assert!((op.reactive_power_var - op.current_rms).abs() < 1e-12);
        assert_eq!(c.phase_deg(f), -90.0);

        let l = coils();
        let lop = l.operating_point(f).unwrap();
        let xl = 2.0 * PI * f * l.equivalent();
        assert!((lop.reactance_ohm - xl).abs() < 1e-9);
        assert!((lop.current_rms - 1.0 / xl).abs() < 1e-12);
        assert_eq!(l.phase_deg(f), 90.0);
    }

    #[test]
    fn the_reference_frequency_is_where_the_reactance_is_one_kilohm() {
        let c = caps();
        assert!((c.reactance_ohm(c.reference_hz()) - REFERENCE_OHM).abs() < 1e-6);
        let l = coils();
        assert!((l.reactance_ohm(l.reference_hz()) - REFERENCE_OHM).abs() < 1e-6);
    }

    #[test]
    fn bad_values_are_rejected() {
        let c = caps();
        assert!(CapacitorNetwork {
            input: ComboInput {
                part2: 0.0,
                ..c.input
            },
            ..c
        }
        .operating_point(1000.0)
        .is_err());
        assert!(CapacitorNetwork {
            input: ComboInput {
                voltage_rms: -1.0,
                ..c.input
            },
            ..c
        }
        .operating_point(1000.0)
        .is_err());
        assert!(c.operating_point(0.0).is_err());
        assert!(coils().operating_point(f64::NAN).is_err());
    }
}
