//! QSPICE's own stand-ins for a part nobody has given a value: `<val>`, and
//! `SIN Vdc Vamp Freq` on a source. Each is filled by the part's name, so a drawing works as
//! QSPICE saves it, with nothing to type into it and no list kept per file.
//!
//! A part called `C2` takes, first match wins: a value given as `C2`; `source` if it is `V1`;
//! a value given as `c2`; and, for the first of its kind (`C1`, `L1`, `R1`), `capacitance`,
//! `inductance` or `resistance`. A circuit whose names say something else gives the value
//! under the part's name.

use qs_viewer::model::{Document, Root};

const SOURCE: &str = "SIN Vdc Vamp Freq";

/// The element kind of a part, from the designator QSpice documents for it: the kind
/// letter followed by digits (`Rnnn`, `Cnnn`, and so on).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Kind {
    Resistor,
    Capacitor,
    Inductor,
    /// The `K`-device, mutual inductance between inductors, whose value is a coupling
    /// coefficient between -1 and 1.
    MutualInductance,
    VoltageSource,
    CurrentSource,
    Diode,
    BipolarTransistor,
    /// The `J`-device JFET, whose value is a model name (`.model <name> NJF|PJF`).
    Jfet,
    /// The `M`-device MOSFET, whose value is a model name (`.model <name> NMOS|PMOS`).
    Mosfet,
    /// The `Z`-device MESFET, whose value is a model name (`.model <name> NMF|PMF`).
    Mesfet,
    /// The `O`-device lossy transmission line, whose value is an LTRA model name.
    LossyTransmissionLine,
    /// The `T`-device lossless transmission line, whose value is a `Zo=`/`Td=` parameter
    /// list.
    LosslessTransmissionLine,
    /// The `U`-device uniform RC-line, whose value is a URC model name plus `L=`/`N=`.
    UniformRcLine,
    /// The `Y`-device piezoelectric crystal, whose value is a resonant frequency plus
    /// `dF=`/`Ctot=` (`Q=`) parameters.
    PiezoelectricCrystal,
    Subcircuit,
    /// The `×`-device transformer.
    Transformer,
    /// The arbitrary behavioral source, whose value is a `V=`, `I=` or `R=` expression.
    BehavioralSource,
    /// The dependent sources: E senses a voltage and sources a voltage, F senses a
    /// current and sources a current, G senses a voltage and sources a current, and H
    /// senses a current and sources a voltage.
    VoltageDependentVoltageSource,
    CurrentDependentCurrentSource,
    VoltageDependentCurrentSource,
    CurrentDependentVoltageSource,
    /// The `S`-device voltage controlled switch, whose value is a SW model name.
    VoltageControlledSwitch,
    /// The `W`-device current controlled switch, whose value is a model name.
    CurrentControlledSwitch,
    /// The `€`-device, a 12-bit DAC whose designator is the euro sign.
    Dac,
    /// The `¥`-device, 16-pin functional blocks (gates, flip-flops and more) whose value
    /// is a TYPE name such as `AND` or `D-FLOP`.
    FunctionalBlock,
    /// The `Ã`-device, a configurable Gm block or op-amp whose value is a TYPE name such
    /// as `MULTGMAMP` or `RROPAMP`.
    GmBlock,
    /// The `Ø`-device, a link to a module defined in a .DLL, whose value names the module.
    DllModule,
    /// The `£`-device (sterling), 64-pin mostly digital blocks whose value is a TYPE name
    /// such as `MULTIPLEXER` or `3STATE`.
    DigitalBlock,
    /// Any designator that is not the kind letter followed by digits (`RL`, `Vout`).
    Other,
}

