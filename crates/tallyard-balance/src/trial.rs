//! The trial balance.
//!
//! One row per account that can be posted to, in chart order, with debits and
//! credits in their own columns. It is the report every close starts from, and
//! the one that catches a ledger which has drifted: if the two columns do not
//! agree, something has gone in that should not have.
//!
//! Rows cover leaves only. A parent account cannot be posted to, so a row for
//! one would either be empty or would double-count its children.

use core::fmt;

use tallyard_chart::Chart;
use tallyard_core::canon::Canon;
use tallyard_core::{AccountId, AccountKind, Currency, Digest, Hasher, LedgerError, Money, Side};
use tallyard_journal::Journal;

use crate::balance_book::BalanceBook;

/// One line of a trial balance.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct TrialRow {
    account: AccountId,
    code: String,
    name: String,
    kind: AccountKind,
    currency: Currency,
    debits: Money,
    credits: Money,
}

impl TrialRow {
    /// Which account this row is for.
    pub fn account(&self) -> AccountId {
        self.account
    }

    /// The account's code.
    pub fn code(&self) -> &str {
        &self.code
    }

    /// The account's name.
    pub fn name(&self) -> &str {
        &self.name
    }

    /// The account's class.
    pub fn kind(&self) -> AccountKind {
        self.kind
    }

    /// The account's currency.
    pub fn currency(&self) -> Currency {
        self.currency
    }

    /// The debit column.
    pub fn debits(&self) -> Money {
        self.debits
    }

    /// The credit column.
    pub fn credits(&self) -> Money {
        self.credits
    }

    /// Whether both columns are empty.
    pub fn is_empty(&self) -> bool {
        self.debits.is_zero() && self.credits.is_zero()
    }

    /// The row rendered as one line.
    pub fn render(&self) -> String {
        format!(
            "{} {} {} {}",
            self.code,
            self.name,
            self.debits.amount_text(),
            self.credits.amount_text()
        )
    }

    /// The canonical form of this row.
    pub fn canon(&self) -> Canon {
        let mut record = Canon::new("trial_row");
        record
            .text("code", &self.code)
            .text("kind", self.kind.label())
            .text("currency", self.currency.code())
            .int("debits", self.debits.minor())
            .int("credits", self.credits.minor());
        record
    }
}

/// A trial balance over a whole journal.
#[derive(Clone, Debug, Default)]
pub struct TrialBalance {
    rows: Vec<TrialRow>,
}

impl TrialBalance {
    /// Build a trial balance from a journal and the chart it was posted to.
    pub fn of(journal: &Journal, chart: &Chart) -> Result<TrialBalance, LedgerError> {
        let book = BalanceBook::of(journal, chart)?;
        TrialBalance::from_book(&book, chart)
    }

    /// Build a trial balance from balances already folded.
    pub fn from_book(book: &BalanceBook, chart: &Chart) -> Result<TrialBalance, LedgerError> {
        let mut rows = Vec::new();
        for account in chart.accounts() {
            if !chart.children(account.id()).is_empty() {
                continue;
            }
            let balance = book.require(account.id())?;
            rows.push(TrialRow {
                account: account.id(),
                code: account.code().as_str().to_string(),
                name: account.name().to_string(),
                kind: account.kind(),
                currency: account.currency(),
                debits: balance.debits(),
                credits: balance.credits(),
            });
        }
        Ok(TrialBalance { rows })
    }

    /// Every row, in chart order.
    pub fn rows(&self) -> &[TrialRow] {
        &self.rows
    }

    /// Only the rows that have moved.
    pub fn moved(&self) -> Vec<&TrialRow> {
        self.rows.iter().filter(|row| !row.is_empty()).collect()
    }

    /// How many rows there are.
    pub fn len(&self) -> usize {
        self.rows.len()
    }

    /// Whether there are no rows at all.
    pub fn is_empty(&self) -> bool {
        self.rows.is_empty()
    }

    /// The row for one account, if it has one.
    pub fn row(&self, account: AccountId) -> Option<&TrialRow> {
        self.rows.iter().find(|row| row.account == account)
    }

    /// Every currency any row is kept in, in order and without repeats.
    pub fn currencies(&self) -> Vec<Currency> {
        let mut currencies: Vec<Currency> = self.rows.iter().map(|row| row.currency).collect();
        currencies.sort();
        currencies.dedup();
        currencies
    }

