//! Matching a statement against the journal.
//!
//! Matching happens in two passes. References go first, because a reference
//! both sides agree on is the strongest evidence there is. Only then are
//! amounts considered, and only when exactly one candidate is left: two
//! entries of the same size are genuinely ambiguous, and guessing between them
//! produces a reconciliation that looks clean and is not.
//!
//! Every match is one line to one entry. A statement line that covers three
//! entries at once stays unmatched here.

use tallyard_core::canon::Canon;
use tallyard_core::{
    AccountId, Currency, Digest, EntryId, Hasher, LedgerError, Money, StatementId,
};
use tallyard_journal::Journal;

use crate::statement::Statement;

/// Why a line and an entry were paired.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum MatchBasis {
    /// Both sides carried the same reference.
    Reference,
    /// Exactly one unmatched entry moved the same amount.
    Amount,
}

impl MatchBasis {
    /// The wire-stable name of this basis.
    pub fn label(&self) -> &'static str {
        match self {
            MatchBasis::Reference => "reference",
            MatchBasis::Amount => "amount",
        }
    }

    /// Both bases, strongest first.
    pub fn all() -> &'static [MatchBasis] {
        &[MatchBasis::Reference, MatchBasis::Amount]
    }
}

/// One line paired with one entry.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Match {
    line: StatementId,
    entry: EntryId,
    basis: MatchBasis,
}

impl Match {
    /// The statement line.
    pub fn line(&self) -> StatementId {
        self.line
    }

    /// The journal entry.
    pub fn entry(&self) -> EntryId {
        self.entry
    }

    /// Why they were paired.
    pub fn basis(&self) -> MatchBasis {
        self.basis
    }

    /// The canonical form of this match.
    pub fn canon(&self) -> Canon {
        let mut record = Canon::new("match");
        record
            .text("line", &self.line.to_string())
            .text("entry", &self.entry.to_string())
            .text("basis", self.basis.label());
        record
    }
}

/// The outcome of matching a statement against the journal.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Reconciliation {
    account: AccountId,
    currency: Currency,
    matches: Vec<Match>,
    unmatched_lines: Vec<StatementId>,
    ambiguous_lines: Vec<StatementId>,
    unmatched_entries: Vec<EntryId>,
}

impl Reconciliation {
    /// The account that was reconciled.
    pub fn account(&self) -> AccountId {
        self.account
    }

    /// Every pairing, in statement order.
    pub fn matches(&self) -> &[Match] {
        &self.matches
    }

    /// Lines with no candidate at all, in statement order.
    pub fn unmatched_lines(&self) -> &[StatementId] {
        &self.unmatched_lines
    }

    /// Lines with more than one equally good candidate, in statement order.
    pub fn ambiguous_lines(&self) -> &[StatementId] {
        &self.ambiguous_lines
    }

    /// Entries on the account that no line claimed, oldest first.
    pub fn unmatched_entries(&self) -> &[EntryId] {
        &self.unmatched_entries
    }

    /// Whether everything on both sides was paired.
    pub fn is_clean(&self) -> bool {
        self.unmatched_lines.is_empty()
            && self.ambiguous_lines.is_empty()
            && self.unmatched_entries.is_empty()
    }

    /// The entry a line was paired with, if it was.
    pub fn entry_for(&self, line: StatementId) -> Option<EntryId> {
        self.matches
            .iter()
            .find(|found| found.line == line)
            .map(|found| found.entry)
    }

    /// A fingerprint of the whole outcome.
    pub fn digest(&self) -> Digest {
        let mut hasher = Hasher::new();
        hasher.write_u64(self.account.value());
        hasher.write_str(self.currency.code());
        for found in &self.matches {
            hasher.write_digest(found.canon().digest());
        }
        for line in &self.unmatched_lines {
            hasher.write_u64(line.value());
        }
        for line in &self.ambiguous_lines {
            hasher.write_u64(line.value());
        }
        for entry in &self.unmatched_entries {
            hasher.write_u64(entry.value());
        }
        hasher.finish()
    }
}

/// How much one entry moved one account, signed the way a statement signs.
pub fn movement(
    journal: &Journal,
    entry: EntryId,
    account: AccountId,
    currency: Currency,
) -> Result<Money, LedgerError> {
    let entry = journal.require(entry)?;
    let mut running = Money::zero(currency);
    for posting in entry.postings() {
        if posting.account() != account || posting.amount().currency() != currency {
            continue;
        }
        running = running.checked_add(&posting.signed())?;
    }
    Ok(running)
}

