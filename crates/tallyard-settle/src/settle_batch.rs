//! Grouping instructions for settlement.
//!
//! A batch is a fixed list of outstanding instructions in one currency, taken
//! together so they succeed or fail as a unit. Assembling one checks every
//! member up front, so a batch that exists is a batch that can be settled.
//!
//! Totals here are gross: everything owed to us on one side, everything we owe
//! on the other. Deciding what actually has to move between each pair of
//! parties is a separate question and this module does not answer it.

use tallyard_core::canon::Canon;
use tallyard_core::{BatchId, Currency, Digest, InstructionId, LedgerError, Money, PartyId};

use crate::instruction::InstructionBook;

/// A fixed group of instructions settled together.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct SettlementBatch {
    id: BatchId,
    currency: Currency,
    members: Vec<InstructionId>,
}

impl SettlementBatch {
    /// Gather instructions into a batch.
    ///
    /// Every member must be outstanding and in `currency`, and no member may
    /// appear twice. An empty batch is refused — there is nothing for it to
    /// do, and letting one exist means every total it reports is a total
    /// nobody asked for.
    pub fn assemble(
        id: BatchId,
        book: &InstructionBook,
        currency: Currency,
        members: &[InstructionId],
    ) -> Result<SettlementBatch, LedgerError> {
        if members.is_empty() {
            return Err(LedgerError::invalid("a settlement batch needs members"));
        }
        let mut seen: Vec<InstructionId> = Vec::with_capacity(members.len());
        for member in members {
            if seen.contains(member) {
                return Err(LedgerError::duplicate(InstructionId::WHAT, member));
            }
            seen.push(*member);
            let instruction = book.require(*member)?;
            if !instruction.state().is_open() {
                return Err(LedgerError::conflict(format!(
                    "instruction {member} is already {}",
                    instruction.state().label()
                )));
            }
            if instruction.amount().currency() != currency {
                return Err(LedgerError::CurrencyMismatch {
                    left: currency,
                    right: instruction.amount().currency(),
                });
            }
        }
        Ok(SettlementBatch {
            id,
            currency,
            members: members.to_vec(),
        })
    }

    /// The batch's identifier.
    pub fn id(&self) -> BatchId {
        self.id
    }

    /// The currency every member is denominated in.
    pub fn currency(&self) -> Currency {
        self.currency
    }

    /// The members, in the order they were gathered.
    pub fn members(&self) -> &[InstructionId] {
        &self.members
    }

    /// How many members the batch has.
    pub fn len(&self) -> usize {
        self.members.len()
    }

    /// Whether the batch has no members, which assembly never allows.
    pub fn is_empty(&self) -> bool {
        self.members.is_empty()
    }

    /// Everything owed to us across the batch.
    pub fn gross_receivable(&self, book: &InstructionBook) -> Result<Money, LedgerError> {
        let mut running = Money::zero(self.currency);
        for member in &self.members {
            let amount = book.require(*member)?.amount();
            if amount.is_positive() {
                running = running.checked_add(&amount)?;
            }
        }
        Ok(running)
    }

    /// Everything we owe across the batch, as a positive figure.
    pub fn gross_payable(&self, book: &InstructionBook) -> Result<Money, LedgerError> {
        let mut running = Money::zero(self.currency);
        for member in &self.members {
            let amount = book.require(*member)?.amount();
            if amount.is_negative() {
                running = running.checked_sub(&amount)?;
            }
        }
        Ok(running)
    }

    /// Receivable less payable.
    pub fn net(&self, book: &InstructionBook) -> Result<Money, LedgerError> {
        self.gross_receivable(book)?
            .checked_sub(&self.gross_payable(book)?)
    }

    /// Every party in the batch, in order and without repeats.
    pub fn parties(&self, book: &InstructionBook) -> Result<Vec<PartyId>, LedgerError> {
        let mut parties = Vec::with_capacity(self.members.len());
        for member in &self.members {
            parties.push(book.require(*member)?.party());
        }
        parties.sort();
        parties.dedup();
        Ok(parties)
    }

