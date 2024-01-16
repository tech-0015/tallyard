//! Account classification and the two sides of every posting.
//!
//! The only piece of accounting theory the ledger hard-codes lives here: which
//! side increases an account of a given class. Everything downstream —
//! balances, trial balances, period close — reads the answer from these two
//! enums rather than repeating the rule.

use core::fmt;

use crate::fault::LedgerError;

/// Which side of the ledger a posting lands on.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum Side {
    Debit,
    Credit,
}

impl Side {
    /// The other side.
    pub fn opposite(&self) -> Side {
        match self {
            Side::Debit => Side::Credit,
            Side::Credit => Side::Debit,
        }
    }

    /// The wire-stable name of this side.
    pub fn label(&self) -> &'static str {
        match self {
            Side::Debit => "debit",
            Side::Credit => "credit",
        }
    }

    /// A single-character form, for compact reports.
    pub fn glyph(&self) -> char {
        match self {
            Side::Debit => 'D',
            Side::Credit => 'C',
        }
    }

    /// Read a side back from its label.
    pub fn parse(text: &str) -> Result<Side, LedgerError> {
        match text {
            "debit" => Ok(Side::Debit),
            "credit" => Ok(Side::Credit),
            other => Err(LedgerError::invalid(format!("unknown side {other:?}"))),
        }
    }

    /// Both sides, debits first.
    pub fn all() -> &'static [Side] {
        &[Side::Debit, Side::Credit]
    }
}

impl fmt::Display for Side {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter.write_str(self.label())
    }
}

/// The five classical account classes.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum AccountKind {
    Asset,
    Liability,
    Equity,
    Revenue,
    Expense,
}

impl AccountKind {
    /// The side that increases an account of this class.
    pub fn normal_side(&self) -> Side {
        match self {
            AccountKind::Asset | AccountKind::Expense => Side::Debit,
            AccountKind::Liability | AccountKind::Equity | AccountKind::Revenue => Side::Credit,
        }
    }

    /// The wire-stable name of this class.
    pub fn label(&self) -> &'static str {
        match self {
            AccountKind::Asset => "asset",
            AccountKind::Liability => "liability",
            AccountKind::Equity => "equity",
            AccountKind::Revenue => "revenue",
            AccountKind::Expense => "expense",
        }
    }

    /// Read a class back from its label.
    pub fn parse(text: &str) -> Result<AccountKind, LedgerError> {
        for kind in AccountKind::all() {
            if kind.label() == text {
                return Ok(*kind);
            }
        }
        Err(LedgerError::invalid(format!(
            "unknown account kind {text:?}"
        )))
    }

    /// Whether balances of this class carry across a period boundary.
    ///
    /// Balance-sheet accounts do; income-statement accounts are swept into
    /// retained earnings at close and start the next period at zero.
    pub fn is_permanent(&self) -> bool {
        matches!(
            self,
            AccountKind::Asset | AccountKind::Liability | AccountKind::Equity
        )
    }

    /// The complement of [`AccountKind::is_permanent`].
    pub fn is_temporary(&self) -> bool {
        !self.is_permanent()
    }

    /// How a posting on `side` moves the natural balance of this class.
    ///
    /// Returns `1` when the posting increases the balance and `-1` when it
    /// reduces it, so a caller can multiply rather than branch.
    pub fn direction(&self, side: Side) -> i128 {
        if side == self.normal_side() {
            1
        } else {
            -1
        }
    }

    /// Every class, in declaration order.
    pub fn all() -> &'static [AccountKind] {
        &[
            AccountKind::Asset,
            AccountKind::Liability,
            AccountKind::Equity,
            AccountKind::Revenue,
            AccountKind::Expense,
        ]
    }
}

impl fmt::Display for AccountKind {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter.write_str(self.label())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn debit_and_credit_are_each_others_opposite() {
        assert_eq!(Side::Debit.opposite(), Side::Credit);
        assert_eq!(Side::Credit.opposite(), Side::Debit);
    }

