//! Pure electrical model for an ideal transformer, in two wirings: centre-tapped (one
//! load on each half, meeting at the tap) and simple (one load across the whole
//! secondary, the tap not used). No Iced or plotting dependencies.
//!
//! An ideal transformer is frequency-independent: every result below is the same at
//! any frequency, which is also why the plot is a flat line.
//!
//! * Full secondary: Vs = Vp · Ns/Np = Vp / ratio, where ratio = Np/Ns.
//! * Centre tap: the tap halves the winding, so each half sees Vs / 2 and carries its
//!   own load; the two halves' VA adds.
//! * Simple: the whole winding drives a single load.
//! * Each load reflects to the primary by the square of the turns in front of it: a
//!   half load as R · (2·ratio)² (two identical halves in parallel: 2·R·ratio²), a
//!   full-winding load as R · ratio².
use std::fmt;
use uom::si::{
    electric_potential::volt,
    electrical_resistance::ohm,
    f64::{ElectricPotential, ElectricalResistance, Ratio},
    ratio::ratio as ratio_unit,
};

/// How the secondary is wired and loaded.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum TransformerMode {
    /// Two identical loads, one per half, joined at the centre tap.
    CentreTap,
    /// One load across the whole secondary; the tap is not brought out.
    Simple,
}

impl TransformerMode {
    pub const ALL: [TransformerMode; 2] = [Self::CentreTap, Self::Simple];

    /// Short name for the output picker.
    pub fn label(self) -> &'static str {
        match self {
            Self::CentreTap => "Centre tap",
            Self::Simple => "Simple",
        }
    }
}

impl fmt::Display for TransformerMode {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(self.label())
    }
}

#[derive(Debug, Clone, Copy)]
pub struct TransformerInput {
    /// Primary (applied) voltage, RMS.
    primary_rms: ElectricPotential,
    /// Whole-winding turns ratio Np:Ns. 1 is a 1:1 transformer; 4 steps 10 V down to
    /// 2.5 V across the full secondary.
    ratio: Ratio,
    /// Load resistance in ohms. Centre-tapped, this is the load on each half (both
    /// assumed identically loaded, which is what a push-pull stage or a centre-tap
    /// rectifier pair looks like to the transformer); simple, it is the load across the
    /// whole secondary.
    load_ohm: ElectricalResistance,
}

impl Default for TransformerInput {
    fn default() -> Self {
        Self::new(10.0, 2.0, 8.0)
    }
}

impl TransformerInput {
    /// Builds an input from base-SI numbers.
    pub fn new(primary_rms: f64, ratio: f64, load_ohm: f64) -> Self {
        Self {
            primary_rms: ElectricPotential::new::<volt>(primary_rms),
            ratio: Ratio::new::<ratio_unit>(ratio),
            load_ohm: ElectricalResistance::new::<ohm>(load_ohm),
        }
    }

    pub fn with_primary_rms(mut self, primary_rms: f64) -> Self {
        self.primary_rms = ElectricPotential::new::<volt>(primary_rms);
        self
    }

    pub fn with_ratio(mut self, ratio: f64) -> Self {
        self.ratio = Ratio::new::<ratio_unit>(ratio);
        self
    }

    pub fn with_load_ohm(mut self, load_ohm: f64) -> Self {
        self.load_ohm = ElectricalResistance::new::<ohm>(load_ohm);
        self
    }

    pub fn primary_rms(&self) -> f64 {
        self.primary_rms.get::<volt>()
    }

    pub fn ratio(&self) -> f64 {
        self.ratio.get::<ratio_unit>()
    }

    pub fn load_ohm(&self) -> f64 {
        self.load_ohm.get::<ohm>()
    }

    pub fn validate(&self) -> Result<(), String> {
        if !self.primary_rms().is_finite() || self.primary_rms() < 0.0 {
            return Err("Primary voltage must be finite and non-negative.".into());
        }
        if !self.ratio().is_finite() || self.ratio() <= 0.0 {
            return Err("Turns ratio must be finite and greater than zero.".into());
        }
        if !self.load_ohm().is_finite() || self.load_ohm() <= 0.0 {
            return Err("Load must be finite and greater than zero.".into());
        }
        Ok(())
    }
}

/// One transformer circuit: the shared values plus how the secondary is wired.
#[derive(Debug, Clone, Copy)]
pub struct TransformerNetwork {
    pub input: TransformerInput,
    pub mode: TransformerMode,
}

/// The transformer at one operating point.
#[derive(Debug, Clone, Copy)]
pub struct TransformerOperatingPoint {
    /// Which wiring produced these numbers, so the results panel can label them.
    pub mode: TransformerMode,
    /// Voltage across the full secondary, RMS.
    pub secondary_rms: f64,
    /// Voltage across one loaded winding section: half the secondary when the tap is
    /// used, the whole secondary when it is not.
    pub load_rms: f64,
    /// Current in one load.
    pub current_rms: f64,
    /// Apparent power delivered to all the secondary loads together.
    pub total_va: f64,
    /// Primary current, from VA in = VA out.
    pub primary_current_rms: f64,
    /// All the secondary loads seen from the primary, in ohms.
    pub reflected_ohm: f64,
}

impl TransformerNetwork {
    pub fn validate(&self) -> Result<(), String> {
        self.input.validate()
    }

    /// Full secondary voltage, RMS.
    pub fn secondary_rms(&self) -> f64 {
        self.input.primary_rms() / self.input.ratio()
    }

