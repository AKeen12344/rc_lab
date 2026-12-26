//! Pure electrical model for the reactance of a capacitor and of an inductor. No Iced or
//! plotting dependencies.
//!
//! * Capacitor: Xc = 1 / 2πfC. A real capacitor also has equivalent series resistance
//!   (ESR) in series, so Z = ESR - jXc, |Z| = sqrt(ESR² + Xc²) and the current leads the
//!   voltage by atan(Xc / ESR). With ESR = 0 this is the ideal capacitor: Z = -jXc and
//!   the lead is exactly 90°.
//! * Inductor: XL = 2πfL. A real coil also has winding (DC) resistance Rw in series, so
//!   Z = Rw + jXL, |Z| = sqrt(Rw² + XL²) and the voltage leads the current by atan(XL / Rw).
//!   With Rw = 0 this is the ideal coil: Z = jXL and the lead is exactly 90°.
//! * Series R-L-C: Z = R + j(XL - Xc), inductive above resonance and capacitive below
//!   it, purely resistive (|Z| = R) at resonance.
use super::rl::DEFAULT_WINDING_OHM;
use std::f64::consts::PI;
use uom::si::{
    capacitance::farad,
    electric_potential::volt,
    electrical_resistance::ohm,
    f64::{Capacitance, ElectricPotential, ElectricalResistance, Inductance},
    inductance::henry,
};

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
    voltage_rms: ElectricPotential,
    capacitance_f: Capacitance,
    /// Equivalent series resistance (ESR), in series with the capacitance.
    esr_ohm: ElectricalResistance,
}

#[derive(Debug, Clone, Copy)]
pub struct CapacitorOperatingPoint {
    /// Xc, a magnitude in ohms.
    pub reactance_ohm: f64,
    /// |Z| = sqrt(ESR² + Xc²).
    pub impedance_ohm: f64,
    /// Angle of Z: how far the current leads the voltage (negative, like Z's angle).
    pub phase_deg: f64,
    pub current_rms: f64,
    /// P = I² ESR, in watts.
    pub real_power_w: f64,
    /// Q = I² Xc, in var.
    pub reactive_power_var: f64,
    /// Xc / ESR, or `None` for an ideal capacitor.
    pub q_factor: Option<f64>,
}

impl Default for CapacitorInput {
    fn default() -> Self {
        Self::new(1.0, 1.0e-6, 0.0)
    }
}

impl CapacitorInput {
    /// Builds an input from base-SI numbers.
    pub fn new(voltage_rms: f64, capacitance_f: f64, esr_ohm: f64) -> Self {
        Self {
            voltage_rms: ElectricPotential::new::<volt>(voltage_rms),
            capacitance_f: Capacitance::new::<farad>(capacitance_f),
            esr_ohm: ElectricalResistance::new::<ohm>(esr_ohm),
        }
    }

    pub fn with_voltage_rms(mut self, voltage_rms: f64) -> Self {
        self.voltage_rms = ElectricPotential::new::<volt>(voltage_rms);
        self
    }

    pub fn with_capacitance_f(mut self, capacitance_f: f64) -> Self {
        self.capacitance_f = Capacitance::new::<farad>(capacitance_f);
        self
    }

    pub fn with_esr_ohm(mut self, esr_ohm: f64) -> Self {
        self.esr_ohm = ElectricalResistance::new::<ohm>(esr_ohm);
        self
    }

    pub fn voltage_rms(&self) -> f64 {
        self.voltage_rms.get::<volt>()
    }

    pub fn capacitance_f(&self) -> f64 {
        self.capacitance_f.get::<farad>()
    }

    pub fn esr_ohm(&self) -> f64 {
        self.esr_ohm.get::<ohm>()
    }

    pub fn validate(&self) -> Result<(), String> {
        check_voltage(self.voltage_rms())?;
        if !self.capacitance_f().is_finite() || self.capacitance_f() <= 0.0 {
            return Err("Capacitance must be finite and greater than zero.".into());
        }
        if !self.esr_ohm().is_finite() || self.esr_ohm() < 0.0 {
            return Err("ESR must be finite and non-negative.".into());
        }
        Ok(())
    }

    /// Xc = 1 / 2πfC.
    pub fn reactance(&self, frequency_hz: f64) -> f64 {
        1.0 / (2.0 * PI * frequency_hz * self.capacitance_f())
    }

    /// |Z| = sqrt(ESR² + Xc²).
    pub fn magnitude(&self, frequency_hz: f64) -> f64 {
        self.reactance(frequency_hz).hypot(self.esr_ohm())
    }