    /// Mark every member settled.
    ///
    /// The whole batch is checked before anything changes, so a batch that
    /// cannot be settled leaves the book exactly as it found it.
    pub fn settle(&self, book: &mut InstructionBook) -> Result<usize, LedgerError> {
        for member in &self.members {
            let instruction = book.require(*member)?;
            if !instruction.state().is_open() {
                return Err(LedgerError::conflict(format!(
                    "instruction {member} is already {}",
                    instruction.state().label()
                )));
            }
        }
        for member in &self.members {
            book.settle(*member)?;
        }
        Ok(self.members.len())
    }

    /// The canonical form of this batch.
    pub fn canon(&self) -> Canon {
        let mut record = Canon::new("batch");
        record
            .text("id", &self.id.to_string())
            .text("currency", self.currency.code())
            .uint("members", self.members.len() as u64);
        for member in &self.members {
            record.text("member", &member.to_string());
        }
        record
    }

    /// The fingerprint of this batch.
    pub fn digest(&self) -> Digest {
        self.canon().digest()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use tallyard_core::AccountId;

    fn usd(minor: i128) -> Money {
        Money::new(minor, Currency::USD)
    }

    fn party(value: u64) -> PartyId {
        PartyId::new(value)
    }

    fn instruction(value: u64) -> InstructionId {
        InstructionId::new(value)
    }

    fn book() -> InstructionBook {
        let mut book = InstructionBook::new();
        let account = AccountId::new(1);
        book.submit(party(1), account, usd(1_000), None).unwrap();
        book.submit(party(1), account, usd(-400), None).unwrap();
        book.submit(party(2), account, usd(250), None).unwrap();
        book.submit(party(2), account, Money::new(700, Currency::EUR), None)
            .unwrap();
        book
    }

    fn batch(book: &InstructionBook) -> SettlementBatch {
        SettlementBatch::assemble(
            BatchId::new(1),
            book,
            Currency::USD,
            &[instruction(1), instruction(2), instruction(3)],
        )
        .unwrap()
    }

    #[test]
    fn a_batch_keeps_its_members_in_order() {
        let book = book();
        let batch = batch(&book);
        assert_eq!(batch.id(), BatchId::new(1));
        assert_eq!(batch.currency(), Currency::USD);
        assert_eq!(batch.len(), 3);
        assert!(!batch.is_empty());
        assert_eq!(
            batch.members(),
            &[instruction(1), instruction(2), instruction(3)]
        );
    }

    #[test]
    fn an_empty_batch_is_refused() {
        let book = book();
        assert!(SettlementBatch::assemble(BatchId::new(1), &book, Currency::USD, &[]).is_err());
    }

    #[test]
    fn a_repeated_member_is_refused() {
        let book = book();
        let error = SettlementBatch::assemble(
            BatchId::new(1),
            &book,
            Currency::USD,
            &[instruction(1), instruction(1)],
        )
        .unwrap_err();
        assert_eq!(error.kind(), tallyard_core::ErrorKind::Duplicate);
    }

    #[test]
    fn an_unknown_member_is_refused() {
        let book = book();
        assert!(SettlementBatch::assemble(
            BatchId::new(1),
            &book,
            Currency::USD,
            &[instruction(99)]
        )
        .is_err());
    }

    #[test]
    fn a_member_in_another_currency_is_refused() {
        let book = book();
        let error = SettlementBatch::assemble(
            BatchId::new(1),
            &book,
            Currency::USD,
            &[instruction(1), instruction(4)],
        )
        .unwrap_err();
        assert_eq!(error.kind(), tallyard_core::ErrorKind::CurrencyMismatch);
    }

    #[test]
    fn a_member_that_is_already_settled_is_refused() {
        let mut book = book();
        book.settle(instruction(1)).unwrap();
        assert!(SettlementBatch::assemble(
            BatchId::new(1),
            &book,
            Currency::USD,
            &[instruction(1)]
        )
        .is_err());
    }

    #[test]
    fn a_member_that_is_cancelled_is_refused() {
        let mut book = book();
        book.cancel(instruction(2)).unwrap();
        assert!(SettlementBatch::assemble(
            BatchId::new(1),
            &book,
            Currency::USD,
            &[instruction(2)]
        )
        .is_err());
    }

    #[test]
    fn gross_totals_keep_the_two_directions_apart() {
        let book = book();
        let batch = batch(&book);
        assert_eq!(batch.gross_receivable(&book).unwrap(), usd(1_250));
        assert_eq!(batch.gross_payable(&book).unwrap(), usd(400));
    }

    #[test]
    fn the_net_is_receivable_less_payable() {
        let book = book();
        assert_eq!(batch(&book).net(&book).unwrap(), usd(850));
    }

    #[test]
    fn a_batch_of_only_payables_nets_negative() {
        let book = book();
        let batch =
            SettlementBatch::assemble(BatchId::new(2), &book, Currency::USD, &[instruction(2)])
                .unwrap();
        assert!(batch.gross_receivable(&book).unwrap().is_zero());
        assert_eq!(batch.gross_payable(&book).unwrap(), usd(400));
        assert_eq!(batch.net(&book).unwrap(), usd(-400));
    }

    #[test]
    fn a_batch_of_only_receivables_nets_positive() {
        let book = book();
        let batch = SettlementBatch::assemble(
            BatchId::new(2),
            &book,
            Currency::USD,
            &[instruction(1), instruction(3)],
        )
        .unwrap();
        assert_eq!(batch.net(&book).unwrap(), usd(1_250));
        assert!(batch.gross_payable(&book).unwrap().is_zero());
    }

    #[test]
    fn totals_come_back_in_the_batch_currency() {
        let book = book();
        assert_eq!(batch(&book).net(&book).unwrap().currency(), Currency::USD);
    }

    #[test]
    fn parties_are_listed_once_each() {
        let book = book();
        assert_eq!(
            batch(&book).parties(&book).unwrap(),
            vec![party(1), party(2)]
        );
    }

    #[test]
    fn settling_closes_every_member() {
        let mut book = book();
        let batch = batch(&book);
        assert_eq!(batch.settle(&mut book).unwrap(), 3);
        for member in batch.members() {
            assert!(!book.require(*member).unwrap().state().is_open());
        }
    }

    #[test]
    fn settling_leaves_instructions_outside_the_batch_alone() {
        let mut book = book();
        batch(&book).settle(&mut book).unwrap();
        assert!(book.require(instruction(4)).unwrap().state().is_open());
    }

    #[test]
    fn settling_twice_is_refused() {
        let mut book = book();
        let batch = batch(&book);
        batch.settle(&mut book).unwrap();
        assert!(batch.settle(&mut book).is_err());
    }

    #[test]
    fn a_batch_whose_member_closed_underneath_it_changes_nothing() {
        let mut book = book();
        let batch = batch(&book);
        book.cancel(instruction(2)).unwrap();
        assert!(batch.settle(&mut book).is_err());
        assert!(book.require(instruction(1)).unwrap().state().is_open());
        assert!(book.require(instruction(3)).unwrap().state().is_open());
    }

    #[test]
    fn the_digest_is_reproducible() {
        let book = book();
        assert_eq!(batch(&book).digest(), batch(&book).digest());
    }

    #[test]
    fn the_digest_notices_the_member_order() {
        let book = book();
        let forward = batch(&book);
        let backward = SettlementBatch::assemble(
            BatchId::new(1),
            &book,
            Currency::USD,
            &[instruction(3), instruction(2), instruction(1)],
        )
        .unwrap();
        assert_ne!(forward.digest(), backward.digest());
    }

    #[test]
    fn the_digest_notices_the_batch_identifier() {
        let book = book();
        let other = SettlementBatch::assemble(
            BatchId::new(2),
            &book,
            Currency::USD,
            &[instruction(1), instruction(2), instruction(3)],
        )
        .unwrap();
        assert_ne!(batch(&book).digest(), other.digest());
    }

    #[test]
    fn a_batch_canon_lists_every_member() {
        let book = book();
        let record = batch(&book).canon();
        assert_eq!(record.tag(), "batch");
        assert_eq!(record.get("members"), Some("3"));
        assert_eq!(record.get("member"), Some("instr:00000001"));
        assert_eq!(record.len(), 6);
    }
}
