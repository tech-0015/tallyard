//! The shapes a generated book is described in.
//!
//! These are plain borrowed-string records rather than the real [`Chart`] and
//! [`RuleBook`] types, because the corpus has to compile without pulling the
//! whole workspace in and because a specification that cannot be malformed is
//! not much of a test fixture. Turning one into real objects is what
//! [`crate::load`] does, and that is where the validation happens.
//!
//! [`Chart`]: tallyard_chart::Chart
//! [`RuleBook`]: tallyard_chart::RuleBook

/// One account in a generated book.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct AccountSpec {
    pub code: &'static str,
    pub name: &'static str,
    pub kind: &'static str,
    pub currency: &'static str,
}

/// One posting rule in a generated book.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct RuleSpec {
    pub name: &'static str,
    pub debit: &'static str,
    pub credit: &'static str,
    pub memo: &'static str,
}

/// A whole generated book.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct BookSpec {
    pub name: &'static str,
    pub currency: &'static str,
    pub exponent: u8,
    pub accounts: &'static [AccountSpec],
    pub rules: &'static [RuleSpec],
}

impl BookSpec {
    /// How many accounts the book describes.
    pub fn account_count(&self) -> usize {
        self.accounts.len()
    }

    /// How many rules the book describes.
    pub fn rule_count(&self) -> usize {
        self.rules.len()
    }

    /// The accounts that no other account sits under.
    pub fn roots(&self) -> Vec<&'static AccountSpec> {
        self.accounts
            .iter()
            .filter(|account| !account.code.contains('.'))
            .collect()
    }

    /// The accounts that nothing sits under.
    pub fn leaves(&self) -> Vec<&'static AccountSpec> {
        self.accounts
            .iter()
            .filter(|account| {
                let prefix = format!("{}.", account.code);
                !self
                    .accounts
                    .iter()
                    .any(|other| other.code.starts_with(&prefix))
            })
            .collect()
    }
}