/// Match a statement against every entry touching its account.
pub fn reconcile(statement: &Statement, journal: &Journal) -> Result<Reconciliation, LedgerError> {
    let account = statement.account();
    let currency = statement.currency();

    let mut candidates: Vec<(EntryId, Money)> = Vec::new();
    for entry in journal.entries_for(account) {
        let moved = movement(journal, entry.id(), account, currency)?;
        if !moved.is_zero() {
            candidates.push((entry.id(), moved));
        }
    }

    let mut claimed = vec![false; candidates.len()];
    let mut matches = Vec::new();
    let mut unmatched_lines = Vec::new();
    let mut ambiguous_lines = Vec::new();

    for line in statement.lines() {
        let Some(reference) = line.reference() else {
            continue;
        };
        for (index, (entry, moved)) in candidates.iter().enumerate() {
            if claimed[index] || *moved != line.amount() {
                continue;
            }
            let entry_reference = journal.require(*entry)?.reference().cloned();
            if entry_reference.as_ref() == Some(reference) {
                claimed[index] = true;
                matches.push(Match {
                    line: line.id(),
                    entry: *entry,
                    basis: MatchBasis::Reference,
                });
                break;
            }
        }
    }

    for line in statement.lines() {
        if matches.iter().any(|found| found.line == line.id()) {
            continue;
        }
        let available: Vec<usize> = candidates
            .iter()
            .enumerate()
            .filter(|(index, (_, moved))| !claimed[*index] && *moved == line.amount())
            .map(|(index, _)| index)
            .collect();
        match available.len() {
            0 => unmatched_lines.push(line.id()),
            1 => {
                let index = available[0];
                claimed[index] = true;
                matches.push(Match {
                    line: line.id(),
                    entry: candidates[index].0,
                    basis: MatchBasis::Amount,
                });
            }
            _ => ambiguous_lines.push(line.id()),
        }
    }

    matches.sort_by_key(|found| found.line.value());
    let unmatched_entries = candidates
        .iter()
        .enumerate()
        .filter(|(index, _)| !claimed[*index])
        .map(|(_, (entry, _))| *entry)
        .collect();

    Ok(Reconciliation {
        account,
        currency,
        matches,
        unmatched_lines,
        ambiguous_lines,
        unmatched_entries,
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use tallyard_chart::Chart;
    use tallyard_core::{AccountKind, Reference};
    use tallyard_journal::{EntryDraft, Posting};

    fn usd(minor: i128) -> Money {
        Money::new(minor, Currency::USD)
    }

    fn chart() -> Chart {
        let mut chart = Chart::new();
        chart
            .open("1000", "Bank", AccountKind::Asset, Currency::USD)
            .unwrap();
        chart
            .open("4000", "Sales", AccountKind::Revenue, Currency::USD)
            .unwrap();
        chart
    }

    fn bank() -> AccountId {
        AccountId::new(1)
    }

    fn sales() -> AccountId {
        AccountId::new(2)
    }

    fn post(journal: &mut Journal, minor: i128, reference: Option<&str>) -> EntryId {
        let mut draft = if minor > 0 {
            EntryDraft::new("in")
                .with(Posting::debit(bank(), usd(minor), "").unwrap())
                .with(Posting::credit(sales(), usd(minor), "").unwrap())
        } else {
            EntryDraft::new("out")
                .with(Posting::credit(bank(), usd(-minor), "").unwrap())
                .with(Posting::debit(sales(), usd(-minor), "").unwrap())
        };
        if let Some(reference) = reference {
            draft = draft.with_reference(Reference::new(reference).unwrap());
        }
        journal.post(draft, &chart()).unwrap()
    }

    fn statement(lines: &[(i128, Option<&str>)]) -> Statement {
        let mut statement = Statement::new(bank(), Currency::USD);
        for (minor, reference) in lines {
            let reference = reference.map(|text| Reference::new(text).unwrap());
            statement.add(usd(*minor), "line", reference).unwrap();
        }
        statement
    }

    #[test]
    fn an_entry_movement_is_signed_from_the_accounts_side() {
        let mut journal = Journal::new();
        let inbound = post(&mut journal, 1_000, None);
        let outbound = post(&mut journal, -400, None);
        assert_eq!(
            movement(&journal, inbound, bank(), Currency::USD).unwrap(),
            usd(1_000)
        );
        assert_eq!(
            movement(&journal, outbound, bank(), Currency::USD).unwrap(),
            usd(-400)
        );
    }

    #[test]
    fn a_movement_on_an_untouched_account_is_zero() {
        let mut journal = Journal::new();
        let entry = post(&mut journal, 1_000, None);
        assert!(movement(&journal, entry, AccountId::new(9), Currency::USD)
            .unwrap()
            .is_zero());
    }

    #[test]
    fn a_shared_reference_pairs_the_line_with_the_entry() {
        let mut journal = Journal::new();
        let entry = post(&mut journal, 1_000, Some("wire/1"));
        let report = reconcile(&statement(&[(1_000, Some("wire/1"))]), &journal).unwrap();
        assert_eq!(report.matches().len(), 1);
        assert_eq!(report.matches()[0].basis(), MatchBasis::Reference);
        assert_eq!(report.matches()[0].entry(), entry);
        assert!(report.is_clean());
    }

    #[test]
    fn a_reference_only_pairs_when_the_amount_agrees_too() {
        let mut journal = Journal::new();
        post(&mut journal, 900, Some("wire/1"));
        let report = reconcile(&statement(&[(1_000, Some("wire/1"))]), &journal).unwrap();
        assert!(report.matches().is_empty());
        assert_eq!(report.unmatched_lines(), &[StatementId::new(1)]);
        assert_eq!(report.unmatched_entries().len(), 1);
    }

    #[test]
    fn a_unique_amount_pairs_without_a_reference() {
        let mut journal = Journal::new();
        let entry = post(&mut journal, 1_000, None);
        let report = reconcile(&statement(&[(1_000, None)]), &journal).unwrap();
        assert_eq!(report.matches()[0].basis(), MatchBasis::Amount);
        assert_eq!(report.entry_for(StatementId::new(1)), Some(entry));
    }

    #[test]
    fn two_entries_of_the_same_size_leave_the_line_ambiguous() {
        let mut journal = Journal::new();
        post(&mut journal, 1_000, None);
        post(&mut journal, 1_000, None);
        let report = reconcile(&statement(&[(1_000, None)]), &journal).unwrap();
        assert!(report.matches().is_empty());
        assert_eq!(report.ambiguous_lines(), &[StatementId::new(1)]);
        assert!(!report.is_clean());
    }

    #[test]
    fn a_reference_resolves_what_the_amount_could_not() {
        let mut journal = Journal::new();
        post(&mut journal, 1_000, None);
        let referenced = post(&mut journal, 1_000, Some("wire/1"));
        let report = reconcile(&statement(&[(1_000, Some("wire/1"))]), &journal).unwrap();
        assert_eq!(report.matches().len(), 1);
        assert_eq!(report.matches()[0].entry(), referenced);
        assert_eq!(report.unmatched_entries().len(), 1);
    }

    #[test]
    fn references_are_matched_before_amounts() {
        let mut journal = Journal::new();
        let plain = post(&mut journal, 1_000, None);
        let referenced = post(&mut journal, 1_000, Some("wire/1"));
        let report = reconcile(
            &statement(&[(1_000, None), (1_000, Some("wire/1"))]),
            &journal,
        )
        .unwrap();
        assert_eq!(report.entry_for(StatementId::new(2)), Some(referenced));
        assert_eq!(report.entry_for(StatementId::new(1)), Some(plain));
        assert!(report.is_clean());
    }

    #[test]
    fn each_entry_is_claimed_at_most_once() {
        let mut journal = Journal::new();
        post(&mut journal, 1_000, None);
        let report = reconcile(&statement(&[(1_000, None), (1_000, None)]), &journal).unwrap();
        assert_eq!(report.matches().len(), 1);
        assert_eq!(report.ambiguous_lines().len(), 0);
        assert_eq!(report.unmatched_lines().len(), 1);
    }

    #[test]
    fn a_line_with_no_candidate_is_unmatched() {
        let mut journal = Journal::new();
        post(&mut journal, 1_000, None);
        let report = reconcile(&statement(&[(555, None)]), &journal).unwrap();
        assert_eq!(report.unmatched_lines(), &[StatementId::new(1)]);
        assert_eq!(report.unmatched_entries().len(), 1);
    }

    #[test]
    fn an_entry_no_line_claimed_is_reported() {
        let mut journal = Journal::new();
        post(&mut journal, 1_000, None);
        let extra = post(&mut journal, 250, None);
        let report = reconcile(&statement(&[(1_000, None)]), &journal).unwrap();
        assert_eq!(report.unmatched_entries(), &[extra]);
        assert!(!report.is_clean());
    }

    #[test]
    fn outbound_lines_match_outbound_entries() {
        let mut journal = Journal::new();
        let out = post(&mut journal, -400, None);
        let report = reconcile(&statement(&[(-400, None)]), &journal).unwrap();
        assert_eq!(report.entry_for(StatementId::new(1)), Some(out));
    }

    #[test]
    fn a_line_never_matches_the_opposite_direction() {
        let mut journal = Journal::new();
        post(&mut journal, 400, None);
        let report = reconcile(&statement(&[(-400, None)]), &journal).unwrap();
        assert!(report.matches().is_empty());
    }

    #[test]
    fn an_empty_statement_leaves_every_entry_unmatched() {
        let mut journal = Journal::new();
        post(&mut journal, 1_000, None);
        let report = reconcile(&Statement::new(bank(), Currency::USD), &journal).unwrap();
        assert!(report.matches().is_empty());
        assert_eq!(report.unmatched_entries().len(), 1);
    }

    #[test]
    fn an_empty_journal_leaves_every_line_unmatched() {
        let report = reconcile(&statement(&[(1_000, None)]), &Journal::new()).unwrap();
        assert_eq!(report.unmatched_lines().len(), 1);
        assert!(report.unmatched_entries().is_empty());
    }

    #[test]
    fn nothing_on_either_side_reconciles_cleanly() {
        let report = reconcile(&Statement::new(bank(), Currency::USD), &Journal::new()).unwrap();
        assert!(report.is_clean());
    }

    #[test]
    fn entries_that_do_not_touch_the_account_are_ignored() {
        let mut journal = Journal::new();
        post(&mut journal, 1_000, None);
        let report = reconcile(&Statement::new(sales(), Currency::USD), &journal).unwrap();
        assert_eq!(report.account(), sales());
        assert_eq!(report.unmatched_entries().len(), 1);
    }

    #[test]
    fn matches_come_back_in_statement_order() {
        let mut journal = Journal::new();
        post(&mut journal, 250, None);
        post(&mut journal, 1_000, Some("wire/1"));
        let report = reconcile(
            &statement(&[(250, None), (1_000, Some("wire/1"))]),
            &journal,
        )
        .unwrap();
        let lines: Vec<u64> = report.matches().iter().map(|m| m.line().value()).collect();
        assert_eq!(lines, vec![1, 2]);
    }

    #[test]
    fn a_line_that_was_not_matched_has_no_entry() {
        let report = reconcile(&statement(&[(1_000, None)]), &Journal::new()).unwrap();
        assert_eq!(report.entry_for(StatementId::new(1)), None);
    }

    #[test]
    fn bases_have_distinct_labels() {
        assert_eq!(MatchBasis::all().len(), 2);
        assert_eq!(MatchBasis::Reference.label(), "reference");
        assert_eq!(MatchBasis::Amount.label(), "amount");
    }

    #[test]
    fn the_digest_is_reproducible() {
        let mut journal = Journal::new();
        post(&mut journal, 1_000, None);
        let statement = statement(&[(1_000, None)]);
        assert_eq!(
            reconcile(&statement, &journal).unwrap().digest(),
            reconcile(&statement, &journal).unwrap().digest()
        );
    }

    #[test]
    fn the_digest_notices_an_unmatched_line() {
        let mut journal = Journal::new();
        post(&mut journal, 1_000, None);
        let clean = reconcile(&statement(&[(1_000, None)]), &journal).unwrap();
        let dirty = reconcile(&statement(&[(1_000, None), (5, None)]), &journal).unwrap();
        assert_ne!(clean.digest(), dirty.digest());
    }

    #[test]
    fn a_match_canon_names_both_sides() {
        let mut journal = Journal::new();
        post(&mut journal, 1_000, None);
        let report = reconcile(&statement(&[(1_000, None)]), &journal).unwrap();
        let record = report.matches()[0].canon();
        assert_eq!(record.tag(), "match");
        assert_eq!(record.get("line"), Some("stmt:00000001"));
        assert_eq!(record.get("basis"), Some("amount"));
    }
}
