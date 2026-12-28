//! DC voltage-divider page: the output voltage, loop current, and resistor voltage drops.
use super::calc_page::{Circuit, FieldSpec, Fields, Fixed};
use crate::drawings;
use crate::model::divider::{DividerInput, DividerOperatingPoint};
use crate::model::units::si;
use crate::model::units::VoltageKind;
use crate::netlist::{self, Plan};
use crate::plot::{Model, TraceRole, Wave, WaveTrace};
use iced::widget::{text, Column};

pub struct DividerPage;

/// A DC level is shown for a short fixed interval; there is no frequency to choose.
const DC_DURATION_S: f64 = 1.0e-3;

impl Circuit for DividerPage {
    type Input = DividerInput;
    type Op = DividerOperatingPoint;
    type Output = Fixed;

    const BREADCRUMB: &'static str = "RC FILTER LAB / CALCULATE / DIV";
    const RESULTS_TITLE: &'static str = "DC OPERATING POINT";
    const RESULTS_HEIGHT: Option<f32> = None;
    const WAVEFORM: bool = true;
    const AC_SWEEP: bool = false;
    const FIELDS: &'static [FieldSpec] = &[
        FieldSpec::new("vin", "Supply voltage", "V1 Supply (V)", || {
            DividerInput::default().supply_v()
        }),
        FieldSpec::new("r1", "R1 resistance", "R1 Resistance (Ω)", || {
            DividerInput::default().r1_ohm()
        }),
        FieldSpec::new("r2", "R2 resistance", "R2 Resistance (Ω)", || {
            DividerInput::default().r2_ohm()
        }),
    ];
    const OUTPUTS: &'static [Fixed] = &[Fixed::Only];

    fn default_output() -> Fixed {
        Fixed::Only
    }

    fn schematic_file(_: Fixed) -> &'static str {
        drawings::divider::schematic_file()
    }

    fn subtitle(_: Fixed) -> &'static str {
        drawings::divider::subtitle()
    }

    fn part_keys(_: Fixed) -> &'static [(&'static str, &'static str)] {
        drawings::divider::part_keys()
    }

    fn build(f: &Fields, _: Fixed) -> DividerInput {
        DividerInput::new(f.get("vin"), f.get("r1"), f.get("r2"))
    }

    fn validate(input: &DividerInput) -> Result<(), String> {
        input.validate()
    }

    fn operating_point(input: &DividerInput, _hz: f64) -> Result<DividerOperatingPoint, String> {
        input.operating_point()
    }

    fn model(_: DividerInput) -> Option<Model> {
        None
    }

    fn waveform(input: &DividerInput) -> Option<Wave> {
        let point = input.operating_point().ok()?;
        Some(Wave {
            duration_s: DC_DURATION_S,
            traces: vec![
                WaveTrace {
                    name: "V1",
                    role: TraceRole::Source,
                    points: vec![(0.0, input.supply_v()), (DC_DURATION_S, input.supply_v())],
                },
                WaveTrace {
                    name: "Vout",
                    role: TraceRole::Output,
                    points: vec![(0.0, point.output_v), (DC_DURATION_S, point.output_v)],
                },
            ],
            levels: Vec::new(),
            tau_s: None,
        })
    }

    fn netlist(input: &DividerInput, _: &Plan) -> String {
        netlist::divider(input, DC_DURATION_S)
    }

    fn result_lines<'a, M: 'a>(
        point: DividerOperatingPoint,
        _: VoltageKind,
        lines: Column<'a, M>,
    ) -> Column<'a, M> {
        lines
            .push(text(format!("Vout: {}", si(point.output_v, "V"))).size(12))
            .push(text(format!("Current: {}", si(point.current_a, "A"))).size(12))
            .push(text(format!("VR1: {}", si(point.r1_voltage_v, "V"))).size(12))
            .push(text(format!("VR2: {}", si(point.r2_voltage_v, "V"))).size(12))
    }
}
