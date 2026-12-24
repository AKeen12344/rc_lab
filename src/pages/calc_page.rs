//! The generic calculator page.
//!
//! RC, RL, LCR and the AC+DC network used to be four hand-copied state structs. They only
//! differ in *data*: which fields they have, how those map onto the electrical model, and how
//! the results read. A circuit describes that by implementing [`Circuit`]; [`CalcState`]
//! and [`view`] do everything else (parsing, validation, plot state, voltage-unit switching,
//! schematic placeholders, layout).
//!
//! Nothing here knows the application's `Message` or `Page`: the view returns `CalcMsg`s
//! (including `Back` and `OpenGuide`) and the host maps them. `registry.rs` lists the circuits.
//!
//! The field table (`Circuit::FIELDS`) is the single source of truth for a page's inputs: the
//! widgets, the schematic placeholders, the defaults and "does editing this change the curve?"
//! are all derived from it.
use crate::model::supply::DiodeKind;
use crate::model::units::{
    convert_text, format_prefixed, format_value, parse_scaled, parse_si, VoltageKind,
};
use crate::netlist::{Analysis, Plan};
use crate::plot::{Model, PlotEvent, PlotView, Wave};
use crate::schematic::{parts, Schematic};
use crate::simulator::netlister::SimJob;
use crate::ui::{
    diode_row, inline_field, page_shell, plot_canvas, plot_panel, schematic_view, side_panel,
    voltage_row, wave_canvas, SchematicCache, ERROR_RED, LABEL_WIDTH,
};
use iced::{
    widget::{button, column, container, pick_list, row, text, toggler, Column},
    Alignment, Element, Fill, Length, Theme,
};
use std::collections::HashMap;
use std::f64::consts::SQRT_2;
use std::fmt;

// ---------------------------------------------------------------------------
// Field table
// ---------------------------------------------------------------------------

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum FieldKind {
    /// Operating frequency in Hz. Moves the marker on the plot, never the curve.
    Frequency,
    /// Source amplitude; shown with the RMS / peak / p-p / average picker.
    Voltage,
    /// A diode type; shown as a dropdown of [`DiodeKind`], whose drop fills the box.
    Diode,
    Plain,
}

#[derive(Debug, Clone, Copy)]
pub struct FieldSpec {
    /// Placeholder name in the schematic JSON (`{key}`) and the lookup key for [`Fields::get`].
    pub key: &'static str,
    /// Name used in error messages ("Resistance must be a valid number").
    pub name: &'static str,
    /// Row label, including its unit as typed by the user.
    pub label: &'static str,
    /// Heading the field is listed under.
    pub group: &'static str,
    pub kind: FieldKind,
    /// Typed unit → SI. 1e-6 for fields entered in µF, 1e-3 for mH.
    pub scale: f64,
    /// Does editing this field move the curve itself (so the plot re-centers and re-sharpens)?
    pub affects_curve: bool,
    /// Initial value in SI units. Points at the model's `Default`, so it cannot drift.
    pub default_si: fn() -> f64,
}

pub const SETTINGS: &str = "SETTINGS";

impl FieldSpec {
    /// An ordinary component value. Editing it changes the curve; opt out with [`no_curve`].
    pub const fn new(
        key: &'static str,
        name: &'static str,
        label: &'static str,
        default_si: fn() -> f64,
    ) -> Self {
        Self {
            key,
            name,
            label,
            group: SETTINGS,
            kind: FieldKind::Plain,
            scale: 1.0,
            affects_curve: true,
            default_si,
        }
    }

    pub const fn frequency(default_hz: fn() -> f64) -> Self {
        Self {
            kind: FieldKind::Frequency,
            affects_curve: false,
            ..Self::new("frequency", "Frequency", "Frequency (Hz)", default_hz)
        }
    }

    /// Overrides the row label, so a field can name the schematic element it drives
    /// (for example `V1 Frequency (Hz)`).
    pub const fn labeled(mut self, label: &'static str) -> Self {
        self.label = label;
        self
    }

    /// `default_rms` is in volts RMS; the field starts out in RMS mode.
    pub const fn voltage(name: &'static str, default_rms: fn() -> f64) -> Self {
        Self {
            kind: FieldKind::Voltage,
            affects_curve: false,
            ..Self::new("voltage", name, "Voltage (V)", default_rms)
        }
    }

    /// The box holds the drop in volts; the row shows a dropdown that fills it.
    pub const fn diode(name: &'static str, default_drop: fn() -> f64) -> Self {
        Self {
            kind: FieldKind::Diode,
            ..Self::new("diode", name, "Diode", default_drop)
        }
    }

    pub const fn scale(mut self, scale: f64) -> Self {
        self.scale = scale;
        self
    }

    pub const fn group(mut self, group: &'static str) -> Self {
        self.group = group;
        self
    }

    /// Editing this moves an operating point, not the curve (e.g. a DC supply level).
    pub const fn no_curve(mut self) -> Self {
        self.affects_curve = false;
        self
    }
}

/// Parsed field values in SI units, in `FIELDS` order. The voltage field is already RMS.
pub struct Fields {
    specs: &'static [FieldSpec],
    /// In `FIELDS` order. A field the page is not showing (see [`Circuit::used_fields`]) is 0.
    values: Vec<f64>,
    parts: usize,
}

impl Fields {
    /// Panics on an unknown key. That is a typo in a `Circuit` impl, and the tests build
    /// every page, so it cannot reach a user.
    pub fn get(&self, key: &str) -> f64 {
        match self.specs.iter().position(|s| s.key == key) {
            Some(i) => self.values[i],
            None => panic!("no field with key `{key}`"),
        }
    }

    /// How many parts the user has chosen, for a circuit with [`Circuit::part_limits`]; 0 for
    /// every other circuit.
    pub fn parts(&self) -> usize {
        self.parts
    }

    /// The frequency to mark on the plot. A circuit with no frequency field (a DC step) gets
    /// 1 Hz, which nothing it shows depends on.
    fn frequency(&self) -> f64 {
        self.specs
            .iter()
            .position(|s| s.kind == FieldKind::Frequency)
            .map_or(1.0, |i| self.values[i])
    }
}

// ---------------------------------------------------------------------------
// Circuit description
// ---------------------------------------------------------------------------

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

