//! Settlement instructions.
//!
//! An instruction is an intention to move money with a counterparty: positive
//! when the party owes us, negative when we owe them. Signed amounts are the
//! point — a book of instructions that all pointed the same way could not be
//! netted, and netting is the whole reason instructions are collected before
//! they are acted on.
//!
//! Nothing here posts to the journal. An instruction is settled when someone
//! says it settled; turning that into entries is the caller's job, and keeping
//! the two apart is what lets a batch be assembled, inspected and abandoned.

use std::collections::BTreeMap;

use tallyard_core::canon::Canon;
use tallyard_core::{
    AccountId, Currency, Digest, Hasher, InstructionId, LedgerError, Money, PartyId, Reference,
};

/// Where an instruction stands.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum InstructionState {
    /// Waiting to be settled.
    Pending,
    /// Settled.
    Settled,
    /// Abandoned without settling.
    Cancelled,
}

impl InstructionState {
    /// The wire-stable name of this state.
    pub fn label(&self) -> &'static str {
        match self {
            InstructionState::Pending => "pending",
            InstructionState::Settled => "settled",
            InstructionState::Cancelled => "cancelled",
        }
    }

    /// Whether an instruction in this state is still outstanding.
    pub fn is_open(&self) -> bool {
        matches!(self, InstructionState::Pending)
    }

    /// Every state, in declaration order.
    pub fn all() -> &'static [InstructionState] {
        &[
            InstructionState::Pending,
            InstructionState::Settled,
            InstructionState::Cancelled,
        ]
    }
}

/// One intended movement with a counterparty.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Instruction {
    id: InstructionId,
    party: PartyId,
    account: AccountId,
    amount: Money,
    reference: Option<Reference>,
    state: InstructionState,
}

impl Instruction {
    /// The instruction's identifier.
    pub fn id(&self) -> InstructionId {
        self.id
    }

    /// The counterparty.
    pub fn party(&self) -> PartyId {
        self.party
    }

    /// The account the movement will land on.
    pub fn account(&self) -> AccountId {
        self.account
    }

    /// The signed amount: positive when the party owes us.
    pub fn amount(&self) -> Money {
        self.amount
    }

    /// The external reference, if one was supplied.
    pub fn reference(&self) -> Option<&Reference> {
        self.reference.as_ref()
    }

    /// Where the instruction stands.
    pub fn state(&self) -> InstructionState {
        self.state
    }

    /// Whether the party owes us on this instruction.
    pub fn is_receivable(&self) -> bool {
        self.amount.is_positive()
    }

    /// Whether we owe the party on this instruction.
    pub fn is_payable(&self) -> bool {
        self.amount.is_negative()
    }

    /// The canonical form of this instruction.
    pub fn canon(&self) -> Canon {
        let mut record = Canon::new("instruction");
        record
            .text("id", &self.id.to_string())
            .text("party", &self.party.to_string())
            .text("account", &self.account.to_string())
            .text("currency", self.amount.currency().code())
            .int("amount", self.amount.minor())
            .text("state", self.state.label())
            .text(
                "reference",
                self.reference
                    .as_ref()
                    .map(Reference::as_str)
                    .unwrap_or_default(),
            );
        record
    }
}

/// Every instruction the ledger is tracking.
#[derive(Clone, Debug, Default)]
pub struct InstructionBook {
    instructions: BTreeMap<InstructionId, Instruction>,
    by_reference: BTreeMap<String, InstructionId>,
    next: u64,
}

impl InstructionBook {
    /// A book with no instructions.
    pub fn new() -> InstructionBook {
        InstructionBook {
            instructions: BTreeMap::new(),
            by_reference: BTreeMap::new(),
            next: 0,
        }
    }

