//! Pure electrical model for a first-order RL filter with an inductor that has winding
//! (DC) resistance. No Iced or plotting dependencies.
//!
//! The real inductor is modeled as an ideal inductor L in series with its winding
//! resistance Rw. Let Rt = R + Rw and X = ωL.
//!
//! * Low-pass: series inductor, output across the shunt resistor R.
//!   H = R / (Rt + jX)           DC gain R/Rt, pole at Rt / 2πL.
//! * High-pass: series resistor, output across the shunt inductor (with its Rw).
//!   H = (Rw + jX) / (Rt + jX)   zero at Rw / 2πL, pole at Rt / 2πL.
//!   With Rw = 0 this is the ideal jωL / (R + jωL) and the zero is at DC.
use std::{f64::consts::PI, fmt};
use uom::si::{
    electric_potential::volt,
    electrical_resistance::ohm,
    f64::{ElectricPotential, ElectricalResistance, Inductance},
    inductance::henry,
};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum RlOutput {
    LowPass,
    HighPass,
}

impl RlOutput {
    pub const ALL: [RlOutput; 2] = [Self::LowPass, Self::HighPass];

    pub fn subtitle(self) -> &'static str {
        match self {
            Self::LowPass => "1st-order RL low-pass",
            Self::HighPass => "1st-order RL high-pass",
        }
    }
}

impl fmt::Display for RlOutput {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(match self {
            Self::LowPass => "Low-pass (across R)",
            Self::HighPass => "High-pass (across L)",
        })
    }
}

#[derive(Debug, Clone, Copy)]
pub struct RlInput {
    voltage_rms: ElectricPotential,
    resistance_ohm: ElectricalResistance,
    inductance_h: Inductance,
    /// Winding (DC) resistance of the inductor, in series with it.
    winding_ohm: ElectricalResistance,
    pub output: RlOutput,
}

#[derive(Debug, Clone, Copy)]
pub struct RlOperatingPoint {
    /// Pole frequency (Rw + R) / 2πL. With Rw = 0 this is the ordinary cutoff.
    pub pole_hz: f64,
    /// Zero frequency Rw / 2πL. Only present for the high-pass with Rw > 0.
    pub zero_hz: Option<f64>,
    /// Gain at DC in dB, or `None` when it is exactly zero (ideal high-pass).
    pub dc_gain_db: Option<f64>,
    pub gain_db: f64,
    pub phase_deg: f64,
    pub output_voltage_rms: f64,
}

/// A realistic winding (DC) resistance for the default 10 mH inductor. Real inductors are never
/// ideal, so the calculator starts with one that has some.
pub const DEFAULT_WINDING_OHM: f64 = 5.0;

impl Default for RlInput {
    fn default() -> Self {
        Self::new(1.0, 100.0, 10.0e-3, DEFAULT_WINDING_OHM, RlOutput::LowPass)
    }
}

