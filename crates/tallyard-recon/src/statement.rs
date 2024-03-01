//! External statements.
//!
//! A statement is what somebody else says happened to an account — a bank, a
//! processor, a counterparty. It is not evidence about the ledger; it is a
//! second opinion, and the whole point of reconciliation is that the two can
//! disagree.
//!
//! Line amounts are signed from the account's point of view: positive when
//! money arrived, negative when it left. That matches how a posting signs on
//! the same account, so the comparison is a subtraction rather than a case
//! analysis.

use tallyard_core::canon::Canon;
use tallyard_core::{
    AccountId, Currency, Digest, Hasher, LedgerError, Money, Reference, StatementId,
};

/// The longest description a statement line may carry.
pub const MAX_DESCRIPTION: usize = 140;

/// One line of an external statement.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct StatementLine {
    id: StatementId,
    amount: Money,
    description: String,
    reference: Option<Reference>,
}

impl StatementLine {
    /// The line's identifier within its statement.
    pub fn id(&self) -> StatementId {
        self.id
    }

    /// The signed amount, positive when money arrived.
    pub fn amount(&self) -> Money {
        self.amount
    }

    /// The description the source supplied.
    pub fn description(&self) -> &str {
        &self.description
    }

    /// The reference the source supplied, if any.
    pub fn reference(&self) -> Option<&Reference> {
        self.reference.as_ref()
    }

    /// Whether money arrived on this line.
    pub fn is_credit_to_us(&self) -> bool {
        self.amount.is_positive()
    }

    /// The canonical form of this line.
    pub fn canon(&self) -> Canon {
        let mut record = Canon::new("statement_line");
        record
            .text("id", &self.id.to_string())
            .int("amount", self.amount.minor())
            .text("description", &self.description)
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

/// A run of statement lines for one account in one currency.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Statement {
    account: AccountId,
    currency: Currency,
    lines: Vec<StatementLine>,
}

impl Statement {
    /// An empty statement for one account.
    pub fn new(account: AccountId, currency: Currency) -> Statement {
        Statement {
            account,
            currency,
            lines: Vec::new(),
        }
    }

    /// Append a line.
    ///
    /// A zero line is refused. Statements do carry them in practice, but a
    /// line that moves nothing matches everything and nothing, and letting one
    /// in makes the match ambiguous for no benefit.
    pub fn add(
        &mut self,
        amount: Money,
        description: &str,
        reference: Option<Reference>,
    ) -> Result<StatementId, LedgerError> {
        if amount.currency() != self.currency {
            return Err(LedgerError::CurrencyMismatch {
                left: self.currency,
                right: amount.currency(),
            });
        }
        if amount.is_zero() {
            return Err(LedgerError::invalid("statement line moves nothing"));
        }
        if description.len() > MAX_DESCRIPTION {
            return Err(LedgerError::invalid(format!(
                "description of {} characters exceeds {MAX_DESCRIPTION}",
                description.len()
            )));
        }
        if let Some(reference) = reference.as_ref() {
            if self
                .lines
                .iter()
                .any(|line| line.reference.as_ref() == Some(reference))
            {
                return Err(LedgerError::duplicate("statement reference", reference));
            }
        }
        let id = StatementId::new(self.lines.len() as u64 + 1);
        self.lines.push(StatementLine {
            id,
            amount,
            description: description.to_string(),
            reference,
        });
        Ok(id)
    }

    /// The account this statement covers.
    pub fn account(&self) -> AccountId {
        self.account
    }

    /// The currency every line is in.
    pub fn currency(&self) -> Currency {
        self.currency
    }

    /// Every line, in the order it arrived.
    pub fn lines(&self) -> &[StatementLine] {
        &self.lines
    }

    /// How many lines there are.
    pub fn len(&self) -> usize {
        self.lines.len()
    }

    /// Whether there are no lines.
    pub fn is_empty(&self) -> bool {
        self.lines.is_empty()
    }

    /// One line, by identifier.
    pub fn line(&self, id: StatementId) -> Option<&StatementLine> {
        self.lines.iter().find(|line| line.id == id)
    }

    /// The signed total of every line.
    pub fn total(&self) -> Result<Money, LedgerError> {
        let mut running = Money::zero(self.currency);
        for line in &self.lines {
            running = running.checked_add(&line.amount)?;
        }
        Ok(running)
    }

