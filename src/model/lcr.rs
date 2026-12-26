//! Pure electrical model for a series LCR network with a real (lossy) inductor.
//! No Iced or plotting dependencies.
//!
//! The inductor is an ideal L in series with its winding resistance Rw, so the loop
//! resistance is Rt = R + Rw. Outputs taken "across L" include Rw, because that is what a
//! real inductor's terminals present.
use std::{f64::consts::PI, fmt};
use uom::si::{
    capacitance::farad,
    electric_potential::volt,
    electrical_resistance::ohm,
    f64::{Capacitance, ElectricPotential, ElectricalResistance, Inductance},
    inductance::henry,
};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum LcrOutput {
    BandPass,
    LowPass,
    HighPass,
    BandStop,
}

impl LcrOutput {
    pub const ALL: [LcrOutput; 4] = [
        Self::BandPass,
        Self::LowPass,
        Self::HighPass,
        Self::BandStop,
    ];

    pub fn tap_description(self) -> &'static str {
        match self {
            Self::BandPass => "across R",
            Self::LowPass => "across C",
            Self::HighPass => "across L",
            Self::BandStop => "across L + C",
        }
    }
}

impl fmt::Display for LcrOutput {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(match self {
            Self::BandPass => "Band-pass (across R)",
            Self::LowPass => "Low-pass (across C)",
            Self::HighPass => "High-pass (across L)",
            Self::BandStop => "Band-stop (across L + C)",
        })
    }
}

#[derive(Debug, Clone, Copy)]
pub struct LcrInput {
    voltage_rms: ElectricPotential,
    resistance_ohm: ElectricalResistance,
    inductance_h: Inductance,
    /// Winding (DC) resistance of the inductor, in series with it.
    winding_ohm: ElectricalResistance,
    capacitance_f: Capacitance,
    pub output: LcrOutput,
}

#[derive(Debug, Clone, Copy)]
pub struct LcrOperatingPoint {
    pub resonant_hz: f64,
    pub q_factor: f64,
    pub bandwidth_hz: f64,
    pub gain_db: f64,
    pub phase_deg: f64,
    pub output_voltage_rms: f64,
}

/// A realistic winding (DC) resistance for the default 10 mH inductor. Real inductors are never
/// ideal, so the calculator starts with one that has some.
pub const DEFAULT_WINDING_OHM: f64 = 2.0;

impl Default for LcrInput {
    fn default() -> Self {
        Self::new(
            1.0,
            10.0,
            10.0e-3,
            DEFAULT_WINDING_OHM,
            10.0e-6,
            LcrOutput::BandPass,
        )
    }
}

impl LcrInput {
    /// Builds an input from base-SI numbers.
    pub fn new(
        voltage_rms: f64,
        resistance_ohm: f64,
        inductance_h: f64,
        winding_ohm: f64,
        capacitance_f: f64,
        output: LcrOutput,
    ) -> Self {
        Self {
            voltage_rms: ElectricPotential::new::<volt>(voltage_rms),
            resistance_ohm: ElectricalResistance::new::<ohm>(resistance_ohm),
            inductance_h: Inductance::new::<henry>(inductance_h),
            winding_ohm: ElectricalResistance::new::<ohm>(winding_ohm),
            capacitance_f: Capacitance::new::<farad>(capacitance_f),
            output,
        }
    }

    pub fn with_voltage_rms(mut self, voltage_rms: f64) -> Self {
        self.voltage_rms = ElectricPotential::new::<volt>(voltage_rms);
        self
    }

    pub fn with_resistance_ohm(mut self, resistance_ohm: f64) -> Self {
        self.resistance_ohm = ElectricalResistance::new::<ohm>(resistance_ohm);
        self
    }

    pub fn with_inductance_h(mut self, inductance_h: f64) -> Self {
        self.inductance_h = Inductance::new::<henry>(inductance_h);
        self
    }

    pub fn with_winding_ohm(mut self, winding_ohm: f64) -> Self {
        self.winding_ohm = ElectricalResistance::new::<ohm>(winding_ohm);
        self
    }

    pub fn with_capacitance_f(mut self, capacitance_f: f64) -> Self {
        self.capacitance_f = Capacitance::new::<farad>(capacitance_f);
        self
    }

    pub fn with_output(mut self, output: LcrOutput) -> Self {
        self.output = output;
        self
    }

    pub fn voltage_rms(&self) -> f64 {
        self.voltage_rms.get::<volt>()
    }

    pub fn resistance_ohm(&self) -> f64 {
        self.resistance_ohm.get::<ohm>()
    }

    pub fn inductance_h(&self) -> f64 {
        self.inductance_h.get::<henry>()
    }

    pub fn winding_ohm(&self) -> f64 {
        self.winding_ohm.get::<ohm>()
    }

    pub fn capacitance_f(&self) -> f64 {
        self.capacitance_f.get::<farad>()
    }

    pub fn validate(&self) -> Result<(), String> {
        if !self.voltage_rms().is_finite() || self.voltage_rms() < 0.0 {
            return Err("Voltage must be finite and non-negative.".into());
        }
        if !self.resistance_ohm().is_finite() || self.resistance_ohm() <= 0.0 {
            return Err("Resistance must be finite and greater than zero.".into());
        }
        if !self.inductance_h().is_finite() || self.inductance_h() <= 0.0 {
            return Err("Inductance must be finite and greater than zero.".into());
        }
        if !self.winding_ohm().is_finite() || self.winding_ohm() < 0.0 {
            return Err("Winding resistance must be finite and non-negative.".into());
        }
        if !self.capacitance_f().is_finite() || self.capacitance_f() <= 0.0 {
            return Err("Capacitance must be finite and greater than zero.".into());
        }
        Ok(())
    }