    /// Record an instruction.
    ///
    /// A zero amount is refused: an instruction to move nothing would sit in
    /// the book forever without changing any total it took part in.
    pub fn submit(
        &mut self,
        party: PartyId,
        account: AccountId,
        amount: Money,
        reference: Option<Reference>,
    ) -> Result<InstructionId, LedgerError> {
        if amount.is_zero() {
            return Err(LedgerError::invalid("instruction amount is zero"));
        }
        if let Some(reference) = reference.as_ref() {
            if self.by_reference.contains_key(reference.as_str()) {
                return Err(LedgerError::duplicate("instruction reference", reference));
            }
        }
        self.next += 1;
        let id = InstructionId::new(self.next);
        if let Some(reference) = reference.as_ref() {
            self.by_reference.insert(reference.as_str().to_string(), id);
        }
        self.instructions.insert(
            id,
            Instruction {
                id,
                party,
                account,
                amount,
                reference,
                state: InstructionState::Pending,
            },
        );
        Ok(id)
    }

    fn close(&mut self, id: InstructionId, state: InstructionState) -> Result<(), LedgerError> {
        let instruction = self
            .instructions
            .get_mut(&id)
            .ok_or_else(|| LedgerError::missing(InstructionId::WHAT, id))?;
        if !instruction.state.is_open() {
            return Err(LedgerError::conflict(format!(
                "instruction {id} is already {}",
                instruction.state.label()
            )));
        }
        instruction.state = state;
        Ok(())
    }

    /// Mark an instruction settled.
    pub fn settle(&mut self, id: InstructionId) -> Result<(), LedgerError> {
        self.close(id, InstructionState::Settled)
    }

    /// Abandon an instruction.
    pub fn cancel(&mut self, id: InstructionId) -> Result<(), LedgerError> {
        self.close(id, InstructionState::Cancelled)
    }

    /// How many instructions the book has ever recorded.
    pub fn len(&self) -> usize {
        self.instructions.len()
    }

    /// Whether the book has recorded no instructions.
    pub fn is_empty(&self) -> bool {
        self.instructions.is_empty()
    }

    /// Look an instruction up.
    pub fn get(&self, id: InstructionId) -> Option<&Instruction> {
        self.instructions.get(&id)
    }

    /// Look an instruction up, failing if it is absent.
    pub fn require(&self, id: InstructionId) -> Result<&Instruction, LedgerError> {
        self.instructions
            .get(&id)
            .ok_or_else(|| LedgerError::missing(InstructionId::WHAT, id))
    }

    /// Find the instruction recorded under a reference.
    pub fn by_reference(&self, reference: &Reference) -> Option<&Instruction> {
        self.by_reference
            .get(reference.as_str())
            .and_then(|id| self.instructions.get(id))
    }

    /// Every instruction, oldest first.
    pub fn instructions(&self) -> Vec<&Instruction> {
        self.instructions.values().collect()
    }

    /// Every instruction still outstanding, oldest first.
    pub fn pending(&self) -> Vec<&Instruction> {
        self.instructions
            .values()
            .filter(|instruction| instruction.state.is_open())
            .collect()
    }

    /// Every outstanding instruction with one party, oldest first.
    pub fn pending_for(&self, party: PartyId) -> Vec<&Instruction> {
        self.instructions
            .values()
            .filter(|instruction| instruction.state.is_open() && instruction.party == party)
            .collect()
    }

    /// Every party with something outstanding, in order and without repeats.
    pub fn open_parties(&self) -> Vec<PartyId> {
        let mut parties: Vec<PartyId> = self
            .instructions
            .values()
            .filter(|instruction| instruction.state.is_open())
            .map(|instruction| instruction.party)
            .collect();
        parties.sort();
        parties.dedup();
        parties
    }

    /// What one party owes us, less what we owe them, on open instructions.
    pub fn exposure(&self, party: PartyId, currency: Currency) -> Result<Money, LedgerError> {
        let mut running = Money::zero(currency);
        for instruction in self.pending_for(party) {
            if instruction.amount.currency() != currency {
                continue;
            }
            running = running.checked_add(&instruction.amount)?;
        }
        Ok(running)
    }

