//! Undoing an entry.
//!
//! Nothing is ever removed from the journal, so undoing an entry means
//! recording a second one with every line on the opposite side. The two then
//! cancel arithmetically and no balance calculation has to know that anything
//! unusual happened.
//!
//! An entry may be reversed once, and a reversal may not itself be reversed.
//! The second rule is the one worth stating: allowing it would let a pair of
//! entries be undone and redone forever, and "is this entry in force?" would
//! stop being answerable by looking at the entry.

use tallyard_core::{EntryId, LedgerError, Reference};

use crate::entry_draft::EntryDraft;
use crate::journal_log::{EntryStatus, Journal, JournalEntry};

/// Whether an entry can be reversed right now.
pub fn is_reversible(journal: &Journal, id: EntryId) -> bool {
    match journal.get(id) {
        Some(entry) => entry.status() == EntryStatus::Posted && !entry.is_reversal(),
        None => false,
    }
}

/// Record a reversal of `id`.
///
/// The new entry carries the same lines with each side flipped, and points
/// back at the entry it undoes. The original is marked reversed and keeps a
/// pointer forward to its reversal, so the pair can be found from either end.
pub fn reverse(
    journal: &mut Journal,
    id: EntryId,
    memo: &str,
    reference: Option<Reference>,
) -> Result<EntryId, LedgerError> {
    let original = journal.require(id)?;
    if original.status() == EntryStatus::Reversed {
        return Err(LedgerError::conflict(format!(
            "entry {id} has already been reversed"
        )));
    }
    if original.is_reversal() {
        return Err(LedgerError::conflict(format!(
            "entry {id} is itself a reversal"
        )));
    }

    let mut draft = EntryDraft::new(memo);
    for posting in original.postings() {
        draft.push(posting.mirrored());
    }
    if let Some(reference) = reference {
        if journal.contains_reference(&reference) {
            return Err(LedgerError::duplicate("entry reference", reference));
        }
        draft = draft.with_reference(reference);
    }

    let reversal = journal.append(draft, Some(id));
    journal.mark_reversed(id, reversal)?;
    Ok(reversal)
}

/// The entry that reversed `id`, if there is one.
pub fn reversal_of(journal: &Journal, id: EntryId) -> Option<&JournalEntry> {
    journal
        .get(id)
        .and_then(JournalEntry::reversed_by)
        .and_then(|reversal| journal.get(reversal))
}

