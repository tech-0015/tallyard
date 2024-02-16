//! Exchange rates, held as exact ratios.
//!
//! A rate is a numerator over a denominator, never a decimal. `1 USD =
//! 1.0842 EUR` is stored as `10842 / 10000`, which means converting and
//! converting back is a question about integer arithmetic rather than about
//! how much precision survived a `f64`.
//!
//! Rates are quoted between *major* units, the way a rate is written down on
//! a screen. The conversion arithmetic puts the minor-unit exponents back in,
//! so a USD-to-JPY rate of 150 does not have to be secretly 1.5.

use std::collections::BTreeMap;

use tallyard_core::canon::Canon;
use tallyard_core::{Currency, Digest, Hasher, LedgerError, Money, Rounding};

/// A rate between two currencies, as an exact ratio of major units.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Rate {
    from: Currency,
    to: Currency,
    numerator: i128,
    denominator: i128,
}

impl Rate {
    /// Build a rate.
    ///
    /// Both halves of the ratio must be strictly positive, and a currency
    /// cannot be quoted against itself: the identity is not a rate anyone
    /// needs to configure, and allowing it invites a table where `USD/USD`
    /// says something other than one.
    pub fn new(
        from: Currency,
        to: Currency,
        numerator: i128,
        denominator: i128,
    ) -> Result<Rate, LedgerError> {
        if from == to {
            return Err(LedgerError::invalid(format!(
                "rate quotes {from} against itself"
            )));
        }
        if numerator <= 0 || denominator <= 0 {
            return Err(LedgerError::invalid(format!(
                "rate {numerator}/{denominator} is not strictly positive"
            )));
        }
        Ok(Rate {
            from,
            to,
            numerator,
            denominator,
        })
    }

    /// The currency being sold.
    pub fn from(&self) -> Currency {
        self.from
    }

    /// The currency being bought.
    pub fn to(&self) -> Currency {
        self.to
    }

    /// The top of the ratio.
    pub fn numerator(&self) -> i128 {
        self.numerator
    }

    /// The bottom of the ratio.
    pub fn denominator(&self) -> i128 {
        self.denominator
    }

    /// The pair this rate quotes.
    pub fn pair(&self) -> (Currency, Currency) {
        (self.from, self.to)
    }

    /// The same rate quoted the other way round.
    pub fn inverted(&self) -> Rate {
        Rate {
            from: self.to,
            to: self.from,
            numerator: self.denominator,
            denominator: self.numerator,
        }
    }

    /// Convert an amount with this rate.
    ///
    /// The whole calculation is one division: the amount, the ratio and both
    /// minor-unit scales are multiplied together first and divided once at
    /// the end, so nothing is rounded twice.
    pub fn apply(&self, amount: Money, rounding: Rounding) -> Result<Money, LedgerError> {
        if amount.currency() != self.from {
            return Err(LedgerError::CurrencyMismatch {
                left: self.from,
                right: amount.currency(),
            });
        }
        let scaled = amount
            .minor()
            .checked_mul(self.numerator)
            .ok_or(LedgerError::AmountOverflow)?
            .checked_mul(self.to.minor_per_major())
            .ok_or(LedgerError::AmountOverflow)?;
        let divisor = self
            .denominator
            .checked_mul(self.from.minor_per_major())
            .ok_or(LedgerError::AmountOverflow)?;
        let minor = rounding.divide(scaled, divisor)?;
        Ok(Money::new(minor, self.to))
    }

    /// The canonical form of this rate.
    pub fn canon(&self) -> Canon {
        let mut record = Canon::new("rate");
        record
            .text("from", self.from.code())
            .text("to", self.to.code())
            .int("numerator", self.numerator)
            .int("denominator", self.denominator);
        record
    }
}

/// A set of rates, at most one per ordered pair.
#[derive(Clone, Debug, Default)]
pub struct RateTable {
    rates: BTreeMap<(Currency, Currency), Rate>,
}

impl RateTable {
    /// An empty table.
    pub fn new() -> RateTable {
        RateTable {
            rates: BTreeMap::new(),
        }
    }

    /// Record a rate.
    ///
    /// A pair may only be quoted once. Two rates for `USD` to `EUR` is not a
    /// richer table, it is a table that cannot answer the question.
    pub fn insert(&mut self, rate: Rate) -> Result<(), LedgerError> {
        if self.rates.contains_key(&rate.pair()) {
            return Err(LedgerError::duplicate(
                "rate",
                format!("{}/{}", rate.from, rate.to),
            ));
        }
        self.rates.insert(rate.pair(), rate);
        Ok(())
    }

    /// Record a rate and its inverse together.
    pub fn insert_both(&mut self, rate: Rate) -> Result<(), LedgerError> {
        self.insert(rate)?;
        self.insert(rate.inverted())
    }

    /// How many rates the table holds.
    pub fn len(&self) -> usize {
        self.rates.len()
    }

    /// Whether the table holds no rates.
    pub fn is_empty(&self) -> bool {
        self.rates.is_empty()
    }

