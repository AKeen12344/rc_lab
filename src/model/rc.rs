//! Pure electrical model for a first-order RC filter. No Iced or plotting dependencies.
use std::{f64::consts::PI, fmt};
use uom::si::{
    capacitance::farad,
    electric_potential::volt,
    electrical_resistance::ohm,
    f64::{Capacitance, ElectricPotential, ElectricalResistance},
};

/// Which element the output is taken across.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum RcOutput {
    /// Series capacitor, output across the shunt resistor.
    HighPass,
    /// Series resistor, output across the shunt capacitor.
    LowPass,
}

impl RcOutput {
    pub const ALL: [RcOutput; 2] = [Self::HighPass, Self::LowPass];

    pub fn subtitle(self) -> &'static str {
        match self {
            Self::HighPass => "1st-order RC high-pass",
            Self::LowPass => "1st-order RC low-pass",
        }
    }
}

impl fmt::Display for RcOutput {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(match self {
            Self::HighPass => "High-pass (across R)",
            Self::LowPass => "Low-pass (across C)",
        })
    }
}

#[derive(Debug, Clone, Copy)]
pub struct FilterInput {
    voltage_rms: ElectricPotential,
    resistance_ohm: ElectricalResistance,
    capacitance_f: Capacitance,
    pub output: RcOutput,
}

#[derive(Debug, Clone, Copy)]
pub struct OperatingPoint {
    pub cutoff_hz: f64,
    pub gain_linear: f64,
    pub gain_db: f64,
    pub phase_deg: f64,
    pub output_voltage_rms: f64,
}

impl Default for FilterInput {
    fn default() -> Self {
        Self::new(1.0, 1_000.0, 100.0e-6, RcOutput::HighPass)
    }
}

impl FilterInput {
    /// Builds an input from base-SI numbers.
    pub fn new(
        voltage_rms: f64,
        resistance_ohm: f64,
        capacitance_f: f64,
        output: RcOutput,
    ) -> Self {
        Self {
            voltage_rms: ElectricPotential::new::<volt>(voltage_rms),
            resistance_ohm: ElectricalResistance::new::<ohm>(resistance_ohm),
            capacitance_f: Capacitance::new::<farad>(capacitance_f),
            output,
        }
    }

    /// Replaces the RMS source voltage, in volts.
    pub fn with_voltage_rms(mut self, voltage_rms: f64) -> Self {
        self.voltage_rms = ElectricPotential::new::<volt>(voltage_rms);
        self
    }

    /// Replaces the output choice.
    pub fn with_output(mut self, output: RcOutput) -> Self {
        self.output = output;
        self
    }

    pub fn voltage_rms(&self) -> f64 {
        self.voltage_rms.get::<volt>()
    }

    pub fn resistance_ohm(&self) -> f64 {
        self.resistance_ohm.get::<ohm>()
    }

    pub fn capacitance_f(&self) -> f64 {
        self.capacitance_f.get::<farad>()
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
        let capacitance = self.capacitance_f();
        if !capacitance.is_finite() || capacitance <= 0.0 {
            return Err("Capacitance must be finite and greater than zero.".into());
        }
        Ok(())
    }

    pub fn cutoff_hz(&self) -> f64 {
        1.0 / (2.0 * PI * self.resistance_ohm() * self.capacitance_f())
    }

    /// ωRC at the given frequency.
    fn x(&self, frequency_hz: f64) -> f64 {
        2.0 * PI * frequency_hz * self.resistance_ohm() * self.capacitance_f()
    }

    /// |H(jw)|. High-pass: ωRC / √(1 + (ωRC)²). Low-pass: 1 / √(1 + (ωRC)²).
    pub fn magnitude(&self, frequency_hz: f64) -> f64 {
        let x = self.x(frequency_hz);
        match self.output {
            RcOutput::HighPass => x / (1.0 + x * x).sqrt(),
            RcOutput::LowPass => 1.0 / (1.0 + x * x).sqrt(),
        }
    }

    /// Phase in degrees. High-pass: 90° − atan(ωRC). Low-pass: −atan(ωRC).
    pub fn phase_deg(&self, frequency_hz: f64) -> f64 {
        let x = self.x(frequency_hz);
        match self.output {
            RcOutput::HighPass => 90.0 - x.atan().to_degrees(),
            RcOutput::LowPass => -x.atan().to_degrees(),
        }
    }

    pub fn operating_point(&self, frequency_hz: f64) -> Result<OperatingPoint, String> {
        self.validate()?;
        if !frequency_hz.is_finite() || frequency_hz <= 0.0 {
            return Err("Frequency must be finite and greater than zero.".into());
        }
        let gain = self.magnitude(frequency_hz);
        Ok(OperatingPoint {
            cutoff_hz: self.cutoff_hz(),
            gain_linear: gain,
            gain_db: 20.0 * gain.max(1e-12).log10(),
            phase_deg: self.phase_deg(frequency_hz),
            output_voltage_rms: self.voltage_rms() * gain,
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn typed_inputs_round_trip_through_accessors() {
        let f = FilterInput::new(2.0, 4700.0, 100e-9, RcOutput::LowPass);
        assert_eq!(f.voltage_rms(), 2.0);
        assert_eq!(f.resistance_ohm(), 4700.0);
        assert_eq!(f.capacitance_f(), 100e-9);
    }

    #[test]
    fn cutoff_is_minus_three_db_and_45_degrees() {
        let f = FilterInput::default();
        let op = f.operating_point(f.cutoff_hz()).unwrap();
        assert!((op.gain_db + 3.0103).abs() < 0.01);
        assert!((op.phase_deg - 45.0).abs() < 1e-9);
    }

    #[test]
    fn response_increases_with_frequency() {
        let f = FilterInput::default();
        assert!(f.magnitude(1000.0) > f.magnitude(10.0));
    }

    #[test]
    fn low_pass_is_minus_three_db_and_minus_45_degrees_at_cutoff() {
        let f = FilterInput {
            output: RcOutput::LowPass,
            ..FilterInput::default()
        };
        let op = f.operating_point(f.cutoff_hz()).unwrap();
        assert!((op.gain_db + 3.0103).abs() < 0.01);
        assert!((op.phase_deg + 45.0).abs() < 1e-9);
    }

    #[test]
    fn low_pass_passes_dc_and_rolls_off() {
        let f = FilterInput {
            output: RcOutput::LowPass,
            ..FilterInput::default()
        };
        assert!((f.magnitude(1e-3) - 1.0).abs() < 1e-6);
        assert!(f.magnitude(1e5) < 0.01);
        assert!(f.phase_deg(1e5) < -85.0);
    }

    #[test]
    fn high_and_low_pass_are_power_complementary() {
        // |H_hp|² + |H_lp|² = 1 at every frequency.
        let hp = FilterInput::default();
        let lp = FilterInput {
            output: RcOutput::LowPass,
            ..hp
        };
        for f in [1.0, 10.0, 1.6, 100.0, 1e4] {
            let s = hp.magnitude(f).powi(2) + lp.magnitude(f).powi(2);
            assert!((s - 1.0).abs() < 1e-12);
        }
    }
}
