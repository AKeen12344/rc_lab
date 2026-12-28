//! What a page has to say about its circuit: the [`Circuit`] trait.

use super::{FieldSpec, Fields};
use crate::model::units::VoltageKind;
use crate::netlist::Plan;
use crate::plot::{Model, Wave};
use iced::widget::Column;
use std::fmt;

/// How many parts of one kind (capacitors, say) an output can have, and what it starts with.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct PartLimits {
    pub min: usize,
    pub max: usize,
    pub initial: usize,
    /// Plural, for the row label: "Capacitors".
    pub noun: &'static str,
}

/// One entry of a page's own output dropdown: what it says, and the output it selects.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Choice<O> {
    pub label: &'static str,
    pub value: O,
}

impl<O> fmt::Display for Choice<O> {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(self.label)
    }
}

/// A labeled dropdown and what it offers, given the current output.
pub type Picker<O> = (&'static str, Vec<Choice<O>>);

/// Output type for circuits with a single, fixed topology.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Fixed {
    Only,
}

impl fmt::Display for Fixed {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str("Fixed")
    }
}

pub trait Circuit: Sized + 'static {
    type Input: Copy + 'static;
    type Op: Copy + 'static;
    /// What the output is taken across (high-pass / low-pass / ...). `Fixed` if there's no choice.
    type Output: Copy + PartialEq + fmt::Display + fmt::Debug + 'static;

    const BREADCRUMB: &'static str;
    const RESULTS_TITLE: &'static str = "OPERATING POINT";
    /// Fixed height for the results box, or `None` to size to content.
    const RESULTS_HEIGHT: Option<f32>;
    /// Listed top to bottom in this order.
    const FIELDS: &'static [FieldSpec];
    /// One schematic is loaded per entry, in this order.
    const OUTPUTS: &'static [Self::Output];

    fn default_output() -> Self::Output;
    fn schematic_file(output: Self::Output) -> &'static str;

    /// For an output whose number of parts the user can change: the limits and the starting
    /// count. The page then shows an Add and a Remove button. `None` means the output has a
    /// fixed number of parts.
    fn part_limits(_output: Self::Output) -> Option<PartLimits> {
        None
    }
    /// How many of `FIELDS`, counting from the top, are in use for this output and part count.
    /// The others are hidden and left unparsed, so a spare box can hold anything.
    fn used_fields(_output: Self::Output, _parts: usize) -> usize {
        Self::FIELDS.len()
    }
    /// The drawing for this output and part count. Every count between the limits must name a
    /// layout that exists, and the tests check that they do.
    fn schematic_for(output: Self::Output, _parts: usize) -> &'static str {
        Self::schematic_file(output)
    }
    /// For an output made of several independent choices: one dropdown for each, in place
    /// of the single "Output" one. Each must contain an entry equal to the current output.
    fn pickers(_output: Self::Output) -> Vec<Picker<Self::Output>> {
        Vec::new()
    }
    /// Whether this output has a use for the field. One it has not is hidden and left
    /// unparsed, as with [`used_fields`](Self::used_fields).
    fn shows_field(_output: Self::Output, _key: &str) -> bool {
        true
    }
    /// A field that is in use but has no box of its own here: it is still parsed, unlike one
    /// [`shows_field`](Self::shows_field) rules out.
    fn hides_box(_output: Self::Output, _key: &str) -> bool {
        false
    }
    /// The drawing's parts whose names do not lead to their field by themselves (see
    /// [`crate::schematic::parts`]), each with the key of the value it shows.
    fn part_keys(_output: Self::Output) -> &'static [(&'static str, &'static str)] {
        &[]
    }
    fn subtitle(output: Self::Output) -> &'static str;
    /// Values a drawing needs that are worked out from the fields, on top of the fields
    /// themselves. The names must be the same whether or not the boxes parse.
    fn derived_values(_value: &dyn Fn(&str) -> Option<f64>) -> Vec<(&'static str, String)> {
        Vec::new()
    }
    /// When set, `OUTPUTS` holds two ways of entering the same circuit and the page offers
    /// a switch with this label, on meaning the second, in place of the output list.
    const SWITCH_LABEL: Option<&'static str> = None;
    /// The two entries of `OUTPUTS` the switch moves between, off first. A page that also
    /// picks between circuits gives the pair for the one `output` is showing.
    fn switch_pair(_output: Self::Output) -> Option<(Self::Output, Self::Output)> {
        Some((*Self::OUTPUTS.first()?, *Self::OUTPUTS.get(1)?))
    }
    /// The heading over the results.
    fn results_title(_output: Self::Output) -> &'static str {
        Self::RESULTS_TITLE
    }
    /// Called on changing to `output`. If the boxes being hidden no longer hold usable
    /// values, the key to work them out again from, through `linked_fields`.
    fn convert_from(
        _output: Self::Output,
        _value: &dyn Fn(&str) -> Option<f64>,
    ) -> Option<&'static str> {
        None
    }
    /// Why the drawing cannot stand for this circuit when QSPICE netlists it, if it cannot.
    fn drawing_gap(_input: &Self::Input) -> Option<&'static str> {
        None
    }
    /// Fields that follow from one another: after the box `changed` is edited, the new text
    /// for the others. Nothing is returned while the edit does not make sense yet.
    fn linked_fields(
        _changed: &str,
        _value: &dyn Fn(&str) -> Option<f64>,
    ) -> Vec<(&'static str, String)> {
        Vec::new()
    }

    fn build(fields: &Fields, output: Self::Output) -> Self::Input;
    fn validate(input: &Self::Input) -> Result<(), String>;
    fn operating_point(input: &Self::Input, frequency_hz: f64) -> Result<Self::Op, String>;
    /// The curve the Bode plot or impedance plane draws, or `None` for a page that has none.
    fn model(input: Self::Input) -> Option<Model>;
    /// A page whose answer is a waveform over time instead of a response over frequency draws
    /// it in place of the plot: it sets this, and gives the waveform for each valid input.
    const WAVEFORM: bool = false;
    /// Whether to show a plot beside the controls. Without one, the schematic is the main panel.
    const SHOW_PLOT: bool = true;
    fn waveform(_input: &Self::Input) -> Option<Wave> {
        None
    }
    /// Whether the circuit has a meaningful frequency sweep. A rectifier does not: its diodes
    /// make it nonlinear, so only the waveform in QSPICE is offered.
    const AC_SWEEP: bool = true;
    /// The SPICE netlist for this circuit, to run in QSPICE.
    fn netlist(input: &Self::Input, plan: &Plan) -> String;

    /// Append the result lines (under `RESULTS_TITLE`) for a valid operating point.
    fn result_lines<'a, M: 'a>(
        op: Self::Op,
        kind: VoltageKind,
        lines: Column<'a, M>,
    ) -> Column<'a, M>;
}
