//! What a calculator page holds, and what its messages do to it.

use super::rolled::diode_kind_of;
use super::{Circuit, FieldKind, Fields};
use crate::model::supply::DiodeKind;
use crate::model::units::{convert_text, format_prefixed, parse_scaled, parse_si, VoltageKind};
use crate::netlist::Analysis;
use crate::plot::{PlotEvent, PlotView};
use crate::schematic::Schematic;
use crate::ui::SchematicCache;
use std::collections::HashMap;

#[derive(Debug, Clone)]
pub enum CalcMsg<O> {
    /// New text for `FIELDS[index]`.
    Field(usize, String),
    Output(O),
    /// One more part in the current output's network.
    AddPart,
    /// One part fewer.
    RemovePart,
    Plot(PlotEvent),
    /// Run this page's circuit in QSPICE. The app handles it; the page ignores it.
    Simulate(Analysis),
    /// Roll the page's drawing into a .qsch with the inputs filled in. The app handles
    /// it; the page ignores it.
    RollQsch,
    /// The voltage unit picker changed. The app applies it to every calculator.
    VoltageKind(VoltageKind),
    /// Navigation requests, for whoever hosts the page to act on.
    Back,
    OpenGuide,
}

/// What the page needs to know about QSPICE to draw its buttons.
#[derive(Clone, Copy)]
pub struct SimUi<'a> {
    pub available: bool,
    pub status: &'a str,
    /// Who made the last netlist that was run.
    pub source: &'a str,
}

pub struct CalcState<C: Circuit> {
    pub(super) texts: Vec<String>,
    pub(super) output: C::Output,
    pub(super) voltage_kind: VoltageKind,
    pub(super) error: Option<String>,
    pub(super) operating_point: Option<C::Op>,
    pub(super) parsed: Option<(C::Input, f64)>,
    pub(super) plot_ui: PlotView,
    /// The part count of each entry of `C::OUTPUTS`, kept separately so that switching away
    /// and back does not lose it. 0 where the output has no [`Circuit::part_limits`].
    parts: Vec<usize>,
    /// Every drawing the page can show, by file name: each output at each part count.
    pub(super) schematics: HashMap<&'static str, Result<Schematic, String>>,
    /// Shown if a drawing is somehow not in `schematics`.
    pub(super) missing: Result<Schematic, String>,
    /// Caches the rendered drawing handle between frames.
    pub(super) schematic_cache: SchematicCache,
}

impl<C: Circuit> CalcState<C> {
    pub fn new() -> Self {
        let mut s = Self {
            texts: C::FIELDS
                .iter()
                .map(|f| format_prefixed((f.default_si)() / f.scale))
                .collect(),
            output: C::default_output(),
            voltage_kind: VoltageKind::Rms,
            error: None,
            operating_point: None,
            parsed: None,
            plot_ui: PlotView::default(),
            parts: C::OUTPUTS
                .iter()
                .map(|o| C::part_limits(*o).map_or(0, |l| l.initial))
                .collect(),
            schematics: HashMap::new(),
            missing: Err("There is no drawing for this circuit.".into()),
            schematic_cache: SchematicCache::new(),
        };
        s.refresh();
        s
    }

