//! Pure electrical model for an AC-coupled, DC-biased resistive network (no transistor).
//! No Iced or plotting dependencies.
//!
//! Topology (names match the schematic):
//!
//!   Vs ─ R1 ─ C1 ─ R2 ─┬─ Vout
//!                      ├─ R5 ─ V2 (DC supply, AC ground)
//!                      └─ R3 ─┬─ R4 ─ GND
//!                             └─ C2 ─ GND
//!
//! C2 hangs off the junction of R3 and R4, so one circuit covers both textbook versions:
//! * R3 = 0: the junction *is* Vout, so C2 goes straight from Vout to ground and R4 is the
//!   whole bias leg;
//! * R3 > 0: C2 is tapped part-way down the bias leg.
//!
//! There is no switch between them; the value of R3 decides.
//!
//! DC (capacitors open): C1 blocks the source, so Vout is the divider
//! V2 · (R3 + R4) / (R5 + R3 + R4). C1 therefore holds that DC voltage across it.
//!
//! AC (V2 is an AC ground): the bias leg appears as Rp = R5 ∥ (R3 + R4) at midband. C1 and
//! the series resistors R1 + R2 feed it, giving a high-pass corner from C1. C2 adds a pole,
//! and when R3 > 0 also a zero above it, so the response levels off at a shelf instead of
//! falling for ever (R3 shunts Vout to ground through C2's short at high frequency).
//!
//! Vout(t) = DC level + AC component. The transfer function here is for the AC component,
//! Vout_ac / Vs.
use std::{
    f64::consts::{PI, SQRT_2},
    ops::{Add, Div, Mul},
};
use uom::si::{
    capacitance::farad,
    electric_potential::volt,
    electrical_resistance::ohm,
    f64::{Capacitance, ElectricPotential, ElectricalResistance},
};

/// The reference schematic this page starts from. The source in that netlist is
/// `SIN(0 3.2 87.226)`: **3.2 V peak** at 87.226 Hz (the page works in RMS internally).
///
/// This is the one place those numbers live. `CoupledInput::default()` and the page's
/// initial field text are both derived from here.
pub mod reference {
    /// Source frequency.
    pub const FREQUENCY_HZ: f64 = 87.226;
    /// Source amplitude, peak volts.
    pub const AC_PEAK_V: f64 = 3.2;
    /// DC supply V2.
    pub const VDC: f64 = 10.0;
    pub const R1_OHM: f64 = 50.0;
    pub const R2_OHM: f64 = 119.0;
    /// R3 = 0 puts C2 straight on Vout (the common version). The old reference split its
    /// 789 Ω bias leg as 324 Ω + 465 Ω with C2 on Vout, which is the same circuit.
    pub const R3_OHM: f64 = 0.0;
    pub const R4_OHM: f64 = 789.0;
    pub const R5_OHM: f64 = 274.0;
    /// Coupling capacitor, 4.7 µF.
    pub const C1_F: f64 = 4.7e-6;
    /// Shunt capacitor, 22.6 nF.
    pub const C2_F: f64 = 22.6e-9;
}

#[derive(Debug, Clone, Copy)]
struct Cx {
    re: f64,
    im: f64,
}

impl Cx {
    fn new(re: f64, im: f64) -> Self {
        Self { re, im }
    }
    fn real(re: f64) -> Self {
        Self { re, im: 0.0 }
    }
    fn abs(self) -> f64 {
        self.re.hypot(self.im)
    }
    fn arg_deg(self) -> f64 {
        self.im.atan2(self.re).to_degrees()
    }
    fn par(self, other: Cx) -> Cx {
        (self * other) / (self + other)
    }
}

impl Add for Cx {
    type Output = Cx;
    fn add(self, o: Cx) -> Cx {
        Cx::new(self.re + o.re, self.im + o.im)
    }
}

impl Mul for Cx {
    type Output = Cx;
    fn mul(self, o: Cx) -> Cx {
        Cx::new(
            self.re * o.re - self.im * o.im,
            self.re * o.im + self.im * o.re,
        )
    }
}

