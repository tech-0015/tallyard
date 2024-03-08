//! Which periods are open, and what has been posted into them.
//!
//! Closing a period is how a ledger says "this is final". Once closed, nothing
//! more may be filed against it, and a correction has to go into a later
//! period where it will be visible.
//!
//! Periods close in order. Closing March while February is still open would
//! leave a hole that any later reopening rule has to reason about, and there
//! is no reading of the books in which that hole is useful.

use std::collections::BTreeMap;

use tallyard_core::canon::Canon;
use tallyard_core::{Digest, EntryId, Hasher, LedgerError};

use crate::calendar::PeriodCode;

/// Whether a period still accepts filings.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum PeriodState {
    /// Accepting entries.
    Open,
    /// Final.
    Closed,
}

impl PeriodState {
    /// The wire-stable name of this state.
    pub fn label(&self) -> &'static str {
        match self {
            PeriodState::Open => "open",
            PeriodState::Closed => "closed",
        }
    }

    /// Whether a period in this state accepts entries.
    pub fn accepts(&self) -> bool {
        matches!(self, PeriodState::Open)
    }

    /// Both states, in declaration order.
    pub fn all() -> &'static [PeriodState] {
        &[PeriodState::Open, PeriodState::Closed]
    }
}

/// One period and what has been filed against it.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Period {
    code: PeriodCode,
    state: PeriodState,
    entries: Vec<EntryId>,
}

impl Period {
    /// Which period this is.
    pub fn code(&self) -> PeriodCode {
        self.code
    }

    /// Whether it still accepts entries.
    pub fn state(&self) -> PeriodState {
        self.state
    }

    /// The entries filed against it, in the order they were filed.
    pub fn entries(&self) -> &[EntryId] {
        &self.entries
    }

    /// How many entries were filed against it.
    pub fn len(&self) -> usize {
        self.entries.len()
    }

    /// Whether nothing was filed against it.
    pub fn is_empty(&self) -> bool {
        self.entries.is_empty()
    }

    /// The canonical form of this period.
    pub fn canon(&self) -> Canon {
        let mut record = Canon::new("period");
        record
            .text("code", &self.code.to_string())
            .text("state", self.state.label())
            .uint("entries", self.entries.len() as u64);
        record
    }
}

/// Every period the ledger knows about.
#[derive(Clone, Debug, Default)]
pub struct PeriodBook {
    periods: BTreeMap<PeriodCode, Period>,
    filed: BTreeMap<u64, PeriodCode>,
}

impl PeriodBook {
    /// A book with no periods.
    pub fn new() -> PeriodBook {
        PeriodBook {
            periods: BTreeMap::new(),
            filed: BTreeMap::new(),
        }
    }

    /// A book with one period already open.
    pub fn starting(code: PeriodCode) -> PeriodBook {
        let mut book = PeriodBook::new();
        book.periods.insert(
            code,
            Period {
                code,
                state: PeriodState::Open,
                entries: Vec::new(),
            },
        );
        book
    }

    /// Open a period.
    pub fn open(&mut self, code: PeriodCode) -> Result<(), LedgerError> {
        if self.periods.contains_key(&code) {
            return Err(LedgerError::duplicate("period", code));
        }
        self.periods.insert(
            code,
            Period {
                code,
                state: PeriodState::Open,
                entries: Vec::new(),
            },
        );
        Ok(())
    }

    /// Open the period following the latest one known.
    pub fn open_next(&mut self) -> Result<PeriodCode, LedgerError> {
        let latest = self
            .periods
            .keys()
            .next_back()
            .copied()
            .ok_or_else(|| LedgerError::invalid("no period is open yet"))?;
        let next = latest.next()?;
        self.open(next)?;
        Ok(next)
    }

    /// Close a period.
    ///
    /// Every earlier period must be closed already.
    pub fn close(&mut self, code: PeriodCode) -> Result<(), LedgerError> {
        if !self.periods.contains_key(&code) {
            return Err(LedgerError::missing("period", code));
        }
        if let Some(earlier) = self
            .periods
            .values()
            .find(|period| period.code < code && period.state.accepts())
        {
            return Err(LedgerError::conflict(format!(
                "period {} is still open before {code}",
                earlier.code
            )));
        }
        let period = self.periods.get_mut(&code).expect("checked above");
        if !period.state.accepts() {
            return Err(LedgerError::conflict(format!(
                "period {code} is already closed"
            )));
        }
        period.state = PeriodState::Closed;
        Ok(())
    }

    /// File an entry against a period.
    pub fn file(&mut self, entry: EntryId, code: PeriodCode) -> Result<(), LedgerError> {
        if self.filed.contains_key(&entry.value()) {
            return Err(LedgerError::duplicate(EntryId::WHAT, entry));
        }
        let period = self
            .periods
            .get_mut(&code)
            .ok_or_else(|| LedgerError::missing("period", code))?;
        if !period.state.accepts() {
            return Err(LedgerError::PeriodClosed {
                period: code.to_string(),
            });
        }
        period.entries.push(entry);
        self.filed.insert(entry.value(), code);
        Ok(())
    }