/// The entry that `id` reverses, if it is a reversal.
pub fn reversed_entry(journal: &Journal, id: EntryId) -> Option<&JournalEntry> {
    journal
        .get(id)
        .and_then(JournalEntry::reverses)
        .and_then(|original| journal.get(original))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::posting::Posting;
    use tallyard_chart::Chart;
    use tallyard_core::{AccountId, AccountKind, Currency, Money, Side};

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

    fn sale(minor: i128) -> EntryDraft {
        EntryDraft::new("a sale")
            .with(Posting::debit(cash(), usd(minor), "in").unwrap())
            .with(Posting::credit(sales(), usd(minor), "out").unwrap())
    }

    fn posted() -> (Journal, EntryId) {
        let mut journal = Journal::new();
        let id = journal.post(sale(1_000), &chart()).unwrap();
        (journal, id)
    }

    #[test]
    fn a_posted_entry_is_reversible() {
        let (journal, id) = posted();
        assert!(is_reversible(&journal, id));
    }

    #[test]
    fn an_unknown_entry_is_not_reversible() {
        let (journal, _) = posted();
        assert!(!is_reversible(&journal, EntryId::new(99)));
    }

    #[test]
    fn reversing_records_a_second_entry() {
        let (mut journal, id) = posted();
        let reversal = reverse(&mut journal, id, "undo", None).unwrap();
        assert_eq!(journal.len(), 2);
        assert_ne!(reversal, id);
    }

    #[test]
    fn the_reversal_mirrors_every_line() {
        let (mut journal, id) = posted();
        let reversal = reverse(&mut journal, id, "undo", None).unwrap();
        let entry = journal.require(reversal).unwrap();
        assert_eq!(entry.postings().len(), 2);
        assert_eq!(entry.postings()[0].side(), Side::Credit);
        assert_eq!(entry.postings()[0].account(), cash());
        assert_eq!(entry.postings()[1].side(), Side::Debit);
        assert_eq!(entry.postings()[1].account(), sales());
    }

    #[test]
    fn the_reversal_keeps_the_amounts() {
        let (mut journal, id) = posted();
        let reversal = reverse(&mut journal, id, "undo", None).unwrap();
        for posting in journal.require(reversal).unwrap().postings() {
            assert_eq!(posting.amount(), usd(1_000));
        }
    }

    #[test]
    fn the_reversal_carries_its_own_memo() {
        let (mut journal, id) = posted();
        let reversal = reverse(&mut journal, id, "undo", None).unwrap();
        assert_eq!(journal.require(reversal).unwrap().memo(), "undo");
    }

    #[test]
    fn the_reversal_points_back_at_the_original() {
        let (mut journal, id) = posted();
        let reversal = reverse(&mut journal, id, "undo", None).unwrap();
        let entry = journal.require(reversal).unwrap();
        assert!(entry.is_reversal());
        assert_eq!(entry.reverses(), Some(id));
    }

    #[test]
    fn the_original_points_forward_at_its_reversal() {
        let (mut journal, id) = posted();
        let reversal = reverse(&mut journal, id, "undo", None).unwrap();
        let entry = journal.require(id).unwrap();
        assert_eq!(entry.status(), EntryStatus::Reversed);
        assert_eq!(entry.reversed_by(), Some(reversal));
    }

    #[test]
    fn the_pair_can_be_walked_from_either_end() {
        let (mut journal, id) = posted();
        let reversal = reverse(&mut journal, id, "undo", None).unwrap();
        assert_eq!(reversal_of(&journal, id).unwrap().id(), reversal);
        assert_eq!(reversed_entry(&journal, reversal).unwrap().id(), id);
    }

    #[test]
    fn an_unreversed_entry_has_no_reversal() {
        let (journal, id) = posted();
        assert!(reversal_of(&journal, id).is_none());
        assert!(reversed_entry(&journal, id).is_none());
    }

    #[test]
    fn the_pair_cancels_out() {
        let (mut journal, id) = posted();
        let reversal = reverse(&mut journal, id, "undo", None).unwrap();
        let original_lines = journal.require(id).unwrap().postings().to_vec();
        let reversal_lines = journal.require(reversal).unwrap().postings().to_vec();
        for (left, right) in original_lines.iter().zip(reversal_lines.iter()) {
            let sum = left.signed().checked_add(&right.signed()).unwrap();
            assert!(sum.is_zero());
        }
    }

    #[test]
    fn reversing_twice_is_refused() {
        let (mut journal, id) = posted();
        reverse(&mut journal, id, "undo", None).unwrap();
        let error = reverse(&mut journal, id, "again", None).unwrap_err();
        assert_eq!(error.kind(), tallyard_core::ErrorKind::Conflict);
        assert_eq!(journal.len(), 2);
    }

    #[test]
    fn a_reversed_entry_is_no_longer_reversible() {
        let (mut journal, id) = posted();
        reverse(&mut journal, id, "undo", None).unwrap();
        assert!(!is_reversible(&journal, id));
    }

    #[test]
    fn a_reversal_cannot_itself_be_reversed() {
        let (mut journal, id) = posted();
        let reversal = reverse(&mut journal, id, "undo", None).unwrap();
        assert!(!is_reversible(&journal, reversal));
        let error = reverse(&mut journal, reversal, "redo", None).unwrap_err();
        assert!(error.to_string().contains("reversal"));
    }

    #[test]
    fn reversing_an_unknown_entry_is_refused() {
        let (mut journal, _) = posted();
        let error = reverse(&mut journal, EntryId::new(99), "undo", None).unwrap_err();
        assert_eq!(error.kind(), tallyard_core::ErrorKind::NotFound);
    }

    #[test]
    fn a_reversal_can_carry_its_own_reference() {
        let (mut journal, id) = posted();
        let reference = Reference::new("undo/1").unwrap();
        let reversal = reverse(&mut journal, id, "undo", Some(reference.clone())).unwrap();
        assert_eq!(journal.by_reference(&reference).unwrap().id(), reversal);
    }

    #[test]
    fn a_reversal_reusing_a_reference_is_refused() {
        let mut journal = Journal::new();
        let chart = chart();
        let reference = Reference::new("invoice/1").unwrap();
        let id = journal
            .post(sale(1_000).with_reference(reference.clone()), &chart)
            .unwrap();
        let error = reverse(&mut journal, id, "undo", Some(reference)).unwrap_err();
        assert_eq!(error.kind(), tallyard_core::ErrorKind::Duplicate);
    }

    #[test]
    fn a_refused_reversal_leaves_the_original_posted() {
        let mut journal = Journal::new();
        let chart = chart();
        let reference = Reference::new("invoice/1").unwrap();
        let id = journal
            .post(sale(1_000).with_reference(reference.clone()), &chart)
            .unwrap();
        assert!(reverse(&mut journal, id, "undo", Some(reference)).is_err());
        assert_eq!(journal.require(id).unwrap().status(), EntryStatus::Posted);
        assert_eq!(journal.len(), 1);
    }

    #[test]
    fn a_multi_line_entry_reverses_every_line() {
        let mut journal = Journal::new();
        let draft = EntryDraft::new("split")
            .with(Posting::debit(cash(), usd(600), "").unwrap())
            .with(Posting::debit(cash(), usd(400), "").unwrap())
            .with(Posting::credit(sales(), usd(1_000), "").unwrap());
        let id = journal.post(draft, &chart()).unwrap();
        let reversal = reverse(&mut journal, id, "undo", None).unwrap();
        assert_eq!(journal.require(reversal).unwrap().postings().len(), 3);
    }

    #[test]
    fn reversing_changes_the_journal_digest() {
        let (mut journal, id) = posted();
        let before = journal.digest();
        reverse(&mut journal, id, "undo", None).unwrap();
        assert_ne!(before, journal.digest());
    }
}
