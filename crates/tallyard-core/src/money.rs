//! Amounts of money.
//!
//! An amount is an integer count of minor units with its currency attached.
//! There is no floating point anywhere in the workspace and there will not be:
//! a ledger that cannot say whether two balances are equal is not a ledger.
//! Everything that could leave the representable range says so through a
//! `Result` rather than wrapping or panicking.

use core::cmp::Ordering;
use core::fmt;

use crate::currency::Currency;
use crate::digest::Hasher;
use crate::fault::LedgerError;
use crate::rounding::{allocate, Rounding};

/// An amount in minor units, tagged with its currency.
#[derive(Clone, Copy, PartialEq, Eq, Hash)]
pub struct Money {
    minor: i128,
    currency: Currency,
}

impl Money {
    /// Build an amount from a count of minor units.
    pub const fn new(minor: i128, currency: Currency) -> Money {
        Money { minor, currency }
    }

    /// Nothing, in the given currency.
    pub const fn zero(currency: Currency) -> Money {
        Money::new(0, currency)
    }

    /// Build an amount from a whole number of major units.
    pub fn from_major(major: i128, currency: Currency) -> Result<Money, LedgerError> {
        major
            .checked_mul(currency.minor_per_major())
            .map(|minor| Money::new(minor, currency))
            .ok_or(LedgerError::AmountOverflow)
    }

    /// The count of minor units.
    pub const fn minor(&self) -> i128 {
        self.minor
    }

    /// The currency this amount is denominated in.
    pub const fn currency(&self) -> Currency {
        self.currency
    }

    /// Whether the amount is exactly nothing.
    pub fn is_zero(&self) -> bool {
        self.minor == 0
    }

    /// Whether the amount is strictly above zero.
    pub fn is_positive(&self) -> bool {
        self.minor > 0
    }

    /// Whether the amount is strictly below zero.
    pub fn is_negative(&self) -> bool {
        self.minor < 0
    }

    /// `-1`, `0` or `1` according to the sign.
    pub fn signum(&self) -> i128 {
        self.minor.signum()
    }

    /// Fail unless both amounts share a currency.
    pub fn same_currency(&self, other: &Money) -> Result<(), LedgerError> {
        if self.currency == other.currency {
            Ok(())
        } else {
            Err(LedgerError::CurrencyMismatch {
                left: self.currency,
                right: other.currency,
            })
        }
    }

    /// Add two amounts of the same currency.
    pub fn checked_add(&self, other: &Money) -> Result<Money, LedgerError> {
        self.same_currency(other)?;
        self.minor
            .checked_add(other.minor)
            .map(|minor| Money::new(minor, self.currency))
            .ok_or(LedgerError::AmountOverflow)
    }

    /// Subtract an amount of the same currency.
    pub fn checked_sub(&self, other: &Money) -> Result<Money, LedgerError> {
        self.same_currency(other)?;
        self.minor
            .checked_sub(other.minor)
            .map(|minor| Money::new(minor, self.currency))
            .ok_or(LedgerError::AmountOverflow)
    }

    /// Flip the sign.
    pub fn checked_neg(&self) -> Result<Money, LedgerError> {
        self.minor
            .checked_neg()
            .map(|minor| Money::new(minor, self.currency))
            .ok_or(LedgerError::AmountOverflow)
    }

    /// Drop the sign.
    pub fn checked_abs(&self) -> Result<Money, LedgerError> {
        self.minor
            .checked_abs()
            .map(|minor| Money::new(minor, self.currency))
            .ok_or(LedgerError::AmountOverflow)
    }

    /// Multiply by a whole number.
    pub fn checked_mul(&self, factor: i128) -> Result<Money, LedgerError> {
        self.minor
            .checked_mul(factor)
            .map(|minor| Money::new(minor, self.currency))
            .ok_or(LedgerError::AmountOverflow)
    }