    /// A fingerprint of the whole statement, in line order.
    pub fn digest(&self) -> Digest {
        let mut hasher = Hasher::new();
        hasher.write_str(self.currency.code());
        hasher.write_u64(self.account.value());
        for line in &self.lines {
            hasher.write_digest(line.canon().digest());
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

    fn account() -> AccountId {
        AccountId::new(1)
    }

    fn statement() -> Statement {
        let mut statement = Statement::new(account(), Currency::USD);
        statement.add(usd(1_000), "deposit", None).unwrap();
        statement.add(usd(-250), "fee", None).unwrap();
        statement
    }

    #[test]
    fn a_new_statement_is_empty() {
        let statement = Statement::new(account(), Currency::USD);
        assert!(statement.is_empty());
        assert_eq!(statement.len(), 0);
        assert_eq!(statement.account(), account());
        assert_eq!(statement.currency(), Currency::USD);
        assert!(statement.total().unwrap().is_zero());
    }

    #[test]
    fn lines_are_numbered_from_one_in_arrival_order() {
        let statement = statement();
        assert_eq!(statement.lines()[0].id(), StatementId::new(1));
        assert_eq!(statement.lines()[1].id(), StatementId::new(2));
    }

    #[test]
    fn a_line_keeps_its_parts() {
        let statement = statement();
        let line = statement.line(StatementId::new(1)).unwrap();
        assert_eq!(line.amount(), usd(1_000));
        assert_eq!(line.description(), "deposit");
        assert!(line.reference().is_none());
        assert!(line.is_credit_to_us());
    }

    #[test]
    fn a_negative_line_is_money_leaving() {
        let statement = statement();
        assert!(!statement
            .line(StatementId::new(2))
            .unwrap()
            .is_credit_to_us());
    }

    #[test]
    fn the_total_nets_both_directions() {
        assert_eq!(statement().total().unwrap(), usd(750));
    }

    #[test]
    fn a_zero_line_is_refused() {
        let mut statement = Statement::new(account(), Currency::USD);
        assert!(statement.add(usd(0), "nothing", None).is_err());
        assert!(statement.is_empty());
    }

    #[test]
    fn a_line_in_the_wrong_currency_is_refused() {
        let mut statement = Statement::new(account(), Currency::USD);
        let error = statement
            .add(Money::new(10, Currency::EUR), "euros", None)
            .unwrap_err();
        assert_eq!(error.kind(), tallyard_core::ErrorKind::CurrencyMismatch);
    }

    #[test]
    fn an_over_long_description_is_refused() {
        let mut statement = Statement::new(account(), Currency::USD);
        let long = "d".repeat(MAX_DESCRIPTION + 1);
        assert!(statement.add(usd(1), &long, None).is_err());
        assert!(statement
            .add(usd(1), &long[..MAX_DESCRIPTION], None)
            .is_ok());
    }

    #[test]
    fn a_reference_is_kept_on_the_line() {
        let mut statement = Statement::new(account(), Currency::USD);
        let reference = Reference::new("bank/1").unwrap();
        let id = statement
            .add(usd(100), "deposit", Some(reference.clone()))
            .unwrap();
        assert_eq!(statement.line(id).unwrap().reference(), Some(&reference));
    }

    #[test]
    fn a_repeated_reference_within_a_statement_is_refused() {
        let mut statement = Statement::new(account(), Currency::USD);
        let reference = Reference::new("bank/1").unwrap();
        statement
            .add(usd(100), "deposit", Some(reference.clone()))
            .unwrap();
        let error = statement
            .add(usd(200), "again", Some(reference))
            .unwrap_err();
        assert_eq!(error.kind(), tallyard_core::ErrorKind::Duplicate);
        assert_eq!(statement.len(), 1);
    }

    #[test]
    fn lines_without_references_never_collide() {
        let mut statement = Statement::new(account(), Currency::USD);
        statement.add(usd(100), "one", None).unwrap();
        statement.add(usd(100), "two", None).unwrap();
        assert_eq!(statement.len(), 2);
    }

    #[test]
    fn an_unknown_line_is_not_found() {
        assert!(statement().line(StatementId::new(9)).is_none());
    }

    #[test]
    fn the_digest_is_reproducible() {
        assert_eq!(statement().digest(), statement().digest());
    }

    #[test]
    fn the_digest_notices_the_line_order() {
        let mut backward = Statement::new(account(), Currency::USD);
        backward.add(usd(-250), "fee", None).unwrap();
        backward.add(usd(1_000), "deposit", None).unwrap();
        assert_ne!(statement().digest(), backward.digest());
    }

    #[test]
    fn the_digest_notices_the_account() {
        let mut other = Statement::new(AccountId::new(2), Currency::USD);
        other.add(usd(1_000), "deposit", None).unwrap();
        other.add(usd(-250), "fee", None).unwrap();
        assert_ne!(statement().digest(), other.digest());
    }

    #[test]
    fn a_line_canon_names_its_fields() {
        let record = statement().line(StatementId::new(2)).unwrap().canon();
        assert_eq!(record.tag(), "statement_line");
        assert_eq!(record.get("amount"), Some("-250"));
        assert_eq!(record.get("description"), Some("fee"));
    }
}