    /// The rate quoted for this exact pair, if there is one.
    pub fn get(&self, from: Currency, to: Currency) -> Option<&Rate> {
        self.rates.get(&(from, to))
    }

    /// Whether this exact pair is quoted.
    pub fn contains(&self, from: Currency, to: Currency) -> bool {
        self.rates.contains_key(&(from, to))
    }

    /// Every pair quoted, in order.
    pub fn pairs(&self) -> Vec<(Currency, Currency)> {
        self.rates.keys().copied().collect()
    }

    /// Every rate, in pair order.
    pub fn rates(&self) -> Vec<&Rate> {
        self.rates.values().collect()
    }

    /// Every currency the table mentions, in order and without repeats.
    pub fn currencies(&self) -> Vec<Currency> {
        let mut currencies = Vec::new();
        for (from, to) in self.rates.keys() {
            currencies.push(*from);
            currencies.push(*to);
        }
        currencies.sort();
        currencies.dedup();
        currencies
    }

    /// A fingerprint of the whole table, in pair order.
    pub fn digest(&self) -> Digest {
        let mut hasher = Hasher::new();
        for rate in self.rates.values() {
            hasher.write_digest(rate.canon().digest());
        }
        hasher.finish()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn usd(minor: i128) -> Money {
        Money::new(minor, Currency::USD)
    }

    fn rate(numerator: i128, denominator: i128) -> Rate {
        Rate::new(Currency::USD, Currency::EUR, numerator, denominator).unwrap()
    }

    #[test]
    fn a_rate_keeps_its_parts() {
        let rate = rate(10_842, 10_000);
        assert_eq!(rate.from(), Currency::USD);
        assert_eq!(rate.to(), Currency::EUR);
        assert_eq!(rate.numerator(), 10_842);
        assert_eq!(rate.denominator(), 10_000);
        assert_eq!(rate.pair(), (Currency::USD, Currency::EUR));
    }

    #[test]
    fn a_rate_against_the_same_currency_is_refused() {
        assert!(Rate::new(Currency::USD, Currency::USD, 1, 1).is_err());
    }

    #[test]
    fn a_zero_or_negative_ratio_is_refused() {
        assert!(Rate::new(Currency::USD, Currency::EUR, 0, 1).is_err());
        assert!(Rate::new(Currency::USD, Currency::EUR, 1, 0).is_err());
        assert!(Rate::new(Currency::USD, Currency::EUR, -1, 1).is_err());
        assert!(Rate::new(Currency::USD, Currency::EUR, 1, -1).is_err());
    }

    #[test]
    fn inverting_swaps_the_currencies_and_the_ratio() {
        let inverted = rate(10_842, 10_000).inverted();
        assert_eq!(inverted.from(), Currency::EUR);
        assert_eq!(inverted.to(), Currency::USD);
        assert_eq!(inverted.numerator(), 10_000);
        assert_eq!(inverted.denominator(), 10_842);
    }

    #[test]
    fn inverting_twice_returns_the_original() {
        let original = rate(3, 2);
        assert_eq!(original.inverted().inverted(), original);
    }

    #[test]
    fn a_whole_rate_converts_exactly() {
        let rate = Rate::new(Currency::USD, Currency::EUR, 2, 1).unwrap();
        assert_eq!(
            rate.apply(usd(100), Rounding::HalfUp).unwrap(),
            Money::new(200, Currency::EUR)
        );
    }

    #[test]
    fn a_fractional_rate_converts_with_rounding() {
        let rate = rate(10_842, 10_000);
        let converted = rate.apply(usd(10_000), Rounding::HalfUp).unwrap();
        assert_eq!(converted, Money::new(10_842, Currency::EUR));
    }

    #[test]
    fn the_rounding_mode_decides_the_last_unit() {
        let rate = Rate::new(Currency::USD, Currency::EUR, 1, 3).unwrap();
        assert_eq!(
            rate.apply(usd(100), Rounding::TowardZero).unwrap().minor(),
            33
        );
        assert_eq!(
            rate.apply(usd(100), Rounding::AwayFromZero)
                .unwrap()
                .minor(),
            34
        );
    }

    #[test]
    fn converting_between_different_exponents_rescales() {
        let rate = Rate::new(Currency::USD, Currency::JPY, 150, 1).unwrap();
        let converted = rate.apply(usd(100), Rounding::HalfUp).unwrap();
        assert_eq!(converted, Money::new(150, Currency::JPY));
        assert_eq!(converted.to_string(), "JPY 150");
    }

    #[test]
    fn converting_from_a_zero_decimal_currency_rescales_too() {
        let rate = Rate::new(Currency::JPY, Currency::USD, 1, 150).unwrap();
        let converted = rate
            .apply(Money::new(150, Currency::JPY), Rounding::HalfUp)
            .unwrap();
        assert_eq!(converted, usd(100));
    }

    #[test]
    fn converting_zero_gives_zero() {
        let converted = rate(10_842, 10_000)
            .apply(usd(0), Rounding::HalfUp)
            .unwrap();
        assert!(converted.is_zero());
        assert_eq!(converted.currency(), Currency::EUR);
    }

    #[test]
    fn converting_a_negative_amount_keeps_the_sign() {
        let converted = rate(2, 1).apply(usd(-100), Rounding::HalfUp).unwrap();
        assert_eq!(converted, Money::new(-200, Currency::EUR));
    }

    #[test]
    fn converting_the_wrong_currency_is_refused() {
        let error = rate(2, 1)
            .apply(Money::new(100, Currency::GBP), Rounding::HalfUp)
            .unwrap_err();
        assert_eq!(error.kind(), tallyard_core::ErrorKind::CurrencyMismatch);
    }

    #[test]
    fn a_conversion_that_overflows_is_reported() {
        let rate = Rate::new(Currency::USD, Currency::EUR, i128::MAX, 1).unwrap();
        assert_eq!(
            rate.apply(usd(i128::MAX), Rounding::HalfUp).unwrap_err(),
            LedgerError::AmountOverflow
        );
    }

    #[test]
    fn a_new_table_is_empty() {
        let table = RateTable::new();
        assert!(table.is_empty());
        assert_eq!(table.len(), 0);
        assert!(table.pairs().is_empty());
        assert!(table.currencies().is_empty());
    }

    #[test]
    fn a_recorded_rate_can_be_found() {
        let mut table = RateTable::new();
        table.insert(rate(2, 1)).unwrap();
        assert!(table.contains(Currency::USD, Currency::EUR));
        assert_eq!(
            table.get(Currency::USD, Currency::EUR).unwrap().numerator(),
            2
        );
    }

    #[test]
    fn a_pair_quoted_one_way_is_not_quoted_the_other() {
        let mut table = RateTable::new();
        table.insert(rate(2, 1)).unwrap();
        assert!(!table.contains(Currency::EUR, Currency::USD));
        assert!(table.get(Currency::EUR, Currency::USD).is_none());
    }

    #[test]
    fn inserting_a_pair_twice_is_refused() {
        let mut table = RateTable::new();
        table.insert(rate(2, 1)).unwrap();
        let error = table.insert(rate(3, 1)).unwrap_err();
        assert_eq!(error.kind(), tallyard_core::ErrorKind::Duplicate);
        assert_eq!(table.len(), 1);
    }

    #[test]
    fn inserting_both_directions_quotes_the_pair_twice() {
        let mut table = RateTable::new();
        table.insert_both(rate(2, 1)).unwrap();
        assert_eq!(table.len(), 2);
        assert!(table.contains(Currency::USD, Currency::EUR));
        assert!(table.contains(Currency::EUR, Currency::USD));
    }

    #[test]
    fn inserting_both_directions_twice_is_refused() {
        let mut table = RateTable::new();
        table.insert_both(rate(2, 1)).unwrap();
        assert!(table.insert_both(rate(2, 1)).is_err());
    }

    #[test]
    fn pairs_come_back_in_order() {
        let mut table = RateTable::new();
        table.insert(rate(2, 1)).unwrap();
        table
            .insert(Rate::new(Currency::GBP, Currency::USD, 5, 4).unwrap())
            .unwrap();
        assert_eq!(
            table.pairs(),
            vec![
                (Currency::GBP, Currency::USD),
                (Currency::USD, Currency::EUR)
            ]
        );
        assert_eq!(table.rates().len(), 2);
    }

    #[test]
    fn currencies_are_listed_once_each() {
        let mut table = RateTable::new();
        table.insert_both(rate(2, 1)).unwrap();
        assert_eq!(table.currencies(), vec![Currency::EUR, Currency::USD]);
    }

    #[test]
    fn the_digest_is_reproducible() {
        let mut left = RateTable::new();
        left.insert(rate(2, 1)).unwrap();
        let mut right = RateTable::new();
        right.insert(rate(2, 1)).unwrap();
        assert_eq!(left.digest(), right.digest());
    }

    #[test]
    fn the_digest_notices_a_changed_ratio() {
        let mut left = RateTable::new();
        left.insert(rate(2, 1)).unwrap();
        let mut right = RateTable::new();
        right.insert(rate(3, 1)).unwrap();
        assert_ne!(left.digest(), right.digest());
    }

    #[test]
    fn the_digest_does_not_depend_on_insertion_order() {
        let other = Rate::new(Currency::GBP, Currency::USD, 5, 4).unwrap();
        let mut forward = RateTable::new();
        forward.insert(rate(2, 1)).unwrap();
        forward.insert(other).unwrap();
        let mut backward = RateTable::new();
        backward.insert(other).unwrap();
        backward.insert(rate(2, 1)).unwrap();
        assert_eq!(forward.digest(), backward.digest());
    }

    #[test]
    fn a_rate_canon_names_its_fields() {
        let record = rate(10_842, 10_000).canon();
        assert_eq!(record.tag(), "rate");
        assert_eq!(record.get("from"), Some("USD"));
        assert_eq!(record.get("to"), Some("EUR"));
        assert_eq!(record.get("numerator"), Some("10842"));
    }
}