    /// The total of one column in one currency.
    pub fn total(&self, currency: Currency, side: Side) -> Result<Money, LedgerError> {
        let mut running = Money::zero(currency);
        for row in &self.rows {
            if row.currency != currency {
                continue;
            }
            let amount = match side {
                Side::Debit => row.debits,
                Side::Credit => row.credits,
            };
            running = running.checked_add(&amount)?;
        }
        Ok(running)
    }

    /// Whether the two columns agree in every currency.
    pub fn is_balanced(&self) -> Result<bool, LedgerError> {
        for currency in self.currencies() {
            if self.total(currency, Side::Debit)? != self.total(currency, Side::Credit)? {
                return Ok(false);
            }
        }
        Ok(true)
    }

    /// The whole report as text, one row per line.
    pub fn render(&self) -> String {
        let mut lines: Vec<String> = self.rows.iter().map(TrialRow::render).collect();
        for currency in self.currencies() {
            let debits = self
                .total(currency, Side::Debit)
                .map(|total| total.amount_text())
                .unwrap_or_else(|_| "?".to_string());
            let credits = self
                .total(currency, Side::Credit)
                .map(|total| total.amount_text())
                .unwrap_or_else(|_| "?".to_string());
            lines.push(format!("total {currency} {debits} {credits}"));
        }
        lines.join("\n")
    }

    /// A fingerprint of the whole report, in row order.
    pub fn digest(&self) -> Digest {
        let mut hasher = Hasher::new();
        for row in &self.rows {
            hasher.write_digest(row.canon().digest());
        }
        hasher.finish()
    }
}