    /// The angle of Z = ESR - jXc: negative, approaching -90° for an ideal capacitor
    /// and 0° as ESR dominates.
    pub fn phase_deg(&self, frequency_hz: f64) -> f64 {
        (-self.reactance(frequency_hz))
            .atan2(self.esr_ohm())
            .to_degrees()
    }

    /// Frequency at which Xc equals ESR (|Z| = ESR·√2, 45°). `None` for an ideal
    /// capacitor.
    pub fn corner_hz(&self) -> Option<f64> {
        (self.esr_ohm() > 0.0).then(|| 1.0 / (2.0 * PI * self.capacitance_f() * self.esr_ohm()))
    }

    /// Frequency at which Xc is [`REFERENCE_OHM`].
    pub fn reference_hz(&self) -> f64 {
        1.0 / (2.0 * PI * self.capacitance_f() * REFERENCE_OHM)
    }

    pub fn operating_point(&self, frequency_hz: f64) -> Result<CapacitorOperatingPoint, String> {
        self.validate()?;
        check_frequency(frequency_hz)?;
        let x = self.reactance(frequency_hz);
        let z = self.magnitude(frequency_hz);
        let i = self.voltage_rms() / z;
        Ok(CapacitorOperatingPoint {
            reactance_ohm: x,
            impedance_ohm: z,
            phase_deg: self.phase_deg(frequency_hz),
            current_rms: i,
            real_power_w: i * i * self.esr_ohm(),
            reactive_power_var: i * i * x,
            q_factor: (self.esr_ohm() > 0.0).then(|| x / self.esr_ohm()),
        })
    }
}

// ---------------------------------------------------------------------------
// Inductor
// ---------------------------------------------------------------------------

#[derive(Debug, Clone, Copy)]
pub struct InductorInput {
    voltage_rms: ElectricPotential,
    inductance_h: Inductance,
    /// Winding (DC) resistance, in series with the inductance.
    winding_ohm: ElectricalResistance,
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
        Self::new(1.0, 10.0e-3, DEFAULT_WINDING_OHM)
    }
}

impl InductorInput {
    /// Builds an input from base-SI numbers.
    pub fn new(voltage_rms: f64, inductance_h: f64, winding_ohm: f64) -> Self {
        Self {
            voltage_rms: ElectricPotential::new::<volt>(voltage_rms),
            inductance_h: Inductance::new::<henry>(inductance_h),
            winding_ohm: ElectricalResistance::new::<ohm>(winding_ohm),
        }
    }

