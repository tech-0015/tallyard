//! Named posting rules.
//!
//! Most of what a ledger records is not bespoke. "A customer paid an invoice"
//! always debits the same account and credits the same one, and the only thing
//! that varies is the amount. A rule book names those pairs so callers can say
//! what happened rather than which accounts to touch, and so the mapping can
//! be checked against the chart once instead of at every call site.

use std::collections::BTreeMap;

use tallyard_core::canon::Canon;
use tallyard_core::{AccountId, Digest, Hasher, LedgerError};

use crate::chart_code::AccountCode;
use crate::chart_tree::Chart;

/// The longest a rule name may be.
pub const MAX_NAME: usize = 48;

/// A named debit-and-credit pair.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct PostingRule {
    name: String,
    debit: AccountCode,
    credit: AccountCode,
    memo: String,
}

impl PostingRule {
    /// The rule's name.
    pub fn name(&self) -> &str {
        &self.name
    }

    /// The code that gets debited.
    pub fn debit(&self) -> &AccountCode {
        &self.debit
    }

    /// The code that gets credited.
    pub fn credit(&self) -> &AccountCode {
        &self.credit
    }

    /// The memo lines posted under this rule carry by default.
    pub fn memo(&self) -> &str {
        &self.memo
    }

    /// The canonical form of this rule.
    pub fn canon(&self) -> Canon {
        let mut record = Canon::new("rule");
        record
            .text("name", &self.name)
            .text("debit", self.debit.as_str())
            .text("credit", self.credit.as_str())
            .text("memo", &self.memo);
        record
    }
}

/// The account pair a rule resolves to in a particular chart.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct ResolvedRule {
    debit: AccountId,
    credit: AccountId,
}

impl ResolvedRule {
    /// The account to debit.
    pub fn debit(&self) -> AccountId {
        self.debit
    }

    /// The account to credit.
    pub fn credit(&self) -> AccountId {
        self.credit
    }
}

/// A collection of named rules.
#[derive(Clone, Debug, Default)]
pub struct RuleBook {
    rules: BTreeMap<String, PostingRule>,
}

impl RuleBook {
    /// An empty rule book.
    pub fn new() -> RuleBook {
        RuleBook {
            rules: BTreeMap::new(),
        }
    }

    /// Define a rule.
    ///
    /// Names are one to [`MAX_NAME`] characters of lower-case ASCII letters,
    /// digits, `_` and `.`. A rule may not debit and credit the same code,
    /// because an entry that does nothing is never what the caller meant.
    pub fn define(
        &mut self,
        name: &str,
        debit: &str,
        credit: &str,
        memo: &str,
    ) -> Result<(), LedgerError> {
        check_name(name)?;
        if self.rules.contains_key(name) {
            return Err(LedgerError::duplicate("posting rule", name));
        }
        let debit = AccountCode::new(debit)?;
        let credit = AccountCode::new(credit)?;
        if debit == credit {
            return Err(LedgerError::invalid(format!(
                "rule {name:?} debits and credits {debit}"
            )));
        }
        self.rules.insert(
            name.to_string(),
            PostingRule {
                name: name.to_string(),
                debit,
                credit,
                memo: memo.to_string(),
            },
        );
        Ok(())
    }

    /// How many rules are defined.
    pub fn len(&self) -> usize {
        self.rules.len()
    }

    /// Whether no rules are defined.
    pub fn is_empty(&self) -> bool {
        self.rules.is_empty()
    }

    /// Look a rule up.
    pub fn get(&self, name: &str) -> Option<&PostingRule> {
        self.rules.get(name)
    }

    /// Look a rule up, failing if it is absent.
    pub fn require(&self, name: &str) -> Result<&PostingRule, LedgerError> {
        self.rules
            .get(name)
            .ok_or_else(|| LedgerError::missing("posting rule", name))
    }

    /// Every rule name, in order.
    pub fn names(&self) -> Vec<&str> {
        self.rules.keys().map(String::as_str).collect()
    }

    /// Every rule, in name order.
    pub fn rules(&self) -> Vec<&PostingRule> {
        self.rules.values().collect()
    }

