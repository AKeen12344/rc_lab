//! Voltage representations for a sine wave, and parsing of typed numbers.
use std::{
    f64::consts::{PI, SQRT_2},
    fmt,
};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum VoltageKind {
    Rms,
    Peak,
    PeakToPeak,
    Average,
}

impl VoltageKind {
    pub const ALL: [VoltageKind; 4] = [Self::Rms, Self::Peak, Self::PeakToPeak, Self::Average];

    pub fn short(self) -> &'static str {
        match self {
            Self::Rms => "RMS",
            Self::Peak => "pk",
            Self::PeakToPeak => "p-p",
            Self::Average => "avg",
        }
    }

    /// The suffix after the volt value in a human-readable label: a bare `V` reads as
    /// RMS, so only the other kinds carry a marker.
    pub fn unit(self) -> &'static str {
        match self {
            Self::Rms => "",
            Self::Peak => "pk",
            Self::PeakToPeak => "pp",
            Self::Average => "avg",
        }
    }

    /// How large this representation is compared with the peak value.
    fn per_peak(self) -> f64 {
        match self {
            Self::Rms => 1.0 / SQRT_2,
            Self::Peak => 1.0,
            Self::PeakToPeak => 2.0,
            Self::Average => 2.0 / PI, // full-wave rectified average
        }
    }

    pub fn to_rms(self, value: f64) -> f64 {
        value / self.per_peak() * Self::Rms.per_peak()
    }

    pub fn rms_into(self, rms: f64) -> f64 {
        rms / Self::Rms.per_peak() * self.per_peak()
    }
}

impl fmt::Display for VoltageKind {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(match self {
            Self::Rms => "RMS",
            Self::Peak => "Peak",
            Self::PeakToPeak => "Peak-to-peak",
            Self::Average => "Average",
        })
    }
}

pub fn format_value(v: f64) -> String {
    trim_fixed(&format!("{v:.6}"))
}

fn trim_fixed(s: &str) -> String {
    s.trim_end_matches('0').trim_end_matches('.').to_string()
}

/// The engineering-notation prefix ladder, largest first. Each entry is the smallest
/// magnitude that uses that prefix; the 0.01% fudge lets a value that rounds up onto the
/// next step (999.95 with three decimals, say) be shown on that step.
const PREFIX_LADDER: [(f64, &str); 8] = [
    (1e9, "G"),
    (1e6, "M"),
    (1e3, "k"),
    (1.0, ""),
    (1e-3, "m"),
    (1e-6, "µ"),
    (1e-9, "n"),
    (1e-12, "p"),
];

/// Split a value into an engineering-notation mantissa and SI prefix, so what the user
/// reads is `mantissa × 10^(a multiple of three)` and the prefix carries the exponent:
/// 0.123456 becomes `("123.456", "m")`. Zero and non-finite values have no prefix.
/// Every renderer of a measured quantity (schematic text, result lines, plot readouts)
/// goes through here, so they all agree on the notation.
pub fn engineering_parts(value: f64, decimals: usize) -> (String, &'static str) {
    if value == 0.0 || !value.is_finite() {
        return (trim_fixed(&format!("{value:.decimals$}")), "");
    }
    let magnitude = value.abs();
    let (scale, prefix) = PREFIX_LADDER
        .iter()
        .copied()
        .find(|(scale, _)| magnitude >= scale * 0.9999)
        .unwrap_or((1e-12, "p"));
    (
        trim_fixed(&format!("{:.*}", decimals, value / scale)),
        prefix,
    )
}

/// A base-SI value as a short typed string in engineering notation: `22.6e-9` becomes
/// `22.6n` and `0.1` becomes `100m`. The result always parses back with [`parse_si`]
/// to (approximately) the same value, which plain [`format_value`] cannot do for sub-milli
/// magnitudes — its six fixed decimals render them as `0`.
pub fn format_prefixed(v: f64) -> String {
    let (mantissa, prefix) = engineering_parts(v, 6);
    format!("{mantissa}{prefix}")
}

/// Re-express a typed voltage in another unit. Unparseable text is left alone.
pub fn convert_text(text: &str, from: VoltageKind, to: VoltageKind) -> String {
    match parse_si(text) {
        Some(p) => format_prefixed(to.rms_into(from.to_rms(p.value))),
        None => text.to_string(),
    }
}

// ---------------------------------------------------------------------------
// Typed numbers with SI prefixes
// ---------------------------------------------------------------------------

/// A typed number.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Parsed {
    /// The number with any prefix applied: `4.7k` is 4700.
    pub value: f64,
    /// True when a prefix or unit followed the number. Such a value is already in base units
    /// (`100n` is 1e-7, whatever unit the box shows); a bare number is read in the unit the
    /// box displays (µF, mH, ...).
    pub suffixed: bool,
}