/// The element kind of `name`, from the documented `Xnnn` designator syntax: the kind
/// letter in either case, followed by digits. A designator of any other shape — a load
/// called `RL`, a net called `Vout` — is [`Kind::Other`]. The `×`, `€`, `£`, `¥`, `Ã` and `Ø`
/// designators are the kinds that are not letters. `value_for`'s defaults deliberately key on the
/// exact first-of-kind designators (`R1`, `C1`, `L1`, `V1`) rather than on this
/// classification, so a network with several parts of one kind is never filled with a
/// single value.
pub fn kind_of(name: &str) -> Kind {
    let mut chars = name.chars();
    let Some(first) = chars.next() else {
        return Kind::Other;
    };
    let kind = match first {
        'R' | 'r' => Kind::Resistor,
        'C' | 'c' => Kind::Capacitor,
        'L' | 'l' => Kind::Inductor,
        'K' | 'k' => Kind::MutualInductance,
        'V' | 'v' => Kind::VoltageSource,
        'I' | 'i' => Kind::CurrentSource,
        'D' | 'd' => Kind::Diode,
        'Q' | 'q' => Kind::BipolarTransistor,
        'J' | 'j' => Kind::Jfet,
        'M' | 'm' => Kind::Mosfet,
        'Z' | 'z' => Kind::Mesfet,
        'O' | 'o' => Kind::LossyTransmissionLine,
        'T' | 't' => Kind::LosslessTransmissionLine,
        'U' | 'u' => Kind::UniformRcLine,
        'Y' | 'y' => Kind::PiezoelectricCrystal,
        'X' | 'x' => Kind::Subcircuit,
        'B' | 'b' => Kind::BehavioralSource,
        'E' | 'e' => Kind::VoltageDependentVoltageSource,
        'F' | 'f' => Kind::CurrentDependentCurrentSource,
        'G' | 'g' => Kind::VoltageDependentCurrentSource,
        'H' | 'h' => Kind::CurrentDependentVoltageSource,
        'S' | 's' => Kind::VoltageControlledSwitch,
        'W' | 'w' => Kind::CurrentControlledSwitch,
        '×' => Kind::Transformer,
        '€' => Kind::Dac,
        '¥' => Kind::FunctionalBlock,
        'Ã' | 'ã' => Kind::GmBlock,
        'Ø' | 'ø' => Kind::DllModule,
        '£' => Kind::DigitalBlock,
        _ => return Kind::Other,
    };
    let rest = chars.as_str();
    if !rest.is_empty() && rest.bytes().all(|b| b.is_ascii_digit()) {
        kind
    } else {
        Kind::Other
    }
}

/// Is this value text one of QSPICE's stand-ins?
pub fn is_stand_in(value: &str) -> bool {
    let value = value.trim();
    (value.starts_with('<') && value.ends_with('>')) || value == SOURCE
}

/// What the part called `name` should show, if `values` has something for it.
pub fn value_for<'a>(name: &str, values: &[(&str, &'a str)]) -> Option<&'a str> {
    let given = |key: &str| values.iter().find(|(k, _)| *k == key).map(|(_, v)| *v);
    let by_kind = || match name {
        "C1" => given("capacitance"),
        "L1" => given("inductance"),
        "R1" => given("resistance"),
        _ => None,
    };
    given(name)
        .or_else(|| (name == "V1").then(|| given("source")).flatten())
        .or_else(|| given(&name.to_ascii_lowercase()))
        .or_else(by_kind)
        .filter(|v| !v.trim().is_empty())
}

/// The name and value text of every placed part. QSPICE writes them as the symbol's first two
/// texts.
pub fn of(doc: &Document) -> Vec<(&str, &str)> {
    let Root::Schematic(s) = &doc.root else {
        return Vec::new();
    };
    s.components
        .iter()
        .filter_map(|c| match c.symbol.texts.as_slice() {
            [name, value, ..] => Some((name.text.as_str(), value.text.as_str())),
            _ => None,
        })
        .collect()
}

