//! Balances, accumulated from the journal.
//!
//! A balance is not stored anywhere authoritative. It is folded out of the
//! entries every time it is asked for, which is slower than keeping a running
//! total and very much harder to get wrong: there is no cache to invalidate
//! and no path by which the balances and the journal can disagree.
//!
//! Both sides are kept separately rather than as one net figure. A trial
//! balance has to show debits and credits in their own columns, and an
//! account that has moved a million dollars in each direction is a different
//! thing from one that has never been touched.

use std::collections::BTreeMap;

use tallyard_chart::Chart;
use tallyard_core::canon::Canon;
use tallyard_core::{AccountId, AccountKind, Currency, Digest, Hasher, LedgerError, Money, Side};
use tallyard_journal::{Journal, JournalEntry};

/// What one account has moved.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct AccountBalance {
    account: AccountId,
    kind: AccountKind,
    currency: Currency,
    debits: Money,
    credits: Money,
}

impl AccountBalance {
    /// An account that has not moved.
    pub fn empty(account: AccountId, kind: AccountKind, currency: Currency) -> AccountBalance {
        AccountBalance {
            account,
            kind,
            currency,
            debits: Money::zero(currency),
            credits: Money::zero(currency),
        }
    }

    /// Which account this is.
    pub fn account(&self) -> AccountId {
        self.account
    }

    /// The account's class.
    pub fn kind(&self) -> AccountKind {
        self.kind
    }

    /// The account's currency.
    pub fn currency(&self) -> Currency {
        self.currency
    }

    /// Everything debited to the account.
    pub fn debits(&self) -> Money {
        self.debits
    }

    /// Everything credited to the account.
    pub fn credits(&self) -> Money {
        self.credits
    }

    /// Debits minus credits.
    pub fn net(&self) -> Result<Money, LedgerError> {
        self.debits.checked_sub(&self.credits)
    }

    /// The balance in the direction the account naturally grows.
    ///
    /// An asset with more debits than credits reports a positive figure, and
    /// so does a liability with more credits than debits. This is the number
    /// a statement prints; [`AccountBalance::net`] is the one arithmetic uses.
    pub fn natural(&self) -> Result<Money, LedgerError> {
        let net = self.net()?;
        if self.kind.normal_side() == Side::Debit {
            Ok(net)
        } else {
            net.checked_neg()
        }
    }

    /// Whether the two sides cancel exactly.
    pub fn is_zero(&self) -> bool {
        matches!(self.net(), Ok(net) if net.is_zero())
    }

    /// Whether the account has seen no movement at all.
    pub fn is_untouched(&self) -> bool {
        self.debits.is_zero() && self.credits.is_zero()
    }

    /// The total moved in either direction.
    pub fn turnover(&self) -> Result<Money, LedgerError> {
        self.debits.checked_add(&self.credits)
    }

    /// Add one side of one posting.
    pub fn accumulate(&mut self, side: Side, amount: Money) -> Result<(), LedgerError> {
        match side {
            Side::Debit => self.debits = self.debits.checked_add(&amount)?,
            Side::Credit => self.credits = self.credits.checked_add(&amount)?,
        }
        Ok(())
    }

    /// The canonical form of this balance.
    pub fn canon(&self) -> Canon {
        let mut record = Canon::new("balance");
        record
            .text("account", &self.account.to_string())
            .text("kind", self.kind.label())
            .text("currency", self.currency.code())
            .int("debits", self.debits.minor())
            .int("credits", self.credits.minor());
        record
    }
}

/// Every account's balance.
#[derive(Clone, Debug, Default)]
pub struct BalanceBook {
    balances: BTreeMap<AccountId, AccountBalance>,
}

impl BalanceBook {
    /// A book in which nothing has moved.
    pub fn new() -> BalanceBook {
        BalanceBook {
            balances: BTreeMap::new(),
        }
    }

