//! The append-only journal.
//!
//! Once an entry is posted it is never edited and never removed. Anything that
//! looks like a change — a mistake, a refund, a cancellation — is another
//! entry that refers back to the first. That is what makes the journal
//! replayable: the state of the ledger at any point is a function of the
//! entries up to that point, and nothing else.

use std::collections::BTreeMap;

use tallyard_chart::Chart;
use tallyard_core::canon::Canon;
use tallyard_core::{
    AccountId, Currency, Digest, EntryId, Hasher, LedgerError, Money, Reference, SeqNo, Side,
};

use crate::entry_draft::EntryDraft;
use crate::posting::Posting;

/// Where an entry stands.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum EntryStatus {
    /// Recorded and in force.
    Posted,
    /// Recorded, then undone by a later entry.
    Reversed,
}

impl EntryStatus {
    /// The wire-stable name of this status.
    pub fn label(&self) -> &'static str {
        match self {
            EntryStatus::Posted => "posted",
            EntryStatus::Reversed => "reversed",
        }
    }

    /// Both statuses, in declaration order.
    pub fn all() -> &'static [EntryStatus] {
        &[EntryStatus::Posted, EntryStatus::Reversed]
    }
}

/// An entry as recorded.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct JournalEntry {
    id: EntryId,
    seq: SeqNo,
    reference: Option<Reference>,
    memo: String,
    postings: Vec<Posting>,
    status: EntryStatus,
    reverses: Option<EntryId>,
    reversed_by: Option<EntryId>,
}

impl JournalEntry {
    /// The entry's identifier.
    pub fn id(&self) -> EntryId {
        self.id
    }

    /// The entry's position in the log.
    pub fn seq(&self) -> SeqNo {
        self.seq
    }

    /// The external reference, if one was supplied.
    pub fn reference(&self) -> Option<&Reference> {
        self.reference.as_ref()
    }

    /// The entry memo.
    pub fn memo(&self) -> &str {
        &self.memo
    }

    /// The lines, in the order they were posted.
    pub fn postings(&self) -> &[Posting] {
        &self.postings
    }

    /// Where the entry stands.
    pub fn status(&self) -> EntryStatus {
        self.status
    }

    /// The entry this one reverses, if it is a reversal.
    pub fn reverses(&self) -> Option<EntryId> {
        self.reverses
    }

    /// The entry that reversed this one, if it has been reversed.
    pub fn reversed_by(&self) -> Option<EntryId> {
        self.reversed_by
    }

    /// Whether this entry is a reversal of another.
    pub fn is_reversal(&self) -> bool {
        self.reverses.is_some()
    }

    /// Whether this entry still counts toward balances.
    ///
    /// A reversed entry does still count. Its reversal is a separate entry
    /// with the opposite lines, so the two cancel out arithmetically and
    /// nothing has to be excluded when balances are summed.
    pub fn is_in_force(&self) -> bool {
        true
    }

    /// Every account this entry touches, in order and without repeats.
    pub fn accounts(&self) -> Vec<AccountId> {
        let mut accounts: Vec<AccountId> = self
            .postings
            .iter()
            .map(|posting| posting.account())
            .collect();
        accounts.sort();
        accounts.dedup();
        accounts
    }

    /// Every currency this entry touches, in order and without repeats.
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

    /// Debits minus credits in one currency, which is always zero.
    pub fn net(&self, currency: Currency) -> Result<Money, LedgerError> {
        let mut running = Money::zero(currency);
        for posting in &self.postings {
            if posting.amount().currency() == currency {
                running = running.checked_add(&posting.signed())?;
            }
        }
        Ok(running)
    }

    /// The total on one side in one currency.
    pub fn total(&self, currency: Currency, side: Side) -> Result<Money, LedgerError> {
        let mut running = Money::zero(currency);
        for posting in &self.postings {
            if posting.side() == side && posting.amount().currency() == currency {
                running = running.checked_add(&posting.amount())?;
            }
        }
        Ok(running)
    }

