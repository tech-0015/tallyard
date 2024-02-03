//! Assembling an entry before it is posted.
//!
//! A draft is the mutable half of the journal. It can be built up line by
//! line, inspected, and thrown away; nothing about it is recorded until the
//! journal accepts it. The balancing rule is checked here rather than at post
//! time so the caller finds out while it still has the context to fix it.
//!
//! Entries balance *per currency*. A draft that debits ten dollars and credits
//! a thousand yen is not balanced just because two amounts happen to be
//! present — there is no rate involved at this layer, so the only entry that
//! balances across currencies is one that balances in each of them.

use std::collections::BTreeMap;

use tallyard_chart::Chart;
use tallyard_core::canon::Canon;
use tallyard_core::{Currency, Digest, Hasher, LedgerError, Money, Reference, Side};

use crate::posting::Posting;

/// The most lines one entry may carry.
pub const MAX_POSTINGS: usize = 256;

/// The longest memo an entry may carry.
pub const MAX_ENTRY_MEMO: usize = 200;

/// An entry under construction.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct EntryDraft {
    reference: Option<Reference>,
    memo: String,
    postings: Vec<Posting>,
}

impl EntryDraft {
    /// A draft with a memo and no lines.
    pub fn new(memo: &str) -> EntryDraft {
        EntryDraft {
            reference: None,
            memo: memo.to_string(),
            postings: Vec::new(),
        }
    }

    /// Attach an external reference.
    pub fn with_reference(mut self, reference: Reference) -> EntryDraft {
        self.reference = Some(reference);
        self
    }

    /// Append a line, consuming the draft.
    pub fn with(mut self, posting: Posting) -> EntryDraft {
        self.postings.push(posting);
        self
    }

    /// Append a line.
    pub fn push(&mut self, posting: Posting) -> &mut EntryDraft {
        self.postings.push(posting);
        self
    }

    /// The attached reference, if any.
    pub fn reference(&self) -> Option<&Reference> {
        self.reference.as_ref()
    }

    /// The entry memo.
    pub fn memo(&self) -> &str {
        &self.memo
    }

    /// The lines, in the order they were added.
    pub fn postings(&self) -> &[Posting] {
        &self.postings
    }

    /// How many lines the draft carries.
    pub fn len(&self) -> usize {
        self.postings.len()
    }

    /// Whether the draft carries no lines.
    pub fn is_empty(&self) -> bool {
        self.postings.is_empty()
    }

    /// Every currency the draft touches, in order and without repeats.
    pub fn currencies(&self) -> Vec<Currency> {
        let mut currencies: Vec<Currency> = self
            .postings
            .iter()
            .map(|posting| posting.amount().currency())
            .collect();
        currencies.sort();
        currencies.dedup();
        currencies
    }

    /// Debits minus credits in one currency.
    pub fn net(&self, currency: Currency) -> Result<Money, LedgerError> {
        let mut running = Money::zero(currency);
        for posting in &self.postings {
            if posting.amount().currency() != currency {
                continue;
            }
            running = running.checked_add(&posting.signed())?;
        }
        Ok(running)
    }

    /// The total of every debit line in one currency.
    pub fn total(&self, currency: Currency, side: Side) -> Result<Money, LedgerError> {
        let mut running = Money::zero(currency);
        for posting in &self.postings {
            if posting.side() != side || posting.amount().currency() != currency {
                continue;
            }
            running = running.checked_add(&posting.amount())?;
        }
        Ok(running)
    }

    /// Every currency whose net is not zero, in currency order.
    pub fn imbalance(&self) -> Result<Vec<Money>, LedgerError> {
        let mut out = Vec::new();
        for currency in self.currencies() {
            let net = self.net(currency)?;
            if !net.is_zero() {
                out.push(net);
            }
        }
        Ok(out)
    }

    /// Whether every currency nets to zero.
    ///
    /// An empty draft is balanced in the arithmetic sense — there is nothing
    /// to be out by — but it is still refused by [`EntryDraft::validate`],
    /// which wants an entry that says something.
    pub fn is_balanced(&self) -> bool {
        matches!(self.imbalance(), Ok(imbalance) if imbalance.is_empty())
    }

