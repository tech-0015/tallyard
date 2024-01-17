//! Identifiers.
//!
//! Every record in the ledger is named by a small integer wrapped in its own
//! type, so an account number can never be passed where an entry number is
//! wanted. The textual form is `prefix:00000042` — the prefix keeps the
//! identifier self-describing in a log line, and the zero padding keeps a
//! plain lexicographic sort agreeing with the numeric one for the first
//! hundred million records.

use core::fmt;

use crate::fault::LedgerError;

/// The number of digits an identifier is padded to.
pub const ID_WIDTH: usize = 8;

fn parse_identifier(prefix: &'static str, text: &str) -> Result<u64, LedgerError> {
    let Some((found, digits)) = text.split_once(':') else {
        return Err(LedgerError::invalid(format!(
            "identifier {text:?} has no {prefix:?} prefix"
        )));
    };
    if found != prefix {
        return Err(LedgerError::invalid(format!(
            "identifier {text:?} is not a {prefix:?}"
        )));
    }
    if digits.is_empty() || !digits.bytes().all(|byte| byte.is_ascii_digit()) {
        return Err(LedgerError::invalid(format!(
            "identifier {text:?} has a non-numeric body"
        )));
    }
    digits
        .parse::<u64>()
        .map_err(|_| LedgerError::invalid(format!("identifier {text:?} is out of range")))
}

macro_rules! identifier {
    ($(#[$doc:meta])* $name:ident, $prefix:literal, $what:literal) => {
        $(#[$doc])*
        #[derive(Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Default)]
        pub struct $name(u64);

        impl $name {
            /// The textual prefix this identifier renders with.
            pub const PREFIX: &'static str = $prefix;

            /// What kind of record this identifier names, for error messages.
            pub const WHAT: &'static str = $what;

            /// The first identifier ever issued.
            pub const FIRST: $name = $name(1);

            /// Wrap a raw number.
            pub const fn new(value: u64) -> $name {
                $name(value)
            }

            /// The raw number.
            pub const fn value(&self) -> u64 {
                self.0
            }

            /// The next identifier, or `None` once the space is exhausted.
            pub fn next(&self) -> Option<$name> {
                self.0.checked_add(1).map($name)
            }

            /// Read an identifier back from its textual form.
            pub fn parse(text: &str) -> Result<$name, LedgerError> {
                parse_identifier($prefix, text).map($name)
            }
        }

        impl fmt::Display for $name {
            fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
                write!(formatter, "{}:{:0width$}", $prefix, self.0, width = ID_WIDTH)
            }
        }

        impl fmt::Debug for $name {
            fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
                fmt::Display::fmt(self, formatter)
            }
        }
    };
}

identifier!(
    /// Names an account in the chart of accounts.
    AccountId,
    "acct",
    "account"
);
identifier!(
    /// Names a journal entry.
    EntryId,
    "entry",
    "entry"
);
identifier!(
    /// Names a batch of journal entries posted together.
    BatchId,
    "batch",
    "batch"
);
identifier!(
    /// Names an external counterparty.
    PartyId,
    "party",
    "party"
);
identifier!(
    /// Names an authorization hold.
    HoldId,
    "hold",
    "hold"
);
identifier!(
    /// Names a settlement instruction.
    InstructionId,
    "instr",
    "instruction"
);
identifier!(
    /// Names a line on an external statement.
    StatementId,
    "stmt",
    "statement line"
);

/// A logical position in the ledger's own ordering.
///
/// The ledger never reads a wall clock. Everything that needs to say "this
/// happened before that" says it with a sequence number, which is handed out
/// by whichever log is doing the recording.
#[derive(Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Default)]
pub struct SeqNo(u64);

impl SeqNo {
    /// The position before anything has been recorded.
    pub const ZERO: SeqNo = SeqNo(0);

    /// Wrap a raw position.
    pub const fn new(value: u64) -> SeqNo {
        SeqNo(value)
    }

    /// The raw position.
    pub const fn value(&self) -> u64 {
        self.0
    }

