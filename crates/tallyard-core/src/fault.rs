//! The one error type the whole workspace reports.
//!
//! Callers routinely want to branch on *what kind* of thing went wrong without
//! caring about the detail attached to it — a retry loop cares that a posting
//! was refused for a duplicate reference, not which reference. So the variants
//! carry the detail and [`LedgerError::kind`] projects them onto a small set of
//! stable labels that can be logged, counted and compared.

use core::fmt;

use crate::currency::Currency;

/// Everything that can go wrong inside the ledger.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum LedgerError {
    /// A currency code that is not in the registry was used.
    UnknownCurrency { code: String },
    /// Two amounts in different currencies were combined.
    CurrencyMismatch { left: Currency, right: Currency },
    /// An arithmetic step left the representable range.
    AmountOverflow,
    /// The caller supplied something the ledger cannot make sense of.
    InvalidInput { detail: String },
    /// A record was referenced that does not exist.
    NotFound { what: &'static str, id: String },
    /// A record was created twice under the same identity.
    Duplicate { what: &'static str, id: String },
    /// Debits and credits did not agree.
    Unbalanced { difference: String },
    /// A configured ceiling was reached.
    LimitExceeded { limit: u64 },
    /// The request contradicts state that is already recorded.
    Conflict { detail: String },
    /// The target period no longer accepts postings.
    PeriodClosed { period: String },
}

impl LedgerError {
    /// The stable category of this error.
    pub fn kind(&self) -> ErrorKind {
        match self {
            LedgerError::UnknownCurrency { .. } => ErrorKind::UnknownCurrency,
            LedgerError::CurrencyMismatch { .. } => ErrorKind::CurrencyMismatch,
            LedgerError::AmountOverflow => ErrorKind::AmountOverflow,
            LedgerError::InvalidInput { .. } => ErrorKind::InvalidInput,
            LedgerError::NotFound { .. } => ErrorKind::NotFound,
            LedgerError::Duplicate { .. } => ErrorKind::Duplicate,
            LedgerError::Unbalanced { .. } => ErrorKind::Unbalanced,
            LedgerError::LimitExceeded { .. } => ErrorKind::LimitExceeded,
            LedgerError::Conflict { .. } => ErrorKind::Conflict,
            LedgerError::PeriodClosed { .. } => ErrorKind::PeriodClosed,
        }
    }

    /// Shorthand for the most common construction.
    pub fn invalid(detail: impl Into<String>) -> LedgerError {
        LedgerError::InvalidInput {
            detail: detail.into(),
        }
    }

    /// Shorthand for a missing record.
    pub fn missing(what: &'static str, id: impl fmt::Display) -> LedgerError {
        LedgerError::NotFound {
            what,
            id: id.to_string(),
        }
    }

    /// Shorthand for a record that already exists.
    pub fn duplicate(what: &'static str, id: impl fmt::Display) -> LedgerError {
        LedgerError::Duplicate {
            what,
            id: id.to_string(),
        }
    }

    /// Shorthand for a contradiction with recorded state.
    pub fn conflict(detail: impl Into<String>) -> LedgerError {
        LedgerError::Conflict {
            detail: detail.into(),
        }
    }
}

impl fmt::Display for LedgerError {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            LedgerError::UnknownCurrency { code } => {
                write!(formatter, "unknown currency {code}")
            }
            LedgerError::CurrencyMismatch { left, right } => {
                write!(formatter, "currency mismatch between {left} and {right}")
            }
            LedgerError::AmountOverflow => formatter.write_str("amount overflow"),
            LedgerError::InvalidInput { detail } => write!(formatter, "invalid input: {detail}"),
            LedgerError::NotFound { what, id } => write!(formatter, "no such {what}: {id}"),
            LedgerError::Duplicate { what, id } => write!(formatter, "duplicate {what}: {id}"),
            LedgerError::Unbalanced { difference } => {
                write!(formatter, "entry is out of balance by {difference}")
            }
            LedgerError::LimitExceeded { limit } => {
                write!(formatter, "limit of {limit} exceeded")
            }
            LedgerError::Conflict { detail } => write!(formatter, "conflict: {detail}"),
            LedgerError::PeriodClosed { period } => write!(formatter, "period {period} is closed"),
        }
    }
}

impl std::error::Error for LedgerError {}

/// The stable category of a [`LedgerError`].
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum ErrorKind {
    UnknownCurrency,
    CurrencyMismatch,
    AmountOverflow,
    InvalidInput,
    NotFound,
    Duplicate,
    Unbalanced,
    LimitExceeded,
    Conflict,
    PeriodClosed,
}

