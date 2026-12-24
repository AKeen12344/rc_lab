//! A capacitor charging or discharging through a resistor: the supply steps from the
//! capacitor's starting voltage to `supply_v` at t = 0. Charging and discharging are the same
//! equation, `v(t) = Vs + (V0 - Vs) e^(-t / RC)`; a discharge is a supply below the start.

/// Time constants after which the capacitor counts as settled.
pub const SETTLED_TAUS: f64 = 5.0;

#[derive(Debug, Clone, Copy)]
pub struct ChargeInput {
    pub supply_v: f64,
    /// The capacitor's voltage at t = 0.
    pub start_v: f64,
    pub resistance_ohm: f64,
    pub capacitance_f: f64,
    /// The moment to work the values out at.
    pub time_s: f64,
    /// The voltage to find the time to.
    pub target_v: f64,
}

impl Default for ChargeInput {
    fn default() -> Self {
        Self {
            supply_v: 12.0,
            start_v: 0.0,
            resistance_ohm: 10e3,
            capacitance_f: 100e-6,
            time_s: 1.0,
            target_v: 9.0,
        }
    }
}

#[derive(Debug, Clone, Copy)]
pub struct ChargePoint {
    pub tau_s: f64,
    pub capacitor_v: f64,
    pub resistor_v: f64,
    /// Into the capacitor: negative while it discharges.
    pub current_a: f64,
    pub start_current_a: f64,
    pub charge_c: f64,
    pub energy_j: f64,
    pub start_energy_j: f64,
    pub final_energy_j: f64,
    /// `None` if the capacitor never gets to the target.
    pub to_target_s: Option<f64>,
}

impl ChargeInput {
    pub fn validate(&self) -> Result<(), String> {
        for (value, name) in [
            (self.resistance_ohm, "Resistance"),
            (self.capacitance_f, "Capacitance"),
        ] {
            if !(value.is_finite() && value > 0.0) {
                return Err(format!("{name} must be greater than zero."));
            }
        }
        if !(self.time_s.is_finite() && self.time_s >= 0.0) {
            return Err("Time cannot be negative.".into());
        }
        let voltages = [self.supply_v, self.start_v, self.target_v];
        if voltages.iter().any(|v| !v.is_finite()) {
            return Err("The voltages must be numbers.".into());
        }
        Ok(())
    }

    pub fn tau_s(&self) -> f64 {
        self.resistance_ohm * self.capacitance_f
    }

    pub fn voltage_at(&self, time_s: f64) -> f64 {
        self.supply_v + (self.start_v - self.supply_v) * (-time_s / self.tau_s()).exp()
    }

    /// How long it takes to reach `target_v`. It gets as close as you like to the supply but
    /// never arrives, and never goes outside the range from the start to the supply.
    pub fn time_to(&self, target_v: f64) -> Option<f64> {
        if target_v == self.start_v {
            return Some(0.0);
        }
        let ratio = (self.supply_v - self.start_v) / (self.supply_v - target_v);
        (ratio.is_finite() && ratio > 1.0).then(|| self.tau_s() * ratio.ln())
    }

    pub fn point(&self) -> Result<ChargePoint, String> {
        self.validate()?;
        let v = self.voltage_at(self.time_s);
        let energy = |v: f64| 0.5 * self.capacitance_f * v * v;
        Ok(ChargePoint {
            tau_s: self.tau_s(),
            capacitor_v: v,
            resistor_v: self.supply_v - v,
            current_a: (self.supply_v - v) / self.resistance_ohm,
            start_current_a: (self.supply_v - self.start_v) / self.resistance_ohm,
            charge_c: self.capacitance_f * v,
            energy_j: energy(v),
            start_energy_j: energy(self.start_v),
            final_energy_j: energy(self.supply_v),
            to_target_s: self.time_to(self.target_v),
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn close(a: f64, b: f64) -> bool {
        (a - b).abs() <= 1e-9 * b.abs().max(1.0)
    }

    #[test]
    fn one_time_constant_gets_63_percent_of_the_way() {
        let p = ChargeInput::default().point().unwrap();
        assert!(close(p.tau_s, 1.0));
        assert!(close(p.capacitor_v, 12.0 * (1.0 - (-1.0f64).exp())));
        assert!(close(p.capacitor_v + p.resistor_v, 12.0));
        assert!(close(p.start_current_a, 1.2e-3));
        assert!(close(p.to_target_s.unwrap(), 4f64.ln()));
    }

    #[test]
    fn a_discharge_runs_the_current_backwards() {
        let input = ChargeInput {
            supply_v: 0.0,
            start_v: 10.0,
            target_v: 5.0,
            ..ChargeInput::default()
        };
        let p = input.point().unwrap();
        assert!(close(p.capacitor_v, 10.0 * (-1.0f64).exp()));
        assert!(p.current_a < 0.0);
        assert!(close(p.to_target_s.unwrap(), 2f64.ln()));
    }

    #[test]
    fn the_supply_and_anything_outside_the_swing_are_never_reached() {
        let input = ChargeInput::default();
        for target in [12.0, 13.0, -1.0] {
            assert_eq!(input.time_to(target), None, "{target}");
        }
        assert_eq!(input.time_to(0.0), Some(0.0));
    }
}
