//! A single line of a journal entry.
//!
//! A posting carries a magnitude and a side, never a signed amount. That looks
//! like a redundant encoding — a credit of five is a debit of minus five — but
//! it is the encoding accountants read, and keeping it means the ledger never
//! has to guess whether a negative debit was meant as a credit or as a
//! correction to an earlier debit.

use tallyard_core::canon::Canon;
use tallyard_core::{AccountId, Digest, LedgerError, Money, Side};

/// The longest memo a posting may carry.
pub const MAX_MEMO: usize = 120;

/// One line of an entry: an account, a side, and how much.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Posting {
    account: AccountId,
    side: Side,
    amount: Money,
    memo: String,
}

impl Posting {
    /// Build a posting.
    ///
    /// The amount must be strictly positive. A zero posting says nothing and
    /// a negative one says something the side already said, so both are
    /// refused rather than normalised.
    pub fn new(
        account: AccountId,
        side: Side,
        amount: Money,
        memo: &str,
    ) -> Result<Posting, LedgerError> {
        if !amount.is_positive() {
            return Err(LedgerError::invalid(format!(
                "posting amount {amount} is not positive"
            )));
        }
        if memo.len() > MAX_MEMO {
            return Err(LedgerError::invalid(format!(
                "posting memo of {} characters exceeds {MAX_MEMO}",
                memo.len()
            )));
        }
        Ok(Posting {
            account,
            side,
            amount,
            memo: memo.to_string(),
        })
    }

    /// Build a debit.
    pub fn debit(account: AccountId, amount: Money, memo: &str) -> Result<Posting, LedgerError> {
        Posting::new(account, Side::Debit, amount, memo)
    }

    /// Build a credit.
    pub fn credit(account: AccountId, amount: Money, memo: &str) -> Result<Posting, LedgerError> {
        Posting::new(account, Side::Credit, amount, memo)
    }

    /// The account this line touches.
    pub fn account(&self) -> AccountId {
        self.account
    }

    /// Which side the line lands on.
    pub fn side(&self) -> Side {
        self.side
    }

    /// The magnitude, always positive.
    pub fn amount(&self) -> Money {
        self.amount
    }

    /// The line's memo.
    pub fn memo(&self) -> &str {
        &self.memo
    }

    /// The amount with debits counted positive and credits negative.
    ///
    /// This is the convention every balancing check in the workspace uses: an
    /// entry balances when its signed amounts sum to zero in each currency.
    pub fn signed(&self) -> Money {
        match self.side {
            Side::Debit => self.amount,
            Side::Credit => Money::new(-self.amount.minor(), self.amount.currency()),
        }
    }

    /// The same line on the other side.
    pub fn mirrored(&self) -> Posting {
        Posting {
            account: self.account,
            side: self.side.opposite(),
            amount: self.amount,
            memo: self.memo.clone(),
        }
    }

    /// The same line against a different account.
    pub fn against(&self, account: AccountId) -> Posting {
        Posting {
            account,
            side: self.side,
            amount: self.amount,
            memo: self.memo.clone(),
        }
    }

    /// The canonical form of this line.
    pub fn canon(&self) -> Canon {
        let mut record = Canon::new("posting");
        record
            .text("account", &self.account.to_string())
            .text("side", self.side.label())
            .text("currency", self.amount.currency().code())
            .int("minor", self.amount.minor())
            .text("memo", &self.memo);
        record
    }