impl Div for Cx {
    type Output = Cx;
    fn div(self, o: Cx) -> Cx {
        let d = o.re * o.re + o.im * o.im;
        Cx::new(
            (self.re * o.re + self.im * o.im) / d,
            (self.im * o.re - self.re * o.im) / d,
        )
    }
}

fn par(a: f64, b: f64) -> f64 {
    a * b / (a + b)
}

#[derive(Debug, Clone, Copy)]
pub struct CoupledInput {
    /// DC supply V2 at the top of R5.
    vdc: ElectricPotential,
    /// Source resistance, before the coupling capacitor.
    r1_ohm: ElectricalResistance,
    /// Series resistor after the coupling capacitor.
    r2_ohm: ElectricalResistance,
    /// Bias leg from Vout: R3 down to the C2 junction (0 puts C2 on Vout), then R4 to ground.
    r3_ohm: ElectricalResistance,
    r4_ohm: ElectricalResistance,
    /// Upper bias resistor to the DC supply.
    r5_ohm: ElectricalResistance,
    /// Coupling capacitor.
    c1_f: Capacitance,
    /// Shunt capacitor, from the R3/R4 junction to ground.
    c2_f: Capacitance,
    /// AC source amplitude, RMS.
    ac_rms: ElectricPotential,
}

#[derive(Debug, Clone, Copy)]
pub struct CoupledOperatingPoint {
    pub vout_dc: f64,
    pub r5_current_a: f64,
    /// DC across C1 (positive plate toward R2).
    pub c1_dc_v: f64,
    /// DC across C2: the share of Vout that R4 holds.
    pub c2_dc_v: f64,
    /// R5 ∥ (R3 + R4): what the node looks like to the AC signal at midband.
    pub rp_ohm: f64,
    pub passband_gain: f64,
    pub passband_gain_db: f64,
    pub high_pass_hz: f64,
    /// The pole C2 adds.
    pub low_pass_hz: f64,
    /// The zero above that pole, when R3 > 0.
    pub zero_hz: Option<f64>,
    /// Gain once C2 is a short, when R3 > 0: the shelf the response settles at.
    pub shelf_gain_db: Option<f64>,
    pub gain_db: f64,
    pub phase_deg: f64,
    pub vout_ac_rms: f64,
    pub vout_ac_peak: f64,
    pub vout_max: f64,
    pub vout_min: f64,
    pub source_current_rms: f64,
}

impl Default for CoupledInput {
    fn default() -> Self {
        use reference::*;
        Self::new(
            VDC,
            [R1_OHM, R2_OHM, R3_OHM, R4_OHM, R5_OHM],
            [C1_F, C2_F],
            AC_PEAK_V / SQRT_2,
        )
    }
}

fn non_negative(name: &str, v: f64) -> Result<(), String> {
    if !v.is_finite() || v < 0.0 {
        return Err(format!("{name} must be finite and non-negative."));
    }
    Ok(())
}

fn positive(name: &str, v: f64) -> Result<(), String> {
    if !v.is_finite() || v <= 0.0 {
        return Err(format!("{name} must be finite and greater than zero."));
    }
    Ok(())
}

impl CoupledInput {
    /// Builds an input from base-SI numbers.
    pub fn new(vdc: f64, resistors: [f64; 5], capacitors: [f64; 2], ac_rms: f64) -> Self {
        Self {
            vdc: ElectricPotential::new::<volt>(vdc),
            r1_ohm: ElectricalResistance::new::<ohm>(resistors[0]),
            r2_ohm: ElectricalResistance::new::<ohm>(resistors[1]),
            r3_ohm: ElectricalResistance::new::<ohm>(resistors[2]),
            r4_ohm: ElectricalResistance::new::<ohm>(resistors[3]),
            r5_ohm: ElectricalResistance::new::<ohm>(resistors[4]),
            c1_f: Capacitance::new::<farad>(capacitors[0]),
            c2_f: Capacitance::new::<farad>(capacitors[1]),
            ac_rms: ElectricPotential::new::<volt>(ac_rms),
        }
    }

    pub fn with_vdc(mut self, vdc: f64) -> Self {
        self.vdc = ElectricPotential::new::<volt>(vdc);
        self
    }

