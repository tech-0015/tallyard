//! Converting an amount through a rate table.
//!
//! A conversion keeps the amount it started from, the amount it produced and
//! the rate that took it there. Callers need all three: the ledger records the
//! two amounts, and the audit trail records which rate was believed at the
//! time, because a conversion nobody can reproduce later is a conversion
//! nobody can defend.
//!
//! Only pairs the table quotes directly are converted, in either direction. A
//! table that knows `USD` to `EUR` and `EUR` to `JPY` still cannot convert
//! `USD` to `JPY`, and says so rather than inventing a cross rate.

use tallyard_core::canon::Canon;
use tallyard_core::{Currency, Digest, LedgerError, Money, Rounding};

use crate::rate_table::{Rate, RateTable};

/// The result of converting one amount into another currency.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Conversion {
    from: Money,
    to: Money,
    rate: Rate,
    inverted: bool,
    rounding: Rounding,
}

impl Conversion {
    /// The amount that was converted.
    pub fn from(&self) -> Money {
        self.from
    }

    /// The amount that came out.
    pub fn to(&self) -> Money {
        self.to
    }

    /// The rate as it was applied, already flipped if it had to be.
    pub fn rate(&self) -> Rate {
        self.rate
    }

    /// Whether the table quoted the opposite pair and the rate was flipped.
    pub fn was_inverted(&self) -> bool {
        self.inverted
    }

    /// The rounding mode that produced the result.
    pub fn rounding(&self) -> Rounding {
        self.rounding
    }

    /// The canonical form of this conversion.
    pub fn canon(&self) -> Canon {
        let mut record = Canon::new("conversion");
        record
            .text("from", &self.from.to_string())
            .text("to", &self.to.to_string())
            .int("numerator", self.rate.numerator())
            .int("denominator", self.rate.denominator())
            .flag("inverted", self.inverted)
            .text("rounding", self.rounding.label());
        record
    }

    /// The fingerprint of this conversion.
    pub fn digest(&self) -> Digest {
        self.canon().digest()
    }
}

/// Convert an amount using a rate already chosen.
pub fn convert_with(
    rate: &Rate,
    amount: Money,
    rounding: Rounding,
) -> Result<Conversion, LedgerError> {
    let converted = rate.apply(amount, rounding)?;
    Ok(Conversion {
        from: amount,
        to: converted,
        rate: *rate,
        inverted: false,
        rounding,
    })
}

/// Convert an amount into `target` using whatever the table quotes.
///
/// The direct pair is preferred. If only the opposite pair is quoted, its
/// inverse is used and the conversion says so. Converting an amount into the
/// currency it is already in is refused: there is nothing to look up, and
/// silently returning the input would hide a caller that had lost track of
/// what it was holding.
pub fn convert(
    table: &RateTable,
    amount: Money,
    target: Currency,
    rounding: Rounding,
) -> Result<Conversion, LedgerError> {
    let source = amount.currency();
    if source == target {
        return Err(LedgerError::invalid(format!(
            "{amount} is already in {target}"
        )));
    }
    if let Some(rate) = table.get(source, target) {
        return convert_with(rate, amount, rounding);
    }
    if let Some(rate) = table.get(target, source) {
        let flipped = rate.inverted();
        let converted = flipped.apply(amount, rounding)?;
        return Ok(Conversion {
            from: amount,
            to: converted,
            rate: flipped,
            inverted: true,
            rounding,
        });
    }
    Err(LedgerError::missing("rate", format!("{source}/{target}")))
}