// ---------------------------------------------------------------------------
// Messages and state
// ---------------------------------------------------------------------------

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
    texts: Vec<String>,
    output: C::Output,
    voltage_kind: VoltageKind,
    error: Option<String>,
    operating_point: Option<C::Op>,
    parsed: Option<(C::Input, f64)>,
    plot_ui: PlotView,
    /// The part count of each entry of `C::OUTPUTS`, kept separately so that switching away
    /// and back does not lose it. 0 where the output has no [`Circuit::part_limits`].
    parts: Vec<usize>,
    /// Every drawing the page can show, by file name: each output at each part count.
    schematics: HashMap<&'static str, Result<Schematic, String>>,
    /// Shown if a drawing is somehow not in `schematics`.
    missing: Result<Schematic, String>,
    /// Caches the rendered drawing handle between frames.
    schematic_cache: SchematicCache,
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
    fn drawings() -> Vec<&'static str> {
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
    fn parts_now(&self) -> usize {
        self.parts[self.output_index()]
    }

    fn used_fields(&self) -> usize {
        C::used_fields(self.output, self.parts_now()).min(C::FIELDS.len())
    }

    /// Is `FIELDS[index]` on screen, and so parsed?
    fn field_in_use(&self, index: usize) -> bool {
        index < self.used_fields() && C::shows_field(self.output, C::FIELDS[index].key)
    }

    /// Does `FIELDS[index]` have a box on screen?
    fn box_shown(&self, index: usize) -> bool {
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
    fn current_drawing(&self) -> &'static str {
        C::schematic_for(self.output, self.parts_now())
    }

    /// What a rolled .qsch fills the placeholders with: the values as QSPICE reads them.
    /// The source rolls in as a whole SINE line — QSPICE takes the DC offset and the peak
    /// amplitude positionally, and the drawn label shows neither — so the voltage is read
    /// back, converted to the peak Vamp takes, and the frequency rides along with it.
    pub fn roll_values(&self) -> Vec<(String, String)> {
        let mut out: Vec<(String, String)> = C::FIELDS
            .iter()
            .zip(&self.texts)
            .enumerate()
            .filter(|(i, _)| self.field_in_use(*i))
            .map(|(_, pair)| pair)
            .map(|(spec, text)| (spec.key.to_owned(), schematic_text(spec, text)))
            .collect();
        out.push(("source".into(), self.roll_source()));
        out.extend(
            self.derived_values()
                .into_iter()
                .map(|(key, value)| (key.to_owned(), value)),
        );
        if let Some(kind) = self.diode_kind() {
            out.push(("diode_type".into(), kind.short().into()));
        }
        for (_, value) in &mut out {
            *value = qspice_text(value);
        }
        for (part, key) in C::part_keys(self.output) {
            if let Some(value) = out.iter().find(|(k, _)| k == key).map(|(_, v)| v.clone()) {
                out.push(((*part).to_owned(), value));
            }
        }
        out
    }

    /// The label the drawing shows for the source: the voltage as `<v>V` with the kind's
    /// suffix (`1V`, `1Vpk`, `1Vpp`, `1Vavg`), and the frequency with Hz on a line of its
    /// own. The sine shape is the symbol in the middle, so the text leaves the waveform
    /// out, and the DC offset is zero here, so it is left out as well.
    pub fn source_text(&self) -> String {
        let (voltage, frequency) = self.source_display();
        format!("{voltage}V{}\n{frequency} Hz", self.voltage_kind.unit())
    }

    /// The source line a rolled .qsch carries. `SIN` is QSPICE's short name for SINE, and
    /// its `Voffset Vamp Freq` fields are positional, so the zero offset has to come back
    /// even though the drawing never shows it.
    fn roll_source(&self) -> String {
        let (voltage, frequency) = self.source_display();
        let amp = parse_si(&voltage)
            .map(|p| format_value(self.voltage_kind.to_rms(p.value) * SQRT_2))
            .unwrap_or(voltage);
        format!("SIN 0 {amp} {frequency}")
    }

    /// The number in the box for `key`, if it holds one.
    fn number(&self, key: &str) -> Option<f64> {
        let i = C::FIELDS.iter().position(|f| f.key == key)?;
        parse_si(&self.texts[i]).map(|p| p.value)
    }

    fn derived_values(&self) -> Vec<(&'static str, String)> {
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

    /// The voltage and frequency fields' display text, in that order. Every circuit has one
    /// frequency and at most one AC voltage (the healthy test pins this down).
    fn source_display(&self) -> (String, String) {
        let mut voltage = String::new();
        let mut frequency = String::new();
        for (spec, text) in C::FIELDS.iter().zip(&self.texts) {
            match spec.kind {
                FieldKind::Voltage => voltage = schematic_text(spec, text),
                FieldKind::Frequency => frequency = schematic_text(spec, text),
                _ => {}
            }
        }
        (voltage, frequency)
    }

    /// The page's drawing rolled into a .qsch with the inputs filled in, ready to open
    /// in QSPICE.
    pub fn roll(&self) -> Result<(&'static str, Vec<u8>), String> {
        let file = self.current_drawing();
        let rolled = self.roll_values();
        let refs: Vec<(&str, &str)> = rolled
            .iter()
            .map(|(k, v)| (k.as_str(), v.as_str()))
            .collect();
        crate::schematic::roll(file, &refs).map(|bytes| (file, bytes))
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

    /// The netlist for the values now on the page: an AC sweep over the plotted span, or ten
    /// cycles of the entered frequency and voltage.
    pub fn netlist(&self, analysis: Analysis) -> Result<String, String> {
        let (input, frequency_hz) = self.parsed.ok_or_else(|| {
            self.error
                .clone()
                .unwrap_or_else(|| "The inputs are not valid.".into())
        })?;
        // Only the AC sweep uses this, so a page without a curve gets a placeholder span.
        let sweep_hz = C::model(input).map_or((frequency_hz / 10.0, frequency_hz * 10.0), |m| {
            m.sweep_hz(frequency_hz)
        });
        Ok(C::netlist(
            &input,
            &Plan {
                analysis,
                frequency_hz,
                sweep_hz,
            },
        ))
    }

    /// What a simulate button needs: the netlist above, and the filled-in drawing for QSPICE
    /// to netlist in its place.
    pub fn sim_job(&self, analysis: Analysis) -> Result<SimJob, String> {
        let builtin = self.netlist(analysis)?;
        let gap = self.parsed.and_then(|(input, _)| C::drawing_gap(&input));
        let drawing = match gap {
            Some(why) => Err(why.to_string()),
            None => self.drawing_for(analysis),
        };
        Ok(SimJob { builtin, drawing })
    }

    fn drawing_for(&self, analysis: Analysis) -> Result<Vec<u8>, String> {
        let mut values = self.roll_values();
        // For a sweep the source is its AC magnitude, the entered voltage as RMS.
        if analysis == Analysis::Ac {
            let (voltage, _) = self.source_display();
            if let Some(v) = parse_si(&voltage) {
                let ac = format!("AC ={}", self.voltage_kind.to_rms(v.value));
                for (key, value) in &mut values {
                    if key == "source" {
                        value.clone_from(&ac);
                    }
                }
            }
        }
        let refs: Vec<(&str, &str)> = values
            .iter()
            .map(|(k, v)| (k.as_str(), v.as_str()))
            .collect();
        let bytes = crate::schematic::roll(self.current_drawing(), &refs)
            .map_err(|_| "there is no usable drawing for this circuit yet".to_string())?;
        netlistable(&bytes)?;
        Ok(bytes)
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

// ---------------------------------------------------------------------------
// View
// ---------------------------------------------------------------------------

/// What the schematic shows for a field. Input with a prefix (`100n`) is normalised to the
/// same short base-SI form, so `100n` and `0.1µF` both draw as `100n`. A bare number or junk
/// is shown as typed.
fn schematic_text(spec: &FieldSpec, typed: &str) -> String {
    match parse_si(typed) {
        // Anything that parses draws in engineering notation, so 0.001 shows as 1m and
        // 1500 as 1.5k whether or not a prefix was typed. The drawing is a summary of
        // the circuit, not a copy of the input boxes.
        Some(p) => format_prefixed(p.value / spec.scale),
        None => typed.to_string(),
    }
}

/// Whether QSPICE can be given this rolled drawing: no part left without a value, and no 0 Ω
/// resistor, which SPICE rejects.
fn netlistable(bytes: &[u8]) -> Result<(), String> {
    let doc = qs_viewer::parse::parse(bytes).map_err(|e| e.to_string())?;
    for (name, value) in parts::of(&doc) {
        if parts::is_stand_in(value) {
            return Err(format!("the drawing's {name} has no value from this page"));
        }
        if name.starts_with('R') && parse_si(value).is_some_and(|p| p.value == 0.0) {
            return Err(format!("{name} is 0 Ω, which QSPICE cannot simulate"));
        }
    }
    Ok(())
}

/// Engineering notation as QSPICE reads it. SPICE ignores case, so `M` would be milli and mega
/// has to be `Meg`; micro is written `u`.
fn qspice_text(value: &str) -> String {
    let words: Vec<String> = value
        .split(' ')
        .map(|word| match word.strip_suffix('M') {
            Some(number) if number.parse::<f64>().is_ok() => format!("{number}Meg"),
            _ => word.replace('µ', "u"),
        })
        .collect();
    words.join(" ")
}

/// The diode type a field box holds, read back from its drop.
fn diode_kind_of(text: &str) -> Option<DiodeKind> {
    parse_si(text).and_then(|p| DiodeKind::from_drop(p.value))
}

fn output_picker<'a, C: Circuit>(selected: C::Output) -> Element<'a, CalcMsg<C::Output>> {
    row![
        container(text("Output").size(12)).width(Length::Fixed(LABEL_WIDTH)),
        pick_list(C::OUTPUTS, Some(selected), CalcMsg::Output)
            .text_size(13)
            .padding(6)
            .width(Fill),
    ]
    .spacing(6)
    .align_y(Alignment::Center)
    .into()
}

/// A switch between the two entries of [`Circuit::switch_pair`].
fn output_switch<'a, C: Circuit>(
    label: &'static str,
    selected: C::Output,
) -> Element<'a, CalcMsg<C::Output>> {
    let Some((first, second)) = C::switch_pair(selected) else {
        // SWITCH_LABEL on a page without two outputs: a disabled switch, never a panic.
        return toggler(false).label(label).text_size(13).into();
    };
    toggler(second == selected)
        .label(label)
        .text_size(13)
        .on_toggle(move |on| CalcMsg::Output(if on { second } else { first }))
        .into()
}

fn choice_picker<'a, O: Copy + PartialEq + 'static>(
    (label, choices): Picker<O>,
    selected: O,
) -> Element<'a, CalcMsg<O>> {
    let current = choices.iter().find(|c| c.value == selected).copied();
    row![
        container(text(label).size(12)).width(Length::Fixed(LABEL_WIDTH)),
        pick_list(choices, current, |c| CalcMsg::Output(c.value))
            .text_size(13)
            .padding(6)
            .width(Fill),
    ]
    .spacing(6)
    .align_y(Alignment::Center)
    .into()
}

