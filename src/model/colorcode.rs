//! The four-band resistor color code. Pure logic: no Iced.
//!
//! Band 1 and band 2 are digits, band 3 is the multiplier (a power of ten), band 4 is the
//! tolerance. Any two-digit value works, not just the standard E-series.
use std::fmt;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum BandColor {
    Black,
    Brown,
    Red,
    Orange,
    Yellow,
    Green,
    Blue,
    Violet,
    Gray,
    White,
    Gold,
    Silver,
}

use BandColor::*;

impl BandColor {
    pub const ALL: [BandColor; 12] = [
        Black, Brown, Red, Orange, Yellow, Green, Blue, Violet, Gray, White, Gold, Silver,
    ];
    /// Band 2: any digit.
    pub const DIGITS: &'static [BandColor] = &[
        Black, Brown, Red, Orange, Yellow, Green, Blue, Violet, Gray, White,
    ];
    /// Band 1: a leading zero is not a digit.
    pub const FIRST_DIGITS: &'static [BandColor] =
        &[Brown, Red, Orange, Yellow, Green, Blue, Violet, Gray, White];
    /// Band 3: every color is a multiplier.
    pub const MULTIPLIERS: &'static [BandColor] = &Self::ALL;
    /// Band 4: the colors that carry a tolerance.
    pub const TOLERANCES: &'static [BandColor] =
        &[Gold, Silver, Brown, Red, Green, Blue, Violet, Gray];

    pub fn name(self) -> &'static str {
        match self {
            Black => "Black",
            Brown => "Brown",
            Red => "Red",
            Orange => "Orange",
            Yellow => "Yellow",
            Green => "Green",
            Blue => "Blue",
            Violet => "Violet",
            Gray => "Gray",
            White => "White",
            Gold => "Gold",
            Silver => "Silver",
        }
    }

    /// A color by name, in any case; the UK spelling "grey" is accepted for gray.
    pub fn from_name(text: &str) -> Option<Self> {
        let t = text.trim();
        if t.eq_ignore_ascii_case("grey") {
            return Some(Gray);
        }
        Self::ALL
            .iter()
            .copied()
            .find(|c| c.name().eq_ignore_ascii_case(t))
    }

    /// The digit this color stands for, if it is one of the ten digit colors.
    pub fn digit(self) -> Option<u8> {
        Self::DIGITS
            .iter()
            .position(|c| *c == self)
            .map(|d| d as u8)
    }

    pub fn from_digit(d: u8) -> Option<Self> {
        Self::DIGITS.get(d as usize).copied()
    }

    /// The power of ten this color multiplies by: black ×1 ... white ×10⁹, gold ×0.1, silver ×0.01.
    pub fn multiplier_exponent(self) -> i32 {
        match self {
            Gold => -1,
            Silver => -2,
            digit => digit.digit().expect("every other color is a digit") as i32,
        }
    }

    pub fn from_exponent(e: i32) -> Option<Self> {
        match e {
            -2 => Some(Silver),
            -1 => Some(Gold),
            0..=9 => Self::from_digit(e as u8),
            _ => None,
        }
    }

    /// ± percent, for the colors that can be a tolerance band.
    pub fn tolerance_percent(self) -> Option<f64> {
        match self {
            Gold => Some(5.0),
            Silver => Some(10.0),
            Brown => Some(1.0),
            Red => Some(2.0),
            Green => Some(0.5),
            Blue => Some(0.25),
            Violet => Some(0.1),
            Gray => Some(0.05),
            _ => None,
        }
    }

    pub fn from_tolerance(percent: f64) -> Option<Self> {
        Self::TOLERANCES
            .iter()
            .copied()
            .find(|c| c.tolerance_percent() == Some(percent))
    }

    /// Display color as (red, green, blue), each 0 to 1.
    pub fn rgb(self) -> (f32, f32, f32) {
        match self {
            Black => (0.07, 0.07, 0.07),
            Brown => (0.45, 0.26, 0.10),
            Red => (0.85, 0.14, 0.12),
            Orange => (0.96, 0.50, 0.08),
            Yellow => (0.96, 0.85, 0.14),
            Green => (0.18, 0.64, 0.25),
            Blue => (0.20, 0.35, 0.86),
            Violet => (0.60, 0.30, 0.80),
            Gray => (0.55, 0.55, 0.57),
            White => (0.97, 0.97, 0.97),
            Gold => (0.83, 0.69, 0.22),
            Silver => (0.76, 0.76, 0.79),
        }
    }
}

impl fmt::Display for BandColor {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(self.name())
    }
}

/// A complete, valid four-band resistor.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Bands {
    pub first: BandColor,
    pub second: BandColor,
    pub multiplier: BandColor,
    pub tolerance: BandColor,
}