    /// How many periods the book knows about.
    pub fn len(&self) -> usize {
        self.periods.len()
    }

    /// Whether the book knows about no periods.
    pub fn is_empty(&self) -> bool {
        self.periods.is_empty()
    }

    /// Look a period up.
    pub fn get(&self, code: PeriodCode) -> Option<&Period> {
        self.periods.get(&code)
    }

    /// Look a period up, failing if it is unknown.
    pub fn require(&self, code: PeriodCode) -> Result<&Period, LedgerError> {
        self.periods
            .get(&code)
            .ok_or_else(|| LedgerError::missing("period", code))
    }

    /// Whether a period exists and accepts entries.
    pub fn is_open(&self, code: PeriodCode) -> bool {
        matches!(self.periods.get(&code), Some(period) if period.state.accepts())
    }

    /// Fail unless the period accepts entries.
    pub fn require_open(&self, code: PeriodCode) -> Result<&Period, LedgerError> {
        let period = self.require(code)?;
        if !period.state.accepts() {
            return Err(LedgerError::PeriodClosed {
                period: code.to_string(),
            });
        }
        Ok(period)
    }

    /// Every period, oldest first.
    pub fn periods(&self) -> Vec<&Period> {
        self.periods.values().collect()
    }

    /// Every open period, oldest first.
    pub fn open_periods(&self) -> Vec<&Period> {
        self.periods
            .values()
            .filter(|period| period.state.accepts())
            .collect()
    }

    /// The earliest period still open.
    pub fn earliest_open(&self) -> Option<PeriodCode> {
        self.periods
            .values()
            .find(|period| period.state.accepts())
            .map(|period| period.code)
    }

    /// Which period an entry was filed against.
    pub fn period_of(&self, entry: EntryId) -> Option<PeriodCode> {
        self.filed.get(&entry.value()).copied()
    }

