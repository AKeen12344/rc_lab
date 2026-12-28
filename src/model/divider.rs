//! Pure DC model for a two-resistor voltage divider.
use uom::si::{
    electric_potential::volt,
    electrical_resistance::ohm,
    f64::{ElectricPotential, ElectricalResistance},
};

#[derive(Debug, Clone, Copy)]
pub struct DividerInput {
    supply_v: ElectricPotential,
    r1_ohm: ElectricalResistance,
    r2_ohm: ElectricalResistance,
}

#[derive(Debug, Clone, Copy)]
pub struct DividerOperatingPoint {
    pub output_v: f64,
    pub current_a: f64,
    pub r1_voltage_v: f64,
    pub r2_voltage_v: f64,
}

impl Default for DividerInput {
    fn default() -> Self {
        Self::new(12.0, 10_000.0, 10_000.0)
    }
}

impl DividerInput {
    /// Builds an input from base-SI numbers.
    pub fn new(supply_v: f64, r1_ohm: f64, r2_ohm: f64) -> Self {
        Self {
            supply_v: ElectricPotential::new::<volt>(supply_v),
            r1_ohm: ElectricalResistance::new::<ohm>(r1_ohm),
            r2_ohm: ElectricalResistance::new::<ohm>(r2_ohm),
        }
    }

    pub fn with_supply_v(mut self, supply_v: f64) -> Self {
        self.supply_v = ElectricPotential::new::<volt>(supply_v);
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

    pub fn supply_v(&self) -> f64 {
        self.supply_v.get::<volt>()
    }

    pub fn r1_ohm(&self) -> f64 {
        self.r1_ohm.get::<ohm>()
    }

    pub fn r2_ohm(&self) -> f64 {
        self.r2_ohm.get::<ohm>()
    }

    pub fn total_resistance_ohm(&self) -> f64 {
        self.r1_ohm() + self.r2_ohm()
    }

    pub fn ratio(&self) -> f64 {
        self.r2_ohm() / self.total_resistance_ohm()
    }

    pub fn output_v(&self) -> f64 {
        self.supply_v() * self.ratio()
    }

    pub fn current_a(&self) -> f64 {
        self.supply_v() / self.total_resistance_ohm()
    }

    pub fn validate(&self) -> Result<(), String> {
        if !self.supply_v().is_finite() {
            return Err("Supply voltage must be finite.".into());
        }
        for (value, name) in [
            (self.r1_ohm(), "R1 resistance"),
            (self.r2_ohm(), "R2 resistance"),
        ] {
            if !value.is_finite() || value <= 0.0 {
                return Err(format!("{name} must be finite and greater than zero."));
            }
        }
        if !self.total_resistance_ohm().is_finite() {
            return Err("Total resistance must be finite.".into());
        }
        Ok(())
    }

    pub fn operating_point(&self) -> Result<DividerOperatingPoint, String> {
        self.validate()?;
        let point = DividerOperatingPoint {
            output_v: self.output_v(),
            current_a: self.current_a(),
            r1_voltage_v: self.supply_v() * self.r1_ohm() / self.total_resistance_ohm(),
            r2_voltage_v: self.output_v(),
        };
        if [
            point.output_v,
            point.current_a,
            point.r1_voltage_v,
            point.r2_voltage_v,
        ]
        .into_iter()
        .any(|value| !value.is_finite())
        {
            return Err("The divider result must be finite.".into());
        }
        Ok(point)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn close(actual: f64, expected: f64) {
        assert!(
            (actual - expected).abs() <= 1e-9 * expected.abs().max(1.0),
            "{actual} != {expected}"
        );
    }

    #[test]
    fn equal_resistors_divide_the_supply_in_half() {
        let point = DividerInput::default().operating_point().unwrap();
        close(point.output_v, 6.0);
        close(point.current_a, 0.0006);
        close(point.r1_voltage_v, 6.0);
        close(point.r2_voltage_v, 6.0);
    }

    #[test]
    fn unequal_resistors_set_the_output_and_loop_current() {
        let input = DividerInput::new(10.0, 1_000.0, 3_000.0);
        let point = input.operating_point().unwrap();
        close(point.output_v, 7.5);
        close(point.current_a, 0.0025);
        close(point.r1_voltage_v, 2.5);
        close(point.r2_voltage_v, 7.5);
    }

    #[test]
    fn dc_polarity_and_zero_supply_are_preserved() {
        let negative = DividerInput::default()
            .with_supply_v(-12.0)
            .operating_point()
            .unwrap();
        close(negative.output_v, -6.0);
        close(negative.current_a, -0.0006);
        let zero = DividerInput::default()
            .with_supply_v(0.0)
            .operating_point()
            .unwrap();
        close(zero.output_v, 0.0);
        close(zero.current_a, 0.0);
    }

    #[test]
    fn invalid_inputs_are_reported() {
        for input in [
            DividerInput::new(f64::NAN, 1.0, 1.0),
            DividerInput::new(1.0, 0.0, 1.0),
            DividerInput::new(1.0, 1.0, -1.0),
            DividerInput::new(1.0, f64::INFINITY, 1.0),
            DividerInput::new(1.0, f64::MAX, f64::MAX),
        ] {
            assert!(input.operating_point().is_err());
        }
    }
}