fn prefix_multiplier(c: char) -> Option<f64> {
    Some(match c {
        'p' => 1e-12,
        'n' => 1e-9,
        'u' | 'µ' | 'μ' => 1e-6, // 'µ' is the micro sign, 'μ' the Greek letter
        'm' => 1e-3,
        'k' | 'K' => 1e3,
        'M' => 1e6,
        'G' => 1e9,
        'T' => 1e12,
        _ => return None,
    })
}

/// Unit letters that may follow a number (or prefix), in any case.
fn is_unit(s: &str) -> bool {
    matches!(
        s.to_lowercase().as_str(),
        "ω" | "ohm" | "ohms" | "f" | "h" | "v" | "hz" | "a"
    )
}

/// Length of the leading number: [sign] digits [. digits] [e [sign] digits].
fn number_end(s: &str) -> Option<usize> {
    let b = s.as_bytes();
    let digits = |mut i: usize| {
        while i < b.len() && b[i].is_ascii_digit() {
            i += 1;
        }
        i
    };
    let mut i = 0;
    if i < b.len() && (b[i] == b'+' || b[i] == b'-') {
        i += 1;
    }
    let int_end = digits(i);
    let mut end = int_end;
    if end < b.len() && b[end] == b'.' {
        end = digits(end + 1);
    }
    if end == i || (end == int_end + 1 && int_end == i) {
        return None; // no digits at all
    }
    // An exponent only counts if digits follow it, so "5e" is 5 followed by a stray "e".
    if end < b.len() && (b[end] == b'e' || b[end] == b'E') {
        let mut j = end + 1;
        if j < b.len() && (b[j] == b'+' || b[j] == b'-') {
            j += 1;
        }
        let k = digits(j);
        if k > j {
            end = k;
        }
    }
    Some(end)
}

fn suffix_multiplier(rest: &str) -> Option<f64> {
    let rest = rest.trim();
    // Quantities that never take a prefix.
    if matches!(rest.to_lowercase().as_str(), "db" | "°" | "deg") {
        return Some(1.0);
    }
    // SPICE writes mega as "meg", since it ignores case and "m" is milli.
    let (multiplier, tail) = if rest.to_lowercase().starts_with("meg") {
        (1e6, &rest[3..])
    } else {
        match rest.chars().next().and_then(prefix_multiplier) {
            Some(m) => (m, &rest[rest.chars().next()?.len_utf8()..]),
            None => (1.0, rest),
        }
    };
    let tail = tail.trim();
    (tail.is_empty() || is_unit(tail)).then_some(multiplier)
}

/// Rewrite the written forms of an exponent — `123.456 × 10^-3`, `123.456*10^-3`,
/// `123.456x10^-3` — into the `e` form the number reader below understands, so a number
/// can be typed exactly as engineering notation is written on paper. The caret is
/// optional. An `x`/`*` that is not followed by ten-to-the-something is left alone and
/// rejected as before.
fn exponent_form(text: &str) -> String {
    // Digits, the caret, and the markers below are all case-neutral, so the text can be
    // scanned without lowercasing it — which would erase the m/M milli/mega distinction.
    let chars: Vec<char> = text.chars().collect();
    let mut out = String::with_capacity(text.len());
    let mut mark = 0; // where out ends if the current run of chars is kept
    let mut i = 0;
    while i < chars.len() {
        if matches!(chars[i], 'x' | 'X' | '*' | '×') {
            // Space around the marker is allowed: "123.456 × 10^-3".
            let mut j = i + 1;
            while matches!(chars.get(j), Some(' ') | Some('\t')) {
                j += 1;
            }
            let ten = chars.get(j) == Some(&'1') && chars.get(j + 1) == Some(&'0');
            if ten {
                let mut k = j + 2;
                if chars.get(k) == Some(&'^') {
                    k += 1;
                }
                let signed = matches!(chars.get(k), Some('+') | Some('-'));
                let digit_at = if signed { k + 1 } else { k };
                if matches!(chars.get(digit_at), Some(d) if d.is_ascii_digit()) {
                    // Everything from the marker through the caret becomes "e"; an
                    // explicit sign is kept, and the exponent digits are copied below.
                    out.truncate(mark);
                    while out.ends_with(' ') || out.ends_with('\t') {
                        out.pop();
                    }
                    out.push('e');
                    if signed {
                        out.push(chars[k]);
                    }
                    i = digit_at;
                    continue;
                }
            }
        }
        out.push(chars[i]);
        mark = out.len();
        i += 1;
    }
    out
}