    /// Scale by the ratio `numerator / denominator`, rounding as asked.
    ///
    /// The multiplication happens before the division, so a rate of
    /// `7 / 10000` applied to a single minor unit still lands where the exact
    /// arithmetic says it should rather than collapsing to zero early.
    pub fn scale(
        &self,
        numerator: i128,
        denominator: i128,
        rounding: Rounding,
    ) -> Result<Money, LedgerError> {
        let scaled = self
            .minor
            .checked_mul(numerator)
            .ok_or(LedgerError::AmountOverflow)?;
        let minor = rounding.divide(scaled, denominator)?;
        Ok(Money::new(minor, self.currency))
    }

    /// Split this amount across `weights`, exactly.
    ///
    /// The parts always add back up to the original, whatever the weights do,
    /// which is the whole reason this lives here rather than at each call
    /// site.
    pub fn split(&self, weights: &[i128]) -> Result<Vec<Money>, LedgerError> {
        let parts = allocate(self.minor, weights)?;
        Ok(parts
            .into_iter()
            .map(|minor| Money::new(minor, self.currency))
            .collect())
    }

    /// The smaller of two amounts of the same currency.
    pub fn checked_min(&self, other: &Money) -> Result<Money, LedgerError> {
        self.same_currency(other)?;
        Ok(if self.minor <= other.minor {
            *self
        } else {
            *other
        })
    }

    /// The larger of two amounts of the same currency.
    pub fn checked_max(&self, other: &Money) -> Result<Money, LedgerError> {
        self.same_currency(other)?;
        Ok(if self.minor >= other.minor {
            *self
        } else {
            *other
        })
    }

    /// Total a run of amounts, all in `currency`.
    ///
    /// The currency is a parameter rather than being read off the first
    /// element so that an empty run has an answer.
    pub fn total(currency: Currency, amounts: &[Money]) -> Result<Money, LedgerError> {
        let mut running = Money::zero(currency);
        for amount in amounts {
            running = running.checked_add(amount)?;
        }
        Ok(running)
    }

    /// Read an amount back from its textual form, for example `USD -12.05`.
    pub fn parse(text: &str) -> Result<Money, LedgerError> {
        let Some((code, amount)) = text.split_once(' ') else {
            return Err(LedgerError::invalid(format!(
                "amount {text:?} has no currency"
            )));
        };
        let currency = Currency::parse(code)?;
        Money::parse_in(amount, currency)
    }

    /// Read the numeric part of an amount in a currency already known.
    pub fn parse_in(amount: &str, currency: Currency) -> Result<Money, LedgerError> {
        let malformed = || LedgerError::invalid(format!("amount {amount:?} is malformed"));
        let (negative, digits) = match amount.strip_prefix('-') {
            Some(rest) => (true, rest),
            None => (false, amount),
        };
        let (whole, fraction) = match digits.split_once('.') {
            Some((whole, fraction)) => {
                if fraction.is_empty() {
                    return Err(malformed());
                }
                (whole, fraction)
            }
            None => (digits, ""),
        };
        if whole.is_empty() || !whole.bytes().all(|byte| byte.is_ascii_digit()) {
            return Err(malformed());
        }
        if !fraction.bytes().all(|byte| byte.is_ascii_digit()) {
            return Err(malformed());
        }
        let places = usize::from(currency.exponent());
        if fraction.len() > places {
            return Err(LedgerError::invalid(format!(
                "amount {amount:?} has more precision than {currency} allows"
            )));
        }

        let whole: i128 = whole.parse().map_err(|_| LedgerError::AmountOverflow)?;
        let mut minor = whole
            .checked_mul(currency.minor_per_major())
            .ok_or(LedgerError::AmountOverflow)?;
        if !fraction.is_empty() {
            let parsed: i128 = fraction.parse().map_err(|_| LedgerError::AmountOverflow)?;
            let padding = 10i128
                .checked_pow((places - fraction.len()) as u32)
                .ok_or(LedgerError::AmountOverflow)?;
            let scaled = parsed
                .checked_mul(padding)
                .ok_or(LedgerError::AmountOverflow)?;
            minor = minor
                .checked_add(scaled)
                .ok_or(LedgerError::AmountOverflow)?;
        }
        if negative {
            minor = minor.checked_neg().ok_or(LedgerError::AmountOverflow)?;
        }
        Ok(Money::new(minor, currency))
    }

