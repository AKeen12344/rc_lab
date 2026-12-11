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
//! * Each half loaded with the same resistance R: I = (Vs/2) / R per half, VA adds.
//! * The load reflects to the primary as R · (Np/Ns_half)² = R · (2·ratio)² per half; two
//!   identically loaded halves in parallel show the primary R · 2·ratio².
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
}

impl Default for TransformerInput {
    fn default() -> Self {
        Self {
            primary_rms: 10.0,
            ratio: 2.0,
            load_ohm: 8.0,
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
    /// Apparent power delivered by one half.
    pub half_va: f64,
    /// Apparent power delivered by both halves together.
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
            return Err("Load must be finite and greater than zero.".into());
        }
        Ok(())
    }

    /// What a resistive load on the halves looks like from the primary. Each half has
    /// Ns/2 turns, so one half's load reflects as R · (Np / (Ns/2))² = R · (2·ratio)², and
    /// the two halves load the primary in parallel.
    pub fn reflected_ohm(&self) -> f64 {
        self.load_ohm * 4.0 * self.ratio * self.ratio / 2.0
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
        let half_va = half_rms * half_current_rms;
        let total_va = 2.0 * half_va;
        Ok(TransformerOperatingPoint {
            secondary_rms,
            half_rms,
            half_current_rms,
            half_va,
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
        assert!((op.half_va - 2.5 * (2.5 / 8.0)).abs() < 1e-12);
        assert!((op.total_va - 2.0 * op.half_va).abs() < 1e-12);
        // VA in = VA out for an ideal transformer.
        assert!((op.primary_current_rms * t.primary_rms - op.total_va).abs() < 1e-12);
    }

    #[test]
    fn the_load_reflects_by_the_square_of_the_turns_per_half() {
        let t = TransformerInput::default();
        // Np/Ns_half = 2·ratio = 4, so each 8 Ω half reflects as 128 Ω; two in parallel
        // show 64 Ω at the primary.
        assert!((t.reflected_ohm() - 64.0).abs() < 1e-12);
        // Power agrees with the reflection: Vp²/Zin = total VA.
        let op = t.operating_point(1000.0).unwrap();
        assert!((t.primary_rms * t.primary_rms / t.reflected_ohm() - op.total_va).abs() < 1e-9);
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
            primary_rms: f64::NAN,
            ..TransformerInput::default()
        }
        .operating_point(1000.0)
        .is_err());
    }
}