    /// The canonical form of this entry, excluding its lines.
    pub fn canon(&self) -> Canon {
        let mut record = Canon::new("entry");
        record
            .text("id", &self.id.to_string())
            .uint("seq", self.seq.value())
            .text(
                "reference",
                self.reference
                    .as_ref()
                    .map(Reference::as_str)
                    .unwrap_or_default(),
            )
            .text("memo", &self.memo)
            .text("status", self.status.label())
            .text(
                "reverses",
                &self.reverses.map(|id| id.to_string()).unwrap_or_default(),
            );
        record
    }

    /// A fingerprint covering the entry and every line in order.
    pub fn digest(&self) -> Digest {
        let mut hasher = Hasher::new();
        hasher.write_digest(self.canon().digest());
        for posting in &self.postings {
            hasher.write_digest(posting.digest());
        }
        hasher.finish()
    }
}

/// The log of everything that has been recorded.
#[derive(Clone, Debug, Default)]
pub struct Journal {
    entries: BTreeMap<EntryId, JournalEntry>,
    by_reference: BTreeMap<String, EntryId>,
    next: u64,
}

impl Journal {
    /// An empty journal.
    pub fn new() -> Journal {
        Journal {
            entries: BTreeMap::new(),
            by_reference: BTreeMap::new(),
            next: 0,
        }
    }

    /// Record a draft.
    ///
    /// The draft is validated against `chart` first, so a journal never holds
    /// an entry that does not balance or that touches an account it should
    /// not. A reference that has been used before is refused; the caller is
    /// telling the ledger two different things under one name.
    pub fn post(&mut self, draft: EntryDraft, chart: &Chart) -> Result<EntryId, LedgerError> {
        draft.validate(chart)?;
        if let Some(reference) = draft.reference() {
            if self.by_reference.contains_key(reference.as_str()) {
                return Err(LedgerError::duplicate("entry reference", reference));
            }
        }
        Ok(self.append(draft, None))
    }

    pub(crate) fn append(&mut self, draft: EntryDraft, reverses: Option<EntryId>) -> EntryId {
        self.next += 1;
        let id = EntryId::new(self.next);
        let entry = JournalEntry {
            id,
            seq: SeqNo::new(self.next),
            reference: draft.reference().cloned(),
            memo: draft.memo().to_string(),
            postings: draft.postings().to_vec(),
            status: EntryStatus::Posted,
            reverses,
            reversed_by: None,
        };
        if let Some(reference) = entry.reference.as_ref() {
            self.by_reference.insert(reference.as_str().to_string(), id);
        }
        self.entries.insert(id, entry);
        id
    }

    pub(crate) fn mark_reversed(&mut self, id: EntryId, by: EntryId) -> Result<(), LedgerError> {
        let entry = self
            .entries
            .get_mut(&id)
            .ok_or_else(|| LedgerError::missing(EntryId::WHAT, id))?;
        entry.status = EntryStatus::Reversed;
        entry.reversed_by = Some(by);
        Ok(())
    }

    /// How many entries the journal holds.
    pub fn len(&self) -> usize {
        self.entries.len()
    }

    /// Whether the journal holds no entries.
    pub fn is_empty(&self) -> bool {
        self.entries.is_empty()
    }

    /// Look an entry up.
    pub fn get(&self, id: EntryId) -> Option<&JournalEntry> {
        self.entries.get(&id)
    }

    /// Look an entry up, failing if it is absent.
    pub fn require(&self, id: EntryId) -> Result<&JournalEntry, LedgerError> {
        self.entries
            .get(&id)
            .ok_or_else(|| LedgerError::missing(EntryId::WHAT, id))
    }

    /// Every entry, oldest first.
    pub fn entries(&self) -> Vec<&JournalEntry> {
        self.entries.values().collect()
    }

    /// Every entry identifier, oldest first.
    pub fn ids(&self) -> Vec<EntryId> {
        self.entries.keys().copied().collect()
    }

    /// Find the entry recorded under a reference.
    pub fn by_reference(&self, reference: &Reference) -> Option<&JournalEntry> {
        self.by_reference
            .get(reference.as_str())
            .and_then(|id| self.entries.get(id))
    }