impl fmt::Display for TrialBalance {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter.write_str(&self.render())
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
            .open("1000", "Assets", AccountKind::Asset, Currency::USD)
            .unwrap();
        chart
            .open("1000.10", "Cash", AccountKind::Asset, Currency::USD)
            .unwrap();
        chart
            .open("1000.20", "Receivable", AccountKind::Asset, Currency::USD)
            .unwrap();
        chart
            .open("4000", "Sales", AccountKind::Revenue, Currency::USD)
            .unwrap();
        chart
    }

    fn cash() -> AccountId {
        AccountId::new(2)
    }

    fn receivable() -> AccountId {
        AccountId::new(3)
    }

    fn sales() -> AccountId {
        AccountId::new(4)
    }

    fn journal(entries: &[(i128, AccountId, AccountId)]) -> Journal {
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
    fn a_row_is_produced_for_every_leaf() {
        let trial = TrialBalance::of(&journal(&[]), &chart()).unwrap();
        assert_eq!(trial.len(), 3);
        assert!(!trial.is_empty());
    }

    #[test]
    fn no_row_is_produced_for_a_parent() {
        let trial = TrialBalance::of(&journal(&[]), &chart()).unwrap();
        assert!(trial.row(AccountId::new(1)).is_none());
        assert!(trial.rows().iter().all(|row| row.code() != "1000"));
    }

    #[test]
    fn rows_come_back_in_chart_order() {
        let trial = TrialBalance::of(&journal(&[]), &chart()).unwrap();
        let codes: Vec<&str> = trial.rows().iter().map(TrialRow::code).collect();
        assert_eq!(codes, vec!["1000.10", "1000.20", "4000"]);
    }

    #[test]
    fn a_row_carries_the_accounts_details() {
        let trial = TrialBalance::of(&journal(&[(500, cash(), sales())]), &chart()).unwrap();
        let row = trial.row(cash()).unwrap();
        assert_eq!(row.code(), "1000.10");
        assert_eq!(row.name(), "Cash");
        assert_eq!(row.kind(), AccountKind::Asset);
        assert_eq!(row.currency(), Currency::USD);
    }

    #[test]
    fn movement_lands_in_the_right_column() {
        let trial = TrialBalance::of(&journal(&[(500, cash(), sales())]), &chart()).unwrap();
        assert_eq!(trial.row(cash()).unwrap().debits(), usd(500));
        assert_eq!(trial.row(cash()).unwrap().credits(), usd(0));
        assert_eq!(trial.row(sales()).unwrap().credits(), usd(500));
    }

    #[test]
    fn an_untouched_account_still_gets_an_empty_row() {
        let trial = TrialBalance::of(&journal(&[(500, cash(), sales())]), &chart()).unwrap();
        let row = trial.row(receivable()).unwrap();
        assert!(row.is_empty());
    }

    #[test]
    fn only_moved_rows_are_listed_as_moved() {
        let trial = TrialBalance::of(&journal(&[(500, cash(), sales())]), &chart()).unwrap();
        let codes: Vec<&str> = trial.moved().iter().map(|row| row.code()).collect();
        assert_eq!(codes, vec!["1000.10", "4000"]);
    }

    #[test]
    fn the_columns_agree() {
        let trial = TrialBalance::of(
            &journal(&[(500, cash(), sales()), (300, receivable(), sales())]),
            &chart(),
        )
        .unwrap();
        assert_eq!(trial.total(Currency::USD, Side::Debit).unwrap(), usd(800));
        assert_eq!(trial.total(Currency::USD, Side::Credit).unwrap(), usd(800));
        assert!(trial.is_balanced().unwrap());
    }

    #[test]
    fn an_empty_journal_produces_an_empty_but_balanced_report() {
        let trial = TrialBalance::of(&journal(&[]), &chart()).unwrap();
        assert!(trial.is_balanced().unwrap());
        assert!(trial.moved().is_empty());
    }

    #[test]
    fn currencies_are_listed_once_each() {
        let trial = TrialBalance::of(&journal(&[]), &chart()).unwrap();
        assert_eq!(trial.currencies(), vec![Currency::USD]);
    }

    #[test]
    fn a_row_renders_its_code_name_and_columns() {
        let trial = TrialBalance::of(&journal(&[(500, cash(), sales())]), &chart()).unwrap();
        assert_eq!(
            trial.row(cash()).unwrap().render(),
            "1000.10 Cash 5.00 0.00"
        );
    }

    #[test]
    fn the_report_renders_one_line_per_row_plus_a_total() {
        let trial = TrialBalance::of(&journal(&[(500, cash(), sales())]), &chart()).unwrap();
        let rendered = trial.render();
        let lines: Vec<&str> = rendered.lines().collect();
        assert_eq!(lines.len(), 4);
        assert_eq!(lines[3], "total USD 5.00 5.00");
    }

    #[test]
    fn display_matches_the_rendering() {
        let trial = TrialBalance::of(&journal(&[(500, cash(), sales())]), &chart()).unwrap();
        assert_eq!(trial.to_string(), trial.render());
    }

    #[test]
    fn building_from_a_book_matches_building_from_a_journal() {
        let chart = chart();
        let journal = journal(&[(500, cash(), sales())]);
        let book = BalanceBook::of(&journal, &chart).unwrap();
        let direct = TrialBalance::of(&journal, &chart).unwrap();
        let indirect = TrialBalance::from_book(&book, &chart).unwrap();
        assert_eq!(direct.digest(), indirect.digest());
    }

    #[test]
    fn the_digest_is_reproducible() {
        let chart = chart();
        let journal = journal(&[(500, cash(), sales())]);
        assert_eq!(
            TrialBalance::of(&journal, &chart).unwrap().digest(),
            TrialBalance::of(&journal, &chart).unwrap().digest()
        );
    }

    #[test]
    fn the_digest_notices_a_different_amount() {
        let chart = chart();
        let left = TrialBalance::of(&journal(&[(500, cash(), sales())]), &chart).unwrap();
        let right = TrialBalance::of(&journal(&[(501, cash(), sales())]), &chart).unwrap();
        assert_ne!(left.digest(), right.digest());
    }

    #[test]
    fn the_digest_notices_which_account_moved() {
        let chart = chart();
        let left = TrialBalance::of(&journal(&[(500, cash(), sales())]), &chart).unwrap();
        let right = TrialBalance::of(&journal(&[(500, receivable(), sales())]), &chart).unwrap();
        assert_ne!(left.digest(), right.digest());
    }

    #[test]
    fn a_row_canon_names_both_columns() {
        let trial = TrialBalance::of(&journal(&[(500, cash(), sales())]), &chart()).unwrap();
        let record = trial.row(cash()).unwrap().canon();
        assert_eq!(record.tag(), "trial_row");
        assert_eq!(record.get("debits"), Some("500"));
        assert_eq!(record.get("credits"), Some("0"));
    }

    #[test]
    fn a_leaf_that_gains_a_child_drops_out_of_the_report() {
        let mut chart = chart();
        chart
            .open("4000.10", "Retail", AccountKind::Revenue, Currency::USD)
            .unwrap();
        let trial = TrialBalance::of(&Journal::new(), &chart).unwrap();
        let codes: Vec<&str> = trial.rows().iter().map(TrialRow::code).collect();
        assert_eq!(codes, vec!["1000.10", "1000.20", "4000.10"]);
    }
}
