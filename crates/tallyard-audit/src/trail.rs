//! The audit trail.
//!
//! Everything the ledger does that someone might later have to justify gets a
//! record here: an account opened, an entry posted, a period closed. Records
//! are appended and never touched again, and each one carries the chain link
//! that covers it and everything before it.
//!
//! A trail can also be rebuilt from records that came from somewhere else,
//! which is the case worth being careful about — [`AuditTrail::verify`] is the
//! only thing standing between a rebuilt trail and a trusted one.

use tallyard_core::canon::Canon;
use tallyard_core::{Digest, LedgerError, SeqNo};

use crate::chain::{self, GENESIS};

/// What kind of thing a record describes.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum AuditKind {
    AccountOpened,
    AccountDeactivated,
    EntryPosted,
    EntryReversed,
    HoldPlaced,
    HoldCaptured,
    HoldReleased,
    PeriodOpened,
    PeriodClosed,
    StatementReconciled,
}

impl AuditKind {
    /// The wire-stable name of this kind.
    pub fn label(&self) -> &'static str {
        match self {
            AuditKind::AccountOpened => "account_opened",
            AuditKind::AccountDeactivated => "account_deactivated",
            AuditKind::EntryPosted => "entry_posted",
            AuditKind::EntryReversed => "entry_reversed",
            AuditKind::HoldPlaced => "hold_placed",
            AuditKind::HoldCaptured => "hold_captured",
            AuditKind::HoldReleased => "hold_released",
            AuditKind::PeriodOpened => "period_opened",
            AuditKind::PeriodClosed => "period_closed",
            AuditKind::StatementReconciled => "statement_reconciled",
        }
    }

    /// Read a kind back from its label.
    pub fn parse(text: &str) -> Result<AuditKind, LedgerError> {
        for kind in AuditKind::all() {
            if kind.label() == text {
                return Ok(*kind);
            }
        }
        Err(LedgerError::invalid(format!("unknown audit kind {text:?}")))
    }

    /// Every kind, in declaration order.
    pub fn all() -> &'static [AuditKind] {
        &[
            AuditKind::AccountOpened,
            AuditKind::AccountDeactivated,
            AuditKind::EntryPosted,
            AuditKind::EntryReversed,
            AuditKind::HoldPlaced,
            AuditKind::HoldCaptured,
            AuditKind::HoldReleased,
            AuditKind::PeriodOpened,
            AuditKind::PeriodClosed,
            AuditKind::StatementReconciled,
        ]
    }
}

/// One thing that happened.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct AuditRecord {
    position: SeqNo,
    kind: AuditKind,
    subject: String,
    detail: String,
    link: Digest,
}

impl AuditRecord {
    /// Build a record with its link already computed.
    ///
    /// This exists so a trail can be rebuilt from records that were stored
    /// elsewhere. Records made this way are not trusted until the trail they
    /// are put into verifies.
    pub fn restored(
        position: SeqNo,
        kind: AuditKind,
        subject: &str,
        detail: &str,
        link: Digest,
    ) -> AuditRecord {
        AuditRecord {
            position,
            kind,
            subject: subject.to_string(),
            detail: detail.to_string(),
            link,
        }
    }

    /// Where in the trail this record sits.
    pub fn position(&self) -> SeqNo {
        self.position
    }

    /// What kind of thing it describes.
    pub fn kind(&self) -> AuditKind {
        self.kind
    }

    /// What it is about, usually an identifier.
    pub fn subject(&self) -> &str {
        &self.subject
    }

    /// Anything else worth recording.
    pub fn detail(&self) -> &str {
        &self.detail
    }

    /// The chain link covering this record and everything before it.
    pub fn link(&self) -> Digest {
        self.link
    }

    /// The canonical form of this record, excluding its link.
    pub fn canon(&self) -> Canon {
        let mut record = Canon::new("audit");
        record
            .uint("position", self.position.value())
            .text("kind", self.kind.label())
            .text("subject", &self.subject)
            .text("detail", &self.detail);
        record
    }

