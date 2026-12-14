//! Zuno's numbers: exact, with no size limit.
//!
//! Every number is kept as an exact fraction of two whole numbers of any
//! size: `0.1` is 1/10, `2.5` is 5/2, and `1 / 3` stays exactly 1/3. So
//! `0.1 + 0.2` is exactly `0.3`, and `1 / 3 * 3` is exactly `1`.
//!
//! The only limit is the computer's memory.

use num_bigint::BigInt;
use num_integer::Integer;
use num_rational::BigRational;
use num_traits::{Signed, Zero};

/// A Zuno number.
pub type Number = BigRational;

/// How many digits after the dot are shown when a number never ends
/// (like 10 / 3 = 3.333…). The number itself stays exact inside.
pub const SHOWN_DECIMALS: usize = 30;

/// Reads a number written with digits and at most one dot, like `42` or
/// `2.5`, as an exact fraction. The lexer only calls this with such text.
pub fn parse(text: &str) -> Number {
    let (whole, decimals) = text.split_once('.').unwrap_or((text, ""));
    let digits = format!("{whole}{decimals}");
    let numerator: BigInt = digits.parse().expect("the lexer only passes digits");
    let denominator = BigInt::from(10u32).pow(decimals.len() as u32);
    BigRational::new(numerator, denominator)
}

/// Shows a number the friendly way, without ever changing its value:
///
/// - whole numbers have no dot: `7`, not `7.0`
/// - decimals that end are shown in full: `0.3`, `2.5`
/// - decimals that never end show 30 digits and then `…`, which says
///   "it keeps going": `3.333333333333333333333333333333…`
pub fn format(n: &Number) -> String {
    let sign = if n.is_negative() { "-" } else { "" };
    let n = n.abs();
    let denominator = n.denom();
    let (whole, mut remainder) = n.numer().div_rem(denominator);

    if remainder.is_zero() {
        return format!("{sign}{whole}");
    }

    // A decimal ends only if the bottom of the fraction is made of 2s and
    // 5s (like 1/8 = 0.125). Those are shown in full; others are cut.
    let ends = ends_after_the_dot(denominator);

    // Long division, one digit at a time, like at school.
    let ten = BigInt::from(10u32);
    let mut decimals = String::new();
    while !remainder.is_zero() && (ends || decimals.len() < SHOWN_DECIMALS) {
        remainder *= &ten;
        let (digit, rest) = remainder.div_rem(denominator);
        decimals.push_str(&digit.to_string());
        remainder = rest;
    }

    if remainder.is_zero() {
        format!("{sign}{whole}.{decimals}")
    } else {
        format!("{sign}{whole}.{decimals}…")
    }
}

/// True if a fraction with this bottom number has a decimal that ends.
fn ends_after_the_dot(denominator: &BigInt) -> bool {
    let mut d = denominator.clone();
    for factor in [2u32, 5] {
        let factor = BigInt::from(factor);
        while d.is_multiple_of(&factor) {
            d /= &factor;
        }
    }
    d == BigInt::from(1u32)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn show(text: &str) -> String {
        format(&parse(text))
    }

    fn fraction(numerator: i64, denominator: i64) -> Number {
        BigRational::new(BigInt::from(numerator), BigInt::from(denominator))
    }

    #[test]
    fn reads_whole_numbers_and_decimals_exactly() {
        assert_eq!(parse("7"), fraction(7, 1));
        assert_eq!(parse("2.5"), fraction(5, 2));
        assert_eq!(parse("0.1"), fraction(1, 10));
        assert_eq!(parse("007"), fraction(7, 1));
    }

    #[test]
    fn whole_numbers_have_no_dot() {
        assert_eq!(show("7"), "7");
        assert_eq!(show("7.0"), "7");
        assert_eq!(show("0"), "0");
        assert_eq!(format(&fraction(-3, 1)), "-3");
    }

    #[test]
    fn decimals_that_end_are_shown_in_full() {
        assert_eq!(show("2.5"), "2.5");
        assert_eq!(show("0.30"), "0.3");
        assert_eq!(format(&fraction(1, 8)), "0.125");
        assert_eq!(format(&fraction(-1, 4)), "-0.25");
        assert_eq!(format(&fraction(-1, 2)), "-0.5");
    }

    #[test]
    fn decimals_that_never_end_show_30_digits_and_dots() {
        assert_eq!(
            format(&fraction(10, 3)),
            "3.333333333333333333333333333333…"
        );
        assert_eq!(format(&fraction(2, 3)), "0.666666666666666666666666666666…");
        assert_eq!(
            format(&fraction(-1, 7)),
            "-0.142857142857142857142857142857…"
        );
    }

    #[test]
    fn a_long_decimal_that_ends_is_not_cut() {
        // 1/2^40 has exactly 40 digits after the dot: all are shown.
        let n = BigRational::new(BigInt::from(1), BigInt::from(2u32).pow(40));
        let text = format(&n);
        assert!(!text.ends_with('…'));
        assert_eq!(text.len(), "0.".len() + 40);
    }

    #[test]
    fn no_size_limit() {
        let big = "123456789012345678901234567890123456789012345678901234567890";
        assert_eq!(show(big), big);
    }
}
