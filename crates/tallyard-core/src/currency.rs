//! Currency codes and the exponent that relates a minor unit to a major one.
//!
//! Every amount in the ledger travels in minor units, so a currency is really
//! two facts: the code that names it, and how many minor units make up one
//! major unit. Keeping the exponent attached to the code is what stops a
//! two-decimal amount from being added to a zero-decimal one by accident.
//!
//! Nothing in this module allocates on the common paths and nothing reads a
//! clock, which is what lets the rest of the workspace stay reproducible.

use core::fmt;

use crate::fault::LedgerError;

/// Ten to the power of the index, for every exponent a currency may carry.
const POWERS: [i128; 9] = [
    1,
    10,
    100,
    1_000,
    10_000,
    100_000,
    1_000_000,
    10_000_000,
    100_000_000,
];

/// The largest minor-unit exponent this ledger will accept.
pub const MAX_EXPONENT: u8 = 8;

/// A currency: a three-letter code plus the exponent of its minor unit.
///
/// `Currency` is a plain value — copying one is free, and two currencies are
/// equal only when both the code and the exponent agree. That second half
/// matters: a ledger that has been fed `JPY` with two decimals by one importer
/// and zero by another should not quietly treat the two as the same money.
#[derive(Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct Currency {
    code: [u8; 3],
    exponent: u8,
}

impl Currency {
    pub const USD: Currency = Currency::from_parts(*b"USD", 2);
    pub const EUR: Currency = Currency::from_parts(*b"EUR", 2);
    pub const GBP: Currency = Currency::from_parts(*b"GBP", 2);
    pub const CHF: Currency = Currency::from_parts(*b"CHF", 2);
    pub const JPY: Currency = Currency::from_parts(*b"JPY", 0);
    pub const KRW: Currency = Currency::from_parts(*b"KRW", 0);
    pub const CLP: Currency = Currency::from_parts(*b"CLP", 0);
    pub const ISK: Currency = Currency::from_parts(*b"ISK", 0);
    pub const BHD: Currency = Currency::from_parts(*b"BHD", 3);
    pub const KWD: Currency = Currency::from_parts(*b"KWD", 3);
    pub const TND: Currency = Currency::from_parts(*b"TND", 3);
    pub const JOD: Currency = Currency::from_parts(*b"JOD", 3);
    pub const CAD: Currency = Currency::from_parts(*b"CAD", 2);
    pub const AUD: Currency = Currency::from_parts(*b"AUD", 2);
    pub const NZD: Currency = Currency::from_parts(*b"NZD", 2);
    pub const SEK: Currency = Currency::from_parts(*b"SEK", 2);
    pub const NOK: Currency = Currency::from_parts(*b"NOK", 2);
    pub const DKK: Currency = Currency::from_parts(*b"DKK", 2);
    pub const PLN: Currency = Currency::from_parts(*b"PLN", 2);
    pub const CZK: Currency = Currency::from_parts(*b"CZK", 2);
    pub const BRL: Currency = Currency::from_parts(*b"BRL", 2);
    pub const MXN: Currency = Currency::from_parts(*b"MXN", 2);
    pub const ARS: Currency = Currency::from_parts(*b"ARS", 2);
    pub const ZAR: Currency = Currency::from_parts(*b"ZAR", 2);
    pub const INR: Currency = Currency::from_parts(*b"INR", 2);
    pub const SGD: Currency = Currency::from_parts(*b"SGD", 2);
    pub const HKD: Currency = Currency::from_parts(*b"HKD", 2);
    pub const CNY: Currency = Currency::from_parts(*b"CNY", 2);

    /// Build a currency from parts without consulting the registry.
    ///
    /// This is `const` so the named constants above can use it. It performs no
    /// validation; prefer [`Currency::custom`] when the parts come from input.
    pub const fn from_parts(code: [u8; 3], exponent: u8) -> Currency {
        Currency { code, exponent }
    }

    /// Look a code up in the registry.
    pub fn parse(code: &str) -> Result<Currency, LedgerError> {
        for candidate in REGISTRY {
            if candidate.code() == code {
                return Ok(*candidate);
            }
        }
        Err(LedgerError::UnknownCurrency {
            code: code.to_string(),
        })
    }

    /// Build a currency that is not in the registry, validating the parts.
    ///
    /// Codes must be exactly three ASCII uppercase letters and the exponent
    /// must not exceed [`MAX_EXPONENT`], because `10^exponent` has to stay
    /// well inside the range where minor-unit arithmetic is exact.
    pub fn custom(code: &str, exponent: u8) -> Result<Currency, LedgerError> {
        let bytes = code.as_bytes();
        if bytes.len() != 3 {
            return Err(LedgerError::InvalidInput {
                detail: format!("currency code {code:?} is not three characters"),
            });
        }
        for byte in bytes {
            if !byte.is_ascii_uppercase() {
                return Err(LedgerError::InvalidInput {
                    detail: format!("currency code {code:?} is not upper case ASCII"),
                });
            }
        }
        if exponent > MAX_EXPONENT {
            return Err(LedgerError::InvalidInput {
                detail: format!("currency exponent {exponent} exceeds {MAX_EXPONENT}"),
            });
        }
        Ok(Currency {
            code: [bytes[0], bytes[1], bytes[2]],
            exponent,
        })
    }

    /// The three-letter code.
    pub fn code(&self) -> &str {
        core::str::from_utf8(&self.code).unwrap_or("???")
    }

    /// How many decimal places the minor unit sits behind the major unit.
    pub fn exponent(&self) -> u8 {
        self.exponent
    }