/// "Capacitors  3  [Remove] [Add]", with each button off at its limit.
fn parts_row<'a, O: Clone + 'a>(limits: PartLimits, count: usize) -> Element<'a, CalcMsg<O>> {
    row![
        container(text(limits.noun).size(12)).width(Length::Fixed(LABEL_WIDTH)),
        text(count.to_string()).size(13).width(Length::Fixed(24.0)),
        button("Remove")
            .style(button::secondary)
            .on_press_maybe((count > limits.min).then_some(CalcMsg::RemovePart)),
        button("Add")
            .style(button::secondary)
            .on_press_maybe((count < limits.max).then_some(CalcMsg::AddPart)),
    ]
    .spacing(6)
    .align_y(Alignment::Center)
    .into()
}

pub fn view<'a, C: Circuit>(
    state: &'a CalcState<C>,
    theme: &Theme,
    refine_step: u8,
    sim: SimUi<'a>,
) -> Element<'a, CalcMsg<C::Output>> {
    // Plot: the response over frequency, or for a rectifier the waveforms over time.
    let plot = if C::WAVEFORM {
        let wave = state.parsed.and_then(|(input, _)| C::waveform(&input));
        plot_panel(
            wave_canvas(wave, state.plot_ui, CalcMsg::Plot),
            "WAVEFORMS",
            state.plot_ui,
            crate::MAX_STEP,
            CalcMsg::Plot(PlotEvent::View(None)),
        )
    } else {
        let model = state.parsed.and_then(|(input, _)| C::model(input));
        let canvas = plot_canvas(
            model,
            state.parsed.map(|(_, f)| f),
            state.plot_ui,
            refine_step,
            CalcMsg::Plot,
        );
        plot_panel(
            canvas,
            model.map_or("BODE RESPONSE", |m| m.panel_title()),
            state.plot_ui,
            refine_step,
            CalcMsg::Plot(PlotEvent::View(None)),
        )
    };

    // Schematic, filled from the same table as the inputs below.
    let shown: Vec<String> = C::FIELDS
        .iter()
        .zip(&state.texts)
        .map(|(spec, text)| schematic_text(spec, text))
        .collect();
    let mut values: Vec<(&str, &str)> = C::FIELDS
        .iter()
        .zip(&shown)
        .map(|(spec, text)| (spec.key, text.as_str()))
        .collect();
    values.push(("voltage_kind", state.voltage_kind.short()));
    if let Some(kind) = state.diode_kind() {
        values.push(("diode_type", kind.short()));
    }
    let source = state.source_text();
    values.push(("source", source.as_str()));
    let derived = state.derived_values();
    values.extend(derived.iter().map(|(key, value)| (*key, value.as_str())));
    for (part, key) in C::part_keys(state.output) {
        if let Some(&(_, value)) = values.iter().find(|(k, _)| k == key) {
            values.push((part, value));
        }
    }
    let file = C::schematic_for(state.output, state.parts_now());
    let drawing = state.schematics.get(file).unwrap_or(&state.missing);
    let schematic = schematic_view(&state.schematic_cache, drawing, theme, &values);

    // Inputs
    let mut inputs: Column<'a, CalcMsg<C::Output>> = column![].spacing(8).width(Fill);
    let mut group = "";
    let fields = C::FIELDS.iter().zip(&state.texts).enumerate();
    for (i, (spec, value)) in fields.filter(|(i, _)| state.field_in_use(*i)) {
        if spec.group != group {
            inputs = inputs.push(text(spec.group).size(17));
            if group.is_empty() {
                let pickers = C::pickers(state.output);
                if let Some(label) = C::SWITCH_LABEL {
                    inputs = inputs.push(output_switch::<C>(label, state.output));
                } else if pickers.is_empty() && C::OUTPUTS.len() > 1 {
                    inputs = inputs.push(output_picker::<C>(state.output));
                }
                for picker in pickers {
                    inputs = inputs.push(choice_picker(picker, state.output));
                }
                if let Some(limits) = C::part_limits(state.output) {
                    inputs = inputs.push(parts_row(limits, state.parts_now()));
                }
            }
            group = spec.group;
        }
        if !state.box_shown(i) {
            continue;
        }
        let on_change = move |v: String| CalcMsg::Field(i, v);
        inputs = inputs.push(match spec.kind {
            FieldKind::Voltage => {
                voltage_row(value, state.voltage_kind, on_change, CalcMsg::VoltageKind)
            }
            FieldKind::Diode => diode_row(
                diode_kind_of(value).unwrap_or(DiodeKind::Silicon),
                move |k| on_change(format_value(k.drop())),
            ),
            _ => inline_field(spec.label, value, on_change),
        });
    }

    // Results
    let mut lines = column![text(C::results_title(state.output)).size(13)].spacing(5);
    if let Some(err) = &state.error {
        lines = lines.push(text(err).size(12).color(ERROR_RED));
    } else if let Some(op) = state.operating_point {
        lines = C::result_lines(op, state.voltage_kind, lines);
    }
    let mut results = container(lines).padding(8).width(Fill);
    if let Some(h) = C::RESULTS_HEIGHT {
        results = results.height(Length::Fixed(h));
    }

    let actions = row![
        button("Back").on_press(CalcMsg::Back),
        button("Input guide")
            .style(button::secondary)
            .on_press(CalcMsg::OpenGuide),
    ]
    .spacing(8);

    // QSPICE: the same values as above, as a sweep or as a waveform at the entered frequency.
    let run = |label: &'static str, analysis| {
        button(label)
            .style(button::secondary)
            .on_press_maybe(sim.available.then_some(CalcMsg::Simulate(analysis)))
    };
    let ac_sweep = button("AC sweep")
        .style(button::secondary)
        .on_press_maybe((sim.available && C::AC_SWEEP).then_some(CalcMsg::Simulate(Analysis::Ac)));
    let status = if sim.status.is_empty() && !sim.available {
        "QSPICE needs Windows and an install (the Q button, top right)."
    } else {
        sim.status
    };
    let roll = button("Roll .qsch")
        .style(button::secondary)
        .on_press(CalcMsg::RollQsch);
    let qspice = column![
        text("QSPICE").size(13),
        row![ac_sweep, run("Waveform", Analysis::Transient), roll].spacing(8),
        text(status).size(12).style(text::secondary),
        text(sim.source).size(12).style(text::secondary),
    ]
    .spacing(6);

    let side = side_panel(
        column![schematic, inputs, results, qspice, actions]
            .spacing(14)
            .width(Fill),
    );

    page_shell(
        C::BREADCRUMB,
        C::subtitle(state.output),
        CalcMsg::Back,
        plot,
        side,
    )
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::model::lcr::LcrOutput;
    use crate::pages::{
        bjt_page::{BjtPage, Polarity, Setup, Timing},
        caps_page::CapsPage,
        coupled_page::CoupledPage,
        inds_page::IndsPage,
        lcr_page::LcrPage,
        rc_page::RcPage,
        rl_page::RlPage,
        supply_page::SupplyPage,
        transformer_page::TransformerPage,
        xc_page::XcPage,
        xl_page::XlPage,
        xlcr_page::XlcrPage,
    };

    fn healthy<C: Circuit>() {
        let s = CalcState::<C>::new();
        assert!(
            s.error.is_none(),
            "default inputs should be valid: {:?}",
            s.error
        );
        assert!(s.parsed.is_some() && s.operating_point.is_some());
        // Table sanity: unique keys, exactly one frequency field and at most one AC voltage.
        let keys: std::collections::HashSet<_> = C::FIELDS.iter().map(|f| f.key).collect();
        assert_eq!(keys.len(), C::FIELDS.len());
        let count = |kind| C::FIELDS.iter().filter(|f| f.kind == kind).count();
        assert!(count(FieldKind::Frequency) <= 1);
        // A DC circuit has plain fields for its voltages, so no RMS/peak choice.
        assert!(count(FieldKind::Voltage) <= 1);
        // The output always comes from OUTPUTS: the default, the pickers and the switch.
        assert!(C::OUTPUTS.contains(&C::default_output()));
        for output in C::OUTPUTS {
            for (label, choices) in C::pickers(*output) {
                assert!(
                    choices.iter().any(|c| c.value == *output),
                    "the {label} picker must contain the current output"
                );
                for c in choices {
                    assert!(
                        C::OUTPUTS.contains(&c.value),
                        "the {label} picker offers {} which is not in OUTPUTS",
                        c.value
                    );
                }
            }
        }
        if C::SWITCH_LABEL.is_some() {
            for output in C::OUTPUTS {
                let (off, on) = C::switch_pair(*output).expect("SWITCH_LABEL needs a pair");
                assert!(
                    *output == off || *output == on,
                    "{output} is not in its pair"
                );
                assert!(C::OUTPUTS.contains(&off) && C::OUTPUTS.contains(&on));
            }
        }
        // Every drawing loads, and every {placeholder} in it is something this page fills in.
        // This is what keeps the layouts and the field tables from drifting apart. A drawing
        // for a resizable network may only name the fields in use at that part count.
        for output in C::OUTPUTS {
            let counts: Vec<usize> = match C::part_limits(*output) {
                Some(l) => {
                    assert!(l.min <= l.initial && l.initial <= l.max, "{output}");
                    (l.min..=l.max).collect()
                }
                None => vec![0],
            };
            for parts in counts {
                let file = C::schematic_for(*output, parts);
                let Ok(schematic) = Schematic::load(file) else {
                    eprintln!("skipped: {file} is not in assets/schematics yet");
                    continue;
                };
                let used = C::used_fields(*output, parts).min(C::FIELDS.len());
                let in_use: std::collections::HashSet<_> = C::FIELDS
                    .iter()
                    .take(used)
                    .map(|f| f.key)
                    .filter(|key| C::shows_field(*output, key))
                    .collect();
                for name in schematic.placeholders() {
                    assert!(
                        name == "voltage_kind"
                            || name == "diode_type"
                            || name == "source"
                            || C::derived_values(&|_| None).iter().any(|(k, _)| *k == name)
                            || in_use.contains(name.as_str()),
                        "{file} uses {{{name}}}, which the page does not supply \
                         for {output} with {parts} parts"
                    );
                }
            }
        }
        // Rolling the drawing with these inputs gives a file that still parses and has
        // nothing left to fill in — the voltage rolls in as the peak amplitude Vamp takes.
        if let Ok((_, bytes)) = s.roll() {
            let left = crate::schematic::placeholders_in(&bytes).unwrap();
            assert!(
                left.is_empty(),
                "{} rolls with {left:?} unfilled",
                s.current_drawing()
            );
            let doc = qs_viewer::parse::parse(&bytes).unwrap();
            for (name, value) in parts::of(&doc) {
                assert!(
                    !parts::is_stand_in(value),
                    "{} rolls with {name} still {value}",
                    s.current_drawing()
                );
            }
        }
        // And every file the page has loaded is one of its drawings.
        let drawings = CalcState::<C>::drawings();
        assert!(s.schematics.keys().all(|f| drawings.contains(f)));
    }

    #[test]
    fn the_switch_page_shows_one_pair_of_timing_boxes_and_every_other_setting() {
        let mut s = CalcState::<BjtPage>::new();
        let shown = |s: &CalcState<BjtPage>| -> Vec<&str> {
            (0..BjtPage::FIELDS.len())
                .filter(|i| s.box_shown(*i))
                .map(|i| BjtPage::FIELDS[i].key)
                .collect()
        };
        let rest = ["vcc", "vin", "vlow", "load", "base", "beta"];
        assert_eq!(shown(&s), [&["frequency", "duty"][..], &rest].concat());
        s.update(CalcMsg::Output(Setup::new(Polarity::Npn, Timing::OnOff)));
        assert_eq!(shown(&s), [&["on_time", "off_time"][..], &rest].concat());
    }

    #[test]
    fn picking_pnp_shows_its_drawing_and_a_drive_high_that_follows_vcc() {
        use crate::model::transistor::Region;
        let mut s = CalcState::<BjtPage>::new();
        let at = |key: &str| BjtPage::FIELDS.iter().position(|f| f.key == key).unwrap();
        s.update(CalcMsg::Output(Setup::new(
            Polarity::Pnp,
            Timing::FrequencyDuty,
        )));
        assert_eq!(s.current_drawing(), "bjt_switch_pnp.qsch");
        assert!(s.box_shown(at("vhigh")) && !s.box_shown(at("vin")));
        assert!(s.error.is_none(), "{:?}", s.error);
        let off = |s: &CalcState<BjtPage>| s.operating_point.unwrap().off.unwrap().region;
        assert_eq!(off(&s), Region::Cutoff);

        s.update(CalcMsg::Field(at("vcc"), "24".into()));
        assert_eq!(s.number("vhigh"), Some(24.0));
        assert_eq!(off(&s), Region::Cutoff);
        s.update(CalcMsg::Field(at("vhigh"), "5".into()));
        assert_ne!(off(&s), Region::Cutoff);

        // The load is on while V1 is low.
        s.update(CalcMsg::Field(at("duty"), "25".into()));
        assert!((s.operating_point.unwrap().duty - 0.75).abs() < 1e-3);

        let job = s.sim_job(Analysis::Transient).unwrap();
        let drawing = String::from_utf8_lossy(&job.drawing.unwrap()).into_owned();
        assert!(drawing.contains("PNP(BF=100)"), "{drawing}");
        assert!(job.builtin.contains("Q1 Vout B VCC QSW"), "{}", job.builtin);
    }

    #[test]
    fn frequency_duty_and_on_off_times_stay_in_step() {
        let mut s = CalcState::<BjtPage>::new();
        let at = |key: &str| BjtPage::FIELDS.iter().position(|f| f.key == key).unwrap();
        let mut edit = |key: &str, text: &str| {
            s.update(CalcMsg::Field(at(key), text.into()));
            ["frequency", "duty", "on_time", "off_time"].map(|k| s.number(k).unwrap())
        };
        let close = |got: [f64; 4], want: [f64; 4]| {
            let ok = got.iter().zip(want).all(|(g, w)| (g - w).abs() <= 1e-3 * w);
            assert!(ok, "{got:?} is not {want:?}");
        };
        close(edit("duty", "25"), [1000.0, 25.0, 250e-6, 750e-6]);
        close(edit("frequency", "2k"), [2000.0, 25.0, 125e-6, 375e-6]);
        close(edit("on_time", "625u"), [1000.0, 62.5, 625e-6, 375e-6]);
        close(edit("off_time", "1.875m"), [400.0, 25.0, 625e-6, 1.875e-3]);
        // A duty cycle of 100 % is not a square wave: the times stay and the page says so.
        close(edit("duty", "100"), [400.0, 100.0, 625e-6, 1.875e-3]);
        assert!(s.error.is_some());
    }

    #[test]
    fn switching_between_the_two_timing_entries_converts_each_way() {
        let mut s = CalcState::<BjtPage>::new();
        let at = |key: &str| BjtPage::FIELDS.iter().position(|f| f.key == key).unwrap();
        let values = |s: &CalcState<BjtPage>| {
            ["frequency", "duty", "on_time", "off_time"].map(|k| s.number(k).unwrap())
        };
        let close = |got: [f64; 4], want: [f64; 4]| {
            let ok = got.iter().zip(want).all(|(g, w)| (g - w).abs() <= 1e-3 * w);
            assert!(ok, "{got:?} is not {want:?}");
        };
        s.update(CalcMsg::Output(Setup::new(Polarity::Npn, Timing::OnOff)));
        close(values(&s), [1000.0, 50.0, 500e-6, 500e-6]);
        s.update(CalcMsg::Field(at("on_time"), "300u".into()));
        s.update(CalcMsg::Field(at("off_time"), "100u".into()));
        s.update(CalcMsg::Output(Setup::new(
            Polarity::Npn,
            Timing::FrequencyDuty,
        )));
        close(values(&s), [2500.0, 75.0, 300e-6, 100e-6]);
        // A box left unusable is worked out again, not left to fail out of sight.
        s.update(CalcMsg::Field(at("duty"), "100".into()));
        s.update(CalcMsg::Output(Setup::new(Polarity::Npn, Timing::OnOff)));
        close(values(&s), [2500.0, 75.0, 300e-6, 100e-6]);
        assert!(s.error.is_none(), "{:?}", s.error);
        s.update(CalcMsg::Field(at("on_time"), "".into()));
        s.update(CalcMsg::Output(Setup::new(
            Polarity::Npn,
            Timing::FrequencyDuty,
        )));
        close(values(&s), [2500.0, 75.0, 300e-6, 100e-6]);
        assert!(s.error.is_none(), "{:?}", s.error);
    }

    #[test]
    fn the_discharge_mode_has_its_own_boxes_drawing_and_a_dc_source() {
        use crate::pages::charge_page::{ChargePage, Mode};
        let mut s = CalcState::<ChargePage>::new();
        let shown = |s: &CalcState<ChargePage>| -> Vec<&str> {
            (0..ChargePage::FIELDS.len())
                .filter(|i| s.box_shown(*i))
                .map(|i| ChargePage::FIELDS[i].key)
                .collect()
        };
        let charge = ["vin", "v0", "resistance", "capacitance", "time", "target"];
        assert_eq!(shown(&s), charge);
        s.update(CalcMsg::Output(Mode::Discharge));
        let discharge = ["vd", "vc0", "resistance", "capacitance", "time", "target_d"];
        assert_eq!(shown(&s), discharge);
        assert_eq!(s.current_drawing(), "cap_discharge.qsch");
        let point = s.operating_point.unwrap().point;
        assert!((point.capacitor_v - 12.0 * (-1.0f64).exp()).abs() < 1e-6);
        assert!((point.to_target_s.unwrap() - 4f64.ln()).abs() < 1e-6);
        let job = s.sim_job(Analysis::Transient).unwrap();
        let drawing = String::from_utf8_lossy(&job.drawing.unwrap()).into_owned();
        assert!(drawing.contains(".ic V(Vout)=12"), "{drawing}");
        assert!(drawing.contains("symbol Vsin"), "{drawing}");
        assert!(job.builtin.contains("V1 N01 0 0e0\n"), "{}", job.builtin);
    }

    #[test]
    fn the_charge_circuit_is_a_dc_source_with_an_initial_condition() {
        use crate::pages::charge_page::ChargePage;
        let job = CalcState::<ChargePage>::new()
            .sim_job(Analysis::Transient)
            .unwrap();
        let drawing = String::from_utf8_lossy(&job.drawing.unwrap()).into_owned();
        assert!(drawing.contains(".ic V(Vout)=0"), "{drawing}");
        for deck in [&drawing, &job.builtin] {
            assert!(!deck.contains("PULSE"), "{deck}");
        }
        assert!(job.builtin.contains("V1 N01 0 1.2e1\n"), "{}", job.builtin);
    }

    #[test]
    fn rolled_values_are_spelled_for_qspice() {
        assert_eq!(qspice_text("1M"), "1Meg");
        assert_eq!(qspice_text("SIN 0 1.4 2.5M"), "SIN 0 1.4 2.5Meg");
        assert_eq!(qspice_text("4.7µ"), "4.7u");
        assert_eq!(qspice_text("10m"), "10m");
    }

    #[test]
    fn the_drawing_is_netlisted_only_when_it_shows_the_whole_circuit() {
        let text = |job: SimJob| {
            job.drawing
                .map(|b| String::from_utf8_lossy(&b).into_owned())
        };
        let mut rc = CalcState::<RcPage>::new();
        rc.update(CalcMsg::Field(2, "1M".into()));
        let sweep = text(rc.sim_job(Analysis::Ac).unwrap()).unwrap();
        assert!(
            sweep.contains("\"AC =1\"") && sweep.contains("\"1Meg\""),
            "{sweep}"
        );
        let wave = text(rc.sim_job(Analysis::Transient).unwrap()).unwrap();
        assert!(wave.contains("SIN 0 1.414214 1k"), "{wave}");

        assert!(text(
            CalcState::<BjtPage>::new()
                .sim_job(Analysis::Transient)
                .unwrap()
        )
        .is_ok());
        // The RL drawing has the winding resistor, which SPICE cannot take as 0 Ω.
        let mut rl = CalcState::<RlPage>::new();
        assert!(text(rl.sim_job(Analysis::Ac).unwrap()).is_ok());
        let winding = RlPage::FIELDS.iter().position(|f| f.key == "winding");
        rl.update(CalcMsg::Field(winding.unwrap(), "0".into()));
        for gap in [
            rl.sim_job(Analysis::Ac),
            CalcState::<SupplyPage>::new().sim_job(Analysis::Transient),
        ] {
            assert!(gap.unwrap().drawing.is_err());
        }
    }

    #[test]
    fn the_bjt_drawing_rolls_a_complete_pulse_source() {
        let s = CalcState::<BjtPage>::new();
        let (_, bytes) = s.roll().unwrap();
        let text = String::from_utf8_lossy(&bytes);
        let spec = text
            .split('"')
            .find(|t| t.starts_with("PULSE"))
            .expect("the drawing's drive source");
        // A PULSE source needs all its parameters: a value of `PULSE {vin}` rolls to
        // `PULSE 5`, which QSPICE cannot simulate and so produces no waveform.
        assert!(spec.starts_with("PULSE 0 "), "{spec}");
        assert!(!spec.contains('{'), "{spec} has unfilled placeholders");
        assert!(
            spec.matches(' ').count() >= 6,
            "{spec} is missing PULSE parameters"
        );
    }

    #[test]
    fn each_lcr_drawing_puts_the_winding_and_the_load_on_the_right_resistor() {
        let mut s = CalcState::<LcrPage>::new();
        for output in LcrPage::OUTPUTS {
            s.update(CalcMsg::Output(*output));
            let bytes = s.roll().unwrap().1;
            let doc = qs_viewer::parse::parse(&bytes).unwrap();
            let shown = parts::of(&doc);
            let value = |name| shown.iter().find(|(n, _)| *n == name).unwrap().1;
            let (load, winding) = match output {
                LcrOutput::LowPass => ("R1", "R2"),
                _ => ("R2", "R1"),
            };
            let values = s.roll_values();
            let field = |key| &values.iter().find(|(k, _)| k == key).unwrap().1;
            assert_eq!(value(load), field("resistance"), "{output}");
            assert_eq!(value(winding), field("winding"), "{output}");
        }
    }

    #[test]
    fn the_transformer_and_rl_drawings_are_netlisted_with_every_value() {
        let netlisted = |job: Result<SimJob, String>| job.unwrap().drawing.unwrap();
        let mut transformer = CalcState::<TransformerPage>::new();
        for output in TransformerPage::OUTPUTS {
            transformer.update(CalcMsg::Output(*output));
            netlisted(transformer.sim_job(Analysis::Ac));
        }
        let mut rl = CalcState::<RlPage>::new();
        for output in RlPage::OUTPUTS {
            rl.update(CalcMsg::Output(*output));
            netlisted(rl.sim_job(Analysis::Transient));
        }
    }

    #[test]
    fn every_page_starts_valid() {
        healthy::<RcPage>();
        healthy::<LcrPage>();
        healthy::<RlPage>();
        healthy::<CoupledPage>();
        healthy::<XcPage>();
        healthy::<XlPage>();
        healthy::<XlcrPage>();
        healthy::<CapsPage>();
        healthy::<SupplyPage>();
        healthy::<BjtPage>();
        healthy::<crate::pages::charge_page::ChargePage>();
        healthy::<IndsPage>();
        healthy::<TransformerPage>();
    }

    #[test]
    fn adding_and_removing_capacitors_stays_within_the_limits() {
        use crate::model::capnet::{CapTopology, MAX_CAPS};
        let mut s = CalcState::<CapsPage>::new();
        // Starts as three in series.
        assert_eq!(s.parts_now(), 3);
        assert_eq!(s.parsed.unwrap().0.count, 3);
        assert!(s.update(CalcMsg::AddPart)); // changes the curve
        assert_eq!(s.parsed.unwrap().0.count, 4);
        for _ in 0..10 {
            s.update(CalcMsg::AddPart);
        }
        assert_eq!(s.parts_now(), MAX_CAPS);
        for _ in 0..10 {
            s.update(CalcMsg::RemovePart);
        }
        // A series network never goes below two.
        assert_eq!(s.parts_now(), 2);
        assert_eq!(s.parsed.unwrap().0.count, 2);
        assert!(s.error.is_none());

        // Each wiring keeps its own count, and the bank needs three at least.
        s.update(CalcMsg::Output(CapTopology::SeriesBank));
        assert_eq!(s.parts_now(), 3);
        for _ in 0..5 {
            s.update(CalcMsg::RemovePart);
        }
        assert_eq!(s.parsed.unwrap().0.count, 3);
        s.update(CalcMsg::Output(CapTopology::Series));
        assert_eq!(s.parts_now(), 2, "series kept its own count");

        // The fixed pair network has no count to change.
        s.update(CalcMsg::Output(CapTopology::SeriesPair));
        s.update(CalcMsg::AddPart);
        assert_eq!(s.parsed.unwrap().0.count, 3);
    }

    #[test]
    fn inductor_networks_add_and_remove_inductors_within_their_limits() {
        use crate::model::indnet::{IndTopology, MAX_INDS};
        let mut s = CalcState::<IndsPage>::new();
        assert_eq!(s.parsed.unwrap().0.count, 3);
        for _ in 0..10 {
            s.update(CalcMsg::AddPart);
        }
        assert_eq!(s.parsed.unwrap().0.count, MAX_INDS);
        for _ in 0..10 {
            s.update(CalcMsg::RemovePart);
        }
        assert_eq!(s.parsed.unwrap().0.count, 2);
        s.update(CalcMsg::Output(IndTopology::SeriesBank));
        for _ in 0..5 {
            s.update(CalcMsg::RemovePart);
        }
        assert_eq!(s.parsed.unwrap().0.count, 3, "the bank needs three");
        s.update(CalcMsg::Output(IndTopology::SeriesPair));
        s.update(CalcMsg::AddPart);
        assert_eq!(s.parsed.unwrap().0.count, 3, "the pair network is fixed");
        // Hidden boxes are not parsed.
        s.update(CalcMsg::Output(IndTopology::Parallel));
        s.update(CalcMsg::Field(5, "junk".into())); // l4, not in a 3-part network
        assert!(s.error.is_none(), "{:?}", s.error);
    }

    #[test]
    fn a_removed_capacitors_box_is_not_parsed() {
        // C3's box holds junk, but with two capacitors it is not in the circuit.
        let mut s = CalcState::<CapsPage>::new();
        s.update(CalcMsg::Field(4, "junk".into())); // c3
        assert_eq!(s.error.as_deref(), Some("C3 must be a valid number"));
        s.update(CalcMsg::RemovePart);
        assert!(s.error.is_none(), "{:?}", s.error);
        // Adding it back brings the junk back into play, so the box is not silently reset.
        s.update(CalcMsg::AddPart);
        assert_eq!(s.error.as_deref(), Some("C3 must be a valid number"));
    }

    #[test]
    fn pages_without_part_limits_ignore_add_and_remove() {
        let mut s = CalcState::<RcPage>::new();
        let before = s.texts.clone();
        s.update(CalcMsg::AddPart);
        s.update(CalcMsg::RemovePart);
        assert_eq!(s.texts, before);
        assert!(s.error.is_none() && s.parsed.is_some());
    }

    #[test]
    fn coupled_defaults_come_from_the_reference_circuit() {
        let s = CalcState::<CoupledPage>::new();
        let by_key: Vec<_> = CoupledPage::FIELDS
            .iter()
            .zip(&s.texts)
            .map(|(f, t)| (f.key, t.as_str()))
            .collect();
        assert_eq!(
            by_key,
            [
                ("frequency", "87.226"),
                ("voltage", "2.262742"), // 3.2 V peak, as RMS
                ("r1", "50"),
                ("c1", "4.7µ"),
                ("r2", "119"),
                ("vdc", "10"),
                ("r5", "274"),
                ("r3", "0"),
                ("r4", "789"),
                ("c2", "22.6n"),
            ]
        );
    }

    #[test]
    fn only_curve_fields_reset_the_view() {
        let curve = |i| CalcState::<CoupledPage>::changes_curve(&CalcMsg::Field(i, "1".into()));
        let name_of = |i: usize| CoupledPage::FIELDS[i].key;
        for i in 0..CoupledPage::FIELDS.len() {
            let expected = !matches!(name_of(i), "frequency" | "voltage" | "vdc");
            assert_eq!(curve(i), expected, "field {}", name_of(i));
        }
        assert!(!CalcState::<CoupledPage>::changes_curve(&CalcMsg::Plot(
            PlotEvent::Hover(None)
        )));
        assert!(CalcState::<RcPage>::changes_curve(&CalcMsg::Output(
            crate::model::rc::RcOutput::LowPass
        )));
    }

    #[test]
    fn update_keeps_zoom_for_frequency_but_recenters_for_components() {
        let mut s = CalcState::<RcPage>::new();
        s.plot_ui.view = Some((1.0, 2.0));
        assert!(!s.update(CalcMsg::Field(0, "2000".into()))); // frequency
        assert_eq!(s.plot_ui.view, Some((1.0, 2.0)));
        assert!(s.update(CalcMsg::Field(2, "470".into()))); // resistance
        assert_eq!(s.plot_ui.view, None);
    }

    #[test]
    fn bad_text_reports_the_field_name_and_clears_the_plot() {
        let mut s = CalcState::<RlPage>::new();
        s.update(CalcMsg::Field(4, "abc".into())); // winding
        assert_eq!(
            s.error.as_deref(),
            Some("Winding resistance must be a valid number")
        );
        assert!(s.parsed.is_none());
    }

    fn capacitance_of(s: &CalcState<RcPage>) -> f64 {
        s.parsed.unwrap().0.capacitance_f
    }

    #[test]
    fn bare_numbers_are_base_units_and_prefixed_ones_are_absolute() {
        let mut s = CalcState::<RcPage>::new();
        let cap = 3; // "capacitance", base SI: farads
        s.update(CalcMsg::Field(cap, "0.0001".into()));
        assert!((capacitance_of(&s) - 100e-6).abs() < 1e-15); // 100 µF
        s.update(CalcMsg::Field(cap, "100n".into()));
        assert!((capacitance_of(&s) - 100e-9).abs() < 1e-18); // 100 nF
        s.update(CalcMsg::Field(cap, "2.2u".into()));
        assert!((capacitance_of(&s) - 2.2e-6).abs() < 1e-15);
        s.update(CalcMsg::Field(cap, "0.1µF".into()));
        assert!((capacitance_of(&s) - 0.1e-6).abs() < 1e-15);
        s.update(CalcMsg::Field(2, "4.7k".into())); // resistance, in Ω
        assert!((s.parsed.unwrap().0.resistance_ohm - 4700.0).abs() < 1e-9);
        s.update(CalcMsg::Field(0, "1.5k".into())); // frequency
        assert!((s.parsed.unwrap().1 - 1500.0).abs() < 1e-9);
    }

    #[test]
    fn henries_and_volts_understand_prefixes() {
        let mut s = CalcState::<RlPage>::new();
        s.update(CalcMsg::Field(3, "0.01".into())); // inductance, base SI: henries
        assert!((s.parsed.unwrap().0.inductance_h - 0.01).abs() < 1e-15);
        s.update(CalcMsg::Field(3, "10m".into())); // 10 mH, typed with a prefix
        assert!((s.parsed.unwrap().0.inductance_h - 0.01).abs() < 1e-15);
        s.update(CalcMsg::Field(3, "0.5".into())); // 0.5 H
        assert!((s.parsed.unwrap().0.inductance_h - 0.5).abs() < 1e-15);
        s.update(CalcMsg::Field(1, "500m".into())); // 500 mV RMS
        assert!((s.parsed.unwrap().0.voltage_rms - 0.5).abs() < 1e-12);
    }

    #[test]
    fn the_diode_dropdown_reads_the_field_box_back() {
        assert_eq!(diode_kind_of("0.7"), Some(DiodeKind::Silicon));
        // The box may hold the drop in engineering notation, as the defaults do.
        assert_eq!(diode_kind_of("700m"), Some(DiodeKind::Silicon));
        assert_eq!(diode_kind_of("0.3"), Some(DiodeKind::Germanium));
        assert_eq!(diode_kind_of("0.2"), Some(DiodeKind::Schottky));
        assert_eq!(diode_kind_of("0.5"), None);
        assert_eq!(diode_kind_of("junk"), None);
        // Picking a type writes its drop, so the model sees the same number.
        assert_eq!(DiodeKind::Schottky.drop(), 0.2);
        assert_eq!(format_value(DiodeKind::Germanium.drop()), "0.3");
    }

    #[test]
    fn schematic_shows_every_number_in_engineering_notation() {
        let cap = &RcPage::FIELDS[3]; // capacitance
        assert_eq!(schematic_text(cap, "100n"), "100n");
        assert_eq!(schematic_text(cap, "0.1µF"), "100n");
        // Bare input is normalised too: same circuit, shorter drawing.
        assert_eq!(schematic_text(cap, "0.0000001"), "100n");
        assert_eq!(schematic_text(cap, "4.70"), "4.7");
        // Junk is not a number, so it is left for the user to see.
        assert_eq!(schematic_text(cap, "junk"), "junk");
    }

    #[test]
    fn switching_voltage_unit_converts_text_and_keeps_the_circuit() {
        let mut s = CalcState::<RcPage>::new();
        let before = s.parsed.unwrap().0.voltage_rms;
        s.set_voltage_kind(VoltageKind::Peak);
        assert_eq!(s.texts[1], "1.414214");
        assert!((s.parsed.unwrap().0.voltage_rms - before).abs() < 1e-5);
    }

    #[test]
    fn the_source_label_is_human_and_the_rolled_one_is_qspices() {
        let mut s = CalcState::<RcPage>::new();
        // A bare V reads as RMS; the frequency takes a line of its own.
        assert_eq!(s.source_text(), "1V\n1k Hz");
        let rolled = |s: &CalcState<RcPage>| {
            s.roll_values()
                .iter()
                .find(|(k, _)| k == "source")
                .map(|(_, v)| v.as_str())
                .unwrap()
                .to_owned()
        };
        assert_eq!(rolled(&s), "SIN 0 1.414214 1k");
        s.set_voltage_kind(VoltageKind::Peak);
        assert_eq!(s.source_text(), "1.414214Vpk\n1k Hz");
    }

    /// A circuit whose inputs validate but whose operating point always fails.
    struct BadOp;

    impl Circuit for BadOp {
        type Input = ();
        type Op = ();
        type Output = Fixed;

        const BREADCRUMB: &'static str = "test";
        const RESULTS_HEIGHT: Option<f32> = None;
        const FIELDS: &'static [FieldSpec] = &[
            FieldSpec::frequency(|| 1000.0),
            FieldSpec::new("load", "Load", "Load (Ω)", || 1.0),
        ];
        const OUTPUTS: &'static [Fixed] = &[Fixed::Only];

        fn default_output() -> Fixed {
            Fixed::Only
        }
        fn schematic_file(_: Fixed) -> &'static str {
            "rc_lowpass.qsch"
        }
        fn subtitle(_: Fixed) -> &'static str {
            "test circuit"
        }
        fn build(_: &Fields, _: Fixed) {}
        fn validate(_: &()) -> Result<(), String> {
            Ok(())
        }
        fn operating_point(_: &(), _: f64) -> Result<(), String> {
            Err("the operating point does not exist".into())
        }
        fn model(_: ()) -> Option<Model> {
            None
        }
        fn netlist(_: &(), _: &Plan) -> String {
            String::new()
        }
        fn result_lines<'a, M: 'a>(_: (), _: VoltageKind, lines: Column<'a, M>) -> Column<'a, M> {
            lines
        }
    }

    #[test]
    fn an_operating_point_failure_is_reported_not_dropped() {
        let s = CalcState::<BadOp>::new();
        assert!(s.parsed.is_some(), "the inputs still parse");
        assert!(s.operating_point.is_none());
        assert_eq!(
            s.error.as_deref(),
            Some("the operating point does not exist")
        );
    }
}
