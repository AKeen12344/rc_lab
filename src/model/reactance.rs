//! Pure electrical model for the reactance of a capacitor and of an inductor. No Iced or
//! plotting dependencies.
//!
//! * Capacitor: Xc = 1 / 2πfC, impedance Z = -jXc, so the current leads the voltage by 90°.
//! * Inductor: XL = 2πfL. A real coil also has winding (DC) resistance Rw in series, so
//!   Z = Rw + jXL, |Z| = sqrt(Rw² + XL²) and the voltage leads the current by atan(XL / Rw).
//!   With Rw = 0 this is the ideal coil: Z = jXL and the lead is exactly 90°.
use super::rl::DEFAULT_WINDING_OHM;
use std::f64::consts::PI;

/// The plot is centred on the frequency where the reactance is 1 kΩ, because that frequency
/// scales with the part (a bigger capacitor or inductor moves it) and never with the operating
/// frequency, so typing a new frequency does not move the curve.
pub const REFERENCE_OHM: f64 = 1_000.0;

fn check_voltage(v: f64) -> Result<(), String> {
    if !v.is_finite() || v < 0.0 {
        return Err("Voltage must be finite and non-negative.".into());
    }
    Ok(())
}

fn check_frequency(f: f64) -> Result<(), String> {
    if !f.is_finite() || f <= 0.0 {
        return Err("Frequency must be finite and greater than zero.".into());
    }
    Ok(())
}

// ---------------------------------------------------------------------------
// Capacitor
// ---------------------------------------------------------------------------

#[derive(Debug, Clone, Copy)]
pub struct CapacitorInput {
    pub voltage_rms: f64,
    pub capacitance_f: f64,
}

#[derive(Debug, Clone, Copy)]
pub struct CapacitorOperatingPoint {
    /// Xc, a magnitude in ohms.
    pub reactance_ohm: f64,
    pub current_rms: f64,
    /// Q = V × I, in var.
    pub reactive_power_var: f64,
}

impl Default for CapacitorInput {
    fn default() -> Self {
        Self {
            voltage_rms: 1.0,
            capacitance_f: 1.0e-6,
        }
    }
}

impl CapacitorInput {
    pub fn validate(&self) -> Result<(), String> {
        check_voltage(self.voltage_rms)?;
        if !self.capacitance_f.is_finite() || self.capacitance_f <= 0.0 {
            return Err("Capacitance must be finite and greater than zero.".into());
        }
        Ok(())
    }

    /// Xc = 1 / 2πfC.
    pub fn reactance(&self, frequency_hz: f64) -> f64 {
        1.0 / (2.0 * PI * frequency_hz * self.capacitance_f)
    }

    /// |Z|, which for an ideal capacitor is Xc.
    pub fn magnitude(&self, frequency_hz: f64) -> f64 {
        self.reactance(frequency_hz)
    }

    /// The angle of Z = -jXc, at every frequency.
    pub fn phase_deg(&self, _frequency_hz: f64) -> f64 {
        -90.0
    }

    /// Frequency at which Xc is [`REFERENCE_OHM`].
    pub fn reference_hz(&self) -> f64 {
        1.0 / (2.0 * PI * self.capacitance_f * REFERENCE_OHM)
    }

    pub fn operating_point(&self, frequency_hz: f64) -> Result<CapacitorOperatingPoint, String> {
        self.validate()?;
        check_frequency(frequency_hz)?;
        let x = self.reactance(frequency_hz);
        let current = self.voltage_rms / x;
        Ok(CapacitorOperatingPoint {
            reactance_ohm: x,
            current_rms: current,
            reactive_power_var: self.voltage_rms * current,
        })
    }
}

// ---------------------------------------------------------------------------
// Inductor
// ---------------------------------------------------------------------------

