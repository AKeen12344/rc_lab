//! The page's values written out: into a rolled .qsch, a netlist and a QSPICE job. The
//! schematic on screen spells its numbers the same way.

use super::{CalcState, Circuit, FieldKind, FieldSpec};
use crate::model::supply::DiodeKind;
use crate::model::units::{format_prefixed, format_value, parse_si};
use crate::netlist::{Analysis, Plan};
use crate::schematic::parts;
use crate::simulator::netlister::SimJob;
use std::f64::consts::SQRT_2;

impl<C: Circuit> CalcState<C> {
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

    /// The voltage and frequency fields' display text, in that order. Every circuit has one
    /// frequency and at most one AC voltage (the healthy test pins this down).
    pub(super) fn source_display(&self) -> (String, String) {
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
}

/// What the schematic shows for a field. Input with a prefix (`100n`) is normalised to the
/// same short base-SI form, so `100n` and `0.1µF` both draw as `100n`. A bare number or junk
/// is shown as typed.
pub(super) fn schematic_text(spec: &FieldSpec, typed: &str) -> String {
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
pub(super) fn qspice_text(value: &str) -> String {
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
pub(super) fn diode_kind_of(text: &str) -> Option<DiodeKind> {
    parse_si(text).and_then(|p| DiodeKind::from_drop(p.value))
}