    pub fn with_r1_ohm(mut self, r1_ohm: f64) -> Self {
        self.r1_ohm = ElectricalResistance::new::<ohm>(r1_ohm);
        self
    }

    pub fn with_r2_ohm(mut self, r2_ohm: f64) -> Self {
        self.r2_ohm = ElectricalResistance::new::<ohm>(r2_ohm);
        self
    }

    pub fn with_r3_ohm(mut self, r3_ohm: f64) -> Self {
        self.r3_ohm = ElectricalResistance::new::<ohm>(r3_ohm);
        self
    }

    pub fn with_r4_ohm(mut self, r4_ohm: f64) -> Self {
        self.r4_ohm = ElectricalResistance::new::<ohm>(r4_ohm);
        self
    }

    pub fn with_r5_ohm(mut self, r5_ohm: f64) -> Self {
        self.r5_ohm = ElectricalResistance::new::<ohm>(r5_ohm);
        self
    }

    pub fn with_c1_f(mut self, c1_f: f64) -> Self {
        self.c1_f = Capacitance::new::<farad>(c1_f);
        self
    }

    pub fn with_c2_f(mut self, c2_f: f64) -> Self {
        self.c2_f = Capacitance::new::<farad>(c2_f);
        self
    }

    pub fn with_ac_rms(mut self, ac_rms: f64) -> Self {
        self.ac_rms = ElectricPotential::new::<volt>(ac_rms);
        self
    }

    pub fn vdc(&self) -> f64 {
        self.vdc.get::<volt>()
    }

    pub fn r1_ohm(&self) -> f64 {
        self.r1_ohm.get::<ohm>()
    }

    pub fn r2_ohm(&self) -> f64 {
        self.r2_ohm.get::<ohm>()
    }

    pub fn r3_ohm(&self) -> f64 {
        self.r3_ohm.get::<ohm>()
    }

    pub fn r4_ohm(&self) -> f64 {
        self.r4_ohm.get::<ohm>()
    }

    pub fn r5_ohm(&self) -> f64 {
        self.r5_ohm.get::<ohm>()
    }

    pub fn c1_f(&self) -> f64 {
        self.c1_f.get::<farad>()
    }

    pub fn c2_f(&self) -> f64 {
        self.c2_f.get::<farad>()
    }

    pub fn ac_rms(&self) -> f64 {
        self.ac_rms.get::<volt>()
    }

    pub fn validate(&self) -> Result<(), String> {
        if !self.vdc().is_finite() {
            return Err("DC supply must be a finite number.".into());
        }
        non_negative("R1", self.r1_ohm())?;
        non_negative("R2", self.r2_ohm())?;
        non_negative("R3", self.r3_ohm())?;
        positive("R4", self.r4_ohm())?; // C2 sits across it, so R4 = 0 would short C2
        positive("R5", self.r5_ohm())?;
        positive("C1", self.c1_f())?;
        positive("C2", self.c2_f())?;
        non_negative("AC voltage", self.ac_rms())?;
        if self.r1_ohm() + self.r2_ohm() <= 0.0 {
            return Err("R1 + R2 must be greater than zero.".into());
        }
        Ok(())
    }

    fn r_series(&self) -> f64 {
        self.r1_ohm() + self.r2_ohm()
    }

    fn r_bottom(&self) -> f64 {
        self.r3_ohm() + self.r4_ohm()
    }

    /// Bias network seen from the output node, ignoring capacitors.
    pub fn rp_ohm(&self) -> f64 {
        par(self.r5_ohm(), self.r_bottom())
    }

    /// DC voltage at Vout (capacitors open).
    pub fn vout_dc(&self) -> f64 {
        self.vdc() * self.r_bottom() / (self.r5_ohm() + self.r_bottom())
    }

    pub fn passband_gain(&self) -> f64 {
        self.rp_ohm() / (self.rp_ohm() + self.r_series())
    }

    pub fn passband_gain_db(&self) -> f64 {
        20.0 * self.passband_gain().max(1e-12).log10()
    }

    /// High-pass corner set by C1 and everything it drives (C2 open).
    pub fn high_pass_hz(&self) -> f64 {
        1.0 / (2.0 * PI * (self.r_series() + self.rp_ohm()) * self.c1_f())
    }