/// Fills the stand-ins of a parsed drawing, for showing it. `shown` shapes each value.
pub fn fill(doc: &mut Document, values: &[(&str, &str)], shown: impl Fn(&str) -> String) {
    let Root::Schematic(s) = &mut doc.root else {
        return;
    };
    for c in &mut s.components {
        let [name, value, ..] = c.symbol.texts.as_mut_slice() else {
            continue;
        };
        if is_stand_in(&value.text) {
            if let Some(v) = value_for(&name.text, values) {
                if value.text.trim() == SOURCE {
                    // QSPICE placed this for its own long text; anything shorter would be
                    // left stranded, so end it beside the source.
                    value.pos.x = name.pos.x + 160;
                    value.pos.y = name.pos.y - 250;
                    value.align = (value.align & !0b1100) | 0b1000;
                }
                value.text = shown(v);
            }
        }
    }
}

/// Fills the stand-ins in the bytes of a file, leaving every other byte as QSPICE wrote it.
pub fn fill_bytes(bytes: &[u8], values: &[(&str, &str)]) -> Vec<u8> {
    let mut out = Vec::with_capacity(bytes.len());
    // How deep in blocks the line is, the depth of the part being read, and its name.
    let mut depth = 0usize;
    let mut part: Option<usize> = None;
    let mut name: Option<String> = None;
    let mut filled = false;
    for line in bytes.split_inclusive(|b| *b == b'\n') {
        let body = line.trim_ascii();
        if body.starts_with(b"\xABcomponent") {
            (part, name, filled) = (Some(depth), None, false);
        }
        let mut replaced = None;
        if part.is_some() && !filled && body.starts_with(b"\xABtext") {
            if let Some((from, to)) = quoted(line) {
                let text = qs_viewer::parse::decode_text(&line[from..to]);
                match &name {
                    None => name = Some(text),
                    Some(n) => {
                        filled = true;
                        replaced = value_for(n, values)
                            .filter(|_| is_stand_in(&text))
                            .map(|v| [&line[..from], v.as_bytes(), &line[to..]].concat());
                    }
                }
            }
        }
        match replaced {
            Some(new) => out.extend(new),
            None => out.extend_from_slice(line),
        }
        if body.starts_with(b"\xAB") && !body.ends_with(b"\xBB") {
            depth += 1;
        } else if body == b"\xBB" {
            depth = depth.saturating_sub(1);
            if part == Some(depth) {
                part = None;
            }
        }
    }
    out
}

