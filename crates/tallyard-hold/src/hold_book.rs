//! Authorization holds.
//!
//! A hold reserves part of an account's balance before anyone knows what the
//! final figure will be — a card authorization, a pending withdrawal, a
//! deposit against an order. It is not a posting: nothing has moved yet, and
//! the journal stays untouched until the hold is captured and the real entry
//! is written.
//!
//! A hold is captured at most once. Capturing less than the whole amount
//! releases the difference, because an authorization that has been settled for
//! less is finished, not partially outstanding.

use std::collections::BTreeMap;

use tallyard_core::canon::Canon;
use tallyard_core::{AccountId, Digest, Hasher, HoldId, LedgerError, Money, Reference, SeqNo};

/// Where a hold stands.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum HoldState {
    /// Still reserving funds.
    Active,
    /// Settled, in whole or in part.
    Captured,
    /// Given up without being captured.
    Released,
}

impl HoldState {
    /// The wire-stable name of this state.
    pub fn label(&self) -> &'static str {
        match self {
            HoldState::Active => "active",
            HoldState::Captured => "captured",
            HoldState::Released => "released",
        }
    }

    /// Whether a hold in this state still reserves anything.
    pub fn is_open(&self) -> bool {
        matches!(self, HoldState::Active)
    }

    /// Every state, in declaration order.
    pub fn all() -> &'static [HoldState] {
        &[HoldState::Active, HoldState::Captured, HoldState::Released]
    }
}

/// One reservation against an account.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Hold {
    id: HoldId,
    account: AccountId,
    amount: Money,
    captured: Money,
    reference: Option<Reference>,
    state: HoldState,
    placed: SeqNo,
}

impl Hold {
    /// The hold's identifier.
    pub fn id(&self) -> HoldId {
        self.id
    }

    /// The account whose funds are reserved.
    pub fn account(&self) -> AccountId {
        self.account
    }

    /// How much was reserved.
    pub fn amount(&self) -> Money {
        self.amount
    }

    /// How much was ultimately captured.
    pub fn captured(&self) -> Money {
        self.captured
    }

    /// The external reference, if one was supplied.
    pub fn reference(&self) -> Option<&Reference> {
        self.reference.as_ref()
    }

    /// Where the hold stands.
    pub fn state(&self) -> HoldState {
        self.state
    }

    /// The position in the book's own ordering at which the hold was placed.
    pub fn placed(&self) -> SeqNo {
        self.placed
    }

    /// How much is still reserved: the full amount, or nothing once closed.
    pub fn reserved(&self) -> Money {
        if self.state.is_open() {
            self.amount
        } else {
            Money::zero(self.amount.currency())
        }
    }

    /// How much of the reservation was given back rather than captured.
    pub fn returned(&self) -> Result<Money, LedgerError> {
        match self.state {
            HoldState::Active => Ok(Money::zero(self.amount.currency())),
            HoldState::Released => Ok(self.amount),
            HoldState::Captured => self.amount.checked_sub(&self.captured),
        }
    }