    #[test]
    fn taking_the_opposite_twice_returns_the_original() {
        for side in Side::all() {
            assert_eq!(side.opposite().opposite(), *side);
        }
    }

    #[test]
    fn side_labels_round_trip() {
        for side in Side::all() {
            assert_eq!(Side::parse(side.label()).unwrap(), *side);
        }
    }

    #[test]
    fn an_unknown_side_label_is_refused() {
        assert!(Side::parse("sideways").is_err());
    }

    #[test]
    fn side_glyphs_are_distinct() {
        assert_eq!(Side::Debit.glyph(), 'D');
        assert_eq!(Side::Credit.glyph(), 'C');
    }

    #[test]
    fn side_display_is_its_label() {
        assert_eq!(Side::Credit.to_string(), "credit");
    }

    #[test]
    fn assets_and_expenses_increase_on_the_debit_side() {
        assert_eq!(AccountKind::Asset.normal_side(), Side::Debit);
        assert_eq!(AccountKind::Expense.normal_side(), Side::Debit);
    }

    #[test]
    fn liabilities_equity_and_revenue_increase_on_the_credit_side() {
        assert_eq!(AccountKind::Liability.normal_side(), Side::Credit);
        assert_eq!(AccountKind::Equity.normal_side(), Side::Credit);
        assert_eq!(AccountKind::Revenue.normal_side(), Side::Credit);
    }

    #[test]
    fn account_kind_labels_round_trip() {
        for kind in AccountKind::all() {
            assert_eq!(AccountKind::parse(kind.label()).unwrap(), *kind);
        }
    }

    #[test]
    fn an_unknown_account_kind_label_is_refused() {
        assert!(AccountKind::parse("goodwill").is_err());
    }

    #[test]
    fn every_account_kind_has_a_distinct_label() {
        let mut labels = AccountKind::all()
            .iter()
            .map(|kind| kind.label())
            .collect::<Vec<_>>();
        let count = labels.len();
        labels.sort_unstable();
        labels.dedup();
        assert_eq!(labels.len(), count);
    }

    #[test]
    fn balance_sheet_classes_are_permanent() {
        assert!(AccountKind::Asset.is_permanent());
        assert!(AccountKind::Liability.is_permanent());
        assert!(AccountKind::Equity.is_permanent());
    }

    #[test]
    fn income_statement_classes_are_temporary() {
        assert!(AccountKind::Revenue.is_temporary());
        assert!(AccountKind::Expense.is_temporary());
    }

    #[test]
    fn permanence_and_temporariness_partition_the_classes() {
        for kind in AccountKind::all() {
            assert_ne!(kind.is_permanent(), kind.is_temporary(), "{kind}");
        }
    }

    #[test]
    fn the_normal_side_increases_the_balance() {
        for kind in AccountKind::all() {
            assert_eq!(kind.direction(kind.normal_side()), 1);
        }
    }

    #[test]
    fn the_opposite_side_reduces_the_balance() {
        for kind in AccountKind::all() {
            assert_eq!(kind.direction(kind.normal_side().opposite()), -1);
        }
    }

    #[test]
    fn a_debit_to_an_asset_and_a_credit_to_a_liability_both_increase() {
        assert_eq!(AccountKind::Asset.direction(Side::Debit), 1);
        assert_eq!(AccountKind::Liability.direction(Side::Credit), 1);
    }

    #[test]
    fn a_credit_to_an_asset_reduces_it() {
        assert_eq!(AccountKind::Asset.direction(Side::Credit), -1);
    }

    #[test]
    fn account_kind_display_is_its_label() {
        assert_eq!(AccountKind::Revenue.to_string(), "revenue");
    }

    #[test]
    fn there_are_five_account_kinds_and_two_sides() {
        assert_eq!(AccountKind::all().len(), 5);
        assert_eq!(Side::all().len(), 2);
    }
}
