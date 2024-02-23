//! What is actually spendable.
//!
//! An account's balance and what a caller may draw on are different numbers,
//! and the gap between them is the outstanding holds. Every check that asks
//! "is there enough?" goes through here rather than reading the balance
//! directly, so a reservation cannot be spent twice.

use tallyard_balance::BalanceBook;
use tallyard_core::canon::Canon;
use tallyard_core::{AccountId, LedgerError, Money};

use crate::hold_book::HoldBook;

/// A balance broken into what is reserved and what is left.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Availability {
    account: AccountId,
    balance: Money,
    reserved: Money,
    available: Money,
}

impl Availability {
    /// Which account this is for.
    pub fn account(&self) -> AccountId {
        self.account
    }

    /// The balance in the account's natural direction.
    pub fn balance(&self) -> Money {
        self.balance
    }

    /// How much of it is held.
    pub fn reserved(&self) -> Money {
        self.reserved
    }

    /// What is left once holds are taken off.
    pub fn available(&self) -> Money {
        self.available
    }

    /// Whether holds have pushed the spendable figure below zero.
    pub fn is_overdrawn(&self) -> bool {
        self.available.is_negative()
    }

    /// Whether `amount` fits within what is available.
    pub fn covers(&self, amount: Money) -> Result<bool, LedgerError> {
        self.available.same_currency(&amount)?;
        Ok(self.available >= amount)
    }

    /// The canonical form of this breakdown.
    pub fn canon(&self) -> Canon {
        let mut record = Canon::new("availability");
        record
            .text("account", &self.account.to_string())
            .int("balance", self.balance.minor())
            .int("reserved", self.reserved.minor())
            .int("available", self.available.minor());
        record
    }
}

/// Work out what is spendable on one account.
pub fn availability(
    balances: &BalanceBook,
    holds: &HoldBook,
    account: AccountId,
) -> Result<Availability, LedgerError> {
    let balance = balances.require(account)?;
    let natural = balance.natural()?;
    let reserved = holds.reserved(account, balance.currency())?;
    Ok(Availability {
        account,
        balance: natural,
        reserved,
        available: natural.checked_sub(&reserved)?,
    })
}

/// Whether `amount` can be drawn from `account` right now.
pub fn can_cover(
    balances: &BalanceBook,
    holds: &HoldBook,
    account: AccountId,
    amount: Money,
) -> Result<bool, LedgerError> {
    availability(balances, holds, account)?.covers(amount)
}

#[cfg(test)]
mod tests {
    use super::*;
    use tallyard_chart::Chart;
    use tallyard_core::{AccountKind, Currency};
    use tallyard_journal::{EntryDraft, Journal, Posting};

    fn usd(minor: i128) -> Money {
        Money::new(minor, Currency::USD)
    }

    fn chart() -> Chart {
        let mut chart = Chart::new();
        chart
            .open("1000", "Cash", AccountKind::Asset, Currency::USD)
            .unwrap();
        chart
            .open("4000", "Sales", AccountKind::Revenue, Currency::USD)
            .unwrap();
        chart
    }

    fn cash() -> AccountId {
        AccountId::new(1)
    }

    fn sales() -> AccountId {
        AccountId::new(2)
    }

    fn balances(minor: i128) -> BalanceBook {
        let chart = chart();
        let mut journal = Journal::new();
        if minor != 0 {
            let draft = EntryDraft::new("funding")
                .with(Posting::debit(cash(), usd(minor), "").unwrap())
                .with(Posting::credit(sales(), usd(minor), "").unwrap());
            journal.post(draft, &chart).unwrap();
        }
        BalanceBook::of(&journal, &chart).unwrap()
    }

    #[test]
    fn with_no_holds_everything_is_available() {
        let view = availability(&balances(10_000), &HoldBook::new(), cash()).unwrap();
        assert_eq!(view.balance(), usd(10_000));
        assert!(view.reserved().is_zero());
        assert_eq!(view.available(), usd(10_000));
        assert!(!view.is_overdrawn());
    }