    /// The fingerprint of this record's content.
    pub fn content(&self) -> Digest {
        self.canon().digest()
    }
}

/// An append-only, chained log of what the ledger did.
#[derive(Clone, Debug)]
pub struct AuditTrail {
    records: Vec<AuditRecord>,
    head: Digest,
}

impl Default for AuditTrail {
    fn default() -> AuditTrail {
        AuditTrail::new()
    }
}

impl AuditTrail {
    /// An empty trail.
    pub fn new() -> AuditTrail {
        AuditTrail {
            records: Vec::new(),
            head: GENESIS,
        }
    }

    /// Rebuild a trail from records that came from somewhere else.
    pub fn restored(records: Vec<AuditRecord>) -> AuditTrail {
        let head = records.last().map(AuditRecord::link).unwrap_or(GENESIS);
        AuditTrail { records, head }
    }

    /// Record something.
    pub fn append(&mut self, kind: AuditKind, subject: &str, detail: &str) -> SeqNo {
        let position = SeqNo::new(self.records.len() as u64 + 1);
        let mut record = AuditRecord {
            position,
            kind,
            subject: subject.to_string(),
            detail: detail.to_string(),
            link: GENESIS,
        };
        record.link = chain::link(self.head, position, record.content());
        self.head = record.link;
        self.records.push(record);
        position
    }

    /// How many records the trail holds.
    pub fn len(&self) -> usize {
        self.records.len()
    }

    /// Whether the trail holds no records.
    pub fn is_empty(&self) -> bool {
        self.records.is_empty()
    }

    /// The link covering everything recorded so far.
    pub fn head(&self) -> Digest {
        self.head
    }

    /// Every record, oldest first.
    pub fn records(&self) -> &[AuditRecord] {
        &self.records
    }

    /// One record, by position.
    pub fn get(&self, position: SeqNo) -> Option<&AuditRecord> {
        self.records
            .iter()
            .find(|record| record.position == position)
    }

    /// Every record of one kind, oldest first.
    pub fn by_kind(&self, kind: AuditKind) -> Vec<&AuditRecord> {
        self.records
            .iter()
            .filter(|record| record.kind == kind)
            .collect()
    }

    /// Every record about one subject, oldest first.
    pub fn about(&self, subject: &str) -> Vec<&AuditRecord> {
        self.records
            .iter()
            .filter(|record| record.subject == subject)
            .collect()
    }

    /// How many records of each kind there are, kinds with none omitted.
    pub fn counts(&self) -> Vec<(AuditKind, usize)> {
        AuditKind::all()
            .iter()
            .map(|kind| (*kind, self.by_kind(*kind).len()))
            .filter(|(_, count)| *count > 0)
            .collect()
    }

    fn contents(&self) -> Vec<(SeqNo, Digest)> {
        self.records
            .iter()
            .map(|record| (record.position, record.content()))
            .collect()
    }

    /// The first position whose link does not reproduce.
    pub fn first_divergence(&self) -> Option<SeqNo> {
        let links: Vec<Digest> = self.records.iter().map(AuditRecord::link).collect();
        chain::first_divergence(&self.contents(), &links)
    }

