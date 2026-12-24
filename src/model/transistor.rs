//! Pure model of an NPN transistor used as a low-side switch: the load sits between Vcc and the
//! collector, and a drive voltage feeds the base through a resistor. No Iced or plotting here.
//!
//! The usual hand method, with a fixed VBE and VCE(sat):
//! * IB = (Vin − VBE) / RB, or 0 below VBE (cut off).
//! * IC(sat) = (Vcc − VCE(sat)) / RL, the most the load lets through.
//! * IC = the smaller of β·IB and IC(sat); at IC(sat) the transistor is saturated.

use super::units::format_prefixed;

/// Base to emitter drop of a conducting silicon transistor.
pub const VBE: f64 = 0.7;
/// Collector to emitter drop of a saturated one.
pub const VCE_SAT: f64 = 0.2;

/// The times of the square wave that drives the switch, for QSPICE's
/// `PULSE V1 V2 Td Trise Tfall Ton Tperiod`.
#[derive(Debug, Clone, Copy)]
pub struct PwmTiming {
    /// Rise time and fall time.
    pub edge_s: f64,
    pub on_s: f64,
    pub period_s: f64,
}

impl PwmTiming {
    pub fn new(on_s: f64, off_s: f64) -> Self {
        Self {
            // Short beside both halves of the cycle, so the wave stays square.
            edge_s: on_s.min(off_s) / 500.0,
            on_s,
            period_s: on_s + off_s,
        }
    }

    /// A 50 % square wave.
    pub fn square(frequency_hz: f64) -> Self {
        let half = 0.5 / frequency_hz;
        Self::new(half, half)
    }

