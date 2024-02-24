//! Authorization holds and the spendable balance.
//!
//! A hold reserves funds without posting anything. [`available`] is the only
//! place that answers "is there enough?", so a reservation is never spent
//! twice.

pub mod available;
pub mod hold_book;

pub use available::{availability, can_cover, Availability};
pub use hold_book::{Hold, HoldBook, HoldState};
