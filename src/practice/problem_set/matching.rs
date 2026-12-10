//! Loose matching of the text people type into a file: names, numbers and units.
use crate::model::units::parse_si;
use crate::practice::round_sig;

pub(super) struct Given {
    pub(super) item: &'static str,
    pub(super) value: String,
    pub(super) unit: String,
}

impl Given {
    pub(super) fn text(item: &'static str, value: &str) -> Self {
        Self {
            item,
            value: value.to_owned(),
            unit: String::new(),
        }
    }

    /// `4700 Ω` is written as `4.7` and `kΩ`, the way a parts list would say it.
    pub(super) fn quantity(item: &'static str, value: f64, unit: &str) -> Self {
        if unit == "%" || value == 0.0 {
            return Self {
                item,
                value: format!("{value}"),
                unit: unit.to_owned(),
            };
        }
        const PREFIXES: [(f64, &str); 8] = [
            (1e9, "G"),
            (1e6, "M"),
            (1e3, "k"),
            (1.0, ""),
            (1e-3, "m"),
            (1e-6, "µ"),
            (1e-9, "n"),
            (1e-12, "p"),
        ];
        let (scale, prefix) = PREFIXES
            .iter()
            .copied()
            .find(|(s, _)| value.abs() >= s * 0.9999)
            .unwrap_or((1e-12, "p"));
        Self {
            item,
            value: format!("{}", round_sig(value / scale, 9)),
            unit: format!("{prefix}{unit}"),
        }
    }
}

/// Lower case letters and digits only, so `Vin (RMS)`, `vin_rms` and `VIN RMS` are one name.
pub(super) fn norm(s: &str) -> String {
    s.chars()
        .filter(|c| c.is_alphanumeric())
        .flat_map(char::to_lowercase)
        .collect()
}

/// `lowpass` as `Low-pass`, for messages.
pub(super) fn pretty(name: &str) -> String {
    let spaced = name.replace("pass", "-pass").replace("stop", "-stop");
    let mut chars = spaced.chars();
    chars
        .next()
        .map(|c| c.to_uppercase().chain(chars).collect())
        .unwrap_or_default()
}

/// Like `norm`, but stops at a bracket: `Low-pass (across C)` is `lowpass`.
pub(super) fn norm_choice(s: &str) -> String {
    norm(s.split('(').next().unwrap_or(""))
}

/// Does `unit` (`kΩ`, `nF`, `MHz`) end in the unit `symbol` stands for?
pub(super) fn unit_matches(unit: &str, symbol: &str) -> bool {
    let u = unit.trim().to_lowercase();
    // A bare prefix ("k", "n") is shorthand for kΩ, nF, ...
    if u.chars().count() == 1 && "pnuµμmk".contains(u.as_str())
        || u == "meg"
        || u == "g"
        || u == "t"
    {
        return true;
    }
    let ends = |tails: &[&str]| tails.iter().any(|t| u.ends_with(t));
    match symbol {
        // Excel's plain CSV turns Ω into `?`.
        "Ω" => ends(&["ω", "ohm", "ohms", "?", "\u{fffd}"]),
        "F" => ends(&["f"]),
        "H" => ends(&["h"]),
        "V" => ends(&["v"]),
        "Hz" => ends(&["hz"]),
        _ => true,
    }
}

/// A given as a number in base units. The value may carry its own prefix and unit (`4.7k`,
/// `100nF`); otherwise the unit cell supplies them.
pub(super) fn quantity(value: &str, unit: &str, symbol: &str) -> Result<f64, String> {
    let value = value.trim();
    let unit = unit.trim();
    if value.is_empty() {
        return Err("no value given".into());
    }
    let own = parse_si(value).ok_or_else(|| format!("{value:?} is not a number"))?;
    let number = if own.suffixed || unit.is_empty() || symbol == "%" {
        own.value
    } else if unit_matches(unit, symbol) {
        let tidy = unit.replace(['?', '\u{fffd}'], "Ω");
        parse_si(&format!("{value}{tidy}"))
            .ok_or_else(|| format!("{value} {unit} is not a valid {symbol} value"))?
            .value
    } else {
        return Err(format!(
            "the unit {unit:?} does not fit ({symbol} expected)"
        ));
    };
    if !number.is_finite() || number.abs() > 1e15 {
        return Err(format!("{value} {unit} is out of range"));
    }
    Ok(number)
}

/// An answer written by a spreadsheet-safe export (`'=1` for `=1`) back to what was typed.
pub(super) fn unguard(cell: &str) -> String {
    match cell.strip_prefix('\'') {
        Some(rest) if rest.starts_with(['=', '@', '+', '-', '\t']) => rest.to_owned(),
        _ => cell.to_owned(),
    }
}

/// A typed answer that a spreadsheet might take for a formula gets a leading `'`.
pub(super) fn guard(answer: &str) -> String {
    let risky = answer.starts_with(['=', '@', '\t'])
        || (answer.starts_with(['+', '-']) && parse_si(answer).is_none());
    if risky {
        format!("'{answer}")
    } else {
        answer.to_owned()
    }
}