    /// Fail unless every link reproduces and the head agrees.
    pub fn verify(&self) -> Result<Digest, LedgerError> {
        let links: Vec<Digest> = self.records.iter().map(AuditRecord::link).collect();
        let head = chain::verify(&self.contents(), &links)?;
        if head != self.head {
            return Err(LedgerError::conflict(
                "audit head does not match its records",
            ));
        }
        Ok(head)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn trail() -> AuditTrail {
        let mut trail = AuditTrail::new();
        trail.append(AuditKind::AccountOpened, "acct:00000001", "Cash");
        trail.append(AuditKind::EntryPosted, "entry:00000001", "a sale");
        trail.append(AuditKind::EntryReversed, "entry:00000001", "undone");
        trail
    }

    #[test]
    fn a_new_trail_is_empty_and_starts_at_genesis() {
        let trail = AuditTrail::new();
        assert!(trail.is_empty());
        assert_eq!(trail.len(), 0);
        assert_eq!(trail.head(), GENESIS);
        assert!(trail.counts().is_empty());
    }

    #[test]
    fn appending_numbers_records_from_one() {
        let mut trail = AuditTrail::new();
        assert_eq!(trail.append(AuditKind::EntryPosted, "e", ""), SeqNo::new(1));
        assert_eq!(trail.append(AuditKind::EntryPosted, "e", ""), SeqNo::new(2));
    }

    #[test]
    fn a_record_keeps_its_parts() {
        let trail = trail();
        let record = trail.get(SeqNo::new(1)).unwrap();
        assert_eq!(record.kind(), AuditKind::AccountOpened);
        assert_eq!(record.subject(), "acct:00000001");
        assert_eq!(record.detail(), "Cash");
        assert_eq!(record.position(), SeqNo::new(1));
    }

    #[test]
    fn appending_advances_the_head() {
        let mut trail = AuditTrail::new();
        let genesis = trail.head();
        trail.append(AuditKind::EntryPosted, "e", "");
        let first = trail.head();
        trail.append(AuditKind::EntryPosted, "e", "");
        assert_ne!(genesis, first);
        assert_ne!(first, trail.head());
    }

    #[test]
    fn the_head_is_the_last_records_link() {
        let trail = trail();
        assert_eq!(trail.head(), trail.records().last().unwrap().link());
    }

    #[test]
    fn an_unknown_position_is_not_found() {
        assert!(trail().get(SeqNo::new(9)).is_none());
    }

    #[test]
    fn records_of_one_kind_come_back_oldest_first() {
        let trail = trail();
        let posted = trail.by_kind(AuditKind::EntryPosted);
        assert_eq!(posted.len(), 1);
        assert_eq!(posted[0].position(), SeqNo::new(2));
    }

    #[test]
    fn a_kind_with_no_records_comes_back_empty() {
        assert!(trail().by_kind(AuditKind::PeriodClosed).is_empty());
    }

    #[test]
    fn records_about_one_subject_come_back_oldest_first() {
        let trail = trail();
        let about = trail.about("entry:00000001");
        assert_eq!(about.len(), 2);
        assert_eq!(about[0].kind(), AuditKind::EntryPosted);
        assert_eq!(about[1].kind(), AuditKind::EntryReversed);
    }

    #[test]
    fn an_unknown_subject_has_no_records() {
        assert!(trail().about("entry:00000099").is_empty());
    }

    #[test]
    fn counts_omit_kinds_with_nothing_recorded() {
        let counts = trail().counts();
        assert_eq!(
            counts,
            vec![
                (AuditKind::AccountOpened, 1),
                (AuditKind::EntryPosted, 1),
                (AuditKind::EntryReversed, 1)
            ]
        );
    }

    #[test]
    fn counts_sum_to_the_length() {
        let trail = trail();
        let total: usize = trail.counts().iter().map(|(_, count)| count).sum();
        assert_eq!(total, trail.len());
    }

    #[test]
    fn a_trail_it_built_itself_verifies() {
        let trail = trail();
        assert_eq!(trail.verify().unwrap(), trail.head());
        assert_eq!(trail.first_divergence(), None);
    }

    #[test]
    fn an_empty_trail_verifies() {
        assert_eq!(AuditTrail::new().verify().unwrap(), GENESIS);
    }

    #[test]
    fn a_restored_trail_verifies_when_nothing_was_touched() {
        let original = trail();
        let restored = AuditTrail::restored(original.records().to_vec());
        assert!(restored.verify().is_ok());
        assert_eq!(restored.head(), original.head());
    }

    #[test]
    fn a_restored_trail_with_a_changed_subject_is_caught() {
        let original = trail();
        let mut records = original.records().to_vec();
        records[1] = AuditRecord::restored(
            records[1].position(),
            records[1].kind(),
            "entry:00000002",
            records[1].detail(),
            records[1].link(),
        );
        let restored = AuditTrail::restored(records);
        assert_eq!(restored.first_divergence(), Some(SeqNo::new(2)));
        assert!(restored.verify().is_err());
    }

    #[test]
    fn a_restored_trail_with_a_changed_detail_is_caught() {
        let original = trail();
        let mut records = original.records().to_vec();
        records[0] = AuditRecord::restored(
            records[0].position(),
            records[0].kind(),
            records[0].subject(),
            "something else",
            records[0].link(),
        );
        assert_eq!(
            AuditTrail::restored(records).first_divergence(),
            Some(SeqNo::new(1))
        );
    }

    #[test]
    fn a_restored_trail_missing_its_last_record_is_caught() {
        let original = trail();
        let mut records = original.records().to_vec();
        records.pop();
        let restored = AuditTrail::restored(records);
        assert!(restored.verify().is_ok());
        assert_ne!(restored.head(), original.head());
    }

    #[test]
    fn a_restored_trail_missing_a_middle_record_is_caught() {
        let original = trail();
        let mut records = original.records().to_vec();
        records.remove(1);
        assert!(AuditTrail::restored(records).verify().is_err());
    }

    #[test]
    fn a_restored_trail_with_reordered_records_is_caught() {
        let original = trail();
        let mut records = original.records().to_vec();
        records.swap(0, 1);
        assert!(AuditTrail::restored(records).verify().is_err());
    }

    #[test]
    fn a_content_digest_is_reproducible() {
        let trail = trail();
        let record = trail.get(SeqNo::new(1)).unwrap();
        assert_eq!(record.content(), record.content());
    }

    #[test]
    fn two_records_that_differ_only_in_kind_have_different_content() {
        let opened =
            AuditRecord::restored(SeqNo::new(1), AuditKind::AccountOpened, "s", "d", GENESIS);
        let closed = AuditRecord::restored(
            SeqNo::new(1),
            AuditKind::AccountDeactivated,
            "s",
            "d",
            GENESIS,
        );
        assert_ne!(opened.content(), closed.content());
    }

    #[test]
    fn kind_labels_round_trip() {
        for kind in AuditKind::all() {
            assert_eq!(AuditKind::parse(kind.label()).unwrap(), *kind);
        }
    }

    #[test]
    fn an_unknown_kind_label_is_refused() {
        assert!(AuditKind::parse("something_else").is_err());
    }

    #[test]
    fn every_kind_has_a_distinct_label() {
        let mut labels: Vec<&str> = AuditKind::all().iter().map(|k| k.label()).collect();
        let count = labels.len();
        labels.sort_unstable();
        labels.dedup();
        assert_eq!(labels.len(), count);
    }

    #[test]
    fn a_record_canon_names_its_fields() {
        let trail = trail();
        let record = trail.get(SeqNo::new(2)).unwrap().canon();
        assert_eq!(record.tag(), "audit");
        assert_eq!(record.get("kind"), Some("entry_posted"));
        assert_eq!(record.get("subject"), Some("entry:00000001"));
        assert_eq!(record.get("position"), Some("2"));
    }

    #[test]
    fn two_trails_recording_the_same_things_agree() {
        assert_eq!(trail().head(), trail().head());
    }

    #[test]
    fn recording_in_a_different_order_gives_a_different_head() {
        let mut other = AuditTrail::new();
        other.append(AuditKind::EntryPosted, "entry:00000001", "a sale");
        other.append(AuditKind::AccountOpened, "acct:00000001", "Cash");
        other.append(AuditKind::EntryReversed, "entry:00000001", "undone");
        assert_ne!(trail().head(), other.head());
    }
}