#[derive(Debug, Clone, Copy)]
pub struct InductorInput {
    pub voltage_rms: f64,
    pub inductance_h: f64,
    /// Winding (DC) resistance, in series with the inductance.
    pub winding_ohm: f64,
}

#[derive(Debug, Clone, Copy)]
pub struct InductorOperatingPoint {
    /// XL, a magnitude in ohms.
    pub reactance_ohm: f64,
    /// |Z| = sqrt(Rw² + XL²).
    pub impedance_ohm: f64,
    /// Angle of Z: how far the voltage leads the current.
    pub phase_deg: f64,
    pub current_rms: f64,
    /// P = I² Rw, in watts.
    pub real_power_w: f64,
    /// Q = I² XL, in var.
    pub reactive_power_var: f64,
    /// XL / Rw, or `None` for an ideal coil.
    pub q_factor: Option<f64>,
}

impl Default for InductorInput {
    fn default() -> Self {
        Self {
            voltage_rms: 1.0,
            inductance_h: 10.0e-3,
            winding_ohm: DEFAULT_WINDING_OHM,
        }
    }
}

impl InductorInput {
    pub fn validate(&self) -> Result<(), String> {
        check_voltage(self.voltage_rms)?;
        if !self.inductance_h.is_finite() || self.inductance_h <= 0.0 {
            return Err("Inductance must be finite and greater than zero.".into());
        }
        if !self.winding_ohm.is_finite() || self.winding_ohm < 0.0 {
            return Err("Winding resistance must be finite and non-negative.".into());
        }
        Ok(())
    }

    /// XL = 2πfL.
    pub fn reactance(&self, frequency_hz: f64) -> f64 {
        2.0 * PI * frequency_hz * self.inductance_h
    }

    pub fn magnitude(&self, frequency_hz: f64) -> f64 {
        self.reactance(frequency_hz).hypot(self.winding_ohm)
    }

    pub fn phase_deg(&self, frequency_hz: f64) -> f64 {
        self.reactance(frequency_hz)
            .atan2(self.winding_ohm)
            .to_degrees()
    }

    /// Frequency at which XL equals Rw (|Z| = Rw·√2, 45°). `None` for an ideal coil.
    pub fn corner_hz(&self) -> Option<f64> {
        (self.winding_ohm > 0.0).then(|| self.winding_ohm / (2.0 * PI * self.inductance_h))
    }

    /// Frequency at which XL is [`REFERENCE_OHM`].
    pub fn reference_hz(&self) -> f64 {
        REFERENCE_OHM / (2.0 * PI * self.inductance_h)
    }

