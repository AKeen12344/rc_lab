//! Pure electrical model for an ideal iron-core transformer with a centre-tapped
//! secondary. No Iced or plotting dependencies.
//!
//! The secondary is one winding with a tap at its electrical centre, so each half carries
//! half the turns and half the full-winding voltage, 180° apart around the tap. An ideal
//! transformer is frequency-independent: every result below is the same at any frequency,
//! which is also why the plot is a flat line.
//!
//! * Full secondary: Vs = Vp · Ns/Np = Vp / ratio, where ratio = Np/Ns.
//! * Each half: Vs / 2.
//! * Each half loaded with the same resistance Rh: I = (Vs/2) / Rh per half; a load Rf may
//!   also sit across the whole winding, drawing I = Vs / Rf.
//! * The loads reflect to the primary by the square of their turns ratio: a half load as
//!   Rh · (2·ratio)², the full-winding load as Rf · ratio²; in parallel they show the
//!   primary ratio² / (1/(2·Rh) + 1/Rf).
#[derive(Debug, Clone, Copy)]
pub struct TransformerInput {
    /// Primary (applied) voltage, RMS.
    pub primary_rms: f64,
    /// Whole-winding turns ratio Np:Ns. 1 is a 1:1 transformer; 4 steps 10 V down to
    /// 2.5 V across the full secondary.
    pub ratio: f64,
    /// Load resistance across each half of the secondary, in ohms. Both halves are assumed
    /// identically loaded, which is what a push-pull stage or a centre-tap rectifier pair
    /// looks like to the transformer.
    pub load_ohm: f64,
    /// Load resistance across the whole secondary, in ohms — the resistor between the two
    /// non-centre ends. Optional in a real circuit, so it is modelled separately from the
    /// per-half loads rather than folded into them.
    pub load_full_ohm: f64,
}

impl Default for TransformerInput {
    fn default() -> Self {
        Self {
            primary_rms: 10.0,
            ratio: 2.0,
            load_ohm: 8.0,
            // Two 8 Ω half loads in series would be 16 Ω, so 16 Ω across the whole
            // winding loads it no more than the halves already are.
            load_full_ohm: 16.0,
        }
    }
}

/// The transformer at one operating point.
#[derive(Debug, Clone, Copy)]
pub struct TransformerOperatingPoint {
    /// Voltage across the full secondary, RMS.
    pub secondary_rms: f64,
    /// Voltage from the tap to one end: half the full secondary.
    pub half_rms: f64,
    /// Current in one loaded half.
    pub half_current_rms: f64,
    /// Current through the load across the whole secondary.
    pub full_current_rms: f64,
    /// Apparent power delivered by one half.
    pub half_va: f64,
    /// Apparent power delivered by the whole-winding load.
    pub full_va: f64,
    /// Apparent power delivered by all the secondary loads together.
    pub total_va: f64,
    /// Primary current, from VA in = VA out.
    pub primary_current_rms: f64,
    /// The two loaded halves seen from the primary, in ohms.
    pub reflected_ohm: f64,
}

impl TransformerInput {
    pub fn validate(&self) -> Result<(), String> {
        if !self.primary_rms.is_finite() || self.primary_rms < 0.0 {
            return Err("Primary voltage must be finite and non-negative.".into());
        }
        if !self.ratio.is_finite() || self.ratio <= 0.0 {
            return Err("Turns ratio must be finite and greater than zero.".into());
        }
        if !self.load_ohm.is_finite() || self.load_ohm <= 0.0 {
            return Err("Load per half must be finite and greater than zero.".into());
        }
        if !self.load_full_ohm.is_finite() || self.load_full_ohm <= 0.0 {
            return Err("Full-winding load must be finite and greater than zero.".into());
        }
        Ok(())
    }