    /// The next position, or `None` once the space is exhausted.
    pub fn next(&self) -> Option<SeqNo> {
        self.0.checked_add(1).map(SeqNo)
    }

    /// How far ahead `self` is of `earlier`, saturating at zero.
    pub fn distance_from(&self, earlier: SeqNo) -> u64 {
        self.0.saturating_sub(earlier.0)
    }
}

impl fmt::Display for SeqNo {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(formatter, "{}", self.0)
    }
}

impl fmt::Debug for SeqNo {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(formatter, "seq#{}", self.0)
    }
}

/// An externally supplied reference, used to make posting idempotent.
///
/// Callers hand one of these in with a request; if the ledger has seen it
/// before it returns the record it made the first time instead of making a
/// second one. That only works if two callers agree on what "the same"
/// reference is, so the accepted shape is deliberately narrow.
#[derive(Clone, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct Reference(String);

impl Reference {
    /// The longest reference the ledger will store.
    pub const MAX_LEN: usize = 64;

    /// Validate and wrap a reference.
    ///
    /// References are one to [`Reference::MAX_LEN`] characters of ASCII
    /// letters, digits, `-`, `_`, `.` and `/`. Anything else is refused
    /// rather than normalised, because silently folding two references
    /// together is the one failure mode idempotency cannot survive.
    pub fn new(text: &str) -> Result<Reference, LedgerError> {
        if text.is_empty() {
            return Err(LedgerError::invalid("reference is empty"));
        }
        if text.len() > Reference::MAX_LEN {
            return Err(LedgerError::invalid(format!(
                "reference of {} characters exceeds {}",
                text.len(),
                Reference::MAX_LEN
            )));
        }
        for byte in text.bytes() {
            let acceptable =
                byte.is_ascii_alphanumeric() || matches!(byte, b'-' | b'_' | b'.' | b'/');
            if !acceptable {
                return Err(LedgerError::invalid(format!(
                    "reference {text:?} contains an unsupported character"
                )));
            }
        }
        Ok(Reference(text.to_string()))
    }

    /// The reference text.
    pub fn as_str(&self) -> &str {
        &self.0
    }
}

impl fmt::Display for Reference {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter.write_str(&self.0)
    }
}

impl fmt::Debug for Reference {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(formatter, "ref{:?}", self.0)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn an_identifier_renders_with_its_prefix_and_padding() {
        assert_eq!(AccountId::new(42).to_string(), "acct:00000042");
        assert_eq!(EntryId::new(7).to_string(), "entry:00000007");
        assert_eq!(HoldId::new(1).to_string(), "hold:00000001");
    }

    #[test]
    fn identifiers_round_trip_through_their_text() {
        let account = AccountId::new(915_004);
        assert_eq!(AccountId::parse(&account.to_string()).unwrap(), account);
    }

    #[test]
    fn a_value_wider_than_the_padding_still_round_trips() {
        let entry = EntryId::new(1_234_567_890);
        assert_eq!(entry.to_string(), "entry:1234567890");
        assert_eq!(EntryId::parse(&entry.to_string()).unwrap(), entry);
    }

    #[test]
    fn parsing_rejects_the_wrong_prefix() {
        assert!(AccountId::parse("entry:00000042").is_err());
    }

    #[test]
    fn parsing_rejects_a_missing_prefix() {
        assert!(AccountId::parse("00000042").is_err());
    }

    #[test]
    fn parsing_rejects_an_empty_body() {
        assert!(AccountId::parse("acct:").is_err());
    }

    #[test]
    fn parsing_rejects_a_non_numeric_body() {
        assert!(AccountId::parse("acct:0000004x").is_err());
        assert!(AccountId::parse("acct:-4").is_err());
    }

    #[test]
    fn parsing_rejects_a_body_out_of_range() {
        assert!(AccountId::parse("acct:99999999999999999999999").is_err());
    }

    #[test]
    fn identifiers_of_different_kinds_do_not_share_a_prefix() {
        let prefixes = [
            AccountId::PREFIX,
            EntryId::PREFIX,
            BatchId::PREFIX,
            PartyId::PREFIX,
            HoldId::PREFIX,
            InstructionId::PREFIX,
            StatementId::PREFIX,
        ];
        let mut sorted = prefixes.to_vec();
        sorted.sort_unstable();
        sorted.dedup();
        assert_eq!(sorted.len(), prefixes.len());
    }