    /// The `{names}` the drawing uses, with their values as QSPICE text. Micro is written `u`,
    /// so the drawing file stays plain ASCII.
    pub fn drawing_values(&self) -> [(&'static str, String); 4] {
        let text = |s: f64| short(s).replace('µ', "u");
        [
            ("edge", text(self.edge_s)),
            ("ton", text(self.on_s)),
            ("period", text(self.period_s)),
            // Five cycles.
            ("stop", text(5.0 * self.period_s)),
        ]
    }
}

/// Four significant figures with an SI prefix: 1/3 ms is `333.3µ`.
pub fn short(x: f64) -> String {
    format_prefixed(format!("{x:.3e}").parse().unwrap_or(x))
}

#[derive(Debug, Clone, Copy)]
pub struct SwitchInput {
    pub supply_v: f64,
    /// The drive's high level.
    pub drive_v: f64,
    /// The drive's low level.
    pub drive_low_v: f64,
    pub load_ohm: f64,
    pub base_ohm: f64,
    pub beta: f64,
}

impl Default for SwitchInput {
    fn default() -> Self {
        Self {
            supply_v: 12.0,
            drive_v: 5.0,
            drive_low_v: 0.0,
            load_ohm: 120.0,
            base_ohm: 1000.0,
            beta: 100.0,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Region {
    Cutoff,
    Active,
    Saturated,
}

impl Region {
    pub fn label(self) -> &'static str {
        match self {
            Self::Cutoff => "Cut off (switch open)",
            Self::Active => "Active (not fully on)",
            Self::Saturated => "Saturated (switch closed)",
        }
    }
}

/// The circuit while the drive is high.
#[derive(Debug, Clone, Copy)]
pub struct SwitchOperatingPoint {
    pub region: Region,
    pub base_a: f64,
    pub saturation_a: f64,
    pub collector_a: f64,
    pub vce: f64,
    pub load_v: f64,
    pub load_w: f64,
    /// VCE·IC, the collector's share of the transistor's heat.
    pub collector_w: f64,
    /// VBE·IB, the base's share.
    pub base_w: f64,
    /// IC / IB, below β when saturated. 0 when cut off.
    pub forced_beta: f64,
    /// β·IB / IC(sat): 1 just reaches saturation.
    pub overdrive: f64,
}

impl SwitchInput {
    pub fn validate(&self) -> Result<(), String> {
        let positive = |x: f64, name: &str| {
            if x.is_finite() && x > 0.0 {
                Ok(())
            } else {
                Err(format!("{name} must be greater than zero."))
            }
        };
        positive(self.load_ohm, "Load")?;
        positive(self.base_ohm, "Base resistor")?;
        if !self.supply_v.is_finite() || self.supply_v <= VCE_SAT {
            return Err(format!("Vcc must be above {VCE_SAT} V."));
        }
        if !self.drive_v.is_finite() || self.drive_v < 0.0 {
            return Err("Vin cannot be negative.".into());
        }
        if !self.beta.is_finite() || self.beta < 1.0 {
            return Err("Beta must be at least 1.".into());
        }
        Ok(())
    }

    pub fn operating_point(&self) -> Result<SwitchOperatingPoint, String> {
        self.validate()?;
        let base_a = (self.drive_v - VBE).max(0.0) / self.base_ohm;
        let saturation_a = (self.supply_v - VCE_SAT) / self.load_ohm;
        let wanted = self.beta * base_a;
        let (region, collector_a) = if base_a == 0.0 {
            (Region::Cutoff, 0.0)
        } else if wanted >= saturation_a {
            (Region::Saturated, saturation_a)
        } else {
            (Region::Active, wanted)
        };
        let load_v = collector_a * self.load_ohm;
        let vce = self.supply_v - load_v;
        Ok(SwitchOperatingPoint {
            region,
            base_a,
            saturation_a,
            collector_a,
            vce,
            load_v,
            load_w: load_v * collector_a,
            collector_w: vce * collector_a,
            base_w: if base_a > 0.0 { VBE * base_a } else { 0.0 },
            forced_beta: if base_a > 0.0 {
                collector_a / base_a
            } else {
                0.0
            },
            overdrive: wanted / saturation_a,
        })
    }

    /// The same supply, parts and drive seen by a PNP high-side switch with its base drive
    /// at `level`: the emitter is at Vcc, so what turns it on is how far `level` is below
    /// Vcc. The currents and voltages of an NPN driven by that difference are the PNP's, with
    /// VCE and VBE read as VEC and VEB.
    pub fn high_side(&self, level: f64) -> Self {
        Self {
            drive_v: (self.supply_v - level).max(0.0),
            ..*self
        }
    }

    /// The base resistor that drives the transistor `overdrive` times as hard as saturation
    /// needs. `None` if the drive cannot turn it on at all.
    pub fn base_ohm_for(&self, overdrive: f64) -> Option<f64> {
        let saturation_a = (self.supply_v - VCE_SAT) / self.load_ohm;
        (self.drive_v > VBE && overdrive > 0.0)
            .then_some((self.drive_v - VBE) * self.beta / (overdrive * saturation_a))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn close(a: f64, b: f64) -> bool {
        (a - b).abs() <= 1e-9 * b.abs().max(1.0)
    }

    #[test]
    fn a_high_side_switch_is_on_when_driven_low_and_off_at_the_supply() {
        let input = SwitchInput::default();
        let on = input.high_side(0.0).operating_point().unwrap();
        assert_eq!(on.region, Region::Saturated);
        assert!(close(on.base_a, 11.3e-3));
        for level in [12.0, 15.0, 11.5] {
            let off = input.high_side(level).operating_point().unwrap();
            assert_eq!(off.region, Region::Cutoff, "{level}");
        }
        // A 5 V logic level cannot turn off a 12 V high-side switch.
        let stuck = input.high_side(5.0).operating_point().unwrap();
        assert_ne!(stuck.region, Region::Cutoff);
    }

    #[test]
    fn a_hard_driven_switch_saturates() {
        let op = SwitchInput::default().operating_point().unwrap();
        assert_eq!(op.region, Region::Saturated);
        assert!(close(op.base_a, 4.3e-3));
        assert!(close(op.collector_a, 11.8 / 120.0));
        assert!(close(op.vce, VCE_SAT));
        assert!(close(op.forced_beta, op.collector_a / 4.3e-3));
        assert!(close(op.collector_w, 0.2 * 11.8 / 120.0));
    }

    #[test]
    fn a_weak_drive_stays_active_and_no_drive_is_cut_off() {
        let weak = SwitchInput {
            base_ohm: 100_000.0,
            ..SwitchInput::default()
        };
        let op = weak.operating_point().unwrap();
        assert_eq!(op.region, Region::Active);
        assert!(close(op.collector_a, 100.0 * 4.3e-5));
        assert!(close(op.vce, 12.0 - op.collector_a * 120.0));
        let off = SwitchInput {
            drive_v: 0.0,
            ..SwitchInput::default()
        };
        let op = off.operating_point().unwrap();
        assert_eq!(op.region, Region::Cutoff);
        assert!(op.collector_a == 0.0 && close(op.vce, 12.0) && op.base_w == 0.0);
    }

    #[test]
    fn the_base_resistor_for_an_overdrive_gives_it_back() {
        let mut s = SwitchInput::default();
        s.base_ohm = s.base_ohm_for(5.0).unwrap();
        assert!(close(s.operating_point().unwrap().overdrive, 5.0));
        s.drive_v = 0.5;
        assert!(s.base_ohm_for(5.0).is_none());
    }

    #[test]
    fn the_pwm_times_are_written_for_qspice() {
        let values = PwmTiming::square(1000.0).drawing_values();
        let text: Vec<&str> = values.iter().map(|(_, v)| v.as_str()).collect();
        assert_eq!(text, ["1u", "500u", "1m", "5m"]);
    }

    #[test]
    fn long_times_are_cut_to_four_figures() {
        let values = PwmTiming::square(3000.0).drawing_values();
        let text: Vec<&str> = values.iter().map(|(_, v)| v.as_str()).collect();
        assert_eq!(text, ["333.3n", "166.7u", "333.3u", "1.667m"]);
    }

    #[test]
    fn bad_values_are_rejected() {
        let bad = |f: fn(&mut SwitchInput)| {
            let mut s = SwitchInput::default();
            f(&mut s);
            s.validate().is_err()
        };
        assert!(bad(|s| s.load_ohm = 0.0));
        assert!(bad(|s| s.base_ohm = -1.0));
        assert!(bad(|s| s.supply_v = 0.1));
        assert!(bad(|s| s.drive_v = f64::NAN));
        assert!(bad(|s| s.beta = 0.0));
    }
}