    /// Whether a reference has been used.
    pub fn contains_reference(&self, reference: &Reference) -> bool {
        self.by_reference.contains_key(reference.as_str())
    }

    /// Every line touching one account, oldest entry first.
    pub fn postings_for(&self, account: AccountId) -> Vec<(EntryId, &Posting)> {
        let mut found = Vec::new();
        for entry in self.entries.values() {
            for posting in &entry.postings {
                if posting.account() == account {
                    found.push((entry.id, posting));
                }
            }
        }
        found
    }

    /// Every entry touching one account, oldest first.
    pub fn entries_for(&self, account: AccountId) -> Vec<&JournalEntry> {
        self.entries
            .values()
            .filter(|entry| entry.accounts().contains(&account))
            .collect()
    }

    /// The identifier the next entry will receive.
    pub fn next_id(&self) -> EntryId {
        EntryId::new(self.next + 1)
    }

    /// The position of the most recent entry.
    pub fn head(&self) -> SeqNo {
        SeqNo::new(self.next)
    }

    /// A fingerprint of the whole journal, oldest entry first.
    pub fn digest(&self) -> Digest {
        let mut hasher = Hasher::new();
        for entry in self.entries.values() {
            hasher.write_digest(entry.digest());
        }
        hasher.finish()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use tallyard_core::AccountKind;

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
            .open("5000", "Fees", AccountKind::Expense, Currency::USD)
            .unwrap();
        chart
    }

    fn cash() -> AccountId {
        AccountId::new(1)
    }

    fn sales() -> AccountId {
        AccountId::new(2)
    }

    fn fees() -> AccountId {
        AccountId::new(3)
    }

    fn sale(minor: i128) -> EntryDraft {
        EntryDraft::new("a sale")
            .with(Posting::debit(cash(), usd(minor), "in").unwrap())
            .with(Posting::credit(sales(), usd(minor), "out").unwrap())
    }

    #[test]
    fn a_new_journal_is_empty() {
        let journal = Journal::new();
        assert!(journal.is_empty());
        assert_eq!(journal.len(), 0);
        assert_eq!(journal.head(), SeqNo::ZERO);
        assert!(journal.entries().is_empty());
    }

    #[test]
    fn posting_records_an_entry() {
        let mut journal = Journal::new();
        let id = journal.post(sale(1_000), &chart()).unwrap();
        assert_eq!(journal.len(), 1);
        assert_eq!(journal.require(id).unwrap().memo(), "a sale");
    }

    #[test]
    fn identifiers_are_issued_in_increasing_order() {
        let mut journal = Journal::new();
        let chart = chart();
        let first = journal.post(sale(100), &chart).unwrap();
        let second = journal.post(sale(200), &chart).unwrap();
        assert!(first.value() < second.value());
    }

    #[test]
    fn the_next_identifier_is_reported_before_it_is_used() {
        let mut journal = Journal::new();
        let expected = journal.next_id();
        let actual = journal.post(sale(100), &chart()).unwrap();
        assert_eq!(expected, actual);
    }

    #[test]
    fn the_head_advances_with_each_entry() {
        let mut journal = Journal::new();
        let chart = chart();
        journal.post(sale(100), &chart).unwrap();
        assert_eq!(journal.head(), SeqNo::new(1));
        journal.post(sale(200), &chart).unwrap();
        assert_eq!(journal.head(), SeqNo::new(2));
    }

    #[test]
    fn an_entry_records_its_position() {
        let mut journal = Journal::new();
        let chart = chart();
        journal.post(sale(100), &chart).unwrap();
        let id = journal.post(sale(200), &chart).unwrap();
        assert_eq!(journal.require(id).unwrap().seq(), SeqNo::new(2));
    }

    #[test]
    fn a_new_entry_is_posted_and_not_a_reversal() {
        let mut journal = Journal::new();
        let id = journal.post(sale(100), &chart()).unwrap();
        let entry = journal.require(id).unwrap();
        assert_eq!(entry.status(), EntryStatus::Posted);
        assert!(!entry.is_reversal());
        assert_eq!(entry.reverses(), None);
        assert_eq!(entry.reversed_by(), None);
    }