    pub fn with_voltage_rms(mut self, voltage_rms: f64) -> Self {
        self.voltage_rms = ElectricPotential::new::<volt>(voltage_rms);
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

    pub fn voltage_rms(&self) -> f64 {
        self.voltage_rms.get::<volt>()
    }

    pub fn inductance_h(&self) -> f64 {
        self.inductance_h.get::<henry>()
    }

    pub fn winding_ohm(&self) -> f64 {
        self.winding_ohm.get::<ohm>()
    }

    pub fn validate(&self) -> Result<(), String> {
        check_voltage(self.voltage_rms())?;
        if !self.inductance_h().is_finite() || self.inductance_h() <= 0.0 {
            return Err("Inductance must be finite and greater than zero.".into());
        }
        if !self.winding_ohm().is_finite() || self.winding_ohm() < 0.0 {
            return Err("Winding resistance must be finite and non-negative.".into());
        }
        Ok(())
    }

    /// XL = 2πfL.
    pub fn reactance(&self, frequency_hz: f64) -> f64 {
        2.0 * PI * frequency_hz * self.inductance_h()
    }

    pub fn magnitude(&self, frequency_hz: f64) -> f64 {
        self.reactance(frequency_hz).hypot(self.winding_ohm())
    }

    pub fn phase_deg(&self, frequency_hz: f64) -> f64 {
        self.reactance(frequency_hz)
            .atan2(self.winding_ohm())
            .to_degrees()
    }

    /// Frequency at which XL equals Rw (|Z| = Rw·√2, 45°). `None` for an ideal coil.
    pub fn corner_hz(&self) -> Option<f64> {
        (self.winding_ohm() > 0.0).then(|| self.winding_ohm() / (2.0 * PI * self.inductance_h()))
    }

    /// Frequency at which XL is [`REFERENCE_OHM`].
    pub fn reference_hz(&self) -> f64 {
        REFERENCE_OHM / (2.0 * PI * self.inductance_h())
    }

    pub fn operating_point(&self, frequency_hz: f64) -> Result<InductorOperatingPoint, String> {
        self.validate()?;
        check_frequency(frequency_hz)?;
        let x = self.reactance(frequency_hz);
        let z = self.magnitude(frequency_hz);
        let i = self.voltage_rms() / z;
        Ok(InductorOperatingPoint {
            reactance_ohm: x,
            impedance_ohm: z,
            phase_deg: self.phase_deg(frequency_hz),
            current_rms: i,
            real_power_w: i * i * self.winding_ohm(),
            reactive_power_var: i * i * x,
            q_factor: (self.winding_ohm() > 0.0).then(|| x / self.winding_ohm()),
        })
    }
}

// ---------------------------------------------------------------------------
// Series R-L-C (XLCR)
// ---------------------------------------------------------------------------

/// A resistor, an inductor and a capacitor in series across the source: the Xc and
/// Xl pages combined into one loop. No Iced or plotting dependencies.
///
/// Z = R + j(XL - Xc), so the loop is inductive above resonance (X > 0, voltage
/// leads) and capacitive below it (X < 0, current leads). At resonance XL = Xc, the
/// reactances cancel, and |Z| is exactly R.
#[derive(Debug, Clone, Copy)]
pub struct XlcrInput {
    voltage_rms: ElectricPotential,
    resistance_ohm: ElectricalResistance,
    inductance_h: Inductance,
    capacitance_f: Capacitance,
}

#[derive(Debug, Clone, Copy)]
pub struct XlcrOperatingPoint {
    /// XL = 2πfL, a magnitude in ohms.
    pub xl_ohm: f64,
    /// Xc = 1 / 2πfC, a magnitude in ohms.
    pub xc_ohm: f64,
    /// The net reactance XL - Xc, signed: positive is inductive.
    pub reactance_ohm: f64,
    /// |Z| = sqrt(R² + X²).
    pub impedance_ohm: f64,
    /// Angle of Z: positive means the voltage leads the current.
    pub phase_deg: f64,
    pub current_rms: f64,
    /// P = I² R, in watts.
    pub real_power_w: f64,
    /// Q = I² X, in var, signed like X.
    pub reactive_power_var: f64,
    /// The resonance reactance (XL = Xc there) over R, or `None` for R = 0.
    pub q_factor: Option<f64>,
}

impl Default for XlcrInput {
    fn default() -> Self {
        Self::new(1.0, 10.0, 10.0e-3, 1.0e-6)
    }
}

impl XlcrInput {
    /// Builds an input from base-SI numbers.
    pub fn new(
        voltage_rms: f64,
        resistance_ohm: f64,
        inductance_h: f64,
        capacitance_f: f64,
    ) -> Self {
        Self {
            voltage_rms: ElectricPotential::new::<volt>(voltage_rms),
            resistance_ohm: ElectricalResistance::new::<ohm>(resistance_ohm),
            inductance_h: Inductance::new::<henry>(inductance_h),
            capacitance_f: Capacitance::new::<farad>(capacitance_f),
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

    pub fn with_capacitance_f(mut self, capacitance_f: f64) -> Self {
        self.capacitance_f = Capacitance::new::<farad>(capacitance_f);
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

    pub fn capacitance_f(&self) -> f64 {
        self.capacitance_f.get::<farad>()
    }

    pub fn validate(&self) -> Result<(), String> {
        check_voltage(self.voltage_rms())?;
        if !self.resistance_ohm().is_finite() || self.resistance_ohm() < 0.0 {
            return Err("Resistance must be finite and non-negative.".into());
        }
        if !self.inductance_h().is_finite() || self.inductance_h() <= 0.0 {
            return Err("Inductance must be finite and greater than zero.".into());
        }
        if !self.capacitance_f().is_finite() || self.capacitance_f() <= 0.0 {
            return Err("Capacitance must be finite and greater than zero.".into());
        }
        Ok(())
    }

    /// XL = 2πfL, a magnitude.
    pub fn xl(&self, frequency_hz: f64) -> f64 {
        2.0 * PI * frequency_hz * self.inductance_h()
    }

    /// Xc = 1 / 2πfC, a magnitude.
    pub fn xc(&self, frequency_hz: f64) -> f64 {
        1.0 / (2.0 * PI * frequency_hz * self.capacitance_f())
    }

    /// The net reactance XL - Xc, signed.
    pub fn reactance(&self, frequency_hz: f64) -> f64 {
        self.xl(frequency_hz) - self.xc(frequency_hz)
    }

    /// |Z| = sqrt(R² + X²).
    pub fn magnitude(&self, frequency_hz: f64) -> f64 {
        self.reactance(frequency_hz).hypot(self.resistance_ohm())
    }

    /// The angle of Z: positive above resonance (inductive), negative below.
    pub fn phase_deg(&self, frequency_hz: f64) -> f64 {
        self.reactance(frequency_hz)
            .atan2(self.resistance_ohm())
            .to_degrees()
    }

    /// Frequency at which XL = Xc and |Z| = R.
    pub fn resonant_hz(&self) -> f64 {
        1.0 / (2.0 * PI * (self.inductance_h() * self.capacitance_f()).sqrt())
    }

    /// Frequencies at which |X| = R and the phasor sits at 45°: below resonance on
    /// the capacitive side, above it on the inductive side. Empty for R = 0, whose
    /// locus never leaves the imaginary axis.
    pub fn corner_hz(&self) -> Vec<f64> {
        if self.resistance_ohm() <= 0.0 {
            return Vec::new();
        }
        // XL - Xc = ±R, with ω = 2πf: ω² ∓ (R/L)·ω - 1/(LC) = 0, whose positive
        // roots share one discriminant.
        let rl = self.resistance_ohm() / self.inductance_h();
        let root = (rl * rl + 4.0 / (self.inductance_h() * self.capacitance_f())).sqrt();
        let above = (root + rl) / 2.0;
        let below = (root - rl) / 2.0;
        vec![below / (2.0 * PI), above / (2.0 * PI)]
    }

    pub fn operating_point(&self, frequency_hz: f64) -> Result<XlcrOperatingPoint, String> {
        self.validate()?;
        check_frequency(frequency_hz)?;
        let xl = self.xl(frequency_hz);
        let xc = self.xc(frequency_hz);
        let x = xl - xc;
        let z = self.magnitude(frequency_hz);
        let i = self.voltage_rms() / z;
        Ok(XlcrOperatingPoint {
            xl_ohm: xl,
            xc_ohm: xc,
            reactance_ohm: x,
            impedance_ohm: z,
            phase_deg: self.phase_deg(frequency_hz),
            current_rms: i,
            real_power_w: i * i * self.resistance_ohm(),
            reactive_power_var: i * i * x,
            q_factor: (self.resistance_ohm() > 0.0)
                .then(|| self.xc(self.resonant_hz()) / self.resistance_ohm()),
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
        assert!((op.impedance_ohm - 100.0).abs() < 1e-9);
        assert!((op.phase_deg + 90.0).abs() < 1e-9);
        assert!((op.current_rms - 0.01).abs() < 1e-12);
        assert!((op.reactive_power_var - 0.01).abs() < 1e-12);
        assert_eq!(op.real_power_w, 0.0);
        assert!(op.q_factor.is_none() && c.corner_hz().is_none());
    }

    #[test]
    fn an_ideal_capacitor_leads_by_exactly_90_degrees() {
        let c = CapacitorInput::default();
        assert_eq!(c.phase_deg(123.0), -90.0);
    }

    #[test]
    fn esr_adds_in_quadrature_and_tilts_the_phase_toward_zero() {
        let c = CapacitorInput::default()
            .with_esr_ohm(30.0)
            .with_voltage_rms(5.0);
        let f = 1000.0;
        let op = c.operating_point(f).unwrap();
        let x = 1.0 / (2.0 * PI * f * c.capacitance_f());
        assert!((op.impedance_ohm - x.hypot(30.0)).abs() < 1e-9);
        assert!((op.phase_deg - (-x).atan2(30.0).to_degrees()).abs() < 1e-9);
        assert!((op.q_factor.unwrap() - x / 30.0).abs() < 1e-12);
        // P + jQ = V·I*: the powers add up to the apparent power V·I.
        let s = c.voltage_rms() * op.current_rms;
        assert!((op.real_power_w.hypot(op.reactive_power_var) - s).abs() < 1e-12);
    }

    #[test]
    fn at_the_corner_xc_equals_esr_and_the_phase_is_minus_45_degrees() {
        let c = CapacitorInput::default().with_esr_ohm(10.0);
        let fc = c.corner_hz().unwrap();
        assert!((c.reactance(fc) - c.esr_ohm()).abs() < 1e-9);
        assert!((c.phase_deg(fc) + 45.0).abs() < 1e-9);
        assert!((c.magnitude(fc) - c.esr_ohm() * 2f64.sqrt()).abs() < 1e-9);
    }

    #[test]
    fn capacitive_reactance_halves_per_octave_and_tenths_per_decade() {
        let c = CapacitorInput::default();
        assert!((c.reactance(2000.0) / c.reactance(1000.0) - 0.5).abs() < 1e-12);
        assert!((c.reactance(10_000.0) / c.reactance(1000.0) - 0.1).abs() < 1e-12);
    }

    #[test]
    fn an_ideal_inductor_is_pure_reactance() {
        let l = InductorInput::default().with_winding_ohm(0.0);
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
        let l = InductorInput::default()
            .with_winding_ohm(30.0)
            .with_voltage_rms(5.0);
        let f = 1000.0;
        let op = l.operating_point(f).unwrap();
        let x = 2.0 * PI * f * l.inductance_h();
        assert!((op.impedance_ohm - x.hypot(30.0)).abs() < 1e-9);
        assert!((op.phase_deg - (x / 30.0).atan().to_degrees()).abs() < 1e-9);
        assert!((op.q_factor.unwrap() - x / 30.0).abs() < 1e-12);
        // P + jQ = V·I*: the powers add up to the apparent power V·I.
        let s = l.voltage_rms() * op.current_rms;
        assert!((op.real_power_w.hypot(op.reactive_power_var) - s).abs() < 1e-12);
    }

    #[test]
    fn at_the_corner_xl_equals_rw_and_the_phase_is_45_degrees() {
        let l = InductorInput::default();
        let fc = l.corner_hz().unwrap();
        assert!((l.reactance(fc) - l.winding_ohm()).abs() < 1e-9);
        assert!((l.phase_deg(fc) - 45.0).abs() < 1e-9);
        assert!((l.magnitude(fc) - l.winding_ohm() * 2f64.sqrt()).abs() < 1e-9);
    }

    #[test]
    fn series_rlc_is_purely_resistive_at_resonance() {
        let rlc = XlcrInput::default();
        let op = rlc.operating_point(rlc.resonant_hz()).unwrap();
        assert!((op.xl_ohm - op.xc_ohm).abs() < 1e-9);
        assert!(op.reactance_ohm.abs() < 1e-9);
        assert!((op.impedance_ohm - rlc.resistance_ohm()).abs() < 1e-9);
        assert!(op.phase_deg.abs() < 1e-9);
        // With X cancelled, the source sees only R: I = V/R and P = V²/R.
        assert!((op.current_rms - rlc.voltage_rms() / rlc.resistance_ohm()).abs() < 1e-12);
        assert!((op.real_power_w - rlc.voltage_rms() * op.current_rms).abs() < 1e-12);
        assert!(op.reactive_power_var.abs() < 1e-9);
    }

    #[test]
    fn series_rlc_is_capacitive_below_resonance_and_inductive_above() {
        let rlc = XlcrInput::default();
        let f0 = rlc.resonant_hz();
        assert!(rlc.phase_deg(f0 / 2.0) < 0.0, "capacitive below");
        assert!(rlc.phase_deg(f0 * 2.0) > 0.0, "inductive above");
        // XL ∝ f and Xc ∝ 1/f, so one octave up the loop is 1.5×X0 inductive.
        let x0 = rlc.xl(f0);
        assert!((rlc.reactance(f0 * 2.0) - 1.5 * x0).abs() < 1e-9);
    }

    #[test]
    fn the_rlc_corners_sit_at_45_degrees_either_side_of_resonance() {
        let rlc = XlcrInput::default();
        let f0 = rlc.resonant_hz();
        let corners = rlc.corner_hz();
        assert_eq!(corners.len(), 2);
        assert!(corners[0] < f0 && f0 < corners[1], "{corners:?} vs f0 {f0}");
        for f in corners {
            assert!((rlc.phase_deg(f).abs() - 45.0).abs() < 1e-9, "f = {f}");
            assert!((rlc.reactance(f).abs() - rlc.resistance_ohm()).abs() < 1e-9);
        }
        // No resistance, no corner: the locus never leaves the imaginary axis.
        assert!(rlc.with_resistance_ohm(0.0).corner_hz().is_empty());
    }

    #[test]
    fn bad_rlc_values_are_rejected() {
        let rlc = XlcrInput::default();
        assert!(rlc.with_resistance_ohm(-1.0).validate().is_err());
        assert!(rlc.with_inductance_h(0.0).validate().is_err());
        assert!(rlc.with_capacitance_f(-1.0).validate().is_err());
        assert!(rlc.operating_point(f64::NAN).is_err());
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
        assert!(c.with_capacitance_f(0.0).validate().is_err());
        assert!(c.with_voltage_rms(-1.0).validate().is_err());
        assert!(c.with_esr_ohm(-1.0).validate().is_err());
        assert!(c.operating_point(0.0).is_err());
        let l = InductorInput::default();
        assert!(l.with_inductance_h(-1.0).validate().is_err());
        assert!(l.with_winding_ohm(-1.0).validate().is_err());
        assert!(l.operating_point(f64::NAN).is_err());
    }
}