    /// What the secondary loads look like from the primary. Each load reflects by the
    /// square of the turns between it and the primary: a half load (Ns/2 turns) as
    /// Rh · (Np / (Ns/2))² = Rh · (2·ratio)², the full-winding load (Ns turns) as
    /// Rf · ratio². The reflected loads sit in parallel across the primary, so they add
    /// as conductances.
    pub fn reflected_ohm(&self) -> f64 {
        let n2 = self.ratio * self.ratio;
        n2 / (1.0 / (2.0 * self.load_ohm) + 1.0 / self.load_full_ohm)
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
        let secondary_rms = self.primary_rms / self.ratio;
        let half_rms = secondary_rms / 2.0;
        let half_current_rms = half_rms / self.load_ohm;
        let full_current_rms = secondary_rms / self.load_full_ohm;
        let half_va = half_rms * half_current_rms;
        let full_va = secondary_rms * full_current_rms;
        let total_va = 2.0 * half_va + full_va;
        Ok(TransformerOperatingPoint {
            secondary_rms,
            half_rms,
            half_current_rms,
            full_current_rms,
            half_va,
            full_va,
            total_va,
            primary_current_rms: total_va / self.primary_rms.max(1e-12),
            reflected_ohm: self.reflected_ohm(),
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_two_to_one_transformer_halves_the_voltage_and_again_per_half() {
        let t = TransformerInput::default(); // 10 V, 2:1, 8 Ω
        let op = t.operating_point(1000.0).unwrap();
        assert!((op.secondary_rms - 5.0).abs() < 1e-12);
        assert!((op.half_rms - 2.5).abs() < 1e-12);
    }

    #[test]
    fn currents_and_va_follow_from_the_half_voltages() {
        let t = TransformerInput::default();
        let op = t.operating_point(1000.0).unwrap();
        assert!((op.half_current_rms - 2.5 / 8.0).abs() < 1e-12);
        assert!((op.full_current_rms - 5.0 / 16.0).abs() < 1e-12);
        assert!((op.half_va - 2.5 * (2.5 / 8.0)).abs() < 1e-12);
        assert!((op.full_va - 5.0 * (5.0 / 16.0)).abs() < 1e-12);
        assert!((op.total_va - 2.0 * op.half_va - op.full_va).abs() < 1e-12);
        // VA in = VA out for an ideal transformer.
        assert!((op.primary_current_rms * t.primary_rms - op.total_va).abs() < 1e-12);
    }

    #[test]
    fn the_loads_reflect_by_the_square_of_their_own_turns() {
        let t = TransformerInput::default();
        // Np/Ns_half = 2·ratio = 4, so each 8 Ω half reflects as 128 Ω and the pair of
        // them as 64 Ω; the 16 Ω full-winding load reflects as 16 · ratio² = 64 Ω.
        // In parallel: 32 Ω at the primary.
        assert!((t.reflected_ohm() - 32.0).abs() < 1e-12);
        // Power agrees with the reflection: Vp²/Zin = total VA.
        let op = t.operating_point(1000.0).unwrap();
        assert!((t.primary_rms * t.primary_rms / t.reflected_ohm() - op.total_va).abs() < 1e-9);
        // Without the full-winding load this must reduce to the old R · 2·ratio².
        let halves_only = TransformerInput {
            load_full_ohm: f64::INFINITY,
            ..TransformerInput::default()
        };
        assert!((halves_only.reflected_ohm() - 64.0).abs() < 1e-12);
    }

    #[test]
    fn the_plot_is_flat_because_an_ideal_transformer_has_no_frequency_response() {
        let t = TransformerInput::default();
        assert!((t.magnitude(20.0) - t.magnitude(20_000.0)).abs() < 1e-12);
        assert_eq!(t.phase_deg(1000.0), 0.0);
    }

    #[test]
    fn bad_values_are_rejected() {
        assert!(TransformerInput {
            ratio: 0.0,
            ..TransformerInput::default()
        }
        .operating_point(1000.0)
        .is_err());
        assert!(TransformerInput {
            load_ohm: -1.0,
            ..TransformerInput::default()
        }
        .operating_point(1000.0)
        .is_err());
        assert!(TransformerInput {
            load_full_ohm: 0.0,
            ..TransformerInput::default()
        }
        .operating_point(1000.0)
        .is_err());
        assert!(TransformerInput {
            primary_rms: f64::NAN,
            ..TransformerInput::default()
        }
        .operating_point(1000.0)
        .is_err());
    }
}