/// `value × 10^exp`, without the rounding noise of `powi` with a negative exponent.
fn times_pow10(value: f64, exp: i32) -> f64 {
    if exp >= 0 {
        value * 10f64.powi(exp)
    } else {
        value / 10f64.powi(-exp)
    }
}

impl Bands {
    /// `None` if a color cannot sit in its band (black first digit, or a non-tolerance color
    /// last).
    pub fn new(
        first: BandColor,
        second: BandColor,
        multiplier: BandColor,
        tolerance: BandColor,
    ) -> Option<Self> {
        let valid = BandColor::FIRST_DIGITS.contains(&first)
            && second.digit().is_some()
            && tolerance.tolerance_percent().is_some();
        valid.then_some(Self {
            first,
            second,
            multiplier,
            tolerance,
        })
    }

    pub fn as_array(self) -> [BandColor; 4] {
        [self.first, self.second, self.multiplier, self.tolerance]
    }

    pub fn resistance_ohm(self) -> f64 {
        let digits =
            self.first.digit().unwrap_or(0) as f64 * 10.0 + self.second.digit().unwrap_or(0) as f64;
        times_pow10(digits, self.multiplier.multiplier_exponent())
    }

    pub fn tolerance_percent(self) -> f64 {
        self.tolerance.tolerance_percent().unwrap_or(0.0)
    }

    pub fn min_ohm(self) -> f64 {
        self.resistance_ohm() * (1.0 - self.tolerance_percent() / 100.0)
    }

    pub fn max_ohm(self) -> f64 {
        self.resistance_ohm() * (1.0 + self.tolerance_percent() / 100.0)
    }
}

/// The bands for a resistance, and whether they say it exactly.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Encoded {
    pub bands: Bands,
    /// False when the value needed more than two significant digits and was rounded.
    pub exact: bool,
}