    /// How many minor units make one major unit.
    pub fn minor_per_major(&self) -> i128 {
        POWERS[usize::from(self.exponent.min(MAX_EXPONENT))]
    }

    /// Whether this exact code and exponent pair appears in the registry.
    pub fn is_registered(&self) -> bool {
        REGISTRY.contains(self)
    }
}

impl fmt::Display for Currency {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter.write_str(self.code())
    }
}

impl fmt::Debug for Currency {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(formatter, "{}/{}", self.code(), self.exponent)
    }
}

/// Every currency the ledger knows about without being told.
pub const REGISTRY: &[Currency] = &[
    Currency::USD,
    Currency::EUR,
    Currency::GBP,
    Currency::CHF,
    Currency::JPY,
    Currency::KRW,
    Currency::CLP,
    Currency::ISK,
    Currency::BHD,
    Currency::KWD,
    Currency::TND,
    Currency::JOD,
    Currency::CAD,
    Currency::AUD,
    Currency::NZD,
    Currency::SEK,
    Currency::NOK,
    Currency::DKK,
    Currency::PLN,
    Currency::CZK,
    Currency::BRL,
    Currency::MXN,
    Currency::ARS,
    Currency::ZAR,
    Currency::INR,
    Currency::SGD,
    Currency::HKD,
    Currency::CNY,
];

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_registered_code_parses_back_to_its_constant() {
        assert_eq!(Currency::parse("USD").unwrap(), Currency::USD);
        assert_eq!(Currency::parse("JPY").unwrap(), Currency::JPY);
        assert_eq!(Currency::parse("KWD").unwrap(), Currency::KWD);
    }

    #[test]
    fn an_unregistered_code_is_rejected() {
        let error = Currency::parse("XYZ").unwrap_err();
        assert!(matches!(error, LedgerError::UnknownCurrency { .. }));
    }

    #[test]
    fn parsing_is_case_sensitive() {
        assert!(Currency::parse("usd").is_err());
    }

    #[test]
    fn every_registry_entry_reports_itself_registered() {
        for currency in REGISTRY {
            assert!(currency.is_registered(), "{currency:?}");
        }
    }

    #[test]
    fn the_registry_has_no_duplicate_codes() {
        for (index, currency) in REGISTRY.iter().enumerate() {
            for other in &REGISTRY[index + 1..] {
                assert_ne!(currency.code(), other.code(), "duplicate {currency:?}");
            }
        }
    }

    #[test]
    fn zero_decimal_currencies_have_one_minor_unit_per_major() {
        assert_eq!(Currency::JPY.minor_per_major(), 1);
        assert_eq!(Currency::KRW.minor_per_major(), 1);
    }

    #[test]
    fn two_decimal_currencies_have_a_hundred_minor_units() {
        assert_eq!(Currency::USD.minor_per_major(), 100);
        assert_eq!(Currency::EUR.minor_per_major(), 100);
    }

    #[test]
    fn three_decimal_currencies_have_a_thousand_minor_units() {
        assert_eq!(Currency::BHD.minor_per_major(), 1_000);
        assert_eq!(Currency::KWD.minor_per_major(), 1_000);
    }

    #[test]
    fn a_custom_currency_round_trips_its_parts() {
        let currency = Currency::custom("XBT", 8).unwrap();
        assert_eq!(currency.code(), "XBT");
        assert_eq!(currency.exponent(), 8);
        assert_eq!(currency.minor_per_major(), 100_000_000);
    }

    #[test]
    fn a_custom_currency_is_not_registered() {
        assert!(!Currency::custom("XBT", 8).unwrap().is_registered());
    }

    #[test]
    fn a_short_code_is_refused() {
        assert!(Currency::custom("US", 2).is_err());
    }

    #[test]
    fn a_long_code_is_refused() {
        assert!(Currency::custom("USDT", 2).is_err());
    }

    #[test]
    fn a_lower_case_code_is_refused() {
        assert!(Currency::custom("usd", 2).is_err());
    }

    #[test]
    fn a_digit_in_the_code_is_refused() {
        assert!(Currency::custom("US1", 2).is_err());
    }

    #[test]
    fn an_exponent_past_the_ceiling_is_refused() {
        assert!(Currency::custom("XBT", 9).is_err());
        assert!(Currency::custom("XBT", 8).is_ok());
    }

    #[test]
    fn the_same_code_with_a_different_exponent_is_a_different_currency() {
        let loose = Currency::custom("JPY", 2).unwrap();
        assert_ne!(loose, Currency::JPY);
        assert_eq!(loose.code(), Currency::JPY.code());
    }

    #[test]
    fn display_shows_only_the_code() {
        assert_eq!(Currency::USD.to_string(), "USD");
    }

    #[test]
    fn debug_shows_the_exponent_alongside_the_code() {
        assert_eq!(format!("{:?}", Currency::JPY), "JPY/0");
    }

    #[test]
    fn currencies_order_by_code_then_exponent() {
        let mut codes = [Currency::USD, Currency::EUR, Currency::AUD];
        codes.sort();
        assert_eq!(
            codes.iter().map(|c| c.code()).collect::<Vec<_>>(),
            vec!["AUD", "EUR", "USD"]
        );
    }

    #[test]
    fn the_registry_covers_zero_two_and_three_decimal_currencies() {
        let mut exponents = REGISTRY.iter().map(|c| c.exponent()).collect::<Vec<_>>();
        exponents.sort_unstable();
        exponents.dedup();
        assert_eq!(exponents, vec![0, 2, 3]);
    }
}