/// Parse a number in plain or engineering notation, with an optional SI prefix and unit:
/// `4.7k`, `100n`, `2.2µF`, `10 mH`, `1meg`, `1e-7`, `123.456 × 10^-3`. `m` is milli and
/// `M` is mega. Returns `None` for anything else.
pub fn parse_si(text: &str) -> Option<Parsed> {
    let t = exponent_form(text.trim());
    let end = number_end(&t)?;
    let number: f64 = t[..end].parse().ok()?;
    let rest = t[end..].trim();
    let (value, suffixed) = if rest.is_empty() {
        (number, false)
    } else {
        (number * suffix_multiplier(rest)?, true)
    };
    value.is_finite().then_some(Parsed { value, suffixed })
}

/// Like [`parse_si`], but a bare number is multiplied by `unit_scale` (1e-6 for a box that
/// shows µF). A number with a prefix or unit is already in base units and is left alone.
pub fn parse_scaled(text: &str, unit_scale: f64) -> Option<f64> {
    parse_si(text).map(|p| {
        if p.suffixed {
            p.value
        } else {
            p.value * unit_scale
        }
    })
}

/// Engineering notation with an SI prefix: `si(4700.0, "Ω")` is "4.7 kΩ". Shares the
/// ladder with [`format_prefixed`], so calculators, schematics and
/// worksheets all write the same number the same way.
pub fn si(value: f64, unit: &str) -> String {
    let (mantissa, prefix) = engineering_parts(value, 3);
    format!("{mantissa} {prefix}{unit}")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn one_volt_peak_conversions() {
        assert!((VoltageKind::Peak.to_rms(1.0) - std::f64::consts::FRAC_1_SQRT_2).abs() < 1e-6);
        assert!(
            (VoltageKind::PeakToPeak.to_rms(2.0) - VoltageKind::Peak.to_rms(1.0)).abs() < 1e-12
        );
        assert!(
            (VoltageKind::Average.rms_into(VoltageKind::Peak.to_rms(1.0))
                - std::f64::consts::FRAC_2_PI)
                .abs()
                < 1e-6
        );
    }

    fn v(text: &str) -> f64 {
        parse_si(text)
            .unwrap_or_else(|| panic!("{text:?} should parse"))
            .value
    }

    fn close(a: f64, b: f64) -> bool {
        (a - b).abs() <= 1e-12 * b.abs().max(1e-30)
    }

    #[test]
    fn plain_numbers_are_unsuffixed() {
        for t in ["5", "-2.5", "+3", ".5", "5.", "1e3", "1E-3", " 42 "] {
            assert!(!parse_si(t).unwrap().suffixed, "{t}");
        }
        assert_eq!(v("1e3"), 1000.0);
        assert_eq!(v(".5"), 0.5);
        assert_eq!(v("-2.5"), -2.5);
    }

    #[test]
    fn every_prefix() {
        assert!(close(v("1p"), 1e-12));
        assert!(close(v("1n"), 1e-9));
        assert!(close(v("1u"), 1e-6));
        assert!(close(v("1µ"), 1e-6));
        assert!(close(v("1μ"), 1e-6));
        assert!(close(v("1m"), 1e-3));
        assert!(close(v("1k"), 1e3));
        assert!(close(v("1K"), 1e3));
        assert!(close(v("1M"), 1e6));
        assert!(close(v("1G"), 1e9));
        assert!(close(v("1T"), 1e12));
        assert!(parse_si("1k").unwrap().suffixed);
    }

    #[test]
    fn milli_and_mega_are_told_apart_by_case() {
        assert!(close(v("5m"), 5e-3));
        assert!(close(v("5M"), 5e6));
        assert!(close(v("5meg"), 5e6));
        assert!(close(v("5Meg"), 5e6));
        assert!(close(v("5MEG"), 5e6));
    }

    #[test]
    fn typical_component_entries() {
        assert!(close(v("4.7k"), 4700.0));
        assert!(close(v("100n"), 100e-9));
        assert!(close(v("2.2u"), 2.2e-6));
        assert!(close(v("10m"), 0.01));
        assert!(close(v("1.5e3k"), 1.5e6)); // exponent, then prefix
        assert!(close(v("82M"), 82e6));
    }

    #[test]
    fn units_may_follow_with_or_without_a_prefix() {
        assert!(close(v("4.7kΩ"), 4700.0));
        assert!(close(v("4.7 kohm"), 4700.0));
        assert!(close(v("100nF"), 100e-9));
        assert!(close(v("2.2 µF"), 2.2e-6));
        assert!(close(v("10mH"), 0.01));
        assert!(close(v("1.2kHz"), 1200.0));
        assert!(close(v("5MHz"), 5e6));
        assert!(close(v("500mV"), 0.5));
        assert!(close(v("47F"), 47.0));
        assert!(close(v("3H"), 3.0));
        assert!(close(v("-3dB"), -3.0));
        assert!(close(v("45°"), 45.0));
        assert!(close(v("45deg"), 45.0));
        assert!(parse_si("100F").unwrap().suffixed);
    }

    #[test]
    fn rubbish_is_rejected() {
        for t in [
            "", " ", "abc", "k", "5x", "5kk", "1e", "--5", "5..", ".", "NaN", "inf", "5 6",
            "5kHzz", "1,5", "5mm", "5dBk",
        ] {
            assert!(parse_si(t).is_none(), "{t:?} should not parse");
        }
    }

    #[test]
    fn a_huge_value_that_overflows_is_rejected() {
        assert!(parse_si("1e308T").is_none());
    }

    #[test]
    fn bare_numbers_use_the_box_unit_and_suffixed_ones_do_not() {
        // A box labeled µF.
        assert!(close(parse_scaled("100", 1e-6).unwrap(), 100e-6));
        assert!(close(parse_scaled("100n", 1e-6).unwrap(), 100e-9));
        assert!(close(parse_scaled("100u", 1e-6).unwrap(), 100e-6));
        assert!(close(parse_scaled("0.1", 1e-6).unwrap(), 0.1e-6));
        // A box labeled mH.
        assert!(close(parse_scaled("10", 1e-3).unwrap(), 0.01));
        assert!(close(parse_scaled("10m", 1e-3).unwrap(), 0.01));
        assert!(parse_scaled("x", 1e-3).is_none());
    }

    #[test]
    fn voltage_unit_switch_understands_prefixes() {
        // 500 mV RMS is about 707.107 mV peak.
        assert_eq!(
            convert_text("500m", VoltageKind::Rms, VoltageKind::Peak),
            "707.106781m"
        );
        assert_eq!(
            convert_text("junk", VoltageKind::Rms, VoltageKind::Peak),
            "junk"
        );
    }

    #[test]
    fn voltage_unit_switch_preserves_small_prefixed_values() {
        assert_eq!(
            convert_text("100n", VoltageKind::Rms, VoltageKind::Peak),
            "141.421356n"
        );
        assert_eq!(
            convert_text("141.421356n", VoltageKind::Peak, VoltageKind::Rms),
            "100n"
        );
        assert_eq!(
            convert_text("2.5u", VoltageKind::Rms, VoltageKind::Peak),
            "3.535534µ"
        );
        assert_eq!(
            convert_text("3.535534µ", VoltageKind::Peak, VoltageKind::Rms),
            "2.5µ"
        );
    }

    #[test]
    fn prefixed_formatting_shortens_small_and_large_values() {
        assert_eq!(format_prefixed(22.6e-9), "22.6n");
        assert_eq!(format_prefixed(4.7e-6), "4.7µ");
        assert_eq!(format_prefixed(1.0e-7), "100n");
        assert_eq!(format_prefixed(0.0005), "500µ");
        assert_eq!(format_prefixed(0.123456), "123.456m");
        assert_eq!(format_prefixed(0.1), "100m");
        assert_eq!(format_prefixed(0.5), "500m");
        assert_eq!(format_prefixed(1.0), "1");
        assert_eq!(format_prefixed(87.226), "87.226");
        assert_eq!(format_prefixed(999.0), "999");
        assert_eq!(format_prefixed(1000.0), "1k");
        assert_eq!(format_prefixed(4700.0), "4.7k");
        assert_eq!(format_prefixed(0.0), "0");
    }

    #[test]
    fn engineering_exponent_notation_parses_as_typed() {
        assert!(close(v("123.456e-3"), 0.123456));
        assert!(close(v("123.456E-3"), 0.123456));
        assert!(close(v("123.456 × 10^-3"), 0.123456));
        assert!(close(v("123.456 × 10-3"), 0.123456)); // caret optional
        assert!(close(v("47*10^3"), 47e3));
        assert!(close(v("1.5x10^4Ω"), 15e3));
        // An x or * that is not "times ten" is still not a number.
        assert!(parse_si("5x").is_none());
        assert!(parse_si("2 × 10 apples").is_none());
    }

    #[test]
    fn prefixed_formatting_round_trips_through_parse_si() {
        for v in [
            22.6e-9, 4.7e-6, 1.0e-7, 0.123456, 0.1, 1.0, 1000.0, 1.0e6, 2.262742, 1.5e-12, 3.3e9,
        ] {
            let text = format_prefixed(v);
            let back = parse_si(&text)
                .unwrap_or_else(|| panic!("{text:?} should parse"))
                .value;
            assert!((back - v).abs() <= 1e-6 * v.abs().max(1e-30), "{text:?}");
        }
    }
}