/// The four-band code for `ohms`, rounded to two significant digits if it needs more. `None`
/// outside 0.1 Ω to 99 GΩ, or if `tolerance` is not a tolerance color.
pub fn encode(ohms: f64, tolerance: BandColor) -> Option<Encoded> {
    tolerance.tolerance_percent()?;
    if !ohms.is_finite() || ohms <= 0.0 {
        return None;
    }
    // Two significant digits: `m` in 10..=99, with `exp10` the power of ten of the leading digit.
    let two_digits = |exp10: i32| times_pow10(ohms, 1 - exp10).round();
    let mut exp10 = ohms.log10().floor() as i32;
    let mut m = two_digits(exp10);
    if m >= 100.0 {
        // Either rounding carried over (99.6 → 100), or log10 came out a hair low.
        exp10 += 1;
        m = two_digits(exp10);
    }
    if m < 10.0 {
        exp10 -= 1;
        m = two_digits(exp10);
    }
    let m = m as u8;
    let bands = Bands::new(
        BandColor::from_digit(m / 10)?,
        BandColor::from_digit(m % 10)?,
        BandColor::from_exponent(exp10 - 1)?,
        tolerance,
    )?;
    let exact = ((bands.resistance_ohm() - ohms) / ohms).abs() < 1e-9;
    Some(Encoded { bands, exact })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn bands(a: BandColor, b: BandColor, c: BandColor, d: BandColor) -> Bands {
        Bands::new(a, b, c, d).unwrap()
    }

    #[test]
    fn colors_are_found_by_name_in_any_case() {
        assert_eq!(BandColor::from_name(" violet "), Some(Violet));
        assert_eq!(BandColor::from_name("GRAY"), Some(Gray));
        assert_eq!(BandColor::from_name("Grey"), Some(Gray));
        assert_eq!(BandColor::from_name("pink"), None);
        for c in BandColor::ALL {
            assert_eq!(BandColor::from_name(c.name()), Some(c));
        }
    }

    #[test]
    fn well_known_resistors() {
        let r = bands(Yellow, Violet, Red, Gold);
        assert_eq!(r.resistance_ohm(), 4700.0);
        assert_eq!(r.tolerance_percent(), 5.0);
        assert_eq!(bands(Brown, Black, Black, Gold).resistance_ohm(), 10.0);
        assert_eq!(
            bands(Orange, Orange, Orange, Gold).resistance_ohm(),
            33_000.0
        );
        assert_eq!(bands(Green, Blue, Gold, Silver).resistance_ohm(), 5.6);
        assert_eq!(bands(Red, Red, Silver, Gold).resistance_ohm(), 0.22);
        assert_eq!(bands(Brown, Black, Green, Brown).resistance_ohm(), 1.0e6);
        assert_eq!(bands(White, White, White, Gold).resistance_ohm(), 99.0e9);
    }

    #[test]
    fn tolerance_range() {
        let r = bands(Yellow, Violet, Red, Gold);
        assert!((r.min_ohm() - 4465.0).abs() < 1e-9);
        assert!((r.max_ohm() - 4935.0).abs() < 1e-9);
        let tight = bands(Brown, Black, Orange, Gray);
        assert!((tight.min_ohm() - 9995.0).abs() < 1e-9);
    }

    #[test]
    fn colors_know_their_meaning() {
        assert_eq!(Black.digit(), Some(0));
        assert_eq!(White.digit(), Some(9));
        assert_eq!(Gold.digit(), None);
        assert_eq!(Gold.multiplier_exponent(), -1);
        assert_eq!(Silver.multiplier_exponent(), -2);
        assert_eq!(Orange.multiplier_exponent(), 3);
        assert_eq!(Gold.tolerance_percent(), Some(5.0));
        assert_eq!(Orange.tolerance_percent(), None);
        assert_eq!(BandColor::from_tolerance(0.25), Some(Blue));
        assert_eq!(BandColor::from_tolerance(3.0), None);
        for c in BandColor::ALL {
            assert_eq!(BandColor::from_exponent(c.multiplier_exponent()), Some(c));
        }
    }

    #[test]
    fn bands_must_be_valid() {
        assert!(Bands::new(Black, Red, Red, Gold).is_none()); // no leading zero
        assert!(Bands::new(Gold, Red, Red, Gold).is_none()); // gold is not a digit
        assert!(Bands::new(Brown, Silver, Red, Gold).is_none());
        assert!(Bands::new(Brown, Black, Red, Orange).is_none()); // orange is not a tolerance
        assert!(Bands::new(Brown, Black, Gold, Silver).is_some()); // any color multiplies
    }

    #[test]
    fn encoding_reads_back_as_the_same_bands_for_every_combination() {
        let mut n = 0;
        for &first in BandColor::FIRST_DIGITS {
            for &second in BandColor::DIGITS {
                for &multiplier in &BandColor::ALL {
                    for &tolerance in BandColor::TOLERANCES {
                        let b = bands(first, second, multiplier, tolerance);
                        let e = encode(b.resistance_ohm(), tolerance)
                            .unwrap_or_else(|| panic!("{b:?}"));
                        assert_eq!(e.bands, b, "{} Ω", b.resistance_ohm());
                        assert!(e.exact);
                        n += 1;
                    }
                }
            }
        }
        assert_eq!(n, 9 * 10 * 12 * 8);
    }

    #[test]
    fn encoding_known_values() {
        let e = encode(4700.0, Gold).unwrap();
        assert_eq!(e.bands, bands(Yellow, Violet, Red, Gold));
        assert!(e.exact);
        assert_eq!(
            encode(10.0, Gold).unwrap().bands,
            bands(Brown, Black, Black, Gold)
        );
        assert_eq!(
            encode(1000.0, Red).unwrap().bands,
            bands(Brown, Black, Red, Red)
        );
        assert_eq!(
            encode(0.1, Gold).unwrap().bands,
            bands(Brown, Black, Silver, Gold)
        );
        assert_eq!(
            encode(1.0, Gold).unwrap().bands,
            bands(Brown, Black, Gold, Gold)
        );
        assert_eq!(
            encode(100.0, Gold).unwrap().bands,
            bands(Brown, Black, Brown, Gold)
        );
        assert_eq!(
            encode(1.0e6, Gold).unwrap().bands,
            bands(Brown, Black, Green, Gold)
        );
        assert_eq!(
            encode(2.2e6, Gold).unwrap().bands,
            bands(Red, Red, Green, Gold)
        );
    }

    #[test]
    fn values_needing_more_digits_are_rounded_and_flagged() {
        let e = encode(4750.0, Gold).unwrap();
        assert!(!e.exact);
        let r = e.bands.resistance_ohm();
        assert!((r - 4750.0).abs() <= 50.0, "{r}"); // nearest 2-digit value: 4.7k or 4.8k
                                                    // Rounding that carries into the next decade.
        let e = encode(99.7, Gold).unwrap();
        assert!(!e.exact);
        assert_eq!(e.bands.resistance_ohm(), 100.0);
        let e = encode(9.99, Gold).unwrap();
        assert_eq!(e.bands.resistance_ohm(), 10.0);
    }

    #[test]
    fn out_of_range_values_have_no_four_band_code() {
        assert!(encode(0.0, Gold).is_none());
        assert!(encode(-5.0, Gold).is_none());
        assert!(encode(f64::NAN, Gold).is_none());
        assert!(encode(f64::INFINITY, Gold).is_none());
        assert!(encode(0.01, Gold).is_none()); // below 10 × 0.01 Ω
        assert!(encode(1.0e12, Gold).is_none());
        assert!(encode(100.0, Orange).is_none()); // not a tolerance color
    }
}