    /// Total loop resistance R + Rw.
    pub fn total_resistance(&self) -> f64 {
        self.resistance_ohm() + self.winding_ohm()
    }

    pub fn resonant_hz(&self) -> f64 {
        1.0 / (2.0 * PI * (self.inductance_h() * self.capacitance_f()).sqrt())
    }

    pub fn q_factor(&self) -> f64 {
        (self.inductance_h() / self.capacitance_f()).sqrt() / self.total_resistance()
    }

    pub fn bandwidth_hz(&self) -> f64 {
        self.total_resistance() / (2.0 * PI * self.inductance_h())
    }

    /// H(jw) = Vout / Vin as (real, imaginary). Loop impedance is Z = Rt + jX.
    pub fn transfer(&self, frequency_hz: f64) -> (f64, f64) {
        let w = 2.0 * PI * frequency_hz;
        let rt = self.total_resistance();
        let xl = w * self.inductance_h();
        let xc = 1.0 / (w * self.capacitance_f());
        let x = xl - xc;
        // Numerator = impedance of the element(s) the output is taken across.
        let (nr, ni) = match self.output {
            LcrOutput::BandPass => (self.resistance_ohm(), 0.0),
            LcrOutput::LowPass => (0.0, -xc),
            LcrOutput::HighPass => (self.winding_ohm(), xl),
            LcrOutput::BandStop => (self.winding_ohm(), x),
        };
        // (nr + j ni) / (rt + j x)
        let d = rt * rt + x * x;
        ((nr * rt + ni * x) / d, (ni * rt - nr * x) / d)
    }

    pub fn magnitude(&self, frequency_hz: f64) -> f64 {
        let (re, im) = self.transfer(frequency_hz);
        re.hypot(im)
    }

    pub fn phase_deg(&self, frequency_hz: f64) -> f64 {
        let (re, im) = self.transfer(frequency_hz);
        im.atan2(re).to_degrees()
    }

    pub fn operating_point(&self, frequency_hz: f64) -> Result<LcrOperatingPoint, String> {
        self.validate()?;
        if !frequency_hz.is_finite() || frequency_hz <= 0.0 {
            return Err("Frequency must be finite and greater than zero.".into());
        }
        let gain = self.magnitude(frequency_hz);
        Ok(LcrOperatingPoint {
            resonant_hz: self.resonant_hz(),
            q_factor: self.q_factor(),
            bandwidth_hz: self.bandwidth_hz(),
            gain_db: 20.0 * gain.max(1e-12).log10(),
            phase_deg: self.phase_deg(frequency_hz),
            output_voltage_rms: self.voltage_rms() * gain,
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The textbook inductor: no winding resistance.
    fn ideal() -> LcrInput {
        LcrInput::default().with_winding_ohm(0.0)
    }

    #[test]
    fn the_default_inductor_has_some_winding_resistance() {
        assert!(LcrInput::default().winding_ohm() > 0.0);
        assert!(LcrInput::default().validate().is_ok());
    }

    #[test]
    fn band_pass_is_unity_at_resonance() {
        let f = ideal();
        assert!((f.magnitude(f.resonant_hz()) - 1.0).abs() < 1e-9);
        assert!(f.phase_deg(f.resonant_hz()).abs() < 1e-6);
    }

    #[test]
    fn low_pass_gain_equals_q_at_resonance() {
        let f = LcrInput::default().with_output(LcrOutput::LowPass);
        assert!((f.magnitude(f.resonant_hz()) - f.q_factor()).abs() < 1e-9);
    }

    #[test]
    fn band_stop_nulls_at_resonance() {
        let f = ideal().with_output(LcrOutput::BandStop);
        assert!(f.magnitude(f.resonant_hz()) < 1e-6);
    }

    #[test]
    fn winding_resistance_lowers_q_and_widens_bandwidth() {
        let ideal = ideal();
        let lossy = ideal.with_winding_ohm(10.0);
        assert!((lossy.q_factor() - ideal.q_factor() / 2.0).abs() < 1e-9);
        assert!((lossy.bandwidth_hz() - 2.0 * ideal.bandwidth_hz()).abs() < 1e-9);
        // Resonant frequency does not depend on resistance.
        assert!((lossy.resonant_hz() - ideal.resonant_hz()).abs() < 1e-12);
    }

    #[test]
    fn band_pass_peak_drops_to_r_over_r_plus_rw() {
        let f = LcrInput::default().with_winding_ohm(10.0);
        assert!((f.magnitude(f.resonant_hz()) - 0.5).abs() < 1e-9);
    }

    #[test]
    fn band_stop_notch_depth_is_set_by_winding_resistance() {
        let f = LcrInput::default()
            .with_winding_ohm(2.0)
            .with_output(LcrOutput::BandStop);
        // At resonance only Rw is left across L + C: Rw / (R + Rw).
        assert!((f.magnitude(f.resonant_hz()) - 2.0 / 12.0).abs() < 1e-9);
    }

    #[test]
    fn high_pass_includes_winding_resistance_at_dc() {
        let f = LcrInput::default()
            .with_winding_ohm(5.0)
            .with_output(LcrOutput::HighPass);
        // At very low frequency the capacitor blocks everything, so the gain is tiny.
        assert!(f.magnitude(1e-3) < 1e-3);
        // Far above resonance the whole inductor (L + Rw) carries the voltage.
        assert!((f.magnitude(1e7) - 1.0).abs() < 1e-3);
    }
}