    /// What the source and R5 look like from R3 with C1 shorted: R5 ∥ (R1 + R2).
    fn r_drive(&self) -> f64 {
        par(self.r5_ohm(), self.r_series())
    }

    /// The pole C2 adds (C1 shorted): (Ra + R3 + R4) / (2π R4 C2 (Ra + R3)), where Ra is
    /// R5 ∥ (R1 + R2). With R3 = 0 this is 1 / (2π C2 (Ra ∥ R4)), the plain low-pass corner.
    pub fn low_pass_hz(&self) -> f64 {
        let ra = self.r_drive();
        (ra + self.r_bottom()) / (2.0 * PI * self.r4_ohm() * self.c2_f() * (ra + self.r3_ohm()))
    }

    /// The zero above the pole, (R3 + R4) / (2π R3 R4 C2). Only when R3 > 0.
    pub fn zero_hz(&self) -> Option<f64> {
        (self.r3_ohm() > 0.0)
            .then(|| self.r_bottom() / (2.0 * PI * self.r3_ohm() * self.r4_ohm() * self.c2_f()))
    }

    /// Gain with C2 a short (high frequency), where R3 and R5 shunt Vout to ground. Only
    /// when R3 > 0; with R3 = 0 the gain keeps falling.
    pub fn shelf_gain(&self) -> Option<f64> {
        (self.r3_ohm() > 0.0).then(|| {
            let shunt = par(self.r5_ohm(), self.r3_ohm());
            shunt / (shunt + self.r_series())
        })
    }

    /// The load on the series path at one frequency: R5 in parallel with R3 plus (R4 ∥ C2).
    fn z_load(&self, w: f64) -> Cx {
        let zc2 = Cx::new(0.0, -1.0 / (w * self.c2_f()));
        let tap = Cx::real(self.r4_ohm()).par(zc2);
        Cx::real(self.r5_ohm()).par(Cx::real(self.r3_ohm()) + tap)
    }

    /// Vout_ac / Vs as a complex number.
    fn transfer(&self, frequency_hz: f64) -> Cx {
        let w = 2.0 * PI * frequency_hz;
        let zc1 = Cx::new(0.0, -1.0 / (w * self.c1_f()));
        let zl = self.z_load(w);
        let zs = Cx::real(self.r_series()) + zc1;
        zl / (zs + zl)
    }

    pub fn magnitude(&self, frequency_hz: f64) -> f64 {
        self.transfer(frequency_hz).abs()
    }

    /// Positive (lead) at low frequency, negative (lag) at high frequency.
    pub fn phase_deg(&self, frequency_hz: f64) -> f64 {
        self.transfer(frequency_hz).arg_deg()
    }

