//! Resistor colour-code practice: read a resistor's four bands, and pick the four bands for a
//! value. Values are any two-digit number times a power of ten, not just standard values.
//!
//! This is not a [`Worksheet`]: part of it is picking colours, not typing numbers.
use super::*;
use crate::model::colorcode::{BandColor, Bands};

/// Multiplier powers of ten, as (exponent, weight): the middle decades are the common ones.
const EXPONENTS: [(f64, u32); 10] = [
    (-2.0, 1),
    (-1.0, 2),
    (0.0, 6),
    (1.0, 8),
    (2.0, 10),
    (3.0, 10),
    (4.0, 8),
    (5.0, 6),
    (6.0, 3),
    (7.0, 1),
];

/// Tolerances, as (percent, weight): gold and silver are what most resistors wear.
const TOLERANCES: [(f64, u32); 8] = [
    (5.0, 40),
    (10.0, 15),
    (1.0, 15),
    (2.0, 10),
    (0.5, 6),
    (0.25, 4),
    (0.1, 2),
    (0.05, 1),
];

/// Two independent resistors, so the one you read never gives away the one you build.
#[derive(Debug, Clone, Copy)]
pub struct Problem {
    /// Shown as coloured bands: read the value.
    pub read: Bands,
    /// Shown as a value: choose the bands.
    pub choose: Bands,
}

fn random_bands(rng: &mut Rng) -> Bands {
    let digit = |rng: &mut Rng, lo: usize, n: usize| {
        BandColor::from_digit((lo + rng.below(n)) as u8).expect("a digit below 10")
    };
    let multiplier =
        BandColor::from_exponent(rng.weighted(&EXPONENTS) as i32).expect("exponents are in range");
    let tolerance = BandColor::from_tolerance(rng.weighted(&TOLERANCES)).expect("known tolerances");
    Bands::new(digit(rng, 1, 9), digit(rng, 0, 10), multiplier, tolerance)
        .expect("generated colours fit their bands")
}

pub fn generate(rng: &mut Rng) -> Problem {
    let read = random_bands(rng);
    let choose = (0..100)
        .map(|_| random_bands(rng))
        .find(|b| b.as_array() != read.as_array())
        .unwrap_or(read);
    Problem { read, choose }
}

/// What to work out from the bands: the value, its tolerance, and the range that tolerance allows.
pub fn read_questions(b: Bands) -> [Question; 4] {
    [
        Question::exact_ohms("Resistance", b.resistance_ohm()),
        Question::percent("Tolerance", b.tolerance_percent()),
        Question::exact_ohms("Minimum", b.min_ohm()),
        Question::exact_ohms("Maximum", b.max_ohm()),
    ]
}

/// "4.7 kΩ ±5%": how the value to build is shown.
pub fn describe(b: Bands) -> String {
    format!(
        "{} ±{}%",
        si(b.resistance_ohm(), "Ω"),
        b.tolerance_percent()
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    fn many() -> impl Iterator<Item = Problem> {
        let mut rng = Rng::from_seed(321);
        (0..1000).map(move |_| generate(&mut rng))
    }

    #[test]
    fn problems_are_valid_distinct_and_in_the_four_band_range() {
        for p in many() {
            for b in [p.read, p.choose] {
                assert_eq!(
                    Bands::new(b.first, b.second, b.multiplier, b.tolerance),
                    Some(b)
                );
                let r = b.resistance_ohm();
                assert!((10.0 * 0.01..=99.0e7).contains(&r), "{r}");
            }
            assert_ne!(p.read.as_array(), p.choose.as_array());
        }
    }

    #[test]
    fn values_are_not_limited_to_the_standard_series() {
        const E12: [u8; 12] = [10, 12, 15, 18, 22, 27, 33, 39, 47, 56, 68, 82];
        let n = many()
            .filter(|p| {
                let m = p.choose.first.digit().unwrap() * 10 + p.choose.second.digit().unwrap();
                !E12.contains(&m)
            })
            .count();
        assert!(n > 500, "only {n}/1000 were off the E12 series");
    }

    #[test]
    fn problems_actually_vary() {
        let all: Vec<_> = many().collect();
        for c in [
            BandColor::Gold,
            BandColor::Silver,
            BandColor::Brown,
            BandColor::Red,
        ] {
            assert!(all.iter().any(|p| p.read.tolerance == c), "{c}");
        }
        let multipliers: std::collections::HashSet<_> =
            all.iter().map(|p| p.read.multiplier.name()).collect();
        assert!(multipliers.len() >= 8, "{multipliers:?}");
        let gold = all
            .iter()
            .filter(|p| p.read.tolerance == BandColor::Gold)
            .count();
        assert!(
            gold > 250,
            "gold should be the most common tolerance, got {gold}/1000"
        );
    }

    #[test]
    fn answers_come_from_the_bands() {
        for p in many().take(200) {
            let q = read_questions(p.read);
            assert_eq!(q[0].answer, p.read.resistance_ohm());
            assert_eq!(q[1].answer, p.read.tolerance_percent());
            assert!(q[2].answer < q[0].answer && q[0].answer < q[3].answer);
            for (i, qu) in q.iter().enumerate() {
                assert_eq!(qu.grade(&format!("{}", qu.answer)), Verdict::Correct, "{i}");
            }
        }
    }

    #[test]
    fn descriptions_read_like_a_parts_list() {
        let b = Bands::new(
            BandColor::Yellow,
            BandColor::Violet,
            BandColor::Red,
            BandColor::Gold,
        )
        .unwrap();
        assert_eq!(describe(b), "4.7 kΩ ±5%");
        let b = Bands::new(
            BandColor::Red,
            BandColor::Red,
            BandColor::Silver,
            BandColor::Grey,
        )
        .unwrap();
        assert_eq!(describe(b), "220 mΩ ±0.05%");
    }
}
