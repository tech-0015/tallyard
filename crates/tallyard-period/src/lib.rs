//! Accounting periods and closing them.
//!
//! A period is a calendar month; the ledger never reads a clock, so which
//! period an entry belongs to is something the caller states. Periods close in
//! order, and a closed period is final.

pub mod calendar;
pub mod period_book;

pub use calendar::PeriodCode;
pub use period_book::{Period, PeriodBook, PeriodState};