    /// A fingerprint of the whole book, oldest period first.
    pub fn digest(&self) -> Digest {
        let mut hasher = Hasher::new();
        for period in self.periods.values() {
            hasher.write_digest(period.canon().digest());
            for entry in &period.entries {
                hasher.write_u64(entry.value());
            }
        }
        hasher.finish()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn period(text: &str) -> PeriodCode {
        PeriodCode::parse(text).unwrap()
    }

    fn entry(value: u64) -> EntryId {
        EntryId::new(value)
    }

    fn book() -> PeriodBook {
        let mut book = PeriodBook::starting(period("2026-01"));
        book.open_next().unwrap();
        book.open_next().unwrap();
        book
    }

    #[test]
    fn a_new_book_knows_no_periods() {
        let book = PeriodBook::new();
        assert!(book.is_empty());
        assert_eq!(book.len(), 0);
        assert_eq!(book.earliest_open(), None);
    }

    #[test]
    fn a_started_book_has_one_open_period() {
        let book = PeriodBook::starting(period("2026-01"));
        assert_eq!(book.len(), 1);
        assert!(book.is_open(period("2026-01")));
        assert_eq!(book.earliest_open(), Some(period("2026-01")));
    }

    #[test]
    fn opening_the_next_period_follows_the_latest() {
        let book = book();
        let codes: Vec<String> = book
            .periods()
            .iter()
            .map(|p| p.code().to_string())
            .collect();
        assert_eq!(codes, vec!["2026-01", "2026-02", "2026-03"]);
    }

    #[test]
    fn opening_the_next_period_of_an_empty_book_is_refused() {
        let mut book = PeriodBook::new();
        assert!(book.open_next().is_err());
    }

    #[test]
    fn opening_a_period_twice_is_refused() {
        let mut book = book();
        let error = book.open(period("2026-02")).unwrap_err();
        assert_eq!(error.kind(), tallyard_core::ErrorKind::Duplicate);
    }

    #[test]
    fn an_unopened_period_is_not_open() {
        let book = book();
        assert!(!book.is_open(period("2026-09")));
        assert!(book.get(period("2026-09")).is_none());
        assert!(book.require(period("2026-09")).is_err());
    }

    #[test]
    fn an_entry_files_against_an_open_period() {
        let mut book = book();
        book.file(entry(1), period("2026-02")).unwrap();
        assert_eq!(
            book.require(period("2026-02")).unwrap().entries(),
            &[entry(1)]
        );
        assert_eq!(book.period_of(entry(1)), Some(period("2026-02")));
    }

    #[test]
    fn entries_keep_the_order_they_were_filed() {
        let mut book = book();
        book.file(entry(5), period("2026-01")).unwrap();
        book.file(entry(2), period("2026-01")).unwrap();
        assert_eq!(
            book.require(period("2026-01")).unwrap().entries(),
            &[entry(5), entry(2)]
        );
    }

    #[test]
    fn an_entry_files_against_one_period_only() {
        let mut book = book();
        book.file(entry(1), period("2026-01")).unwrap();
        let error = book.file(entry(1), period("2026-02")).unwrap_err();
        assert_eq!(error.kind(), tallyard_core::ErrorKind::Duplicate);
        assert!(book.require(period("2026-02")).unwrap().is_empty());
    }

    #[test]
    fn filing_against_an_unknown_period_is_refused() {
        let mut book = book();
        assert!(book.file(entry(1), period("2026-09")).is_err());
        assert_eq!(book.period_of(entry(1)), None);
    }

    #[test]
    fn closing_makes_a_period_final() {
        let mut book = book();
        book.close(period("2026-01")).unwrap();
        assert_eq!(
            book.require(period("2026-01")).unwrap().state(),
            PeriodState::Closed
        );
        assert!(!book.is_open(period("2026-01")));
    }

    #[test]
    fn a_closed_period_refuses_new_entries() {
        let mut book = book();
        book.close(period("2026-01")).unwrap();
        let error = book.file(entry(1), period("2026-01")).unwrap_err();
        assert_eq!(error.kind(), tallyard_core::ErrorKind::PeriodClosed);
        assert!(book.require_open(period("2026-01")).is_err());
    }

    #[test]
    fn a_closed_period_keeps_what_was_already_filed() {
        let mut book = book();
        book.file(entry(1), period("2026-01")).unwrap();
        book.close(period("2026-01")).unwrap();
        assert_eq!(book.require(period("2026-01")).unwrap().len(), 1);
    }

    #[test]
    fn a_later_period_still_accepts_entries() {
        let mut book = book();
        book.close(period("2026-01")).unwrap();
        assert!(book.file(entry(1), period("2026-02")).is_ok());
    }

    #[test]
    fn closing_out_of_order_is_refused() {
        let mut book = book();
        let error = book.close(period("2026-03")).unwrap_err();
        assert_eq!(error.kind(), tallyard_core::ErrorKind::Conflict);
        assert!(book.is_open(period("2026-03")));
    }

    #[test]
    fn closing_in_order_works_all_the_way_along() {
        let mut book = book();
        book.close(period("2026-01")).unwrap();
        book.close(period("2026-02")).unwrap();
        book.close(period("2026-03")).unwrap();
        assert!(book.open_periods().is_empty());
        assert_eq!(book.earliest_open(), None);
    }

    #[test]
    fn closing_twice_is_refused() {
        let mut book = book();
        book.close(period("2026-01")).unwrap();
        assert!(book.close(period("2026-01")).is_err());
    }

    #[test]
    fn closing_an_unknown_period_is_refused() {
        let mut book = book();
        let error = book.close(period("2026-09")).unwrap_err();
        assert_eq!(error.kind(), tallyard_core::ErrorKind::NotFound);
    }

    #[test]
    fn the_earliest_open_period_moves_along_as_periods_close() {
        let mut book = book();
        assert_eq!(book.earliest_open(), Some(period("2026-01")));
        book.close(period("2026-01")).unwrap();
        assert_eq!(book.earliest_open(), Some(period("2026-02")));
    }

    #[test]
    fn open_periods_are_listed_oldest_first() {
        let mut book = book();
        book.close(period("2026-01")).unwrap();
        let codes: Vec<String> = book
            .open_periods()
            .iter()
            .map(|p| p.code().to_string())
            .collect();
        assert_eq!(codes, vec!["2026-02", "2026-03"]);
    }

    #[test]
    fn an_unfiled_entry_belongs_to_no_period() {
        assert_eq!(book().period_of(entry(7)), None);
    }

    #[test]
    fn states_have_distinct_labels() {
        assert_eq!(PeriodState::all().len(), 2);
        assert!(PeriodState::Open.accepts());
        assert!(!PeriodState::Closed.accepts());
    }

    #[test]
    fn the_digest_is_reproducible() {
        assert_eq!(book().digest(), book().digest());
    }

    #[test]
    fn the_digest_notices_a_close() {
        let mut book = book();
        let before = book.digest();
        book.close(period("2026-01")).unwrap();
        assert_ne!(before, book.digest());
    }

    #[test]
    fn the_digest_notices_a_filing() {
        let mut book = book();
        let before = book.digest();
        book.file(entry(1), period("2026-01")).unwrap();
        assert_ne!(before, book.digest());
    }

    #[test]
    fn a_period_canon_names_its_state_and_count() {
        let mut book = book();
        book.file(entry(1), period("2026-01")).unwrap();
        let record = book.require(period("2026-01")).unwrap().canon();
        assert_eq!(record.tag(), "period");
        assert_eq!(record.get("code"), Some("2026-01"));
        assert_eq!(record.get("state"), Some("open"));
        assert_eq!(record.get("entries"), Some("1"));
    }
}