    /// The numeric part of the textual form, without the currency code.
    pub fn amount_text(&self) -> String {
        let places = usize::from(self.currency.exponent());
        let sign = if self.minor < 0 { "-" } else { "" };
        let magnitude = self.minor.unsigned_abs();
        let scale = self.currency.minor_per_major().unsigned_abs();
        let major = magnitude / scale;
        let fraction = magnitude % scale;
        if places == 0 {
            format!("{sign}{major}")
        } else {
            format!("{sign}{major}.{fraction:0places$}")
        }
    }

    /// Feed this amount into a digest.
    pub fn hash_into(&self, hasher: &mut Hasher) {
        hasher.write_str(self.currency.code());
        hasher.write_u8(self.currency.exponent());
        hasher.write_i128(self.minor);
    }
}

impl fmt::Display for Money {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(formatter, "{} {}", self.currency, self.amount_text())
    }
}

impl fmt::Debug for Money {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(formatter, "{}({})", self.currency.code(), self.minor)
    }
}

impl PartialOrd for Money {
    /// Amounts only compare within a currency; across currencies there is no
    /// answer, and inventing one by comparing the raw counts would be worse
    /// than refusing.
    fn partial_cmp(&self, other: &Money) -> Option<Ordering> {
        if self.currency == other.currency {
            Some(self.minor.cmp(&other.minor))
        } else {
            None
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn usd(minor: i128) -> Money {
        Money::new(minor, Currency::USD)
    }

    fn jpy(minor: i128) -> Money {
        Money::new(minor, Currency::JPY)
    }

    #[test]
    fn an_amount_keeps_its_minor_units_and_currency() {
        let amount = usd(1_250);
        assert_eq!(amount.minor(), 1_250);
        assert_eq!(amount.currency(), Currency::USD);
    }

    #[test]
    fn zero_is_zero_and_neither_positive_nor_negative() {
        let amount = Money::zero(Currency::USD);
        assert!(amount.is_zero());
        assert!(!amount.is_positive());
        assert!(!amount.is_negative());
        assert_eq!(amount.signum(), 0);
    }

    #[test]
    fn signs_report_themselves() {
        assert!(usd(1).is_positive());
        assert!(usd(-1).is_negative());
        assert_eq!(usd(-9).signum(), -1);
        assert_eq!(usd(9).signum(), 1);
    }

    #[test]
    fn major_units_scale_by_the_exponent() {
        assert_eq!(Money::from_major(3, Currency::USD).unwrap().minor(), 300);
        assert_eq!(Money::from_major(3, Currency::JPY).unwrap().minor(), 3);
        assert_eq!(Money::from_major(3, Currency::KWD).unwrap().minor(), 3_000);
    }

    #[test]
    fn a_major_amount_beyond_the_range_overflows() {
        assert_eq!(
            Money::from_major(i128::MAX, Currency::USD).unwrap_err(),
            LedgerError::AmountOverflow
        );
    }

    #[test]
    fn amounts_of_one_currency_add_and_subtract() {
        assert_eq!(usd(300).checked_add(&usd(45)).unwrap(), usd(345));
        assert_eq!(usd(300).checked_sub(&usd(45)).unwrap(), usd(255));
    }

    #[test]
    fn subtraction_can_go_below_zero() {
        assert_eq!(usd(10).checked_sub(&usd(25)).unwrap(), usd(-15));
    }

    #[test]
    fn adding_across_currencies_is_refused() {
        let error = usd(1).checked_add(&jpy(1)).unwrap_err();
        assert!(matches!(error, LedgerError::CurrencyMismatch { .. }));
    }

    #[test]
    fn subtracting_across_currencies_is_refused() {
        assert!(usd(1).checked_sub(&jpy(1)).is_err());
    }

    #[test]
    fn addition_overflow_is_reported() {
        let big = usd(i128::MAX);
        assert_eq!(
            big.checked_add(&usd(1)).unwrap_err(),
            LedgerError::AmountOverflow
        );
    }

    #[test]
    fn negation_and_absolute_value_work() {
        assert_eq!(usd(-40).checked_neg().unwrap(), usd(40));
        assert_eq!(usd(-40).checked_abs().unwrap(), usd(40));
        assert_eq!(usd(40).checked_abs().unwrap(), usd(40));
    }

    #[test]
    fn negating_the_smallest_value_overflows() {
        assert!(usd(i128::MIN).checked_neg().is_err());
        assert!(usd(i128::MIN).checked_abs().is_err());
    }

    #[test]
    fn multiplying_by_a_whole_number_repeats_the_amount() {
        assert_eq!(usd(125).checked_mul(4).unwrap(), usd(500));
        assert_eq!(usd(125).checked_mul(0).unwrap(), usd(0));
        assert_eq!(usd(125).checked_mul(-2).unwrap(), usd(-250));
    }

    #[test]
    fn scaling_multiplies_before_it_divides() {
        let fee = usd(1).scale(7, 10_000, Rounding::AwayFromZero).unwrap();
        assert_eq!(fee, usd(1));
        let exact = usd(10_000).scale(7, 10_000, Rounding::HalfUp).unwrap();
        assert_eq!(exact, usd(7));
    }

    #[test]
    fn scaling_respects_the_rounding_mode() {
        let amount = usd(1_005);
        assert_eq!(amount.scale(1, 2, Rounding::HalfUp).unwrap(), usd(503));
        assert_eq!(amount.scale(1, 2, Rounding::HalfDown).unwrap(), usd(502));
        assert_eq!(amount.scale(1, 2, Rounding::TowardZero).unwrap(), usd(502));
    }

    #[test]
    fn scaling_keeps_the_currency() {
        assert_eq!(
            jpy(500).scale(1, 3, Rounding::Floor).unwrap().currency(),
            Currency::JPY
        );
    }

    #[test]
    fn scaling_by_zero_denominator_is_refused() {
        assert!(usd(100).scale(1, 0, Rounding::HalfUp).is_err());
    }

    #[test]
    fn splitting_hands_back_amounts_that_sum_to_the_original() {
        let parts = usd(1_000).split(&[1, 1, 1]).unwrap();
        let total = Money::total(Currency::USD, &parts).unwrap();
        assert_eq!(total, usd(1_000));
        assert_eq!(parts.len(), 3);
    }

    #[test]
    fn splitting_keeps_the_currency_on_every_part() {
        for part in jpy(7).split(&[1, 1, 1]).unwrap() {
            assert_eq!(part.currency(), Currency::JPY);
        }
    }

    #[test]
    fn splitting_a_negative_amount_stays_negative() {
        let parts = usd(-10).split(&[1, 1, 1]).unwrap();
        assert!(parts.iter().all(|part| part.is_negative()));
        assert_eq!(Money::total(Currency::USD, &parts).unwrap(), usd(-10));
    }

    #[test]
    fn totalling_nothing_is_zero_in_the_named_currency() {
        let total = Money::total(Currency::EUR, &[]).unwrap();
        assert!(total.is_zero());
        assert_eq!(total.currency(), Currency::EUR);
    }

    #[test]
    fn totalling_a_mixed_run_is_refused() {
        assert!(Money::total(Currency::USD, &[usd(1), jpy(1)]).is_err());
    }

    #[test]
    fn the_smaller_and_larger_of_two_amounts_are_reported() {
        assert_eq!(usd(5).checked_min(&usd(9)).unwrap(), usd(5));
        assert_eq!(usd(5).checked_max(&usd(9)).unwrap(), usd(9));
        assert_eq!(usd(-5).checked_min(&usd(-9)).unwrap(), usd(-9));
    }

    #[test]
    fn comparing_across_currencies_is_refused() {
        assert!(usd(5).checked_min(&jpy(9)).is_err());
        assert_eq!(usd(5).partial_cmp(&jpy(9)), None);
    }

    #[test]
    fn amounts_of_one_currency_order_numerically() {
        assert!(usd(5) < usd(9));
        assert!(usd(-1) < usd(0));
        assert_eq!(usd(5).partial_cmp(&usd(5)), Some(Ordering::Equal));
    }

    #[test]
    fn equality_takes_the_currency_into_account() {
        assert_ne!(usd(0), jpy(0));
        assert_eq!(usd(0), Money::zero(Currency::USD));
    }

    #[test]
    fn a_two_decimal_amount_renders_with_two_places() {
        assert_eq!(usd(1_234).to_string(), "USD 12.34");
        assert_eq!(usd(4).to_string(), "USD 0.04");
        assert_eq!(usd(0).to_string(), "USD 0.00");
    }

    #[test]
    fn a_negative_amount_renders_with_a_leading_sign() {
        assert_eq!(usd(-5).to_string(), "USD -0.05");
        assert_eq!(usd(-1_234).to_string(), "USD -12.34");
    }

    #[test]
    fn a_zero_decimal_amount_renders_without_a_point() {
        assert_eq!(jpy(1_234).to_string(), "JPY 1234");
        assert_eq!(jpy(-7).to_string(), "JPY -7");
    }

    #[test]
    fn a_three_decimal_amount_renders_with_three_places() {
        let amount = Money::new(1_234, Currency::KWD);
        assert_eq!(amount.to_string(), "KWD 1.234");
    }

    #[test]
    fn amounts_round_trip_through_their_text() {
        for amount in [usd(0), usd(1), usd(-1), usd(123_456), jpy(-9)] {
            assert_eq!(Money::parse(&amount.to_string()).unwrap(), amount);
        }
    }

    #[test]
    fn parsing_accepts_a_missing_fraction() {
        assert_eq!(Money::parse("USD 12").unwrap(), usd(1_200));
    }

    #[test]
    fn parsing_pads_a_short_fraction() {
        assert_eq!(Money::parse("USD 12.5").unwrap(), usd(1_250));
    }

    #[test]
    fn parsing_refuses_more_precision_than_the_currency_has() {
        assert!(Money::parse("USD 12.345").is_err());
        assert!(Money::parse("JPY 12.3").is_err());
    }

    #[test]
    fn parsing_refuses_a_trailing_point() {
        assert!(Money::parse("USD 12.").is_err());
    }

    #[test]
    fn parsing_refuses_a_missing_currency() {
        assert!(Money::parse("12.34").is_err());
    }

    #[test]
    fn parsing_refuses_an_unknown_currency() {
        assert!(Money::parse("XYZ 12.34").is_err());
    }

    #[test]
    fn parsing_refuses_a_leading_plus() {
        assert!(Money::parse("USD +12.34").is_err());
    }

    #[test]
    fn parsing_refuses_letters_in_the_amount() {
        assert!(Money::parse("USD 1a.34").is_err());
        assert!(Money::parse("USD 12.3x").is_err());
    }

    #[test]
    fn parsing_refuses_an_empty_amount() {
        assert!(Money::parse("USD ").is_err());
    }

    #[test]
    fn the_amount_text_omits_the_currency() {
        assert_eq!(usd(-1_234).amount_text(), "-12.34");
        assert_eq!(jpy(9).amount_text(), "9");
    }

    #[test]
    fn debug_shows_the_raw_minor_units() {
        assert_eq!(format!("{:?}", usd(-1_234)), "USD(-1234)");
    }

    #[test]
    fn hashing_separates_amount_from_currency() {
        let mut dollars = Hasher::new();
        usd(100).hash_into(&mut dollars);
        let mut yen = Hasher::new();
        jpy(100).hash_into(&mut yen);
        assert_ne!(dollars.finish(), yen.finish());
    }

    #[test]
    fn hashing_is_reproducible() {
        let mut first = Hasher::new();
        usd(-42).hash_into(&mut first);
        let mut second = Hasher::new();
        usd(-42).hash_into(&mut second);
        assert_eq!(first.finish(), second.finish());
    }
}
