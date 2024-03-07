//! Accounting periods.
//!
//! A period is a calendar month written `2026-03`. The ledger does not read a
//! clock, so a period is never "the current one" — it is whichever period the
//! caller says an entry belongs to, and the only thing this module knows is
//! how periods are named and which one follows which.

use core::cmp::Ordering;
use core::fmt;

use tallyard_core::LedgerError;

/// The earliest year a period may name.
pub const MIN_YEAR: u16 = 1900;

/// The latest year a period may name.
pub const MAX_YEAR: u16 = 2999;

/// One accounting period.
#[derive(Clone, Copy, PartialEq, Eq, Hash)]
pub struct PeriodCode {
    year: u16,
    month: u8,
}

impl PeriodCode {
    /// Build a period from a year and a month.
    pub fn new(year: u16, month: u8) -> Result<PeriodCode, LedgerError> {
        if !(MIN_YEAR..=MAX_YEAR).contains(&year) {
            return Err(LedgerError::invalid(format!(
                "period year {year} is outside {MIN_YEAR}-{MAX_YEAR}"
            )));
        }
        if !(1..=12).contains(&month) {
            return Err(LedgerError::invalid(format!(
                "period month {month} is not 1-12"
            )));
        }
        Ok(PeriodCode { year, month })
    }

    /// Read a period back from its `YYYY-MM` form.
    pub fn parse(text: &str) -> Result<PeriodCode, LedgerError> {
        let malformed = || LedgerError::invalid(format!("period {text:?} is not YYYY-MM"));
        let Some((year, month)) = text.split_once('-') else {
            return Err(malformed());
        };
        if year.len() != 4 || month.len() != 2 {
            return Err(malformed());
        }
        if !year
            .bytes()
            .chain(month.bytes())
            .all(|b| b.is_ascii_digit())
        {
            return Err(malformed());
        }
        PeriodCode::new(
            year.parse().map_err(|_| malformed())?,
            month.parse().map_err(|_| malformed())?,
        )
    }

    /// The year.
    pub fn year(&self) -> u16 {
        self.year
    }

    /// The month, one through twelve.
    pub fn month(&self) -> u8 {
        self.month
    }

    /// How many months have passed since year zero, for ordering and spans.
    pub fn ordinal(&self) -> u32 {
        u32::from(self.year) * 12 + u32::from(self.month) - 1
    }

    /// The period after this one.
    pub fn next(&self) -> Result<PeriodCode, LedgerError> {
        if self.month == 12 {
            PeriodCode::new(self.year + 1, 1)
        } else {
            PeriodCode::new(self.year, self.month + 1)
        }
    }

    /// The period before this one.
    pub fn previous(&self) -> Result<PeriodCode, LedgerError> {
        if self.month == 1 {
            PeriodCode::new(self.year.saturating_sub(1), 12)
        } else {
            PeriodCode::new(self.year, self.month - 1)
        }
    }

    /// Whether this is the first period of its year.
    pub fn is_year_start(&self) -> bool {
        self.month == 1
    }

    /// Whether this is the last period of its year.
    pub fn is_year_end(&self) -> bool {
        self.month == 12
    }

    /// How many periods separate this one from `other`.
    pub fn distance_to(&self, other: PeriodCode) -> i64 {
        i64::from(other.ordinal()) - i64::from(self.ordinal())
    }

    /// Every period from this one up to and including `last`.
    pub fn through(&self, last: PeriodCode) -> Result<Vec<PeriodCode>, LedgerError> {
        if last < *self {
            return Err(LedgerError::invalid(format!(
                "period {last} is before {self}"
            )));
        }
        let mut span = vec![*self];
        let mut current = *self;
        while current < last {
            current = current.next()?;
            span.push(current);
        }
        Ok(span)
    }
}

impl Ord for PeriodCode {
    fn cmp(&self, other: &PeriodCode) -> Ordering {
        self.ordinal().cmp(&other.ordinal())
    }
}

impl PartialOrd for PeriodCode {
    fn partial_cmp(&self, other: &PeriodCode) -> Option<Ordering> {
        Some(self.cmp(other))
    }
}

impl fmt::Display for PeriodCode {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(formatter, "{:04}-{:02}", self.year, self.month)
    }
}

impl fmt::Debug for PeriodCode {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        fmt::Display::fmt(self, formatter)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn period(text: &str) -> PeriodCode {
        PeriodCode::parse(text).unwrap()
    }