    /// Check the draft against a chart.
    pub fn validate(&self, chart: &Chart) -> Result<(), LedgerError> {
        if self.memo.len() > MAX_ENTRY_MEMO {
            return Err(LedgerError::invalid(format!(
                "entry memo of {} characters exceeds {MAX_ENTRY_MEMO}",
                self.memo.len()
            )));
        }
        if self.postings.len() < 2 {
            return Err(LedgerError::invalid("an entry needs at least two postings"));
        }
        if self.postings.len() > MAX_POSTINGS {
            return Err(LedgerError::LimitExceeded {
                limit: MAX_POSTINGS as u64,
            });
        }
        for posting in &self.postings {
            let account = chart.require_postable(posting.account())?;
            if account.currency() != posting.amount().currency() {
                return Err(LedgerError::CurrencyMismatch {
                    left: account.currency(),
                    right: posting.amount().currency(),
                });
            }
        }
        let imbalance = self.imbalance()?;
        if let Some(difference) = imbalance.first() {
            return Err(LedgerError::Unbalanced {
                difference: difference.to_string(),
            });
        }
        Ok(())
    }

    /// How much each account moves, in account order.
    pub fn by_account(&self) -> BTreeMap<tallyard_core::AccountId, Vec<&Posting>> {
        let mut grouped: BTreeMap<tallyard_core::AccountId, Vec<&Posting>> = BTreeMap::new();
        for posting in &self.postings {
            grouped.entry(posting.account()).or_default().push(posting);
        }
        grouped
    }

    /// The canonical form of this draft.
    pub fn canon(&self) -> Canon {
        let mut record = Canon::new("draft");
        record.text(
            "reference",
            self.reference
                .as_ref()
                .map(Reference::as_str)
                .unwrap_or_default(),
        );
        record.text("memo", &self.memo);
        record.uint("postings", self.postings.len() as u64);
        record
    }

