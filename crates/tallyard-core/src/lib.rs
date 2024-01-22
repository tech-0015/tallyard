//! Core value types shared by every other crate in the workspace.
//!
//! Nothing here knows what a journal or a balance is. What it knows is how to
//! hold an amount of money without losing a unit, how to name a record, how to
//! divide something in a way both sides of a reconciliation will agree on, and
//! how to fingerprint the result so it can be checked later.
//!
//! Three properties hold across the whole crate and are relied on everywhere
//! upstream: no floating point, no wall-clock reads, and no iteration whose
//! order depends on anything but the input.

pub mod canon;
pub mod currency;
pub mod digest;
pub mod fault;
pub mod ids;
pub mod kind;
pub mod money;
pub mod rounding;

pub use canon::Canon;
pub use currency::Currency;
pub use digest::{Digest, Hasher};
pub use fault::{ErrorKind, LedgerError};
pub use ids::{
    AccountId, BatchId, EntryId, HoldId, InstructionId, PartyId, Reference, SeqNo, StatementId,
};
pub use kind::{AccountKind, Side};
pub use money::Money;
pub use rounding::{allocate, Rounding};

/// The result type used throughout the workspace.
pub type Result<T> = core::result::Result<T, LedgerError>;