    /// Every account in the chart, all at zero.
    pub fn opened(chart: &Chart) -> BalanceBook {
        let mut book = BalanceBook::new();
        for account in chart.accounts() {
            book.balances.insert(
                account.id(),
                AccountBalance::empty(account.id(), account.kind(), account.currency()),
            );
        }
        book
    }

    /// Fold every entry in the journal into a book.
    pub fn of(journal: &Journal, chart: &Chart) -> Result<BalanceBook, LedgerError> {
        let mut book = BalanceBook::opened(chart);
        for entry in journal.entries() {
            book.apply(entry, chart)?;
        }
        Ok(book)
    }

    /// Fold one entry in.
    pub fn apply(&mut self, entry: &JournalEntry, chart: &Chart) -> Result<(), LedgerError> {
        for posting in entry.postings() {
            let account = chart.require(posting.account())?;
            let balance = self.balances.entry(account.id()).or_insert_with(|| {
                AccountBalance::empty(account.id(), account.kind(), account.currency())
            });
            if balance.currency != posting.amount().currency() {
                return Err(LedgerError::CurrencyMismatch {
                    left: balance.currency,
                    right: posting.amount().currency(),
                });
            }
            balance.accumulate(posting.side(), posting.amount())?;
        }
        Ok(())
    }

    /// How many accounts the book knows about.
    pub fn len(&self) -> usize {
        self.balances.len()
    }

    /// Whether the book knows about no accounts.
    pub fn is_empty(&self) -> bool {
        self.balances.is_empty()
    }

    /// One account's balance.
    pub fn get(&self, account: AccountId) -> Option<&AccountBalance> {
        self.balances.get(&account)
    }

    /// One account's balance, failing if the account is unknown.
    pub fn require(&self, account: AccountId) -> Result<&AccountBalance, LedgerError> {
        self.balances
            .get(&account)
            .ok_or_else(|| LedgerError::missing(AccountId::WHAT, account))
    }

    /// Every balance, in account order.
    pub fn balances(&self) -> Vec<&AccountBalance> {
        self.balances.values().collect()
    }

    /// Every balance that has seen movement, in account order.
    pub fn touched(&self) -> Vec<&AccountBalance> {
        self.balances
            .values()
            .filter(|balance| !balance.is_untouched())
            .collect()
    }

    /// Every currency any account is kept in, in order and without repeats.
    pub fn currencies(&self) -> Vec<Currency> {
        let mut currencies: Vec<Currency> = self
            .balances
            .values()
            .map(|balance| balance.currency)
            .collect();
        currencies.sort();
        currencies.dedup();
        currencies
    }

    /// The total of one side across every account in one currency.
    pub fn total(&self, currency: Currency, side: Side) -> Result<Money, LedgerError> {
        let mut running = Money::zero(currency);
        for balance in self.balances.values() {
            if balance.currency != currency {
                continue;
            }
            let amount = match side {
                Side::Debit => balance.debits,
                Side::Credit => balance.credits,
            };
            running = running.checked_add(&amount)?;
        }
        Ok(running)
    }

    /// The net across every account of one class in one currency.
    pub fn total_for_kind(
        &self,
        currency: Currency,
        kind: AccountKind,
    ) -> Result<Money, LedgerError> {
        let mut running = Money::zero(currency);
        for balance in self.balances.values() {
            if balance.currency != currency || balance.kind != kind {
                continue;
            }
            running = running.checked_add(&balance.natural()?)?;
        }
        Ok(running)
    }

    /// Whether debits and credits agree in every currency.
    pub fn is_balanced(&self) -> Result<bool, LedgerError> {
        for currency in self.currencies() {
            if self.total(currency, Side::Debit)? != self.total(currency, Side::Credit)? {
                return Ok(false);
            }
        }
        Ok(true)
    }