/// Where the text between a record's first and last quote sits.
fn quoted(line: &[u8]) -> Option<(usize, usize)> {
    let from = line.iter().position(|b| *b == b'"')? + 1;
    let to = line.iter().rposition(|b| *b == b'"')?;
    (from <= to).then_some((from, to))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn file(parts: &[(&str, &str)]) -> Vec<u8> {
        let mut out = b"\xFF\xD8\xFF\xDB\xABschematic\r\n".to_vec();
        for (name, value) in parts {
            out.extend_from_slice(b"  \xABcomponent (0,0) 0 0\r\n    \xABsymbol X\r\n");
            out.extend_from_slice(b"      \xABtype: R\xBB\r\n");
            for text in [name, value] {
                let line = format!("\" 1 7 0 0x1000000 -1 -1 \"{text}\"");
                out.extend_from_slice(b"      \xABtext (0,0) ");
                out.extend_from_slice(&line.as_bytes()[2..]);
                out.extend_from_slice(b"\xBB\r\n");
            }
            out.extend_from_slice(b"    \xBB\r\n  \xBB\r\n");
        }
        out.extend_from_slice(b"\xBB\r\n");
        out
    }

    #[test]
    fn stand_ins_are_filled_by_part_name_and_real_values_are_kept() {
        let drawn = file(&[
            ("V1", "SIN Vdc Vamp Freq"),
            ("R1", "<val>"),
            ("C2", "<val>"),
            ("R9", "<val>"),
            ("C3", "47n"),
        ]);
        let values = [
            ("source", "SIN 0 1 1k"),
            ("resistance", "4.7k"),
            ("c2", "1u"),
            ("c3", "2u"),
        ];
        let doc = qs_viewer::parse::parse(&fill_bytes(&drawn, &values)).unwrap();
        assert_eq!(
            of(&doc),
            [
                ("V1", "SIN 0 1 1k"),
                ("R1", "4.7k"),
                ("C2", "1u"),
                ("R9", "<val>"),
                ("C3", "47n"),
            ]
        );
        assert_eq!(fill_bytes(&drawn, &[]), drawn);
    }

    #[test]
    fn a_value_under_the_parts_name_wins() {
        let values = [("resistance", "1k"), ("R1", "5")];
        assert_eq!(value_for("R1", &values), Some("5"));
        assert_eq!(value_for("R2", &values), None);
    }

    #[test]
    fn kinds_follow_the_documented_designators() {
        // The docs write every designator as the kind letter followed by digits.
        assert_eq!(kind_of("R1"), Kind::Resistor);
        assert_eq!(kind_of("R10"), Kind::Resistor);
        assert_eq!(kind_of("C1"), Kind::Capacitor);
        assert_eq!(kind_of("L1"), Kind::Inductor);
        assert_eq!(kind_of("V1"), Kind::VoltageSource);
        assert_eq!(kind_of("I1"), Kind::CurrentSource);
        assert_eq!(kind_of("D1"), Kind::Diode);
        assert_eq!(kind_of("Q1"), Kind::BipolarTransistor);
        assert_eq!(kind_of("J1"), Kind::Jfet);
        assert_eq!(kind_of("M1"), Kind::Mosfet);
        assert_eq!(kind_of("Z1"), Kind::Mesfet);
        assert_eq!(kind_of("O1"), Kind::LossyTransmissionLine);
        assert_eq!(kind_of("T1"), Kind::LosslessTransmissionLine);
        assert_eq!(kind_of("U1"), Kind::UniformRcLine);
        assert_eq!(kind_of("Y1"), Kind::PiezoelectricCrystal);
        assert_eq!(kind_of("K1"), Kind::MutualInductance);
        assert_eq!(kind_of("X1"), Kind::Subcircuit);
        assert_eq!(kind_of("×1"), Kind::Transformer);
        assert_eq!(kind_of("B1"), Kind::BehavioralSource);
        assert_eq!(kind_of("E1"), Kind::VoltageDependentVoltageSource);
        assert_eq!(kind_of("F1"), Kind::CurrentDependentCurrentSource);
        assert_eq!(kind_of("G1"), Kind::VoltageDependentCurrentSource);
        assert_eq!(kind_of("H1"), Kind::CurrentDependentVoltageSource);
        assert_eq!(kind_of("S1"), Kind::VoltageControlledSwitch);
        assert_eq!(kind_of("W1"), Kind::CurrentControlledSwitch);
        assert_eq!(kind_of("€1"), Kind::Dac);
        assert_eq!(kind_of("¥1"), Kind::FunctionalBlock);
        assert_eq!(kind_of("Ã1"), Kind::GmBlock);
        assert_eq!(kind_of("Ø1"), Kind::DllModule);
        assert_eq!(kind_of("£1"), Kind::DigitalBlock);
        // QSpice designators are case-insensitive.
        assert_eq!(kind_of("r1"), Kind::Resistor);
        assert_eq!(kind_of("ã1"), Kind::GmBlock);
        assert_eq!(kind_of("ø1"), Kind::DllModule);
        // Anything that is not the kind letter followed by digits is not of that kind.
        for name in ["RL", "RB", "R", "Vout", "VCC", "N01", ""] {
            assert_eq!(kind_of(name), Kind::Other, "{name}");
        }
    }

    #[test]
    fn quantity_kinds_take_their_documented_values() {
        // Rnnn takes a resistance, Cnnn a capacitance, Lnnn an inductance, and V1 the
        // source description the docs give for voltage sources.
        let values = [
            ("resistance", "1k"),
            ("capacitance", "1u"),
            ("inductance", "10m"),
            ("source", "SIN 0 1 1k"),
        ];
        assert_eq!(value_for("R1", &values), Some("1k"));
        assert_eq!(value_for("C1", &values), Some("1u"));
        assert_eq!(value_for("L1", &values), Some("10m"));
        assert_eq!(value_for("V1", &values), Some("SIN 0 1 1k"));
        // Only V1 takes the source default: a second source needs a value of its own.
        assert_eq!(value_for("V2", &values), None);
    }

    #[test]
    fn model_kinds_never_take_a_quantity_default() {
        // Dnnn, Qnnn, Jnnn, Mnnn, Znnn, Onnn, Snnn, Unnn, Wnnn, Xnnn and the ×-device take a
        // model, subcircuit or TURNS= value, not a quantity, so with only quantity values
        // given their stand-ins are left for QSpice to default.
        let values = [
            ("resistance", "1k"),
            ("capacitance", "1u"),
            ("inductance", "10m"),
            ("source", "SIN 0 1 1k"),
        ];
        for name in [
            "D1", "Q1", "J1", "M1", "Z1", "O1", "S1", "U1", "W1", "X1", "×1",
        ] {
            assert_eq!(value_for(name, &values), None, "{name}");
        }
        // A value given under the part's own name fills any kind, model names included.
        let named = [
            ("D1", "1N4148"),
            ("Q1", "NPN"),
            ("J1", "J2N3819"),
            ("M1", "NMOS"),
            ("Z1", "NMF"),
            ("O1", "LTRA"),
            ("S1", "SW"),
            ("U1", "URC"),
            ("W1", "CSW"),
            ("X1", "OPAMP"),
        ];
        assert_eq!(value_for("D1", &named), Some("1N4148"));
        assert_eq!(value_for("Q1", &named), Some("NPN"));
        assert_eq!(value_for("J1", &named), Some("J2N3819"));
        assert_eq!(value_for("M1", &named), Some("NMOS"));
        assert_eq!(value_for("Z1", &named), Some("NMF"));
        assert_eq!(value_for("O1", &named), Some("LTRA"));
        assert_eq!(value_for("S1", &named), Some("SW"));
        assert_eq!(value_for("U1", &named), Some("URC"));
        assert_eq!(value_for("W1", &named), Some("CSW"));
        assert_eq!(value_for("X1", &named), Some("OPAMP"));
    }

    #[test]
    fn dependent_and_behavioral_kinds_take_no_quantity_default() {
        // The docs give the dependent sources a gain or a sense-device name and gain,
        // the behavioral source an expression, the K-device a coupling coefficient, the
        // T-device a Zo=/Td= parameter list, the Y-device a frequency with dF=/Ctot=
        // parameters, the ¥, Ã and £ blocks and the DAC their TYPE instance parameters,
        // and the Ø-device a module name, so none of them takes a quantity default from
        // the page's values. The current source likewise gets no default: only V1 takes
        // the source value.
        let values = [
            ("resistance", "1k"),
            ("capacitance", "1u"),
            ("inductance", "10m"),
            ("source", "SIN 0 1 1k"),
            ("current", "1a"),
        ];
        for name in [
            "B1", "E1", "F1", "G1", "H1", "I1", "K1", "T1", "Y1", "€1", "¥1", "Ã1", "Ø1", "£1",
        ] {
            assert_eq!(value_for(name, &values), None, "{name}");
        }
        // An explicit value under the part's own name fills any kind.
        let named = [("E1", "2"), ("B1", "V=2*v(1)")];
        assert_eq!(value_for("E1", &named), Some("2"));
        assert_eq!(value_for("B1", &named), Some("V=2*v(1)"));
    }
}