    #[test]
    fn the_first_identifier_is_one() {
        assert_eq!(AccountId::FIRST.value(), 1);
        assert_eq!(BatchId::FIRST.value(), 1);
    }

    #[test]
    fn identifiers_advance_by_one() {
        assert_eq!(AccountId::new(4).next().unwrap(), AccountId::new(5));
    }

    #[test]
    fn an_exhausted_identifier_space_reports_nothing() {
        assert_eq!(AccountId::new(u64::MAX).next(), None);
    }

    #[test]
    fn identifiers_sort_numerically() {
        let mut ids = vec![AccountId::new(30), AccountId::new(4), AccountId::new(100)];
        ids.sort();
        assert_eq!(
            ids,
            vec![AccountId::new(4), AccountId::new(30), AccountId::new(100)]
        );
    }

    #[test]
    fn padded_text_sorts_the_same_way_as_the_numbers() {
        let mut text = [
            AccountId::new(30).to_string(),
            AccountId::new(4).to_string(),
            AccountId::new(100).to_string(),
        ];
        text.sort();
        assert_eq!(text[0], "acct:00000004");
        assert_eq!(text[2], "acct:00000100");
    }

    #[test]
    fn debug_and_display_agree_for_identifiers() {
        let party = PartyId::new(9);
        assert_eq!(format!("{party:?}"), party.to_string());
    }

    #[test]
    fn each_identifier_knows_what_it_names() {
        assert_eq!(AccountId::WHAT, "account");
        assert_eq!(StatementId::WHAT, "statement line");
    }

    #[test]
    fn a_sequence_starts_at_zero_and_advances() {
        assert_eq!(SeqNo::ZERO.value(), 0);
        assert_eq!(SeqNo::ZERO.next().unwrap(), SeqNo::new(1));
    }

    #[test]
    fn a_sequence_renders_as_a_plain_number() {
        assert_eq!(SeqNo::new(12).to_string(), "12");
        assert_eq!(format!("{:?}", SeqNo::new(12)), "seq#12");
    }

    #[test]
    fn sequence_distance_counts_forward_only() {
        assert_eq!(SeqNo::new(10).distance_from(SeqNo::new(4)), 6);
        assert_eq!(SeqNo::new(4).distance_from(SeqNo::new(10)), 0);
    }

    #[test]
    fn an_exhausted_sequence_reports_nothing() {
        assert_eq!(SeqNo::new(u64::MAX).next(), None);
    }

    #[test]
    fn a_plain_reference_is_accepted() {
        let reference = Reference::new("invoice/2026-03-14_001").unwrap();
        assert_eq!(reference.as_str(), "invoice/2026-03-14_001");
        assert_eq!(reference.to_string(), "invoice/2026-03-14_001");
    }

    #[test]
    fn an_empty_reference_is_refused() {
        assert!(Reference::new("").is_err());
    }

    #[test]
    fn an_over_long_reference_is_refused() {
        let long = "a".repeat(Reference::MAX_LEN + 1);
        assert!(Reference::new(&long).is_err());
        assert!(Reference::new(&long[..Reference::MAX_LEN]).is_ok());
    }

    #[test]
    fn a_reference_with_whitespace_is_refused() {
        assert!(Reference::new("invoice 001").is_err());
    }

    #[test]
    fn a_reference_with_a_colon_is_refused() {
        assert!(Reference::new("invoice:001").is_err());
    }

    #[test]
    fn references_that_differ_only_in_case_stay_distinct() {
        assert_ne!(
            Reference::new("Ref-1").unwrap(),
            Reference::new("ref-1").unwrap()
        );
    }

    #[test]
    fn reference_debug_quotes_the_text() {
        let reference = Reference::new("abc").unwrap();
        assert_eq!(format!("{reference:?}"), "ref\"abc\"");
    }
}