impl RlInput {
    /// Builds an input from base-SI numbers.
    pub fn new(
        voltage_rms: f64,
        resistance_ohm: f64,
        inductance_h: f64,
        winding_ohm: f64,
        output: RlOutput,
    ) -> Self {
        Self {
            voltage_rms: ElectricPotential::new::<volt>(voltage_rms),
            resistance_ohm: ElectricalResistance::new::<ohm>(resistance_ohm),
            inductance_h: Inductance::new::<henry>(inductance_h),
            winding_ohm: ElectricalResistance::new::<ohm>(winding_ohm),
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

    pub fn with_output(mut self, output: RlOutput) -> Self {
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

    pub fn validate(&self) -> Result<(), String> {
        let voltage = self.voltage_rms();
        if !voltage.is_finite() || voltage < 0.0 {
            return Err("Voltage must be finite and non-negative.".into());
        }
        let resistance = self.resistance_ohm();
        if !resistance.is_finite() || resistance <= 0.0 {
            return Err("Resistance must be finite and greater than zero.".into());
        }
        let inductance = self.inductance_h();
        if !inductance.is_finite() || inductance <= 0.0 {
            return Err("Inductance must be finite and greater than zero.".into());
        }
        let winding = self.winding_ohm();
        if !winding.is_finite() || winding < 0.0 {
            return Err("Winding resistance must be finite and non-negative.".into());
        }
        Ok(())
    }

    /// R + Rw.
    pub fn total_resistance(&self) -> f64 {
        self.resistance_ohm() + self.winding_ohm()
    }

    pub fn pole_hz(&self) -> f64 {
        self.total_resistance() / (2.0 * PI * self.inductance_h())
    }

    /// Only the high-pass has a finite zero, and only when Rw > 0.
    pub fn zero_hz(&self) -> Option<f64> {
        (self.output == RlOutput::HighPass && self.winding_ohm() > 0.0)
            .then(|| self.winding_ohm() / (2.0 * PI * self.inductance_h()))
    }

    /// |H| at DC.
    pub fn dc_gain(&self) -> f64 {
        match self.output {
            RlOutput::LowPass => self.resistance_ohm() / self.total_resistance(),
            RlOutput::HighPass => self.winding_ohm() / self.total_resistance(),
        }
    }

    pub fn dc_gain_db(&self) -> Option<f64> {
        let g = self.dc_gain();
        (g > 1e-12).then(|| 20.0 * g.log10())
    }

    /// H(jw) as (real, imaginary).
    pub fn transfer(&self, frequency_hz: f64) -> (f64, f64) {
        let x = 2.0 * PI * frequency_hz * self.inductance_h();
        let rt = self.total_resistance();
        let d = rt * rt + x * x;
        match self.output {
            // R / (Rt + jX) = R (Rt - jX) / d
            RlOutput::LowPass => (
                self.resistance_ohm() * rt / d,
                -self.resistance_ohm() * x / d,
            ),
            // (Rw + jX) / (Rt + jX) = [(Rw Rt + X²) + j X (Rt - Rw)] / d
            RlOutput::HighPass => (
                (self.winding_ohm() * rt + x * x) / d,
                x * self.resistance_ohm() / d,
            ),
        }
    }

    pub fn magnitude(&self, frequency_hz: f64) -> f64 {
        let (re, im) = self.transfer(frequency_hz);
        re.hypot(im)
    }

    pub fn phase_deg(&self, frequency_hz: f64) -> f64 {
        let (re, im) = self.transfer(frequency_hz);
        im.atan2(re).to_degrees()
    }

    pub fn operating_point(&self, frequency_hz: f64) -> Result<RlOperatingPoint, String> {
        self.validate()?;
        if !frequency_hz.is_finite() || frequency_hz <= 0.0 {
            return Err("Frequency must be finite and greater than zero.".into());
        }
        let gain = self.magnitude(frequency_hz);
        Ok(RlOperatingPoint {
            pole_hz: self.pole_hz(),
            zero_hz: self.zero_hz(),
            dc_gain_db: self.dc_gain_db(),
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
    fn ideal() -> RlInput {
        RlInput::default().with_winding_ohm(0.0)
    }

    fn hp() -> RlInput {
        ideal().with_output(RlOutput::HighPass)
    }

    #[test]
    fn the_default_inductor_has_some_winding_resistance() {
        assert!(RlInput::default().winding_ohm() > 0.0);
        assert!(RlInput::default().validate().is_ok());
    }

    #[test]
    fn ideal_low_pass_is_minus_three_db_at_cutoff() {
        let f = ideal();
        let op = f.operating_point(f.pole_hz()).unwrap();
        assert!((op.gain_db + 3.0103).abs() < 0.01);
        assert!((op.phase_deg + 45.0).abs() < 1e-6);
    }

    #[test]
    fn ideal_high_pass_is_minus_three_db_at_cutoff() {
        let f = hp();
        let op = f.operating_point(f.pole_hz()).unwrap();
        assert!((op.gain_db + 3.0103).abs() < 0.01);
        assert!((op.phase_deg - 45.0).abs() < 1e-6);
        assert!(f.zero_hz().is_none());
        assert!(f.dc_gain_db().is_none());
    }

    #[test]
    fn winding_resistance_lowers_low_pass_dc_gain() {
        let f = RlInput::default().with_winding_ohm(25.0);
        // R / (R + Rw) = 100 / 125
        assert!((f.magnitude(1e-3) - 0.8).abs() < 1e-6);
        assert!((f.dc_gain_db().unwrap() - 20.0 * 0.8f64.log10()).abs() < 1e-9);
        // The pole moves up with the extra series resistance.
        assert!((f.pole_hz() - 125.0 / (2.0 * PI * 10.0e-3)).abs() < 1e-9);
    }

    #[test]
    fn winding_resistance_gives_high_pass_a_floor_and_a_zero() {
        let f = hp().with_winding_ohm(10.0);
        // Rw / (R + Rw) = 10 / 110
        assert!((f.magnitude(1e-3) - 10.0 / 110.0).abs() < 1e-6);
        let fz = f.zero_hz().unwrap();
        assert!((fz - 10.0 / (2.0 * PI * 10.0e-3)).abs() < 1e-9);
        assert!(fz < f.pole_hz());
        // High frequencies still pass.
        assert!((f.magnitude(1e7) - 1.0).abs() < 1e-3);
        // The phase starts at 0° (resistive), peaks, and returns toward 0°.
        assert!(f.phase_deg(1e-3).abs() < 1e-3);
        assert!(f.phase_deg((fz * f.pole_hz()).sqrt()) > 30.0);
        assert!(f.phase_deg(1e7) < 1.0);
    }

    #[test]
    fn zero_winding_matches_the_ideal_formulas() {
        let f = hp();
        let x = 2.0 * PI * 500.0 * f.inductance_h() / f.resistance_ohm();
        assert!((f.magnitude(500.0) - x / (1.0 + x * x).sqrt()).abs() < 1e-12);
        assert!((f.phase_deg(500.0) - (90.0 - x.atan().to_degrees())).abs() < 1e-9);
    }

    #[test]
    fn negative_winding_is_rejected() {
        let f = RlInput::default().with_winding_ohm(-1.0);
        assert!(f.validate().is_err());
    }
}