    pub fn operating_point(&self, frequency_hz: f64) -> Result<InductorOperatingPoint, String> {
        self.validate()?;
        check_frequency(frequency_hz)?;
        let x = self.reactance(frequency_hz);
        let z = self.magnitude(frequency_hz);
        let i = self.voltage_rms / z;
        Ok(InductorOperatingPoint {
            reactance_ohm: x,
            impedance_ohm: z,
            phase_deg: self.phase_deg(frequency_hz),
            current_rms: i,
            real_power_w: i * i * self.winding_ohm,
            reactive_power_var: i * i * x,
            q_factor: (self.winding_ohm > 0.0).then(|| x / self.winding_ohm),
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The default 1 µF and the default 10 mH each have a reactance of 100 Ω at this frequency:
    /// 1 / (2π · 1 µF · 100 Ω) = 100 Ω / (2π · 10 mH).
    const HZ: f64 = 1_591.549_430_918_953_4;

    #[test]
    fn a_capacitor_is_100_ohms_at_the_textbook_frequency() {
        let c = CapacitorInput::default();
        let op = c.operating_point(HZ).unwrap();
        assert!((op.reactance_ohm - 100.0).abs() < 1e-9);
        assert!((op.current_rms - 0.01).abs() < 1e-12);
        assert!((op.reactive_power_var - 0.01).abs() < 1e-12);
        assert_eq!(c.phase_deg(HZ), -90.0);
    }

    #[test]
    fn capacitive_reactance_halves_per_octave_and_tenths_per_decade() {
        let c = CapacitorInput::default();
        assert!((c.reactance(2000.0) / c.reactance(1000.0) - 0.5).abs() < 1e-12);
        assert!((c.reactance(10_000.0) / c.reactance(1000.0) - 0.1).abs() < 1e-12);
    }

    #[test]
    fn an_ideal_inductor_is_pure_reactance() {
        let l = InductorInput {
            winding_ohm: 0.0,
            ..InductorInput::default()
        };
        let op = l.operating_point(HZ).unwrap();
        assert!((op.reactance_ohm - 100.0).abs() < 1e-9);
        assert!((op.impedance_ohm - 100.0).abs() < 1e-9);
        assert!((op.phase_deg - 90.0).abs() < 1e-9);
        assert!(op.q_factor.is_none() && l.corner_hz().is_none());
        assert_eq!(op.real_power_w, 0.0);
    }

    #[test]
    fn inductive_reactance_doubles_per_octave_and_grows_tenfold_per_decade() {
        let l = InductorInput::default();
        assert!((l.reactance(2000.0) / l.reactance(1000.0) - 2.0).abs() < 1e-12);
        assert!((l.reactance(10_000.0) / l.reactance(1000.0) - 10.0).abs() < 1e-12);
    }

    #[test]
    fn winding_resistance_adds_in_quadrature_and_tilts_the_phase() {
        let l = InductorInput {
            winding_ohm: 30.0,
            voltage_rms: 5.0,
            ..InductorInput::default()
        };
        let f = 1000.0;
        let op = l.operating_point(f).unwrap();
        let x = 2.0 * PI * f * l.inductance_h;
        assert!((op.impedance_ohm - x.hypot(30.0)).abs() < 1e-9);
        assert!((op.phase_deg - (x / 30.0).atan().to_degrees()).abs() < 1e-9);
        assert!((op.q_factor.unwrap() - x / 30.0).abs() < 1e-12);
        // P + jQ = V·I*: the powers add up to the apparent power V·I.
        let s = l.voltage_rms * op.current_rms;
        assert!((op.real_power_w.hypot(op.reactive_power_var) - s).abs() < 1e-12);
    }

    #[test]
    fn at_the_corner_xl_equals_rw_and_the_phase_is_45_degrees() {
        let l = InductorInput::default();
        let fc = l.corner_hz().unwrap();
        assert!((l.reactance(fc) - l.winding_ohm).abs() < 1e-9);
        assert!((l.phase_deg(fc) - 45.0).abs() < 1e-9);
        assert!((l.magnitude(fc) - l.winding_ohm * 2f64.sqrt()).abs() < 1e-9);
    }

    #[test]
    fn the_reference_frequency_is_where_x_is_one_kilohm() {
        let c = CapacitorInput::default();
        assert!((c.reactance(c.reference_hz()) - REFERENCE_OHM).abs() < 1e-6);
        let l = InductorInput::default();
        assert!((l.reactance(l.reference_hz()) - REFERENCE_OHM).abs() < 1e-6);
    }

    #[test]
    fn bad_values_are_rejected() {
        let c = CapacitorInput::default();
        assert!(CapacitorInput {
            capacitance_f: 0.0,
            ..c
        }
        .validate()
        .is_err());
        assert!(CapacitorInput {
            voltage_rms: -1.0,
            ..c
        }
        .validate()
        .is_err());
        assert!(c.operating_point(0.0).is_err());
        let l = InductorInput::default();
        assert!(InductorInput {
            inductance_h: -1.0,
            ..l
        }
        .validate()
        .is_err());
        assert!(InductorInput {
            winding_ohm: -1.0,
            ..l
        }
        .validate()
        .is_err());
        assert!(l.operating_point(f64::NAN).is_err());
    }
}
