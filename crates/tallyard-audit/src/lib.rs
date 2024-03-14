//! The audit trail and the hash chain that ties it together.
//!
//! Records are appended and never touched again. Each carries a link covering
//! itself and everything before it, so a partial edit cannot be made to add
//! up — see [`chain`] for what that does and does not buy.

pub mod chain;
pub mod trail;

pub use chain::{first_divergence, link, recompute, verify, GENESIS};
pub use trail::{AuditKind, AuditRecord, AuditTrail};
