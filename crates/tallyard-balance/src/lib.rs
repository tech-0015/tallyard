//! Balances and the trial balance.
//!
//! Nothing here is authoritative. Every figure is folded out of the journal on
//! demand, so there is no cached total that can drift away from the entries it
//! is supposed to summarise.

pub mod balance_book;
pub mod trial;

pub use balance_book::{AccountBalance, BalanceBook};
pub use trial::{TrialBalance, TrialRow};