impl ErrorKind {
    /// The wire-stable name of this category.
    ///
    /// These strings appear in reports and in the audit trail, so they are
    /// part of the ledger's contract and do not change with refactoring.
    pub fn label(&self) -> &'static str {
        match self {
            ErrorKind::UnknownCurrency => "unknown_currency",
            ErrorKind::CurrencyMismatch => "currency_mismatch",
            ErrorKind::AmountOverflow => "amount_overflow",
            ErrorKind::InvalidInput => "invalid_input",
            ErrorKind::NotFound => "not_found",
            ErrorKind::Duplicate => "duplicate",
            ErrorKind::Unbalanced => "unbalanced",
            ErrorKind::LimitExceeded => "limit_exceeded",
            ErrorKind::Conflict => "conflict",
            ErrorKind::PeriodClosed => "period_closed",
        }
    }

    /// Whether retrying the identical request could plausibly succeed later.
    ///
    /// A caller that batches work uses this to decide whether to park a
    /// request or drop it: a closed period may reopen and a limit may be
    /// raised, but malformed input will still be malformed next time.
    pub fn is_transient(&self) -> bool {
        matches!(
            self,
            ErrorKind::LimitExceeded | ErrorKind::PeriodClosed | ErrorKind::Conflict
        )
    }

    /// Every category, in declaration order.
    pub fn all() -> &'static [ErrorKind] {
        &[
            ErrorKind::UnknownCurrency,
            ErrorKind::CurrencyMismatch,
            ErrorKind::AmountOverflow,
            ErrorKind::InvalidInput,
            ErrorKind::NotFound,
            ErrorKind::Duplicate,
            ErrorKind::Unbalanced,
            ErrorKind::LimitExceeded,
            ErrorKind::Conflict,
            ErrorKind::PeriodClosed,
        ]
    }
}

impl fmt::Display for ErrorKind {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter.write_str(self.label())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_kind_has_a_distinct_label() {
        let mut labels = ErrorKind::all()
            .iter()
            .map(|k| k.label())
            .collect::<Vec<_>>();
        let count = labels.len();
        labels.sort_unstable();
        labels.dedup();
        assert_eq!(labels.len(), count);
    }

    #[test]
    fn labels_are_lower_snake_case() {
        for kind in ErrorKind::all() {
            let label = kind.label();
            assert!(!label.is_empty());
            assert!(
                label.chars().all(|c| c.is_ascii_lowercase() || c == '_'),
                "{label}"
            );
        }
    }

    #[test]
    fn display_of_a_kind_is_its_label() {
        assert_eq!(ErrorKind::NotFound.to_string(), "not_found");
    }

    #[test]
    fn an_unknown_currency_reports_its_own_kind() {
        let error = LedgerError::UnknownCurrency {
            code: "XYZ".to_string(),
        };
        assert_eq!(error.kind(), ErrorKind::UnknownCurrency);
        assert_eq!(error.kind().label(), "unknown_currency");
    }

    #[test]
    fn a_mismatch_names_both_currencies() {
        let error = LedgerError::CurrencyMismatch {
            left: Currency::USD,
            right: Currency::EUR,
        };
        let text = error.to_string();
        assert!(text.contains("USD"), "{text}");
        assert!(text.contains("EUR"), "{text}");
    }

    #[test]
    fn the_missing_helper_records_what_and_which() {
        let error = LedgerError::missing("account", "acct:00000007");
        assert_eq!(error.kind(), ErrorKind::NotFound);
        assert_eq!(error.to_string(), "no such account: acct:00000007");
    }

    #[test]
    fn the_duplicate_helper_records_what_and_which() {
        let error = LedgerError::duplicate("entry", "entry:00000003");
        assert_eq!(error.kind(), ErrorKind::Duplicate);
        assert_eq!(error.to_string(), "duplicate entry: entry:00000003");
    }

    #[test]
    fn the_invalid_helper_keeps_the_detail() {
        let error = LedgerError::invalid("empty batch");
        assert_eq!(error.to_string(), "invalid input: empty batch");
    }

    #[test]
    fn the_conflict_helper_keeps_the_detail() {
        let error = LedgerError::conflict("already captured");
        assert_eq!(error.kind(), ErrorKind::Conflict);
        assert!(error.to_string().contains("already captured"));
    }

    #[test]
    fn overflow_displays_without_detail() {
        assert_eq!(LedgerError::AmountOverflow.to_string(), "amount overflow");
    }

    #[test]
    fn a_closed_period_names_the_period() {
        let error = LedgerError::PeriodClosed {
            period: "2026-03".to_string(),
        };
        assert_eq!(error.to_string(), "period 2026-03 is closed");
        assert_eq!(error.kind(), ErrorKind::PeriodClosed);
    }

    #[test]
    fn an_unbalanced_entry_reports_the_difference() {
        let error = LedgerError::Unbalanced {
            difference: "USD 0.01".to_string(),
        };
        assert!(error.to_string().contains("0.01"));
    }

    #[test]
    fn a_limit_reports_the_ceiling_it_hit() {
        let error = LedgerError::LimitExceeded { limit: 4096 };
        assert!(error.to_string().contains("4096"));
    }

    #[test]
    fn only_the_recoverable_kinds_are_transient() {
        let transient = ErrorKind::all()
            .iter()
            .filter(|kind| kind.is_transient())
            .copied()
            .collect::<Vec<_>>();
        assert_eq!(
            transient,
            vec![
                ErrorKind::LimitExceeded,
                ErrorKind::Conflict,
                ErrorKind::PeriodClosed
            ]
        );
    }

    #[test]
    fn malformed_input_is_never_transient() {
        assert!(!ErrorKind::InvalidInput.is_transient());
        assert!(!ErrorKind::Unbalanced.is_transient());
        assert!(!ErrorKind::AmountOverflow.is_transient());
    }

    #[test]
    fn errors_compare_by_value() {
        assert_eq!(
            LedgerError::invalid("same"),
            LedgerError::invalid("same".to_string())
        );
        assert_ne!(LedgerError::invalid("a"), LedgerError::invalid("b"));
    }

    #[test]
    fn the_kind_list_is_complete() {
        assert_eq!(ErrorKind::all().len(), 10);
    }
}