    #[test]
    fn an_unbalanced_draft_is_refused() {
        let mut journal = Journal::new();
        let draft = EntryDraft::new("short")
            .with(Posting::debit(cash(), usd(100), "").unwrap())
            .with(Posting::credit(sales(), usd(90), "").unwrap());
        assert!(journal.post(draft, &chart()).is_err());
        assert!(journal.is_empty());
    }

    #[test]
    fn a_refused_draft_consumes_no_identifier() {
        let mut journal = Journal::new();
        let chart = chart();
        let draft = EntryDraft::new("short").with(Posting::debit(cash(), usd(100), "").unwrap());
        assert!(journal.post(draft, &chart).is_err());
        let id = journal.post(sale(100), &chart).unwrap();
        assert_eq!(id, EntryId::new(1));
    }

    #[test]
    fn a_reference_is_recorded_and_findable() {
        let mut journal = Journal::new();
        let reference = Reference::new("invoice/1").unwrap();
        let id = journal
            .post(sale(100).with_reference(reference.clone()), &chart())
            .unwrap();
        assert!(journal.contains_reference(&reference));
        assert_eq!(journal.by_reference(&reference).unwrap().id(), id);
    }

    #[test]
    fn an_unused_reference_finds_nothing() {
        let journal = Journal::new();
        let reference = Reference::new("invoice/1").unwrap();
        assert!(!journal.contains_reference(&reference));
        assert!(journal.by_reference(&reference).is_none());
    }

    #[test]
    fn a_repeated_reference_is_refused() {
        let mut journal = Journal::new();
        let chart = chart();
        let reference = Reference::new("invoice/1").unwrap();
        journal
            .post(sale(100).with_reference(reference.clone()), &chart)
            .unwrap();
        let error = journal
            .post(sale(200).with_reference(reference), &chart)
            .unwrap_err();
        assert_eq!(error.kind(), tallyard_core::ErrorKind::Duplicate);
        assert_eq!(journal.len(), 1);
    }

    #[test]
    fn entries_without_references_do_not_collide() {
        let mut journal = Journal::new();
        let chart = chart();
        journal.post(sale(100), &chart).unwrap();
        journal.post(sale(200), &chart).unwrap();
        assert_eq!(journal.len(), 2);
    }

    #[test]
    fn an_unknown_entry_is_not_found() {
        let journal = Journal::new();
        assert!(journal.get(EntryId::new(9)).is_none());
        assert!(journal.require(EntryId::new(9)).is_err());
    }

    #[test]
    fn entries_come_back_oldest_first() {
        let mut journal = Journal::new();
        let chart = chart();
        journal.post(sale(100), &chart).unwrap();
        journal.post(sale(200), &chart).unwrap();
        let ids = journal.ids();
        assert_eq!(ids, vec![EntryId::new(1), EntryId::new(2)]);
        assert_eq!(journal.entries().len(), 2);
    }

    #[test]
    fn a_recorded_entry_balances() {
        let mut journal = Journal::new();
        let id = journal.post(sale(1_000), &chart()).unwrap();
        let entry = journal.require(id).unwrap();
        assert!(entry.net(Currency::USD).unwrap().is_zero());
        assert_eq!(entry.total(Currency::USD, Side::Debit).unwrap(), usd(1_000));
        assert_eq!(
            entry.total(Currency::USD, Side::Credit).unwrap(),
            usd(1_000)
        );
    }

    #[test]
    fn an_entry_lists_the_accounts_it_touches() {
        let mut journal = Journal::new();
        let id = journal.post(sale(100), &chart()).unwrap();
        assert_eq!(
            journal.require(id).unwrap().accounts(),
            vec![cash(), sales()]
        );
    }

    #[test]
    fn an_entry_lists_each_account_once() {
        let mut journal = Journal::new();
        let draft = EntryDraft::new("split")
            .with(Posting::debit(cash(), usd(60), "").unwrap())
            .with(Posting::debit(cash(), usd(40), "").unwrap())
            .with(Posting::credit(sales(), usd(100), "").unwrap());
        let id = journal.post(draft, &chart()).unwrap();
        assert_eq!(journal.require(id).unwrap().accounts().len(), 2);
    }

