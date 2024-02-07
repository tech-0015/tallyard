//! The append-only double-entry journal.
//!
//! A [`posting::Posting`] is one line, an [`entry_draft::EntryDraft`] gathers
//! lines until they balance, and [`journal_log::Journal`] records the result
//! and never lets go of it. Corrections go through [`reversal`], which records
//! the opposite entry rather than editing the original.

pub mod entry_draft;
pub mod journal_log;
pub mod posting;
pub mod reversal;

pub use entry_draft::EntryDraft;
pub use journal_log::{EntryStatus, Journal, JournalEntry};
pub use posting::Posting;
pub use reversal::{is_reversible, reversal_of, reverse, reversed_entry};