    /// A fingerprint covering the draft and every line in order.
    pub fn digest(&self) -> Digest {
        let mut hasher = Hasher::new();
        hasher.write_digest(self.canon().digest());
        for posting in &self.postings {
            hasher.write_digest(posting.digest());
        }
        hasher.finish()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use tallyard_core::{AccountId, AccountKind};

    fn usd(minor: i128) -> Money {
        Money::new(minor, Currency::USD)
    }

    fn eur(minor: i128) -> Money {
        Money::new(minor, Currency::EUR)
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
            .open("5000", "Euro cash", AccountKind::Asset, Currency::EUR)
            .unwrap();
        chart
            .open("6000", "Euro sales", AccountKind::Revenue, Currency::EUR)
            .unwrap();
        chart
            .open("7000", "Group", AccountKind::Expense, Currency::USD)
            .unwrap();
        chart
            .open("7000.10", "Leaf", AccountKind::Expense, Currency::USD)
            .unwrap();
        chart
    }

    fn cash() -> AccountId {
        AccountId::new(1)
    }

    fn sales() -> AccountId {
        AccountId::new(2)
    }

    fn simple() -> EntryDraft {
        EntryDraft::new("a sale")
            .with(Posting::debit(cash(), usd(1_000), "in").unwrap())
            .with(Posting::credit(sales(), usd(1_000), "out").unwrap())
    }

    #[test]
    fn a_new_draft_is_empty() {
        let draft = EntryDraft::new("nothing");
        assert!(draft.is_empty());
        assert_eq!(draft.len(), 0);
        assert_eq!(draft.memo(), "nothing");
        assert!(draft.reference().is_none());
    }

    #[test]
    fn lines_keep_the_order_they_were_added() {
        let draft = simple();
        assert_eq!(draft.len(), 2);
        assert_eq!(draft.postings()[0].side(), Side::Debit);
        assert_eq!(draft.postings()[1].side(), Side::Credit);
    }

    #[test]
    fn pushing_appends_in_place() {
        let mut draft = EntryDraft::new("built up");
        draft.push(Posting::debit(cash(), usd(10), "").unwrap());
        draft.push(Posting::credit(sales(), usd(10), "").unwrap());
        assert_eq!(draft.len(), 2);
    }

    #[test]
    fn a_reference_can_be_attached() {
        let reference = Reference::new("invoice/7").unwrap();
        let draft = simple().with_reference(reference.clone());
        assert_eq!(draft.reference(), Some(&reference));
    }

    #[test]
    fn a_balanced_draft_nets_to_zero() {
        assert!(simple().net(Currency::USD).unwrap().is_zero());
        assert!(simple().is_balanced());
        assert!(simple().imbalance().unwrap().is_empty());
    }

    #[test]
    fn an_unbalanced_draft_reports_the_difference() {
        let draft = EntryDraft::new("short")
            .with(Posting::debit(cash(), usd(1_000), "").unwrap())
            .with(Posting::credit(sales(), usd(900), "").unwrap());
        assert!(!draft.is_balanced());
        assert_eq!(draft.net(Currency::USD).unwrap(), usd(100));
        assert_eq!(draft.imbalance().unwrap(), vec![usd(100)]);
    }

    #[test]
    fn an_over_credited_draft_nets_negative() {
        let draft = EntryDraft::new("long")
            .with(Posting::debit(cash(), usd(900), "").unwrap())
            .with(Posting::credit(sales(), usd(1_000), "").unwrap());
        assert_eq!(draft.net(Currency::USD).unwrap(), usd(-100));
    }

    #[test]
    fn an_empty_draft_nets_to_zero_in_any_currency() {
        let draft = EntryDraft::new("");
        assert!(draft.net(Currency::USD).unwrap().is_zero());
        assert!(draft.is_balanced());
    }

    #[test]
    fn currencies_come_back_sorted_and_deduplicated() {
        let draft = EntryDraft::new("mixed")
            .with(Posting::debit(cash(), usd(10), "").unwrap())
            .with(Posting::credit(sales(), usd(10), "").unwrap())
            .with(Posting::debit(AccountId::new(3), eur(5), "").unwrap())
            .with(Posting::credit(AccountId::new(4), eur(5), "").unwrap());
        assert_eq!(draft.currencies(), vec![Currency::EUR, Currency::USD]);
    }

    #[test]
    fn each_currency_nets_on_its_own() {
        let draft = EntryDraft::new("mixed")
            .with(Posting::debit(cash(), usd(10), "").unwrap())
            .with(Posting::credit(sales(), usd(10), "").unwrap())
            .with(Posting::debit(AccountId::new(3), eur(5), "").unwrap());
        assert!(draft.net(Currency::USD).unwrap().is_zero());
        assert_eq!(draft.net(Currency::EUR).unwrap(), eur(5));
        assert_eq!(draft.imbalance().unwrap(), vec![eur(5)]);
    }

    #[test]
    fn a_currency_that_balances_alone_does_not_rescue_another() {
        let draft = EntryDraft::new("mixed")
            .with(Posting::debit(cash(), usd(10), "").unwrap())
            .with(Posting::credit(AccountId::new(4), eur(10), "").unwrap());
        assert!(!draft.is_balanced());
        assert_eq!(draft.imbalance().unwrap().len(), 2);
    }

    #[test]
    fn totals_add_up_one_side_at_a_time() {
        let draft = EntryDraft::new("split")
            .with(Posting::debit(cash(), usd(600), "").unwrap())
            .with(Posting::debit(cash(), usd(400), "").unwrap())
            .with(Posting::credit(sales(), usd(1_000), "").unwrap());
        assert_eq!(draft.total(Currency::USD, Side::Debit).unwrap(), usd(1_000));
        assert_eq!(
            draft.total(Currency::USD, Side::Credit).unwrap(),
            usd(1_000)
        );
    }

    #[test]
    fn totals_ignore_other_currencies() {
        let draft = EntryDraft::new("mixed")
            .with(Posting::debit(cash(), usd(600), "").unwrap())
            .with(Posting::debit(AccountId::new(3), eur(400), "").unwrap());
        assert_eq!(draft.total(Currency::USD, Side::Debit).unwrap(), usd(600));
        assert_eq!(draft.total(Currency::EUR, Side::Debit).unwrap(), eur(400));
    }

    #[test]
    fn a_sound_draft_validates() {
        assert!(simple().validate(&chart()).is_ok());
    }

    #[test]
    fn a_draft_with_one_line_is_refused() {
        let draft = EntryDraft::new("lonely").with(Posting::debit(cash(), usd(10), "").unwrap());
        assert!(draft.validate(&chart()).is_err());
    }

    #[test]
    fn an_empty_draft_is_refused() {
        assert!(EntryDraft::new("nothing").validate(&chart()).is_err());
    }

    #[test]
    fn an_unbalanced_draft_is_refused_with_the_difference() {
        let draft = EntryDraft::new("short")
            .with(Posting::debit(cash(), usd(1_000), "").unwrap())
            .with(Posting::credit(sales(), usd(900), "").unwrap());
        let error = draft.validate(&chart()).unwrap_err();
        assert_eq!(error.kind(), tallyard_core::ErrorKind::Unbalanced);
        assert!(error.to_string().contains("1.00"), "{error}");
    }

    #[test]
    fn a_posting_to_a_missing_account_is_refused() {
        let draft = EntryDraft::new("ghost")
            .with(Posting::debit(AccountId::new(99), usd(10), "").unwrap())
            .with(Posting::credit(sales(), usd(10), "").unwrap());
        assert!(draft.validate(&chart()).is_err());
    }

    #[test]
    fn a_posting_to_a_parent_account_is_refused() {
        let group = AccountId::new(5);
        let draft = EntryDraft::new("parent")
            .with(Posting::debit(group, usd(10), "").unwrap())
            .with(Posting::credit(sales(), usd(10), "").unwrap());
        assert!(draft.validate(&chart()).is_err());
    }

    #[test]
    fn a_posting_in_the_wrong_currency_for_its_account_is_refused() {
        let draft = EntryDraft::new("wrong money")
            .with(Posting::debit(cash(), eur(10), "").unwrap())
            .with(Posting::credit(AccountId::new(4), eur(10), "").unwrap());
        let error = draft.validate(&chart()).unwrap_err();
        assert_eq!(error.kind(), tallyard_core::ErrorKind::CurrencyMismatch);
    }

    #[test]
    fn a_balanced_multi_currency_draft_validates() {
        let draft = EntryDraft::new("two books")
            .with(Posting::debit(cash(), usd(10), "").unwrap())
            .with(Posting::credit(sales(), usd(10), "").unwrap())
            .with(Posting::debit(AccountId::new(3), eur(5), "").unwrap())
            .with(Posting::credit(AccountId::new(4), eur(5), "").unwrap());
        assert!(draft.validate(&chart()).is_ok());
    }

    #[test]
    fn an_over_long_entry_memo_is_refused() {
        let long = "m".repeat(MAX_ENTRY_MEMO + 1);
        let draft = EntryDraft::new(&long)
            .with(Posting::debit(cash(), usd(10), "").unwrap())
            .with(Posting::credit(sales(), usd(10), "").unwrap());
        assert!(draft.validate(&chart()).is_err());
    }

    #[test]
    fn a_draft_past_the_line_ceiling_is_refused() {
        let mut draft = EntryDraft::new("many");
        for _ in 0..MAX_POSTINGS / 2 + 1 {
            draft.push(Posting::debit(cash(), usd(2), "").unwrap());
            draft.push(Posting::credit(sales(), usd(2), "").unwrap());
        }
        let error = draft.validate(&chart()).unwrap_err();
        assert_eq!(error.kind(), tallyard_core::ErrorKind::LimitExceeded);
    }

    #[test]
    fn many_lines_against_one_account_are_allowed() {
        let draft = EntryDraft::new("split")
            .with(Posting::debit(cash(), usd(600), "").unwrap())
            .with(Posting::debit(cash(), usd(400), "").unwrap())
            .with(Posting::credit(sales(), usd(1_000), "").unwrap());
        assert!(draft.validate(&chart()).is_ok());
        assert_eq!(draft.by_account()[&cash()].len(), 2);
    }

    #[test]
    fn grouping_by_account_covers_every_line() {
        let draft = simple();
        let grouped = draft.by_account();
        assert_eq!(grouped.len(), 2);
        assert_eq!(grouped.values().map(Vec::len).sum::<usize>(), 2);
    }

    #[test]
    fn the_digest_is_reproducible() {
        assert_eq!(simple().digest(), simple().digest());
    }

    #[test]
    fn the_digest_notices_a_reordered_line() {
        let forward = simple();
        let backward = EntryDraft::new("a sale")
            .with(Posting::credit(sales(), usd(1_000), "out").unwrap())
            .with(Posting::debit(cash(), usd(1_000), "in").unwrap());
        assert_ne!(forward.digest(), backward.digest());
    }

    #[test]
    fn the_digest_notices_the_reference() {
        let plain = simple();
        let referenced = simple().with_reference(Reference::new("x").unwrap());
        assert_ne!(plain.digest(), referenced.digest());
    }

    #[test]
    fn the_digest_notices_the_memo() {
        let other = EntryDraft::new("another sale")
            .with(Posting::debit(cash(), usd(1_000), "in").unwrap())
            .with(Posting::credit(sales(), usd(1_000), "out").unwrap());
        assert_ne!(simple().digest(), other.digest());
    }

    #[test]
    fn the_canon_counts_the_lines() {
        let record = simple().canon();
        assert_eq!(record.tag(), "draft");
        assert_eq!(record.get("postings"), Some("2"));
        assert_eq!(record.get("reference"), Some(""));
    }
}