    /// The file name of every drawing: each output at every count it allows.
    #[cfg(test)]
    pub(super) fn drawings() -> Vec<&'static str> {
        let mut files = Vec::new();
        for output in C::OUTPUTS {
            match C::part_limits(*output) {
                Some(l) => files.extend((l.min..=l.max).map(|n| C::schematic_for(*output, n))),
                None => files.push(C::schematic_for(*output, 0)),
            }
        }
        files.sort_unstable();
        files.dedup();
        files
    }

    /// The position of the current output in `OUTPUTS`. The output always comes from
    /// `OUTPUTS` — the default, the pickers and the switch — and the `healthy` test checks
    /// that the pickers only offer entries of `OUTPUTS`, so this cannot miss.
    fn output_index(&self) -> usize {
        C::OUTPUTS
            .iter()
            .position(|o| *o == self.output)
            .expect("the output is always one of OUTPUTS")
    }

    /// The part count of the current output, 0 if it has none to change.
    pub(super) fn parts_now(&self) -> usize {
        self.parts[self.output_index()]
    }

    fn used_fields(&self) -> usize {
        C::used_fields(self.output, self.parts_now()).min(C::FIELDS.len())
    }

    /// Is `FIELDS[index]` on screen, and so parsed?
    pub(super) fn field_in_use(&self, index: usize) -> bool {
        index < self.used_fields() && C::shows_field(self.output, C::FIELDS[index].key)
    }

    /// Does `FIELDS[index]` have a box on screen?
    pub(super) fn box_shown(&self, index: usize) -> bool {
        self.field_in_use(index) && !C::hides_box(self.output, C::FIELDS[index].key)
    }

    /// Does this message move the curve? Derived from the field table, so there is no second
    /// list to keep in sync.
    pub fn changes_curve(msg: &CalcMsg<C::Output>) -> bool {
        match msg {
            CalcMsg::Field(i, _) => C::FIELDS.get(*i).is_some_and(|f| f.affects_curve),
            CalcMsg::Output(_) | CalcMsg::AddPart | CalcMsg::RemovePart => true,
            CalcMsg::Plot(_)
            | CalcMsg::Simulate(_)
            | CalcMsg::RollQsch
            | CalcMsg::VoltageKind(_)
            | CalcMsg::Back
            | CalcMsg::OpenGuide => false,
        }
    }

    /// Applies the message. Returns true when the curve changed, so the caller can restart
    /// the plot's progressive refinement.
    pub fn update(&mut self, msg: CalcMsg<C::Output>) -> bool {
        let changes = Self::changes_curve(&msg);
        match msg {
            CalcMsg::Field(i, v) => {
                if let Some(slot) = self.texts.get_mut(i) {
                    *slot = v;
                }
                self.follow(i);
                self.refresh();
            }
            CalcMsg::Output(o) => {
                self.output = o;
                if let Some(key) = C::convert_from(o, &|key| self.number(key)) {
                    if let Some(i) = C::FIELDS.iter().position(|f| f.key == key) {
                        self.follow(i);
                    }
                }
                self.refresh();
            }
            CalcMsg::AddPart => self.resize(1),
            CalcMsg::RemovePart => self.resize(-1),
            CalcMsg::Plot(e) => self.plot_ui.apply(e),
            // Handled by the host, which owns navigation and the shared voltage unit.
            CalcMsg::Simulate(_)
            | CalcMsg::RollQsch
            | CalcMsg::VoltageKind(_)
            | CalcMsg::Back
            | CalcMsg::OpenGuide => {}
        }
        if changes {
            self.plot_ui.view = None; // recenter on the new curve
        }
        changes
    }

    /// Add or remove a part from the current output, within its limits.
    fn resize(&mut self, by: isize) {
        let Some(limits) = C::part_limits(self.output) else {
            return;
        };
        let i = self.output_index();
        let n = self.parts[i].saturating_add_signed(by);
        self.parts[i] = n.clamp(limits.min, limits.max);
        self.refresh();
    }

    /// The page's diode type, if it has a diode field and its box holds a known drop.
    pub fn diode_kind(&self) -> Option<DiodeKind> {
        let (i, _) = C::FIELDS
            .iter()
            .enumerate()
            .find(|(_, f)| f.kind == FieldKind::Diode)?;
        diode_kind_of(&self.texts[i])
    }

    /// The file the page is showing right now.
    pub(super) fn current_drawing(&self) -> &'static str {
        C::schematic_for(self.output, self.parts_now())
    }

    /// The number in the box for `key`, if it holds one.
    pub(super) fn number(&self, key: &str) -> Option<f64> {
        let i = C::FIELDS.iter().position(|f| f.key == key)?;
        parse_si(&self.texts[i]).map(|p| p.value)
    }

    pub(super) fn derived_values(&self) -> Vec<(&'static str, String)> {
        C::derived_values(&|key| self.number(key))
    }

    /// Rewrite the boxes that follow from the one just edited.
    fn follow(&mut self, edited: usize) {
        let Some(spec) = C::FIELDS.get(edited) else {
            return;
        };
        for (key, text) in C::linked_fields(spec.key, &|key| self.number(key)) {
            if let Some(i) = C::FIELDS.iter().position(|f| f.key == key) {
                self.texts[i] = text;
            }
        }
    }

    pub fn set_voltage_kind(&mut self, kind: VoltageKind) {
        for (spec, text) in C::FIELDS.iter().zip(self.texts.iter_mut()) {
            if spec.kind == FieldKind::Voltage {
                *text = convert_text(text, self.voltage_kind, kind);
            }
        }
        self.voltage_kind = kind;
        self.refresh();
    }

    fn parse_fields(&self) -> Result<Fields, String> {
        let mut values = Vec::with_capacity(C::FIELDS.len());
        for (i, (spec, text)) in C::FIELDS.iter().zip(&self.texts).enumerate() {
            if !self.field_in_use(i) {
                values.push(0.0);
                continue;
            }
            // A bare number is in the unit the box shows (µF, mH, ...). One with a prefix or
            // unit (`100n`, `4.7kΩ`) is already in base units.
            let value = match spec.kind {
                FieldKind::Voltage => parse_si(text).map(|p| self.voltage_kind.to_rms(p.value)),
                _ => parse_scaled(text, spec.scale),
            };
            values.push(value.ok_or_else(|| format!("{} must be a valid number", spec.name))?);
        }
        Ok(Fields {
            specs: C::FIELDS,
            values,
            parts: self.parts_now(),
        })
    }

    fn read_input(&self) -> Result<(C::Input, f64), String> {
        let fields = self.parse_fields()?;
        let input = C::build(&fields, self.output);
        C::validate(&input)?;
        let frequency = fields.frequency();
        if !frequency.is_finite() || frequency <= 0.0 {
            return Err("Frequency must be greater than zero.".into());
        }
        Ok((input, frequency))
    }

    fn refresh(&mut self) {
        match self.read_input() {
            Ok((input, frequency)) => {
                self.parsed = Some((input, frequency));
                match C::operating_point(&input, frequency) {
                    Ok(op) => {
                        self.operating_point = Some(op);
                        self.error = None;
                    }
                    Err(error) => {
                        self.operating_point = None;
                        self.error = Some(error);
                    }
                }
            }
            Err(error) => {
                self.error = Some(error);
                self.operating_point = None;
                self.parsed = None;
            }
        }
        self.ensure_drawing();
    }

    /// The drawing the page is showing right now, loaded the first time it is needed. A page
    /// only ever shows one drawing at a time, so loading every drawing of every output and
    /// part count up front made startup parse all of them for calculators never visited.
    fn ensure_drawing(&mut self) {
        let file = self.current_drawing();
        if !self.schematics.contains_key(file) {
            self.schematics.insert(file, Schematic::load(file));
        }
    }
}