    /// A fingerprint of the whole book, oldest instruction first.
    pub fn digest(&self) -> Digest {
        let mut hasher = Hasher::new();
        for instruction in self.instructions.values() {
            hasher.write_digest(instruction.canon().digest());
        }
        hasher.finish()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn usd(minor: i128) -> Money {
        Money::new(minor, Currency::USD)
    }

    fn party(value: u64) -> PartyId {
        PartyId::new(value)
    }

    fn account() -> AccountId {
        AccountId::new(1)
    }

    fn book() -> InstructionBook {
        let mut book = InstructionBook::new();
        book.submit(party(1), account(), usd(1_000), None).unwrap();
        book.submit(party(1), account(), usd(-400), None).unwrap();
        book.submit(party(2), account(), usd(250), None).unwrap();
        book
    }

    #[test]
    fn a_new_book_is_empty() {
        let book = InstructionBook::new();
        assert!(book.is_empty());
        assert_eq!(book.len(), 0);
        assert!(book.open_parties().is_empty());
    }

    #[test]
    fn submitting_records_a_pending_instruction() {
        let mut book = InstructionBook::new();
        let id = book.submit(party(1), account(), usd(1_000), None).unwrap();
        let instruction = book.require(id).unwrap();
        assert_eq!(instruction.party(), party(1));
        assert_eq!(instruction.account(), account());
        assert_eq!(instruction.amount(), usd(1_000));
        assert_eq!(instruction.state(), InstructionState::Pending);
    }

    #[test]
    fn a_positive_instruction_is_receivable() {
        let book = book();
        let instruction = book.require(InstructionId::new(1)).unwrap();
        assert!(instruction.is_receivable());
        assert!(!instruction.is_payable());
    }

    #[test]
    fn a_negative_instruction_is_payable() {
        let book = book();
        let instruction = book.require(InstructionId::new(2)).unwrap();
        assert!(instruction.is_payable());
        assert!(!instruction.is_receivable());
    }

    #[test]
    fn a_zero_instruction_is_refused() {
        let mut book = InstructionBook::new();
        assert!(book.submit(party(1), account(), usd(0), None).is_err());
        assert!(book.is_empty());
    }

    #[test]
    fn identifiers_are_issued_in_increasing_order() {
        let book = book();
        assert_eq!(
            book.instructions()
                .iter()
                .map(|i| i.id())
                .collect::<Vec<_>>(),
            vec![
                InstructionId::new(1),
                InstructionId::new(2),
                InstructionId::new(3)
            ]
        );
    }

    #[test]
    fn a_reference_is_recorded_and_findable() {
        let mut book = InstructionBook::new();
        let reference = Reference::new("wire/1").unwrap();
        let id = book
            .submit(party(1), account(), usd(100), Some(reference.clone()))
            .unwrap();
        assert_eq!(book.by_reference(&reference).unwrap().id(), id);
    }

    #[test]
    fn a_repeated_reference_is_refused() {
        let mut book = InstructionBook::new();
        let reference = Reference::new("wire/1").unwrap();
        book.submit(party(1), account(), usd(100), Some(reference.clone()))
            .unwrap();
        assert!(book
            .submit(party(1), account(), usd(200), Some(reference))
            .is_err());
        assert_eq!(book.len(), 1);
    }

    #[test]
    fn settling_closes_an_instruction() {
        let mut book = book();
        book.settle(InstructionId::new(1)).unwrap();
        assert_eq!(
            book.require(InstructionId::new(1)).unwrap().state(),
            InstructionState::Settled
        );
    }

    #[test]
    fn cancelling_closes_an_instruction() {
        let mut book = book();
        book.cancel(InstructionId::new(1)).unwrap();
        assert_eq!(
            book.require(InstructionId::new(1)).unwrap().state(),
            InstructionState::Cancelled
        );
    }

    #[test]
    fn a_closed_instruction_cannot_be_closed_again() {
        let mut book = book();
        book.settle(InstructionId::new(1)).unwrap();
        assert!(book.settle(InstructionId::new(1)).is_err());
        assert!(book.cancel(InstructionId::new(1)).is_err());
    }

    #[test]
    fn a_cancelled_instruction_cannot_be_settled() {
        let mut book = book();
        book.cancel(InstructionId::new(1)).unwrap();
        let error = book.settle(InstructionId::new(1)).unwrap_err();
        assert_eq!(error.kind(), tallyard_core::ErrorKind::Conflict);
    }

    #[test]
    fn an_unknown_instruction_is_not_found() {
        let mut book = book();
        assert!(book.get(InstructionId::new(99)).is_none());
        assert!(book.require(InstructionId::new(99)).is_err());
        assert!(book.settle(InstructionId::new(99)).is_err());
    }

    #[test]
    fn closed_instructions_drop_out_of_the_pending_list() {
        let mut book = book();
        assert_eq!(book.pending().len(), 3);
        book.settle(InstructionId::new(1)).unwrap();
        assert_eq!(book.pending().len(), 2);
        assert_eq!(book.instructions().len(), 3);
    }

    #[test]
    fn pending_instructions_are_listed_per_party() {
        let book = book();
        assert_eq!(book.pending_for(party(1)).len(), 2);
        assert_eq!(book.pending_for(party(2)).len(), 1);
        assert!(book.pending_for(party(3)).is_empty());
    }

    #[test]
    fn open_parties_are_listed_once_each() {
        let book = book();
        assert_eq!(book.open_parties(), vec![party(1), party(2)]);
    }

    #[test]
    fn a_party_with_everything_closed_drops_out() {
        let mut book = book();
        book.settle(InstructionId::new(3)).unwrap();
        assert_eq!(book.open_parties(), vec![party(1)]);
    }

    #[test]
    fn exposure_nets_both_directions() {
        let book = book();
        assert_eq!(book.exposure(party(1), Currency::USD).unwrap(), usd(600));
        assert_eq!(book.exposure(party(2), Currency::USD).unwrap(), usd(250));
    }

    #[test]
    fn exposure_ignores_closed_instructions() {
        let mut book = book();
        book.cancel(InstructionId::new(2)).unwrap();
        assert_eq!(book.exposure(party(1), Currency::USD).unwrap(), usd(1_000));
    }

    #[test]
    fn exposure_to_an_unknown_party_is_zero() {
        assert!(book().exposure(party(9), Currency::USD).unwrap().is_zero());
    }

    #[test]
    fn exposure_is_kept_per_currency() {
        let mut book = InstructionBook::new();
        book.submit(party(1), account(), usd(1_000), None).unwrap();
        book.submit(party(1), account(), Money::new(500, Currency::EUR), None)
            .unwrap();
        assert_eq!(book.exposure(party(1), Currency::USD).unwrap(), usd(1_000));
        assert_eq!(
            book.exposure(party(1), Currency::EUR).unwrap(),
            Money::new(500, Currency::EUR)
        );
    }

    #[test]
    fn states_have_distinct_labels() {
        assert_eq!(InstructionState::all().len(), 3);
        assert!(InstructionState::Pending.is_open());
        assert!(!InstructionState::Settled.is_open());
        assert!(!InstructionState::Cancelled.is_open());
    }

    #[test]
    fn the_digest_is_reproducible() {
        assert_eq!(book().digest(), book().digest());
    }

    #[test]
    fn the_digest_notices_a_settlement() {
        let mut book = book();
        let before = book.digest();
        book.settle(InstructionId::new(1)).unwrap();
        assert_ne!(before, book.digest());
    }

    #[test]
    fn an_instruction_canon_names_its_fields() {
        let record = book().require(InstructionId::new(2)).unwrap().canon();
        assert_eq!(record.tag(), "instruction");
        assert_eq!(record.get("amount"), Some("-400"));
        assert_eq!(record.get("state"), Some("pending"));
    }
}