/// Whether the table can convert between these two currencies in one step.
pub fn can_convert(table: &RateTable, source: Currency, target: Currency) -> bool {
    source != target && (table.contains(source, target) || table.contains(target, source))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn usd(minor: i128) -> Money {
        Money::new(minor, Currency::USD)
    }

    fn eur(minor: i128) -> Money {
        Money::new(minor, Currency::EUR)
    }

    fn table() -> RateTable {
        let mut table = RateTable::new();
        table
            .insert(Rate::new(Currency::USD, Currency::EUR, 2, 1).unwrap())
            .unwrap();
        table
            .insert(Rate::new(Currency::GBP, Currency::JPY, 190, 1).unwrap())
            .unwrap();
        table
    }

    #[test]
    fn a_direct_pair_converts() {
        let conversion = convert(&table(), usd(100), Currency::EUR, Rounding::HalfUp).unwrap();
        assert_eq!(conversion.from(), usd(100));
        assert_eq!(conversion.to(), eur(200));
        assert!(!conversion.was_inverted());
    }

    #[test]
    fn the_reverse_of_a_quoted_pair_converts_by_inversion() {
        let conversion = convert(&table(), eur(200), Currency::USD, Rounding::HalfUp).unwrap();
        assert_eq!(conversion.to(), usd(100));
        assert!(conversion.was_inverted());
        assert_eq!(conversion.rate().from(), Currency::EUR);
        assert_eq!(conversion.rate().to(), Currency::USD);
    }

    #[test]
    fn an_unquoted_pair_is_refused() {
        let error = convert(&table(), usd(100), Currency::JPY, Rounding::HalfUp).unwrap_err();
        assert_eq!(error.kind(), tallyard_core::ErrorKind::NotFound);
    }

    #[test]
    fn a_cross_rate_is_not_invented() {
        let mut table = RateTable::new();
        table
            .insert(Rate::new(Currency::USD, Currency::EUR, 2, 1).unwrap())
            .unwrap();
        table
            .insert(Rate::new(Currency::EUR, Currency::JPY, 3, 1).unwrap())
            .unwrap();
        assert!(convert(&table, usd(100), Currency::JPY, Rounding::HalfUp).is_err());
    }

    #[test]
    fn converting_into_the_same_currency_is_refused() {
        let error = convert(&table(), usd(100), Currency::USD, Rounding::HalfUp).unwrap_err();
        assert_eq!(error.kind(), tallyard_core::ErrorKind::InvalidInput);
    }

    #[test]
    fn conversion_keeps_the_rounding_mode_it_used() {
        let conversion = convert(&table(), usd(100), Currency::EUR, Rounding::Floor).unwrap();
        assert_eq!(conversion.rounding(), Rounding::Floor);
    }

    #[test]
    fn the_rounding_mode_changes_the_result() {
        let mut table = RateTable::new();
        table
            .insert(Rate::new(Currency::USD, Currency::EUR, 1, 3).unwrap())
            .unwrap();
        let down = convert(&table, usd(100), Currency::EUR, Rounding::TowardZero).unwrap();
        let up = convert(&table, usd(100), Currency::EUR, Rounding::AwayFromZero).unwrap();
        assert_eq!(down.to().minor(), 33);
        assert_eq!(up.to().minor(), 34);
    }

    #[test]
    fn converting_with_a_chosen_rate_is_never_inverted() {
        let rate = Rate::new(Currency::USD, Currency::EUR, 2, 1).unwrap();
        let conversion = convert_with(&rate, usd(100), Rounding::HalfUp).unwrap();
        assert!(!conversion.was_inverted());
        assert_eq!(conversion.to(), eur(200));
    }

    #[test]
    fn converting_with_a_mismatched_rate_is_refused() {
        let rate = Rate::new(Currency::GBP, Currency::JPY, 190, 1).unwrap();
        assert!(convert_with(&rate, usd(100), Rounding::HalfUp).is_err());
    }

    #[test]
    fn converting_zero_gives_zero_in_the_target() {
        let conversion = convert(&table(), usd(0), Currency::EUR, Rounding::HalfUp).unwrap();
        assert!(conversion.to().is_zero());
        assert_eq!(conversion.to().currency(), Currency::EUR);
    }

    #[test]
    fn a_negative_amount_converts_negatively() {
        let conversion = convert(&table(), usd(-100), Currency::EUR, Rounding::HalfUp).unwrap();
        assert_eq!(conversion.to(), eur(-200));
    }

    #[test]
    fn a_quoted_pair_is_convertible_both_ways() {
        let table = table();
        assert!(can_convert(&table, Currency::USD, Currency::EUR));
        assert!(can_convert(&table, Currency::EUR, Currency::USD));
    }

    #[test]
    fn an_unquoted_pair_is_not_convertible() {
        assert!(!can_convert(&table(), Currency::USD, Currency::JPY));
    }

    #[test]
    fn a_currency_is_never_convertible_into_itself() {
        assert!(!can_convert(&table(), Currency::USD, Currency::USD));
    }

    #[test]
    fn a_round_trip_through_a_whole_rate_returns_the_original() {
        let table = table();
        let out = convert(&table, usd(100), Currency::EUR, Rounding::HalfUp).unwrap();
        let back = convert(&table, out.to(), Currency::USD, Rounding::HalfUp).unwrap();
        assert_eq!(back.to(), usd(100));
    }

    #[test]
    fn a_round_trip_through_a_fractional_rate_may_lose_a_unit() {
        let mut table = RateTable::new();
        table
            .insert(Rate::new(Currency::USD, Currency::EUR, 1, 3).unwrap())
            .unwrap();
        let out = convert(&table, usd(100), Currency::EUR, Rounding::TowardZero).unwrap();
        let back = convert(&table, out.to(), Currency::USD, Rounding::TowardZero).unwrap();
        assert_eq!(out.to().minor(), 33);
        assert_eq!(back.to().minor(), 99);
    }

    #[test]
    fn crossing_minor_unit_scales_converts_correctly() {
        let table = table();
        let conversion = convert(
            &table,
            Money::new(100, Currency::GBP),
            Currency::JPY,
            Rounding::HalfUp,
        )
        .unwrap();
        assert_eq!(conversion.to(), Money::new(190, Currency::JPY));
    }

    #[test]
    fn the_digest_is_reproducible() {
        let table = table();
        let left = convert(&table, usd(100), Currency::EUR, Rounding::HalfUp).unwrap();
        let right = convert(&table, usd(100), Currency::EUR, Rounding::HalfUp).unwrap();
        assert_eq!(left.digest(), right.digest());
    }

    #[test]
    fn the_digest_notices_the_direction() {
        let table = table();
        let forward = convert(&table, usd(100), Currency::EUR, Rounding::HalfUp).unwrap();
        let backward = convert(&table, eur(200), Currency::USD, Rounding::HalfUp).unwrap();
        assert_ne!(forward.digest(), backward.digest());
    }

    #[test]
    fn the_digest_notices_the_rounding_mode() {
        let table = table();
        let up = convert(&table, usd(100), Currency::EUR, Rounding::HalfUp).unwrap();
        let down = convert(&table, usd(100), Currency::EUR, Rounding::Floor).unwrap();
        assert_ne!(up.digest(), down.digest());
    }

    #[test]
    fn a_conversion_canon_names_both_amounts() {
        let table = table();
        let record = convert(&table, usd(100), Currency::EUR, Rounding::HalfUp)
            .unwrap()
            .canon();
        assert_eq!(record.tag(), "conversion");
        assert_eq!(record.get("from"), Some("USD 1.00"));
        assert_eq!(record.get("to"), Some("EUR 2.00"));
        assert_eq!(record.get("inverted"), Some("no"));
    }

    #[test]
    fn an_empty_table_converts_nothing() {
        let table = RateTable::new();
        assert!(convert(&table, usd(100), Currency::EUR, Rounding::HalfUp).is_err());
        assert!(!can_convert(&table, Currency::USD, Currency::EUR));
    }
}
