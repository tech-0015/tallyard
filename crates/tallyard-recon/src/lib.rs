//! Reconciling an external statement against the journal.
//!
//! References are matched before amounts, and an amount only matches when
//! exactly one candidate is left. Anything else is reported rather than
//! guessed at.

pub mod matcher;
pub mod statement;

pub use matcher::{movement, reconcile, Match, MatchBasis, Reconciliation};
pub use statement::{Statement, StatementLine};
