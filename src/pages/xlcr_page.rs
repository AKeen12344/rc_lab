//! Series R-L-C impedance page: XL, Xc, the net X, |Z|, the phase and the power.
use super::calc_page::{Circuit, FieldSpec, Fields, Fixed};
use crate::model::reactance::{XlcrInput, XlcrOperatingPoint};
use crate::model::units::VoltageKind;
use crate::netlist::{self, Plan};
use crate::plot::Model;
use crate::practice::si;
use iced::widget::{text, Column};

pub struct XlcrPage;

const START_HZ: f64 = 1000.0;

impl Circuit for XlcrPage {
    type Input = XlcrInput;
    type Op = XlcrOperatingPoint;
    type Output = Fixed;

    const BREADCRUMB: &'static str = "RC FILTER LAB / CALCULATE / XLCR";
    const RESULTS_TITLE: &'static str = "IMPEDANCE";
    const RESULTS_HEIGHT: Option<f32> = None;
    const FIELDS: &'static [FieldSpec] = &[
        FieldSpec::frequency(|| START_HZ),
        FieldSpec::voltage("Voltage", || XlcrInput::default().voltage_rms),
        FieldSpec::new("resistance", "Resistance", "Resistance (Ω)", || {
            XlcrInput::default().resistance_ohm
        }),
        FieldSpec::new("inductance", "Inductance", "Inductance (H)", || {
            XlcrInput::default().inductance_h
        }),
        FieldSpec::new("capacitance", "Capacitance", "Capacitance (F)", || {
            XlcrInput::default().capacitance_f
        }),
    ];
    const OUTPUTS: &'static [Fixed] = &[Fixed::Only];

    fn default_output() -> Fixed {
        Fixed::Only
    }

    // R2 is the current-sense resistor the netlist measures across.
    fn part_keys(_: Fixed) -> &'static [(&'static str, &'static str)] {
        &[("R2", "sense")]
    }

    fn derived_values(_: &dyn Fn(&str) -> Option<f64>) -> Vec<(&'static str, String)> {
        vec![("sense", "1m".into())]
    }

    fn schematic_file(_: Fixed) -> &'static str {
        "xlcr.qsch"
    }

    fn subtitle(_: Fixed) -> &'static str {
        "Series R-L-C impedance"
    }

    fn build(f: &Fields, _: Fixed) -> XlcrInput {
        XlcrInput {
            voltage_rms: f.get("voltage"),
            resistance_ohm: f.get("resistance"),
            inductance_h: f.get("inductance"),
            capacitance_f: f.get("capacitance"),
        }
    }

    fn validate(input: &XlcrInput) -> Result<(), String> {
        input.validate()
    }

    fn operating_point(input: &XlcrInput, hz: f64) -> Result<XlcrOperatingPoint, String> {
        input.operating_point(hz)
    }

    fn model(input: XlcrInput) -> Option<Model> {
        Some(Model::Xlcr(input))
    }

    fn netlist(input: &XlcrInput, plan: &Plan) -> String {
        netlist::xlcr(input, plan)
    }

    fn result_lines<'a, M: 'a>(
        op: XlcrOperatingPoint,
        _: VoltageKind,
        lines: Column<'a, M>,
    ) -> Column<'a, M> {
        // Z as the plane's rectangular coordinates (R, X) with the j term's sign on
        // the j, then the same phasor in polar form underneath, with the lead noted
        // whichever way round the loop is sitting.
        let j = if op.reactance_ohm < 0.0 {
            format!("- j{}", si(-op.reactance_ohm, "Ω"))
        } else {
            format!("+ j{}", si(op.reactance_ohm, "Ω"))
        };
        let lead = if op.phase_deg > 0.0 {
            "voltage leads current"
        } else if op.phase_deg < 0.0 {
            "current leads voltage"
        } else {
            "in phase"
        };
        let q = match op.q_factor {
            Some(q) => format!("Q = X₀ / R: {q:.3}"),
            None => "Q = X₀ / R: ∞ (no resistance)".to_string(),
        };
        lines
            .push(text(format!("XL: {}", si(op.xl_ohm, "Ω"))).size(12))
            .push(text(format!("Xc: {}", si(op.xc_ohm, "Ω"))).size(12))
            .push(text(format!("X = XL - Xc: {}", si(op.reactance_ohm, "Ω"))).size(12))
            .push(
                text(format!(
                    "Z = {} {}",
                    si(op.impedance_ohm * op.phase_deg.to_radians().cos(), "Ω"),
                    j
                ))
                .size(12),
            )
            .push(
                text(format!(
                    "  = {} ∠ {:.2}° ({lead})",
                    si(op.impedance_ohm, "Ω"),
                    op.phase_deg
                ))
                .size(12),
            )
            .push(text(q).size(12))
            .push(text(format!("Current: {} RMS", si(op.current_rms, "A"))).size(12))
            .push(text(format!("Real power: {}", si(op.real_power_w, "W"))).size(12))
            .push(
                text(format!(
                    "Reactive power: {}",
                    si(op.reactive_power_var, "var")
                ))
                .size(12),
            )
    }
}