    /// What the secondary load(s) look like from the primary. Each load reflects by the
    /// square of the turns between it and the primary: a half load (Ns/2 turns) as
    /// R · (Np / (Ns/2))² = R · (2·ratio)², a full-winding load (Ns turns) as
    /// R · ratio². Two identically loaded halves sit in parallel at the primary.
    pub fn reflected_ohm(&self) -> f64 {
        let n2 = self.input.ratio() * self.input.ratio();
        match self.mode {
            TransformerMode::CentreTap => 2.0 * self.input.load_ohm() * n2,
            TransformerMode::Simple => self.input.load_ohm() * n2,
        }
    }

    /// |Z| the plot draws: the reflected load, the same at every frequency.
    pub fn magnitude(&self, _frequency_hz: f64) -> f64 {
        self.reflected_ohm()
    }

    /// A resistive reflection: no phase shift.
    pub fn phase_deg(&self, _frequency_hz: f64) -> f64 {
        0.0
    }

    pub fn operating_point(&self, _frequency_hz: f64) -> Result<TransformerOperatingPoint, String> {
        self.validate()?;
        let secondary_rms = self.secondary_rms();
        let (load_rms, loads) = match self.mode {
            // The tap halves the winding; both halves are loaded identically.
            TransformerMode::CentreTap => (secondary_rms / 2.0, 2.0),
            // One load across the whole winding.
            TransformerMode::Simple => (secondary_rms, 1.0),
        };
        let current_rms = load_rms / self.input.load_ohm();
        let total_va = loads * load_rms * current_rms;
        Ok(TransformerOperatingPoint {
            mode: self.mode,
            secondary_rms,
            load_rms,
            current_rms,
            total_va,
            primary_current_rms: total_va / self.input.primary_rms().max(1e-12),
            reflected_ohm: self.reflected_ohm(),
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_two_to_one_transformer_halves_the_voltage_and_again_per_half() {
        let t = TransformerNetwork {
            input: TransformerInput::default(), // 10 V, 2:1, 8 Ω
            mode: TransformerMode::CentreTap,
        };
        let op = t.operating_point(1000.0).unwrap();
        assert!((op.secondary_rms - 5.0).abs() < 1e-12);
        assert!((op.load_rms - 2.5).abs() < 1e-12);
    }

    #[test]
    fn the_simple_wiring_puts_the_full_secondary_across_the_load() {
        let t = TransformerNetwork {
            input: TransformerInput::default(),
            mode: TransformerMode::Simple,
        };
        let op = t.operating_point(1000.0).unwrap();
        assert!((op.secondary_rms - 5.0).abs() < 1e-12);
        assert!((op.load_rms - 5.0).abs() < 1e-12);
        assert!((op.current_rms - 5.0 / 8.0).abs() < 1e-12);
        assert!((op.total_va - 5.0 * (5.0 / 8.0)).abs() < 1e-12);
        // VA in = VA out for an ideal transformer.
        assert!((op.primary_current_rms * t.input.primary_rms() - op.total_va).abs() < 1e-12);
    }

    #[test]
    fn currents_and_va_follow_from_the_half_voltages() {
        let t = TransformerNetwork {
            input: TransformerInput::default(),
            mode: TransformerMode::CentreTap,
        };
        let op = t.operating_point(1000.0).unwrap();
        assert!((op.current_rms - 2.5 / 8.0).abs() < 1e-12);
        assert!((op.total_va - 2.0 * 2.5 * (2.5 / 8.0)).abs() < 1e-12);
        // VA in = VA out for an ideal transformer.
        assert!((op.primary_current_rms * t.input.primary_rms() - op.total_va).abs() < 1e-12);
    }

    #[test]
    fn the_loads_reflect_by_the_square_of_their_own_turns() {
        // Np/Ns_half = 2·ratio = 4, so each 8 Ω half reflects as 128 Ω and the pair of
        // them as 64 Ω at the primary; the same 8 Ω across the whole winding reflects
        // as 8 · ratio² = 32 Ω.
        let tapped = TransformerNetwork {
            input: TransformerInput::default(),
            mode: TransformerMode::CentreTap,
        };
        assert!((tapped.reflected_ohm() - 64.0).abs() < 1e-12);
        let simple = TransformerNetwork {
            input: TransformerInput::default(),
            mode: TransformerMode::Simple,
        };
        assert!((simple.reflected_ohm() - 32.0).abs() < 1e-12);
        // Power agrees with the reflection: Vp²/Zin = total VA, in both wirings.
        for net in [tapped, simple] {
            let op = net.operating_point(1000.0).unwrap();
            assert!(
                (net.input.primary_rms() * net.input.primary_rms() / net.reflected_ohm()
                    - op.total_va)
                    .abs()
                    < 1e-9
            );
        }
    }

    #[test]
    fn the_plot_is_flat_because_an_ideal_transformer_has_no_frequency_response() {
        let t = TransformerNetwork {
            input: TransformerInput::default(),
            mode: TransformerMode::CentreTap,
        };
        assert!((t.magnitude(20.0) - t.magnitude(20_000.0)).abs() < 1e-12);
        assert_eq!(t.phase_deg(1000.0), 0.0);
    }

    #[test]
    fn bad_values_are_rejected() {
        let bad = |input: TransformerInput| TransformerNetwork {
            input,
            mode: TransformerMode::Simple,
        };
        assert!(bad(TransformerInput::default().with_ratio(0.0))
            .operating_point(1000.0)
            .is_err());
        assert!(bad(TransformerInput::default().with_load_ohm(-1.0))
            .operating_point(1000.0)
            .is_err());
        assert!(bad(TransformerInput::default().with_primary_rms(f64::NAN))
            .operating_point(1000.0)
            .is_err());
    }
}