    /// The fingerprint of this line.
    pub fn digest(&self) -> Digest {
        self.canon().digest()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use tallyard_core::Currency;

    fn usd(minor: i128) -> Money {
        Money::new(minor, Currency::USD)
    }

    fn account(value: u64) -> AccountId {
        AccountId::new(value)
    }

    #[test]
    fn a_posting_keeps_its_parts() {
        let posting = Posting::debit(account(1), usd(500), "rent").unwrap();
        assert_eq!(posting.account(), account(1));
        assert_eq!(posting.side(), Side::Debit);
        assert_eq!(posting.amount(), usd(500));
        assert_eq!(posting.memo(), "rent");
    }

    #[test]
    fn a_credit_builds_on_the_credit_side() {
        let posting = Posting::credit(account(2), usd(500), "").unwrap();
        assert_eq!(posting.side(), Side::Credit);
    }

    #[test]
    fn a_zero_amount_is_refused() {
        assert!(Posting::debit(account(1), usd(0), "").is_err());
    }

    #[test]
    fn a_negative_amount_is_refused() {
        assert!(Posting::debit(account(1), usd(-1), "").is_err());
        assert!(Posting::credit(account(1), usd(-1), "").is_err());
    }

    #[test]
    fn an_over_long_memo_is_refused() {
        let long = "m".repeat(MAX_MEMO + 1);
        assert!(Posting::debit(account(1), usd(1), &long).is_err());
        assert!(Posting::debit(account(1), usd(1), &long[..MAX_MEMO]).is_ok());
    }

    #[test]
    fn an_empty_memo_is_allowed() {
        assert!(Posting::debit(account(1), usd(1), "").is_ok());
    }

    #[test]
    fn a_debit_signs_positive() {
        let posting = Posting::debit(account(1), usd(500), "").unwrap();
        assert_eq!(posting.signed(), usd(500));
    }

    #[test]
    fn a_credit_signs_negative() {
        let posting = Posting::credit(account(1), usd(500), "").unwrap();
        assert_eq!(posting.signed(), usd(-500));
    }

    #[test]
    fn the_signed_amount_keeps_the_currency() {
        let posting = Posting::credit(account(1), Money::new(7, Currency::JPY), "").unwrap();
        assert_eq!(posting.signed().currency(), Currency::JPY);
    }

    #[test]
    fn mirroring_flips_the_side_and_keeps_everything_else() {
        let posting = Posting::debit(account(3), usd(250), "fee").unwrap();
        let mirrored = posting.mirrored();
        assert_eq!(mirrored.side(), Side::Credit);
        assert_eq!(mirrored.account(), posting.account());
        assert_eq!(mirrored.amount(), posting.amount());
        assert_eq!(mirrored.memo(), posting.memo());
    }

    #[test]
    fn mirroring_twice_returns_the_original() {
        let posting = Posting::debit(account(3), usd(250), "fee").unwrap();
        assert_eq!(posting.mirrored().mirrored(), posting);
    }

    #[test]
    fn mirroring_negates_the_signed_amount() {
        let posting = Posting::debit(account(3), usd(250), "").unwrap();
        assert_eq!(posting.mirrored().signed(), usd(-250));
    }

    #[test]
    fn redirecting_changes_only_the_account() {
        let posting = Posting::debit(account(3), usd(250), "fee").unwrap();
        let moved = posting.against(account(9));
        assert_eq!(moved.account(), account(9));
        assert_eq!(moved.side(), posting.side());
        assert_eq!(moved.amount(), posting.amount());
    }

    #[test]
    fn a_canon_names_every_field() {
        let posting = Posting::credit(account(4), usd(125), "note").unwrap();
        let record = posting.canon();
        assert_eq!(record.tag(), "posting");
        assert_eq!(record.get("account"), Some("acct:00000004"));
        assert_eq!(record.get("side"), Some("credit"));
        assert_eq!(record.get("currency"), Some("USD"));
        assert_eq!(record.get("minor"), Some("125"));
        assert_eq!(record.get("memo"), Some("note"));
    }

    #[test]
    fn the_digest_is_reproducible() {
        let left = Posting::debit(account(1), usd(500), "rent").unwrap();
        let right = Posting::debit(account(1), usd(500), "rent").unwrap();
        assert_eq!(left.digest(), right.digest());
    }

    #[test]
    fn the_digest_separates_the_two_sides() {
        let debit = Posting::debit(account(1), usd(500), "").unwrap();
        assert_ne!(debit.digest(), debit.mirrored().digest());
    }

    #[test]
    fn the_digest_separates_two_accounts() {
        let posting = Posting::debit(account(1), usd(500), "").unwrap();
        assert_ne!(posting.digest(), posting.against(account(2)).digest());
    }

    #[test]
    fn the_digest_separates_two_currencies() {
        let dollars = Posting::debit(account(1), usd(500), "").unwrap();
        let yen = Posting::debit(account(1), Money::new(500, Currency::JPY), "").unwrap();
        assert_ne!(dollars.digest(), yen.digest());
    }

    #[test]
    fn the_digest_notices_the_memo() {
        let plain = Posting::debit(account(1), usd(500), "").unwrap();
        let noted = Posting::debit(account(1), usd(500), "note").unwrap();
        assert_ne!(plain.digest(), noted.digest());
    }
}