    #[test]
    fn a_hold_reduces_what_is_available() {
        let mut holds = HoldBook::new();
        holds.place(cash(), usd(3_000), None).unwrap();
        let view = availability(&balances(10_000), &holds, cash()).unwrap();
        assert_eq!(view.reserved(), usd(3_000));
        assert_eq!(view.available(), usd(7_000));
    }

    #[test]
    fn several_holds_stack_up() {
        let mut holds = HoldBook::new();
        holds.place(cash(), usd(3_000), None).unwrap();
        holds.place(cash(), usd(2_500), None).unwrap();
        let view = availability(&balances(10_000), &holds, cash()).unwrap();
        assert_eq!(view.available(), usd(4_500));
    }

    #[test]
    fn a_released_hold_stops_reducing_the_balance() {
        let mut holds = HoldBook::new();
        let id = holds.place(cash(), usd(3_000), None).unwrap();
        holds.release(id).unwrap();
        let view = availability(&balances(10_000), &holds, cash()).unwrap();
        assert_eq!(view.available(), usd(10_000));
    }

    #[test]
    fn a_captured_hold_stops_reducing_the_balance() {
        let mut holds = HoldBook::new();
        let id = holds.place(cash(), usd(3_000), None).unwrap();
        holds.capture(id, usd(1_000)).unwrap();
        let view = availability(&balances(10_000), &holds, cash()).unwrap();
        assert!(view.reserved().is_zero());
    }

    #[test]
    fn holds_on_another_account_do_not_count() {
        let mut holds = HoldBook::new();
        holds.place(sales(), usd(3_000), None).unwrap();
        let view = availability(&balances(10_000), &holds, cash()).unwrap();
        assert_eq!(view.available(), usd(10_000));
    }

    #[test]
    fn holds_larger_than_the_balance_overdraw_it() {
        let mut holds = HoldBook::new();
        holds.place(cash(), usd(12_000), None).unwrap();
        let view = availability(&balances(10_000), &holds, cash()).unwrap();
        assert_eq!(view.available(), usd(-2_000));
        assert!(view.is_overdrawn());
    }

    #[test]
    fn an_amount_within_the_available_figure_is_covered() {
        let view = availability(&balances(10_000), &HoldBook::new(), cash()).unwrap();
        assert!(view.covers(usd(9_999)).unwrap());
        assert!(view.covers(usd(10_000)).unwrap());
        assert!(!view.covers(usd(10_001)).unwrap());
    }

    #[test]
    fn coverage_asks_about_the_available_figure_not_the_balance() {
        let mut holds = HoldBook::new();
        holds.place(cash(), usd(9_000), None).unwrap();
        assert!(!can_cover(&balances(10_000), &holds, cash(), usd(5_000)).unwrap());
        assert!(can_cover(&balances(10_000), &holds, cash(), usd(1_000)).unwrap());
    }

    #[test]
    fn coverage_in_the_wrong_currency_is_refused() {
        let view = availability(&balances(10_000), &HoldBook::new(), cash()).unwrap();
        assert!(view.covers(Money::new(1, Currency::EUR)).is_err());
    }

    #[test]
    fn an_unknown_account_is_refused() {
        let error =
            availability(&balances(10_000), &HoldBook::new(), AccountId::new(99)).unwrap_err();
        assert_eq!(error.kind(), tallyard_core::ErrorKind::NotFound);
    }

    #[test]
    fn an_untouched_account_has_nothing_available() {
        let view = availability(&balances(0), &HoldBook::new(), cash()).unwrap();
        assert!(view.available().is_zero());
        assert!(!view.is_overdrawn());
    }

    #[test]
    fn a_revenue_account_reports_its_natural_balance() {
        let view = availability(&balances(10_000), &HoldBook::new(), sales()).unwrap();
        assert_eq!(view.balance(), usd(10_000));
    }

    #[test]
    fn the_canon_names_all_three_figures() {
        let mut holds = HoldBook::new();
        holds.place(cash(), usd(3_000), None).unwrap();
        let record = availability(&balances(10_000), &holds, cash())
            .unwrap()
            .canon();
        assert_eq!(record.tag(), "availability");
        assert_eq!(record.get("balance"), Some("10000"));
        assert_eq!(record.get("reserved"), Some("3000"));
        assert_eq!(record.get("available"), Some("7000"));
    }
}