    #[test]
    fn an_entry_lists_the_currencies_it_touches() {
        let mut journal = Journal::new();
        let id = journal.post(sale(100), &chart()).unwrap();
        assert_eq!(
            journal.require(id).unwrap().currencies(),
            vec![Currency::USD]
        );
    }

    #[test]
    fn postings_for_an_account_come_back_oldest_first() {
        let mut journal = Journal::new();
        let chart = chart();
        journal.post(sale(100), &chart).unwrap();
        journal.post(sale(200), &chart).unwrap();
        let found = journal.postings_for(cash());
        assert_eq!(found.len(), 2);
        assert_eq!(found[0].0, EntryId::new(1));
        assert_eq!(found[1].1.amount(), usd(200));
    }

    #[test]
    fn postings_for_an_untouched_account_are_empty() {
        let mut journal = Journal::new();
        journal.post(sale(100), &chart()).unwrap();
        assert!(journal.postings_for(fees()).is_empty());
        assert!(journal.entries_for(fees()).is_empty());
    }

    #[test]
    fn entries_for_an_account_list_each_entry_once() {
        let mut journal = Journal::new();
        let draft = EntryDraft::new("split")
            .with(Posting::debit(cash(), usd(60), "").unwrap())
            .with(Posting::debit(cash(), usd(40), "").unwrap())
            .with(Posting::credit(sales(), usd(100), "").unwrap());
        journal.post(draft, &chart()).unwrap();
        assert_eq!(journal.entries_for(cash()).len(), 1);
        assert_eq!(journal.postings_for(cash()).len(), 2);
    }

    #[test]
    fn every_recorded_entry_is_in_force() {
        let mut journal = Journal::new();
        let id = journal.post(sale(100), &chart()).unwrap();
        assert!(journal.require(id).unwrap().is_in_force());
    }

    #[test]
    fn statuses_have_distinct_labels() {
        assert_eq!(EntryStatus::Posted.label(), "posted");
        assert_eq!(EntryStatus::Reversed.label(), "reversed");
        assert_eq!(EntryStatus::all().len(), 2);
    }

    #[test]
    fn the_digest_is_reproducible() {
        let mut left = Journal::new();
        let mut right = Journal::new();
        let chart = chart();
        left.post(sale(100), &chart).unwrap();
        right.post(sale(100), &chart).unwrap();
        assert_eq!(left.digest(), right.digest());
    }

    #[test]
    fn the_digest_of_an_empty_journal_is_the_empty_digest() {
        assert_eq!(Journal::new().digest(), Digest::EMPTY);
    }

    #[test]
    fn the_digest_notices_a_new_entry() {
        let mut journal = Journal::new();
        let chart = chart();
        journal.post(sale(100), &chart).unwrap();
        let before = journal.digest();
        journal.post(sale(200), &chart).unwrap();
        assert_ne!(before, journal.digest());
    }

    #[test]
    fn the_digest_notices_a_different_amount() {
        let mut left = Journal::new();
        let mut right = Journal::new();
        let chart = chart();
        left.post(sale(100), &chart).unwrap();
        right.post(sale(101), &chart).unwrap();
        assert_ne!(left.digest(), right.digest());
    }

    #[test]
    fn the_order_entries_arrive_in_changes_the_digest() {
        let chart = chart();
        let mut forward = Journal::new();
        forward.post(sale(100), &chart).unwrap();
        forward.post(sale(200), &chart).unwrap();
        let mut backward = Journal::new();
        backward.post(sale(200), &chart).unwrap();
        backward.post(sale(100), &chart).unwrap();
        assert_ne!(forward.digest(), backward.digest());
    }

    #[test]
    fn an_entry_canon_names_its_fields() {
        let mut journal = Journal::new();
        let id = journal.post(sale(100), &chart()).unwrap();
        let record = journal.require(id).unwrap().canon();
        assert_eq!(record.tag(), "entry");
        assert_eq!(record.get("id"), Some("entry:00000001"));
        assert_eq!(record.get("status"), Some("posted"));
        assert_eq!(record.get("reverses"), Some(""));
    }
}