    /// The canonical form of this hold.
    pub fn canon(&self) -> Canon {
        let mut record = Canon::new("hold");
        record
            .text("id", &self.id.to_string())
            .text("account", &self.account.to_string())
            .text("currency", self.amount.currency().code())
            .int("amount", self.amount.minor())
            .int("captured", self.captured.minor())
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

/// Every hold the ledger is tracking.
#[derive(Clone, Debug, Default)]
pub struct HoldBook {
    holds: BTreeMap<HoldId, Hold>,
    by_reference: BTreeMap<String, HoldId>,
    next: u64,
}

impl HoldBook {
    /// A book with no holds.
    pub fn new() -> HoldBook {
        HoldBook {
            holds: BTreeMap::new(),
            by_reference: BTreeMap::new(),
            next: 0,
        }
    }

    /// Place a hold.
    pub fn place(
        &mut self,
        account: AccountId,
        amount: Money,
        reference: Option<Reference>,
    ) -> Result<HoldId, LedgerError> {
        if !amount.is_positive() {
            return Err(LedgerError::invalid(format!(
                "hold amount {amount} is not positive"
            )));
        }
        if let Some(reference) = reference.as_ref() {
            if self.by_reference.contains_key(reference.as_str()) {
                return Err(LedgerError::duplicate("hold reference", reference));
            }
        }
        self.next += 1;
        let id = HoldId::new(self.next);
        if let Some(reference) = reference.as_ref() {
            self.by_reference.insert(reference.as_str().to_string(), id);
        }
        self.holds.insert(
            id,
            Hold {
                id,
                account,
                amount,
                captured: Money::zero(amount.currency()),
                reference,
                state: HoldState::Active,
                placed: SeqNo::new(self.next),
            },
        );
        Ok(id)
    }

    /// Capture a hold, in whole or in part.
    ///
    /// The captured amount must be positive and no larger than the hold. The
    /// remainder is not left outstanding — the hold closes either way.
    pub fn capture(&mut self, id: HoldId, amount: Money) -> Result<Money, LedgerError> {
        let hold = self
            .holds
            .get_mut(&id)
            .ok_or_else(|| LedgerError::missing(HoldId::WHAT, id))?;
        if !hold.state.is_open() {
            return Err(LedgerError::conflict(format!(
                "hold {id} is already {}",
                hold.state.label()
            )));
        }
        if !amount.is_positive() {
            return Err(LedgerError::invalid(format!(
                "capture amount {amount} is not positive"
            )));
        }
        hold.amount.same_currency(&amount)?;
        if amount > hold.amount {
            return Err(LedgerError::LimitExceeded {
                limit: hold.amount.minor().unsigned_abs() as u64,
            });
        }
        hold.captured = amount;
        hold.state = HoldState::Captured;
        Ok(amount)
    }

    /// Give a hold up without capturing anything.
    pub fn release(&mut self, id: HoldId) -> Result<Money, LedgerError> {
        let hold = self
            .holds
            .get_mut(&id)
            .ok_or_else(|| LedgerError::missing(HoldId::WHAT, id))?;
        if !hold.state.is_open() {
            return Err(LedgerError::conflict(format!(
                "hold {id} is already {}",
                hold.state.label()
            )));
        }
        hold.state = HoldState::Released;
        Ok(hold.amount)
    }

    /// How many holds the book has ever recorded.
    pub fn len(&self) -> usize {
        self.holds.len()
    }

    /// Whether the book has recorded no holds.
    pub fn is_empty(&self) -> bool {
        self.holds.is_empty()
    }

    /// Look a hold up.
    pub fn get(&self, id: HoldId) -> Option<&Hold> {
        self.holds.get(&id)
    }

    /// Look a hold up, failing if it is absent.
    pub fn require(&self, id: HoldId) -> Result<&Hold, LedgerError> {
        self.holds
            .get(&id)
            .ok_or_else(|| LedgerError::missing(HoldId::WHAT, id))
    }

    /// Find the hold placed under a reference.
    pub fn by_reference(&self, reference: &Reference) -> Option<&Hold> {
        self.by_reference
            .get(reference.as_str())
            .and_then(|id| self.holds.get(id))
    }

    /// Every hold, oldest first.
    pub fn holds(&self) -> Vec<&Hold> {
        self.holds.values().collect()
    }

    /// Every hold still reserving funds, oldest first.
    pub fn active(&self) -> Vec<&Hold> {
        self.holds
            .values()
            .filter(|hold| hold.state.is_open())
            .collect()
    }

    /// Every hold against one account, oldest first.
    pub fn for_account(&self, account: AccountId) -> Vec<&Hold> {
        self.holds
            .values()
            .filter(|hold| hold.account == account)
            .collect()
    }

    /// How much is currently reserved against one account.
    pub fn reserved(
        &self,
        account: AccountId,
        currency: tallyard_core::Currency,
    ) -> Result<Money, LedgerError> {
        let mut running = Money::zero(currency);
        for hold in self.holds.values() {
            if hold.account != account || !hold.state.is_open() {
                continue;
            }
            if hold.amount.currency() != currency {
                continue;
            }
            running = running.checked_add(&hold.amount)?;
        }
        Ok(running)
    }

    /// A fingerprint of the whole book, oldest hold first.
    pub fn digest(&self) -> Digest {
        let mut hasher = Hasher::new();
        for hold in self.holds.values() {
            hasher.write_digest(hold.canon().digest());
        }
        hasher.finish()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use tallyard_core::Currency;

    fn usd(minor: i128) -> Money {
        Money::new(minor, Currency::USD)
    }

    fn account() -> AccountId {
        AccountId::new(1)
    }

    fn other() -> AccountId {
        AccountId::new(2)
    }

    fn book_with_one() -> (HoldBook, HoldId) {
        let mut book = HoldBook::new();
        let id = book.place(account(), usd(5_000), None).unwrap();
        (book, id)
    }

    #[test]
    fn a_new_book_is_empty() {
        let book = HoldBook::new();
        assert!(book.is_empty());
        assert_eq!(book.len(), 0);
        assert!(book.active().is_empty());
    }

    #[test]
    fn placing_records_an_active_hold() {
        let (book, id) = book_with_one();
        let hold = book.require(id).unwrap();
        assert_eq!(hold.account(), account());
        assert_eq!(hold.amount(), usd(5_000));
        assert_eq!(hold.state(), HoldState::Active);
        assert!(hold.captured().is_zero());
        assert_eq!(hold.placed(), SeqNo::new(1));
    }

    #[test]
    fn identifiers_are_issued_in_increasing_order() {
        let mut book = HoldBook::new();
        let first = book.place(account(), usd(100), None).unwrap();
        let second = book.place(account(), usd(200), None).unwrap();
        assert!(first.value() < second.value());
    }

    #[test]
    fn a_zero_or_negative_hold_is_refused() {
        let mut book = HoldBook::new();
        assert!(book.place(account(), usd(0), None).is_err());
        assert!(book.place(account(), usd(-1), None).is_err());
        assert!(book.is_empty());
    }

    #[test]
    fn a_reference_is_recorded_and_findable() {
        let mut book = HoldBook::new();
        let reference = Reference::new("auth/1").unwrap();
        let id = book
            .place(account(), usd(100), Some(reference.clone()))
            .unwrap();
        assert_eq!(book.by_reference(&reference).unwrap().id(), id);
    }

    #[test]
    fn a_repeated_reference_is_refused() {
        let mut book = HoldBook::new();
        let reference = Reference::new("auth/1").unwrap();
        book.place(account(), usd(100), Some(reference.clone()))
            .unwrap();
        let error = book
            .place(account(), usd(200), Some(reference))
            .unwrap_err();
        assert_eq!(error.kind(), tallyard_core::ErrorKind::Duplicate);
        assert_eq!(book.len(), 1);
    }

    #[test]
    fn an_active_hold_reserves_its_full_amount() {
        let (book, id) = book_with_one();
        assert_eq!(book.require(id).unwrap().reserved(), usd(5_000));
        assert_eq!(book.reserved(account(), Currency::USD).unwrap(), usd(5_000));
    }

    #[test]
    fn reservations_add_up_across_holds() {
        let mut book = HoldBook::new();
        book.place(account(), usd(100), None).unwrap();
        book.place(account(), usd(250), None).unwrap();
        assert_eq!(book.reserved(account(), Currency::USD).unwrap(), usd(350));
    }

    #[test]
    fn reservations_are_kept_per_account() {
        let mut book = HoldBook::new();
        book.place(account(), usd(100), None).unwrap();
        book.place(other(), usd(250), None).unwrap();
        assert_eq!(book.reserved(account(), Currency::USD).unwrap(), usd(100));
        assert_eq!(book.reserved(other(), Currency::USD).unwrap(), usd(250));
    }

    #[test]
    fn reservations_are_kept_per_currency() {
        let mut book = HoldBook::new();
        book.place(account(), usd(100), None).unwrap();
        book.place(account(), Money::new(90, Currency::EUR), None)
            .unwrap();
        assert_eq!(book.reserved(account(), Currency::USD).unwrap(), usd(100));
        assert_eq!(
            book.reserved(account(), Currency::EUR).unwrap(),
            Money::new(90, Currency::EUR)
        );
    }

    #[test]
    fn capturing_in_full_closes_the_hold() {
        let (mut book, id) = book_with_one();
        assert_eq!(book.capture(id, usd(5_000)).unwrap(), usd(5_000));
        let hold = book.require(id).unwrap();
        assert_eq!(hold.state(), HoldState::Captured);
        assert_eq!(hold.captured(), usd(5_000));
        assert!(hold.returned().unwrap().is_zero());
    }

    #[test]
    fn capturing_in_part_returns_the_difference() {
        let (mut book, id) = book_with_one();
        book.capture(id, usd(3_000)).unwrap();
        let hold = book.require(id).unwrap();
        assert_eq!(hold.captured(), usd(3_000));
        assert_eq!(hold.returned().unwrap(), usd(2_000));
    }

    #[test]
    fn a_captured_hold_reserves_nothing() {
        let (mut book, id) = book_with_one();
        book.capture(id, usd(3_000)).unwrap();
        assert!(book.require(id).unwrap().reserved().is_zero());
        assert!(book.reserved(account(), Currency::USD).unwrap().is_zero());
        assert!(book.active().is_empty());
    }

    #[test]
    fn capturing_more_than_the_hold_is_refused() {
        let (mut book, id) = book_with_one();
        let error = book.capture(id, usd(5_001)).unwrap_err();
        assert_eq!(error.kind(), tallyard_core::ErrorKind::LimitExceeded);
        assert_eq!(book.require(id).unwrap().state(), HoldState::Active);
    }

    #[test]
    fn capturing_nothing_is_refused() {
        let (mut book, id) = book_with_one();
        assert!(book.capture(id, usd(0)).is_err());
        assert!(book.capture(id, usd(-1)).is_err());
    }

    #[test]
    fn capturing_in_the_wrong_currency_is_refused() {
        let (mut book, id) = book_with_one();
        assert!(book.capture(id, Money::new(10, Currency::EUR)).is_err());
    }

    #[test]
    fn capturing_twice_is_refused() {
        let (mut book, id) = book_with_one();
        book.capture(id, usd(1_000)).unwrap();
        let error = book.capture(id, usd(1_000)).unwrap_err();
        assert_eq!(error.kind(), tallyard_core::ErrorKind::Conflict);
        assert_eq!(book.require(id).unwrap().captured(), usd(1_000));
    }

    #[test]
    fn releasing_closes_the_hold_without_capturing() {
        let (mut book, id) = book_with_one();
        assert_eq!(book.release(id).unwrap(), usd(5_000));
        let hold = book.require(id).unwrap();
        assert_eq!(hold.state(), HoldState::Released);
        assert!(hold.captured().is_zero());
        assert_eq!(hold.returned().unwrap(), usd(5_000));
    }

    #[test]
    fn releasing_twice_is_refused() {
        let (mut book, id) = book_with_one();
        book.release(id).unwrap();
        assert!(book.release(id).is_err());
    }

    #[test]
    fn a_released_hold_cannot_be_captured() {
        let (mut book, id) = book_with_one();
        book.release(id).unwrap();
        assert!(book.capture(id, usd(100)).is_err());
    }

    #[test]
    fn a_captured_hold_cannot_be_released() {
        let (mut book, id) = book_with_one();
        book.capture(id, usd(100)).unwrap();
        assert!(book.release(id).is_err());
    }

    #[test]
    fn an_active_hold_has_returned_nothing_yet() {
        let (book, id) = book_with_one();
        assert!(book.require(id).unwrap().returned().unwrap().is_zero());
    }

    #[test]
    fn an_unknown_hold_is_not_found() {
        let (mut book, _) = book_with_one();
        assert!(book.get(HoldId::new(99)).is_none());
        assert!(book.require(HoldId::new(99)).is_err());
        assert!(book.capture(HoldId::new(99), usd(1)).is_err());
        assert!(book.release(HoldId::new(99)).is_err());
    }

    #[test]
    fn holds_for_an_account_come_back_oldest_first() {
        let mut book = HoldBook::new();
        book.place(account(), usd(100), None).unwrap();
        book.place(other(), usd(200), None).unwrap();
        book.place(account(), usd(300), None).unwrap();
        let amounts: Vec<Money> = book
            .for_account(account())
            .iter()
            .map(|hold| hold.amount())
            .collect();
        assert_eq!(amounts, vec![usd(100), usd(300)]);
    }

    #[test]
    fn every_hold_is_listed_whatever_its_state() {
        let (mut book, id) = book_with_one();
        book.place(account(), usd(100), None).unwrap();
        book.release(id).unwrap();
        assert_eq!(book.holds().len(), 2);
        assert_eq!(book.active().len(), 1);
    }

    #[test]
    fn states_have_distinct_labels() {
        assert_eq!(HoldState::all().len(), 3);
        assert!(HoldState::Active.is_open());
        assert!(!HoldState::Captured.is_open());
        assert!(!HoldState::Released.is_open());
    }

    #[test]
    fn the_digest_is_reproducible() {
        let (left, _) = book_with_one();
        let (right, _) = book_with_one();
        assert_eq!(left.digest(), right.digest());
    }

    #[test]
    fn the_digest_notices_a_capture() {
        let (mut book, id) = book_with_one();
        let before = book.digest();
        book.capture(id, usd(1_000)).unwrap();
        assert_ne!(before, book.digest());
    }

    #[test]
    fn a_hold_canon_names_its_fields() {
        let (book, id) = book_with_one();
        let record = book.require(id).unwrap().canon();
        assert_eq!(record.tag(), "hold");
        assert_eq!(record.get("state"), Some("active"));
        assert_eq!(record.get("amount"), Some("5000"));
    }
}