    #[test]
    fn a_period_keeps_its_year_and_month() {
        let code = PeriodCode::new(2026, 3).unwrap();
        assert_eq!(code.year(), 2026);
        assert_eq!(code.month(), 3);
    }

    #[test]
    fn a_period_renders_zero_padded() {
        assert_eq!(PeriodCode::new(2026, 3).unwrap().to_string(), "2026-03");
        assert_eq!(PeriodCode::new(2026, 12).unwrap().to_string(), "2026-12");
    }

    #[test]
    fn a_period_round_trips_through_its_text() {
        for text in ["2026-01", "2026-12", "1900-06"] {
            assert_eq!(period(text).to_string(), text);
        }
    }

    #[test]
    fn a_month_outside_the_year_is_refused() {
        assert!(PeriodCode::new(2026, 0).is_err());
        assert!(PeriodCode::new(2026, 13).is_err());
    }

    #[test]
    fn a_year_outside_the_range_is_refused() {
        assert!(PeriodCode::new(MIN_YEAR - 1, 1).is_err());
        assert!(PeriodCode::new(MAX_YEAR + 1, 1).is_err());
        assert!(PeriodCode::new(MIN_YEAR, 1).is_ok());
        assert!(PeriodCode::new(MAX_YEAR, 12).is_ok());
    }

    #[test]
    fn a_malformed_period_is_refused() {
        for text in [
            "2026", "2026-3", "26-03", "2026-13", "2026/03", "", "abcd-ef",
        ] {
            assert!(PeriodCode::parse(text).is_err(), "{text}");
        }
    }

    #[test]
    fn the_next_period_advances_the_month() {
        assert_eq!(period("2026-03").next().unwrap(), period("2026-04"));
    }

    #[test]
    fn the_next_period_rolls_the_year_over() {
        assert_eq!(period("2026-12").next().unwrap(), period("2027-01"));
    }

    #[test]
    fn the_previous_period_steps_the_month_back() {
        assert_eq!(period("2026-03").previous().unwrap(), period("2026-02"));
    }

    #[test]
    fn the_previous_period_rolls_the_year_back() {
        assert_eq!(period("2027-01").previous().unwrap(), period("2026-12"));
    }

    #[test]
    fn stepping_forward_and_back_returns_the_original() {
        let code = period("2026-07");
        assert_eq!(code.next().unwrap().previous().unwrap(), code);
    }

    #[test]
    fn the_last_period_cannot_advance() {
        assert!(PeriodCode::new(MAX_YEAR, 12).unwrap().next().is_err());
    }

    #[test]
    fn the_first_period_cannot_step_back() {
        assert!(PeriodCode::new(MIN_YEAR, 1).unwrap().previous().is_err());
    }

    #[test]
    fn year_boundaries_are_recognised() {
        assert!(period("2026-01").is_year_start());
        assert!(!period("2026-01").is_year_end());
        assert!(period("2026-12").is_year_end());
    }

    #[test]
    fn periods_order_chronologically() {
        assert!(period("2026-01") < period("2026-02"));
        assert!(period("2026-12") < period("2027-01"));
        assert!(period("2026-09") < period("2026-10"));
    }

    #[test]
    fn periods_sort_chronologically() {
        let mut codes = [period("2027-01"), period("2026-03"), period("2026-12")];
        codes.sort();
        assert_eq!(codes[0], period("2026-03"));
        assert_eq!(codes[2], period("2027-01"));
    }

    #[test]
    fn the_distance_counts_months_in_both_directions() {
        assert_eq!(period("2026-01").distance_to(period("2026-04")), 3);
        assert_eq!(period("2026-04").distance_to(period("2026-01")), -3);
        assert_eq!(period("2026-12").distance_to(period("2027-01")), 1);
        assert_eq!(period("2026-05").distance_to(period("2026-05")), 0);
    }

    #[test]
    fn a_span_covers_both_ends() {
        let span = period("2026-11").through(period("2027-02")).unwrap();
        let text: Vec<String> = span.iter().map(PeriodCode::to_string).collect();
        assert_eq!(text, vec!["2026-11", "2026-12", "2027-01", "2027-02"]);
    }

    #[test]
    fn a_span_of_one_period_is_just_that_period() {
        let span = period("2026-03").through(period("2026-03")).unwrap();
        assert_eq!(span, vec![period("2026-03")]);
    }

    #[test]
    fn a_backwards_span_is_refused() {
        assert!(period("2026-05").through(period("2026-04")).is_err());
    }

    #[test]
    fn debug_and_display_agree() {
        let code = period("2026-03");
        assert_eq!(format!("{code:?}"), code.to_string());
    }
}