    pub fn operating_point(&self, frequency_hz: f64) -> Result<CoupledOperatingPoint, String> {
        self.validate()?;
        if !frequency_hz.is_finite() || frequency_hz <= 0.0 {
            return Err("Frequency must be finite and greater than zero.".into());
        }
        let w = 2.0 * PI * frequency_hz;
        let vout_dc = self.vout_dc();
        let gain = self.magnitude(frequency_hz);
        let vout_ac_rms = gain * self.ac_rms();
        let vout_ac_peak = vout_ac_rms * SQRT_2;

        // Source current: Vs / (R1 + R2 + ZC1 + Zload).
        let zc1 = Cx::new(0.0, -1.0 / (w * self.c1_f()));
        let zl = self.z_load(w);
        let zs = Cx::real(self.r_series()) + zc1;
        let source_current_rms = self.ac_rms() / (zs + zl).abs();

        Ok(CoupledOperatingPoint {
            vout_dc,
            r5_current_a: (self.vdc() - vout_dc) / self.r5_ohm(),
            c1_dc_v: vout_dc,
            c2_dc_v: vout_dc * self.r4_ohm() / self.r_bottom(),
            rp_ohm: self.rp_ohm(),
            passband_gain: self.passband_gain(),
            passband_gain_db: self.passband_gain_db(),
            high_pass_hz: self.high_pass_hz(),
            low_pass_hz: self.low_pass_hz(),
            zero_hz: self.zero_hz(),
            shelf_gain_db: self.shelf_gain().map(|g| 20.0 * g.max(1e-12).log10()),
            gain_db: 20.0 * gain.max(1e-12).log10(),
            phase_deg: self.phase_deg(frequency_hz),
            vout_ac_rms,
            vout_ac_peak,
            vout_max: vout_dc + vout_ac_peak,
            vout_min: vout_dc - vout_ac_peak,
            source_current_rms,
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn dc_level_matches_divider() {
        let f = CoupledInput::default();
        // 10 V * 789 / (274 + 789)
        assert!((f.vout_dc() - 7.4223).abs() < 1e-3);
    }

    #[test]
    fn default_source_is_the_reference_3v2_peak() {
        let f = CoupledInput::default();
        assert!((f.ac_rms() * SQRT_2 - reference::AC_PEAK_V).abs() < 1e-12);
        assert_eq!(f.c2_f(), 0.0226e-6); // 22.6 nF, spelled the old way
    }

    #[test]
    fn midband_gain_is_rp_over_rp_plus_series() {
        let f = CoupledInput::default();
        let ratio = f.magnitude(2000.0) / f.passband_gain();
        assert!((ratio - 1.0).abs() < 0.01);
    }

    #[test]
    fn high_pass_corner_is_three_db_down_with_45_degrees() {
        let f = CoupledInput::default();
        let fc = f.high_pass_hz();
        let ratio = f.magnitude(fc) / f.passband_gain();
        assert!((ratio - std::f64::consts::FRAC_1_SQRT_2).abs() < 0.01);
        assert!((f.phase_deg(fc) - 45.0).abs() < 1.0);
    }

    fn tapped() -> CoupledInput {
        CoupledInput::default()
            .with_r3_ohm(324.0)
            .with_r4_ohm(465.0)
    }

    #[test]
    fn r3_zero_is_c2_straight_to_ground() {
        let f = CoupledInput::default();
        // Old model: pole at 1 / (2π (Rp ∥ Rs) C2).
        let old = 1.0 / (2.0 * PI * par(f.rp_ohm(), f.r_series()) * f.c2_f());
        assert!((f.low_pass_hz() - old).abs() < 1e-6 * old);
        assert!(f.zero_hz().is_none() && f.shelf_gain().is_none());
        let fc = f.low_pass_hz();
        assert!(
            (f.magnitude(fc) / f.passband_gain() - std::f64::consts::FRAC_1_SQRT_2).abs() < 0.01
        );
    }

    #[test]
    fn tapped_c2_has_a_pole_a_zero_and_a_shelf() {
        let f = tapped();
        let (p, z) = (f.low_pass_hz(), f.zero_hz().unwrap());
        assert!(z > p);
        // Far above the zero the gain is the shelf, not zero.
        let hf = f.magnitude(z * 1.0e4);
        assert!((hf / f.shelf_gain().unwrap() - 1.0).abs() < 1e-3);
        assert!(f.shelf_gain().unwrap() < f.passband_gain());
        // The pole is where the gain has fallen to 1/√2 of the way (in power) between plateaus.
        let (a, b) = (f.passband_gain(), f.shelf_gain().unwrap());
        let mid = ((a * a + b * b) / 2.0).sqrt();
        let (lo, hi) = (p, z);
        assert!(f.magnitude(lo) > mid * 0.9 && f.magnitude(hi) < f.magnitude(lo));
    }

    #[test]
    fn c2_dc_voltage_is_the_r4_share() {
        let op = tapped().operating_point(1000.0).unwrap();
        assert!((op.c2_dc_v - op.vout_dc * 465.0 / 789.0).abs() < 1e-9);
    }

    #[test]
    fn r4_must_be_positive() {
        let f = CoupledInput::default().with_r4_ohm(0.0);
        assert!(f.validate().is_err());
    }

    #[test]
    fn response_is_band_pass() {
        let f = CoupledInput::default();
        assert!(f.magnitude(1.0) < 0.05 * f.magnitude(2000.0));
        assert!(f.magnitude(1.0e7) < 0.05 * f.magnitude(2000.0));
        assert!(f.phase_deg(1.0) > 80.0);
        assert!(f.phase_deg(1.0e7) < -80.0);
    }
}