    /// Turn a rule's codes into account identifiers in `chart`.
    ///
    /// Both accounts must exist and must be postable; a rule that points at a
    /// parent account is a rule that can never be used.
    pub fn resolve(&self, name: &str, chart: &Chart) -> Result<ResolvedRule, LedgerError> {
        let rule = self.require(name)?;
        let debit = chart
            .by_code(&rule.debit)
            .ok_or_else(|| LedgerError::missing("account", &rule.debit))?
            .id();
        let credit = chart
            .by_code(&rule.credit)
            .ok_or_else(|| LedgerError::missing("account", &rule.credit))?
            .id();
        chart.require_postable(debit)?;
        chart.require_postable(credit)?;
        Ok(ResolvedRule { debit, credit })
    }

    /// Resolve every rule, reporting the first that does not fit `chart`.
    pub fn check(&self, chart: &Chart) -> Result<(), LedgerError> {
        for name in self.names() {
            self.resolve(name, chart)?;
        }
        Ok(())
    }

    /// A fingerprint of the whole rule book, in name order.
    pub fn digest(&self) -> Digest {
        let mut hasher = Hasher::new();
        for rule in self.rules.values() {
            hasher.write_digest(rule.canon().digest());
        }
        hasher.finish()
    }
}

fn check_name(name: &str) -> Result<(), LedgerError> {
    if name.is_empty() {
        return Err(LedgerError::invalid("rule name is empty"));
    }
    if name.len() > MAX_NAME {
        return Err(LedgerError::invalid(format!(
            "rule name {name:?} is longer than {MAX_NAME} characters"
        )));
    }
    let acceptable = name.bytes().all(|byte| {
        byte.is_ascii_lowercase() || byte.is_ascii_digit() || matches!(byte, b'_' | b'.')
    });
    if !acceptable {
        return Err(LedgerError::invalid(format!(
            "rule name {name:?} has an unsupported character"
        )));
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use tallyard_core::{AccountKind, Currency};

    fn chart() -> Chart {
        let mut chart = Chart::new();
        chart
            .open("1000", "Assets", AccountKind::Asset, Currency::USD)
            .unwrap();
        chart
            .open("1000.10", "Cash", AccountKind::Asset, Currency::USD)
            .unwrap();
        chart
            .open("4000", "Revenue", AccountKind::Revenue, Currency::USD)
            .unwrap();
        chart
            .open("4000.10", "Sales", AccountKind::Revenue, Currency::USD)
            .unwrap();
        chart
    }

    fn book() -> RuleBook {
        let mut book = RuleBook::new();
        book.define("sale", "1000.10", "4000.10", "customer sale")
            .unwrap();
        book
    }

    #[test]
    fn a_new_book_is_empty() {
        let book = RuleBook::new();
        assert!(book.is_empty());
        assert_eq!(book.len(), 0);
        assert!(book.names().is_empty());
    }

    #[test]
    fn a_defined_rule_keeps_its_fields() {
        let book = book();
        let rule = book.require("sale").unwrap();
        assert_eq!(rule.name(), "sale");
        assert_eq!(rule.debit().as_str(), "1000.10");
        assert_eq!(rule.credit().as_str(), "4000.10");
        assert_eq!(rule.memo(), "customer sale");
    }

    #[test]
    fn an_unknown_rule_is_not_found() {
        let book = book();
        assert!(book.get("refund").is_none());
        assert!(book.require("refund").is_err());
    }

    #[test]
    fn a_duplicate_rule_name_is_refused() {
        let mut book = book();
        let error = book
            .define("sale", "1000.10", "4000.10", "again")
            .unwrap_err();
        assert_eq!(error.kind(), tallyard_core::ErrorKind::Duplicate);
    }

    #[test]
    fn a_rule_that_debits_and_credits_one_code_is_refused() {
        let mut book = RuleBook::new();
        assert!(book.define("wash", "1000.10", "1000.10", "").is_err());
    }

    #[test]
    fn an_empty_rule_name_is_refused() {
        let mut book = RuleBook::new();
        assert!(book.define("", "1000.10", "4000.10", "").is_err());
    }

    #[test]
    fn an_over_long_rule_name_is_refused() {
        let mut book = RuleBook::new();
        let long = "a".repeat(MAX_NAME + 1);
        assert!(book.define(&long, "1000.10", "4000.10", "").is_err());
    }

    #[test]
    fn an_upper_case_rule_name_is_refused() {
        let mut book = RuleBook::new();
        assert!(book.define("Sale", "1000.10", "4000.10", "").is_err());
    }

    #[test]
    fn a_rule_name_with_a_space_is_refused() {
        let mut book = RuleBook::new();
        assert!(book.define("cash sale", "1000.10", "4000.10", "").is_err());
    }

    #[test]
    fn dots_and_underscores_are_allowed_in_a_rule_name() {
        let mut book = RuleBook::new();
        assert!(book
            .define("ar.cash_receipt", "1000.10", "4000.10", "")
            .is_ok());
    }

    #[test]
    fn a_malformed_code_in_a_rule_is_refused() {
        let mut book = RuleBook::new();
        assert!(book.define("sale", "10..10", "4000.10", "").is_err());
        assert!(book.define("sale", "1000.10", "", "").is_err());
    }

    #[test]
    fn rule_names_come_back_in_order() {
        let mut book = book();
        book.define("adjustment", "1000.10", "4000.10", "").unwrap();
        book.define("refund", "4000.10", "1000.10", "").unwrap();
        assert_eq!(book.names(), vec!["adjustment", "refund", "sale"]);
        assert_eq!(book.rules().len(), 3);
    }

    #[test]
    fn a_rule_resolves_to_account_identifiers() {
        let chart = chart();
        let resolved = book().resolve("sale", &chart).unwrap();
        assert_eq!(
            resolved.debit(),
            chart.by_code_text("1000.10").unwrap().id()
        );
        assert_eq!(
            resolved.credit(),
            chart.by_code_text("4000.10").unwrap().id()
        );
    }

    #[test]
    fn resolving_an_unknown_rule_is_refused() {
        assert!(book().resolve("refund", &chart()).is_err());
    }

    #[test]
    fn a_rule_pointing_at_a_missing_account_is_refused() {
        let mut book = RuleBook::new();
        book.define("odd", "9000.10", "4000.10", "").unwrap();
        let error = book.resolve("odd", &chart()).unwrap_err();
        assert_eq!(error.kind(), tallyard_core::ErrorKind::NotFound);
    }

    #[test]
    fn a_rule_pointing_at_a_parent_account_is_refused() {
        let mut book = RuleBook::new();
        book.define("parentish", "1000", "4000.10", "").unwrap();
        assert!(book.resolve("parentish", &chart()).is_err());
    }

    #[test]
    fn a_rule_pointing_at_a_deactivated_account_is_refused() {
        let mut chart = chart();
        let cash = chart.by_code_text("1000.10").unwrap().id();
        chart.deactivate(cash).unwrap();
        assert!(book().resolve("sale", &chart).is_err());
    }

    #[test]
    fn checking_a_sound_book_against_its_chart_passes() {
        assert!(book().check(&chart()).is_ok());
    }

    #[test]
    fn checking_reports_the_first_rule_that_does_not_fit() {
        let mut book = book();
        book.define("broken", "9999", "4000.10", "").unwrap();
        assert!(book.check(&chart()).is_err());
    }

    #[test]
    fn checking_an_empty_book_passes() {
        assert!(RuleBook::new().check(&chart()).is_ok());
    }

    #[test]
    fn the_digest_is_reproducible() {
        assert_eq!(book().digest(), book().digest());
    }

    #[test]
    fn the_digest_notices_a_new_rule() {
        let mut extended = book();
        extended.define("refund", "4000.10", "1000.10", "").unwrap();
        assert_ne!(book().digest(), extended.digest());
    }

    #[test]
    fn the_digest_notices_a_changed_memo() {
        let mut different = RuleBook::new();
        different
            .define("sale", "1000.10", "4000.10", "other memo")
            .unwrap();
        assert_ne!(book().digest(), different.digest());
    }

    #[test]
    fn a_rule_canon_names_its_fields() {
        let book = book();
        let record = book.require("sale").unwrap().canon();
        assert_eq!(record.tag(), "rule");
        assert_eq!(record.get("debit"), Some("1000.10"));
        assert_eq!(record.get("credit"), Some("4000.10"));
    }
}