    /// A fingerprint of the whole book, in account order.
    pub fn digest(&self) -> Digest {
        let mut hasher = Hasher::new();
        for balance in self.balances.values() {
            hasher.write_digest(balance.canon().digest());
        }
        hasher.finish()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use tallyard_journal::{EntryDraft, Posting};

    fn usd(minor: i128) -> Money {
        Money::new(minor, Currency::USD)
    }

    fn chart() -> Chart {
        let mut chart = Chart::new();
        chart
            .open("1000", "Cash", AccountKind::Asset, Currency::USD)
            .unwrap();
        chart
            .open("2000", "Payables", AccountKind::Liability, Currency::USD)
            .unwrap();
        chart
            .open("4000", "Sales", AccountKind::Revenue, Currency::USD)
            .unwrap();
        chart
            .open("5000", "Rent", AccountKind::Expense, Currency::USD)
            .unwrap();
        chart
            .open("6000", "Euro cash", AccountKind::Asset, Currency::EUR)
            .unwrap();
        chart
            .open("6100", "Euro sales", AccountKind::Revenue, Currency::EUR)
            .unwrap();
        chart
    }

    fn cash() -> AccountId {
        AccountId::new(1)
    }

    fn payables() -> AccountId {
        AccountId::new(2)
    }

    fn sales() -> AccountId {
        AccountId::new(3)
    }

    fn rent() -> AccountId {
        AccountId::new(4)
    }

    fn journal_with(entries: &[(i128, AccountId, AccountId)]) -> Journal {
        let chart = chart();
        let mut journal = Journal::new();
        for (minor, debit, credit) in entries {
            let draft = EntryDraft::new("entry")
                .with(Posting::debit(*debit, usd(*minor), "").unwrap())
                .with(Posting::credit(*credit, usd(*minor), "").unwrap());
            journal.post(draft, &chart).unwrap();
        }
        journal
    }

    #[test]
    fn a_new_book_knows_nothing() {
        let book = BalanceBook::new();
        assert!(book.is_empty());
        assert_eq!(book.len(), 0);
    }

    #[test]
    fn an_opened_book_covers_every_account_at_zero() {
        let chart = chart();
        let book = BalanceBook::opened(&chart);
        assert_eq!(book.len(), chart.len());
        assert!(book.balances().iter().all(|balance| balance.is_untouched()));
        assert!(book.touched().is_empty());
    }

    #[test]
    fn folding_a_journal_moves_both_sides() {
        let journal = journal_with(&[(1_000, cash(), sales())]);
        let book = BalanceBook::of(&journal, &chart()).unwrap();
        assert_eq!(book.require(cash()).unwrap().debits(), usd(1_000));
        assert_eq!(book.require(cash()).unwrap().credits(), usd(0));
        assert_eq!(book.require(sales()).unwrap().credits(), usd(1_000));
    }

    #[test]
    fn balances_accumulate_across_entries() {
        let journal = journal_with(&[(1_000, cash(), sales()), (500, cash(), sales())]);
        let book = BalanceBook::of(&journal, &chart()).unwrap();
        assert_eq!(book.require(cash()).unwrap().debits(), usd(1_500));
    }

    #[test]
    fn both_directions_are_kept_apart() {
        let journal = journal_with(&[(1_000, cash(), sales()), (400, rent(), cash())]);
        let book = BalanceBook::of(&journal, &chart()).unwrap();
        let balance = book.require(cash()).unwrap();
        assert_eq!(balance.debits(), usd(1_000));
        assert_eq!(balance.credits(), usd(400));
        assert_eq!(balance.net().unwrap(), usd(600));
        assert_eq!(balance.turnover().unwrap(), usd(1_400));
    }

    #[test]
    fn an_asset_grows_on_the_debit_side() {
        let journal = journal_with(&[(1_000, cash(), sales())]);
        let book = BalanceBook::of(&journal, &chart()).unwrap();
        assert_eq!(book.require(cash()).unwrap().natural().unwrap(), usd(1_000));
    }

    #[test]
    fn a_revenue_account_grows_on_the_credit_side() {
        let journal = journal_with(&[(1_000, cash(), sales())]);
        let book = BalanceBook::of(&journal, &chart()).unwrap();
        assert_eq!(
            book.require(sales()).unwrap().natural().unwrap(),
            usd(1_000)
        );
        assert_eq!(book.require(sales()).unwrap().net().unwrap(), usd(-1_000));
    }

    #[test]
    fn a_liability_grows_on_the_credit_side() {
        let journal = journal_with(&[(700, rent(), payables())]);
        let book = BalanceBook::of(&journal, &chart()).unwrap();
        assert_eq!(
            book.require(payables()).unwrap().natural().unwrap(),
            usd(700)
        );
    }

    #[test]
    fn an_expense_grows_on_the_debit_side() {
        let journal = journal_with(&[(700, rent(), payables())]);
        let book = BalanceBook::of(&journal, &chart()).unwrap();
        assert_eq!(book.require(rent()).unwrap().natural().unwrap(), usd(700));
    }

    #[test]
    fn an_account_moved_both_ways_can_net_to_zero() {
        let journal = journal_with(&[(500, cash(), sales()), (500, sales(), cash())]);
        let book = BalanceBook::of(&journal, &chart()).unwrap();
        let balance = book.require(cash()).unwrap();
        assert!(balance.is_zero());
        assert!(!balance.is_untouched());
    }

    #[test]
    fn an_untouched_account_is_zero_and_untouched() {
        let book = BalanceBook::of(&journal_with(&[(500, cash(), sales())]), &chart()).unwrap();
        let balance = book.require(rent()).unwrap();
        assert!(balance.is_zero());
        assert!(balance.is_untouched());
    }

    #[test]
    fn only_moved_accounts_are_listed_as_touched() {
        let book = BalanceBook::of(&journal_with(&[(500, cash(), sales())]), &chart()).unwrap();
        let touched: Vec<AccountId> = book.touched().iter().map(|b| b.account()).collect();
        assert_eq!(touched, vec![cash(), sales()]);
    }

    #[test]
    fn an_unknown_account_is_not_found() {
        let book = BalanceBook::of(&journal_with(&[]), &chart()).unwrap();
        assert!(book.get(AccountId::new(99)).is_none());
        assert!(book.require(AccountId::new(99)).is_err());
    }

    #[test]
    fn balances_come_back_in_account_order() {
        let book = BalanceBook::of(&journal_with(&[(500, cash(), sales())]), &chart()).unwrap();
        let accounts: Vec<u64> = book
            .balances()
            .iter()
            .map(|b| b.account().value())
            .collect();
        let mut sorted = accounts.clone();
        sorted.sort_unstable();
        assert_eq!(accounts, sorted);
    }

    #[test]
    fn every_currency_in_the_chart_is_listed() {
        let book = BalanceBook::opened(&chart());
        assert_eq!(book.currencies(), vec![Currency::EUR, Currency::USD]);
    }

    #[test]
    fn totals_add_one_side_across_the_book() {
        let journal = journal_with(&[(1_000, cash(), sales()), (400, rent(), cash())]);
        let book = BalanceBook::of(&journal, &chart()).unwrap();
        assert_eq!(book.total(Currency::USD, Side::Debit).unwrap(), usd(1_400));
        assert_eq!(book.total(Currency::USD, Side::Credit).unwrap(), usd(1_400));
    }

    #[test]
    fn totals_ignore_other_currencies() {
        let journal = journal_with(&[(1_000, cash(), sales())]);
        let book = BalanceBook::of(&journal, &chart()).unwrap();
        assert!(book.total(Currency::EUR, Side::Debit).unwrap().is_zero());
    }

    #[test]
    fn a_folded_journal_always_balances() {
        let journal = journal_with(&[(1_000, cash(), sales()), (400, rent(), payables())]);
        let book = BalanceBook::of(&journal, &chart()).unwrap();
        assert!(book.is_balanced().unwrap());
    }

    #[test]
    fn an_empty_journal_balances() {
        let book = BalanceBook::of(&journal_with(&[]), &chart()).unwrap();
        assert!(book.is_balanced().unwrap());
    }

    #[test]
    fn a_class_total_adds_natural_balances() {
        let journal = journal_with(&[(1_000, cash(), sales()), (400, rent(), payables())]);
        let book = BalanceBook::of(&journal, &chart()).unwrap();
        assert_eq!(
            book.total_for_kind(Currency::USD, AccountKind::Asset)
                .unwrap(),
            usd(1_000)
        );
        assert_eq!(
            book.total_for_kind(Currency::USD, AccountKind::Expense)
                .unwrap(),
            usd(400)
        );
        assert_eq!(
            book.total_for_kind(Currency::USD, AccountKind::Revenue)
                .unwrap(),
            usd(1_000)
        );
    }

    #[test]
    fn assets_equal_liabilities_plus_equity_plus_income() {
        let journal = journal_with(&[(1_000, cash(), sales()), (400, rent(), cash())]);
        let book = BalanceBook::of(&journal, &chart()).unwrap();
        let assets = book
            .total_for_kind(Currency::USD, AccountKind::Asset)
            .unwrap();
        let revenue = book
            .total_for_kind(Currency::USD, AccountKind::Revenue)
            .unwrap();
        let expense = book
            .total_for_kind(Currency::USD, AccountKind::Expense)
            .unwrap();
        assert_eq!(assets, revenue.checked_sub(&expense).unwrap());
    }

    #[test]
    fn a_class_with_no_accounts_totals_to_zero() {
        let book = BalanceBook::of(&journal_with(&[]), &chart()).unwrap();
        assert!(book
            .total_for_kind(Currency::USD, AccountKind::Equity)
            .unwrap()
            .is_zero());
    }

    #[test]
    fn accumulating_directly_moves_the_right_side() {
        let mut balance = AccountBalance::empty(cash(), AccountKind::Asset, Currency::USD);
        balance.accumulate(Side::Debit, usd(300)).unwrap();
        balance.accumulate(Side::Credit, usd(100)).unwrap();
        assert_eq!(balance.debits(), usd(300));
        assert_eq!(balance.credits(), usd(100));
        assert_eq!(balance.net().unwrap(), usd(200));
    }

    #[test]
    fn accumulating_the_wrong_currency_is_refused() {
        let mut balance = AccountBalance::empty(cash(), AccountKind::Asset, Currency::USD);
        assert!(balance
            .accumulate(Side::Debit, Money::new(1, Currency::EUR))
            .is_err());
    }

    #[test]
    fn the_digest_is_reproducible() {
        let chart = chart();
        let journal = journal_with(&[(1_000, cash(), sales())]);
        let left = BalanceBook::of(&journal, &chart).unwrap();
        let right = BalanceBook::of(&journal, &chart).unwrap();
        assert_eq!(left.digest(), right.digest());
    }

    #[test]
    fn the_digest_notices_a_different_amount() {
        let chart = chart();
        let left = BalanceBook::of(&journal_with(&[(1_000, cash(), sales())]), &chart).unwrap();
        let right = BalanceBook::of(&journal_with(&[(1_001, cash(), sales())]), &chart).unwrap();
        assert_ne!(left.digest(), right.digest());
    }

    #[test]
    fn the_digest_ignores_the_order_entries_arrived_in() {
        let chart = chart();
        let forward = BalanceBook::of(
            &journal_with(&[(100, cash(), sales()), (200, cash(), sales())]),
            &chart,
        )
        .unwrap();
        let backward = BalanceBook::of(
            &journal_with(&[(200, cash(), sales()), (100, cash(), sales())]),
            &chart,
        )
        .unwrap();
        assert_eq!(forward.digest(), backward.digest());
    }

    #[test]
    fn a_balance_canon_names_both_sides() {
        let book = BalanceBook::of(&journal_with(&[(1_000, cash(), sales())]), &chart()).unwrap();
        let record = book.require(cash()).unwrap().canon();
        assert_eq!(record.tag(), "balance");
        assert_eq!(record.get("debits"), Some("1000"));
        assert_eq!(record.get("credits"), Some("0"));
        assert_eq!(record.get("kind"), Some("asset"));
    }
}
