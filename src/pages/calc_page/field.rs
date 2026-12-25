//! The table of input boxes a page has, and the values parsed from them.

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum FieldKind {
    /// Operating frequency in Hz. Moves the marker on the plot, never the curve.
    Frequency,
    /// Source amplitude; shown with the RMS / peak / p-p / average picker.
    Voltage,
    /// A diode type; shown as a dropdown of [`DiodeKind`](crate::model::supply::DiodeKind), whose drop fills the box.
    Diode,
    Plain,
}

#[derive(Debug, Clone, Copy)]
pub struct FieldSpec {
    /// Placeholder name in the drawing (`{key}`) and the lookup key for [`Fields::get`].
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
    pub(super) specs: &'static [FieldSpec],
    /// In `FIELDS` order. A field the page is not showing (see [`Circuit::used_fields`]) is 0.
    pub(super) values: Vec<f64>,
    pub(super) parts: usize,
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
    pub(super) fn frequency(&self) -> f64 {
        self.specs
            .iter()
            .position(|s| s.kind == FieldKind::Frequency)
            .map_or(1.0, |i| self.values[i])
    }
}
