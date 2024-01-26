//! The chart of accounts.
//!
//! The chart is a tree of accounts keyed by [`AccountCode`], and the tree is
//! implied by the codes rather than stored beside them. Opening `1000.100`
//! requires `1000` to exist already, which keeps the two representations from
//! ever disagreeing.
//!
//! Every collection in here is a `BTreeMap`. That is deliberate and it is the
//! rule across the workspace: a hash map would iterate in an order that
//! depends on the allocator and the seed, and a trial balance that comes out
//! in a different order on two machines is worse than useless.

use std::collections::BTreeMap;

use tallyard_core::canon::Canon;
use tallyard_core::{AccountId, AccountKind, Currency, Digest, Hasher, LedgerError};

use crate::chart_code::AccountCode;

/// One account in the chart.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Account {
    id: AccountId,
    code: AccountCode,
    name: String,
    kind: AccountKind,
    currency: Currency,
    active: bool,
}

impl Account {
    /// The account's identifier.
    pub fn id(&self) -> AccountId {
        self.id
    }

    /// The account's hierarchical code.
    pub fn code(&self) -> &AccountCode {
        &self.code
    }

    /// The human-readable name.
    pub fn name(&self) -> &str {
        &self.name
    }

    /// The account's class.
    pub fn kind(&self) -> AccountKind {
        self.kind
    }

    /// The single currency this account is kept in.
    pub fn currency(&self) -> Currency {
        self.currency
    }

    /// Whether the account currently accepts postings.
    pub fn is_active(&self) -> bool {
        self.active
    }

    /// The canonical form of this account.
    pub fn canon(&self) -> Canon {
        let mut record = Canon::new("account");
        record
            .text("id", &self.id.to_string())
            .text("code", self.code.as_str())
            .text("name", &self.name)
            .text("kind", self.kind.label())
            .text("currency", self.currency.code())
            .flag("active", self.active);
        record
    }
}

/// A tree of accounts.
#[derive(Clone, Debug, Default)]
pub struct Chart {
    accounts: BTreeMap<AccountId, Account>,
    by_code: BTreeMap<AccountCode, AccountId>,
    next: u64,
}

impl Chart {
    /// An empty chart.
    pub fn new() -> Chart {
        Chart {
            accounts: BTreeMap::new(),
            by_code: BTreeMap::new(),
            next: 0,
        }
    }

    /// Open an account.
    ///
    /// The code must be free, and if it names a parent then that parent must
    /// already exist and must agree on both class and currency. Those two
    /// checks are what let a later rollup add a subtree up without having to
    /// re-examine whether the sum means anything.
    pub fn open(
        &mut self,
        code: &str,
        name: &str,
        kind: AccountKind,
        currency: Currency,
    ) -> Result<AccountId, LedgerError> {
        let code = AccountCode::new(code)?;
        if name.trim().is_empty() {
            return Err(LedgerError::invalid("account name is blank"));
        }
        if self.by_code.contains_key(&code) {
            return Err(LedgerError::duplicate("account code", &code));
        }
        if let Some(parent_code) = code.parent() {
            let Some(parent_id) = self.by_code.get(&parent_code) else {
                return Err(LedgerError::missing("parent account", &parent_code));
            };
            let parent = &self.accounts[parent_id];
            if parent.kind != kind {
                return Err(LedgerError::conflict(format!(
                    "account {code} is a {kind} under a {} parent",
                    parent.kind
                )));
            }
            if parent.currency != currency {
                return Err(LedgerError::conflict(format!(
                    "account {code} is in {currency} under a {} parent",
                    parent.currency
                )));
            }
        }

        self.next += 1;
        let id = AccountId::new(self.next);
        let account = Account {
            id,
            code: code.clone(),
            name: name.to_string(),
            kind,
            currency,
            active: true,
        };
        self.accounts.insert(id, account);
        self.by_code.insert(code, id);
        Ok(id)
    }

    /// How many accounts the chart holds.
    pub fn len(&self) -> usize {
        self.accounts.len()
    }

    /// Whether the chart holds no accounts.
    pub fn is_empty(&self) -> bool {
        self.accounts.is_empty()
    }

    /// Look an account up by identifier.
    pub fn get(&self, id: AccountId) -> Option<&Account> {
        self.accounts.get(&id)
    }

    /// Look an account up by identifier, failing if it is absent.
    pub fn require(&self, id: AccountId) -> Result<&Account, LedgerError> {
        self.accounts
            .get(&id)
            .ok_or_else(|| LedgerError::missing(AccountId::WHAT, id))
    }

    /// Look an account up by code.
    pub fn by_code(&self, code: &AccountCode) -> Option<&Account> {
        self.by_code.get(code).map(|id| &self.accounts[id])
    }

    /// Look an account up by the text of its code.
    pub fn by_code_text(&self, code: &str) -> Option<&Account> {
        AccountCode::new(code)
            .ok()
            .and_then(|code| self.by_code(&code))
    }

    /// Every account, in code order.
    pub fn accounts(&self) -> Vec<&Account> {
        self.by_code.values().map(|id| &self.accounts[id]).collect()
    }

    /// Every account identifier, in code order.
    pub fn ids(&self) -> Vec<AccountId> {
        self.by_code.values().copied().collect()
    }

    /// The accounts one level below `id`, in code order.
    pub fn children(&self, id: AccountId) -> Vec<&Account> {
        let Some(parent) = self.accounts.get(&id) else {
            return Vec::new();
        };
        self.accounts()
            .into_iter()
            .filter(|account| account.code.parent().as_ref() == Some(&parent.code))
            .collect()
    }

    /// Every account below `id` at any depth, in code order.
    pub fn descendants(&self, id: AccountId) -> Vec<&Account> {
        let Some(root) = self.accounts.get(&id) else {
            return Vec::new();
        };
        self.accounts()
            .into_iter()
            .filter(|account| root.code.is_ancestor_of(&account.code))
            .collect()
    }

    /// The accounts with no parent, in code order.
    pub fn roots(&self) -> Vec<&Account> {
        self.accounts()
            .into_iter()
            .filter(|account| account.code.is_root())
            .collect()
    }

    /// The chain from the outermost ancestor down to `id` inclusive.
    pub fn path(&self, id: AccountId) -> Vec<&Account> {
        let Some(account) = self.accounts.get(&id) else {
            return Vec::new();
        };
        let mut path: Vec<&Account> = account
            .code
            .ancestors()
            .into_iter()
            .filter_map(|code| self.by_code(&code))
            .collect();
        path.push(account);
        path
    }

    /// Whether the account may receive postings.
    ///
    /// Only active leaves may. Posting to a parent would double-count it
    /// against its own children the moment anything sums a subtree.
    pub fn is_postable(&self, id: AccountId) -> bool {
        match self.accounts.get(&id) {
            Some(account) => account.active && self.children(id).is_empty(),
            None => false,
        }
    }

    /// Fail unless the account may receive postings.
    pub fn require_postable(&self, id: AccountId) -> Result<&Account, LedgerError> {
        let account = self.require(id)?;
        if !account.active {
            return Err(LedgerError::conflict(format!(
                "account {} is not active",
                account.code
            )));
        }
        if !self.children(id).is_empty() {
            return Err(LedgerError::conflict(format!(
                "account {} has children and cannot be posted to",
                account.code
            )));
        }
        Ok(account)
    }

    /// Stop an account accepting postings.
    ///
    /// This affects the named account only. Deactivating a parent does not
    /// reach its children, which are separate accounts with their own state.
    pub fn deactivate(&mut self, id: AccountId) -> Result<(), LedgerError> {
        let account = self
            .accounts
            .get_mut(&id)
            .ok_or_else(|| LedgerError::missing(AccountId::WHAT, id))?;
        account.active = false;
        Ok(())
    }

    /// Let an account accept postings again.
    pub fn activate(&mut self, id: AccountId) -> Result<(), LedgerError> {
        let account = self
            .accounts
            .get_mut(&id)
            .ok_or_else(|| LedgerError::missing(AccountId::WHAT, id))?;
        account.active = true;
        Ok(())
    }

    /// A fingerprint of the whole chart, in code order.
    pub fn digest(&self) -> Digest {
        let mut hasher = Hasher::new();
        for account in self.accounts() {
            hasher.write_digest(account.canon().digest());
        }
        hasher.finish()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn chart() -> Chart {
        let mut chart = Chart::new();
        chart
            .open("1000", "Assets", AccountKind::Asset, Currency::USD)
            .unwrap();
        chart
            .open("1000.100", "Cash", AccountKind::Asset, Currency::USD)
            .unwrap();
        chart
            .open(
                "1000.100.10",
                "Operating",
                AccountKind::Asset,
                Currency::USD,
            )
            .unwrap();
        chart
            .open("1000.100.20", "Reserve", AccountKind::Asset, Currency::USD)
            .unwrap();
        chart
            .open("2000", "Liabilities", AccountKind::Liability, Currency::USD)
            .unwrap();
        chart
            .open(
                "2000.100",
                "Payables",
                AccountKind::Liability,
                Currency::USD,
            )
            .unwrap();
        chart
    }

    #[test]
    fn a_new_chart_is_empty() {
        let chart = Chart::new();
        assert!(chart.is_empty());
        assert_eq!(chart.len(), 0);
        assert!(chart.accounts().is_empty());
    }

    #[test]
    fn opening_an_account_hands_back_an_identifier() {
        let mut chart = Chart::new();
        let id = chart
            .open("1000", "Assets", AccountKind::Asset, Currency::USD)
            .unwrap();
        assert_eq!(chart.len(), 1);
        assert_eq!(chart.require(id).unwrap().name(), "Assets");
    }

    #[test]
    fn identifiers_are_issued_in_increasing_order() {
        let mut chart = Chart::new();
        let first = chart
            .open("1000", "Assets", AccountKind::Asset, Currency::USD)
            .unwrap();
        let second = chart
            .open("2000", "Liabilities", AccountKind::Liability, Currency::USD)
            .unwrap();
        assert!(first.value() < second.value());
    }

    #[test]
    fn an_account_keeps_every_field_it_was_opened_with() {
        let chart = chart();
        let account = chart.by_code_text("1000.100").unwrap();
        assert_eq!(account.code().as_str(), "1000.100");
        assert_eq!(account.name(), "Cash");
        assert_eq!(account.kind(), AccountKind::Asset);
        assert_eq!(account.currency(), Currency::USD);
        assert!(account.is_active());
    }

    #[test]
    fn a_duplicate_code_is_refused() {
        let mut chart = chart();
        let error = chart
            .open("1000.100", "Again", AccountKind::Asset, Currency::USD)
            .unwrap_err();
        assert_eq!(error.kind(), tallyard_core::ErrorKind::Duplicate);
    }

    #[test]
    fn a_malformed_code_is_refused() {
        let mut chart = Chart::new();
        assert!(chart
            .open("10..0", "Bad", AccountKind::Asset, Currency::USD)
            .is_err());
    }

    #[test]
    fn a_blank_name_is_refused() {
        let mut chart = Chart::new();
        assert!(chart
            .open("1000", "   ", AccountKind::Asset, Currency::USD)
            .is_err());
    }

    #[test]
    fn opening_under_a_missing_parent_is_refused() {
        let mut chart = Chart::new();
        let error = chart
            .open("1000.100", "Cash", AccountKind::Asset, Currency::USD)
            .unwrap_err();
        assert_eq!(error.kind(), tallyard_core::ErrorKind::NotFound);
    }

    #[test]
    fn a_child_of_a_different_class_is_refused() {
        let mut chart = chart();
        let error = chart
            .open("1000.200", "Odd", AccountKind::Revenue, Currency::USD)
            .unwrap_err();
        assert_eq!(error.kind(), tallyard_core::ErrorKind::Conflict);
    }

    #[test]
    fn a_child_in_a_different_currency_is_refused() {
        let mut chart = chart();
        assert!(chart
            .open("1000.200", "Euro cash", AccountKind::Asset, Currency::EUR)
            .is_err());
    }

    #[test]
    fn a_root_may_use_any_class_and_currency() {
        let mut chart = chart();
        assert!(chart
            .open("3000", "Equity", AccountKind::Equity, Currency::EUR)
            .is_ok());
    }

    #[test]
    fn an_unknown_identifier_is_not_found() {
        let chart = chart();
        assert!(chart.get(AccountId::new(999)).is_none());
        assert!(chart.require(AccountId::new(999)).is_err());
    }

    #[test]
    fn accounts_come_back_in_code_order() {
        let chart = chart();
        let codes = chart
            .accounts()
            .iter()
            .map(|account| account.code().as_str().to_string())
            .collect::<Vec<_>>();
        assert_eq!(
            codes,
            vec![
                "1000",
                "1000.100",
                "1000.100.10",
                "1000.100.20",
                "2000",
                "2000.100"
            ]
        );
    }

    #[test]
    fn identifiers_come_back_in_code_order_too() {
        let chart = chart();
        let ids = chart.ids();
        let accounts = chart.accounts();
        assert_eq!(ids.len(), accounts.len());
        for (id, account) in ids.iter().zip(accounts.iter()) {
            assert_eq!(*id, account.id());
        }
    }

    #[test]
    fn children_are_one_level_down_only() {
        let chart = chart();
        let cash = chart.by_code_text("1000.100").unwrap().id();
        let names = chart
            .children(cash)
            .iter()
            .map(|account| account.name())
            .collect::<Vec<_>>();
        assert_eq!(names, vec!["Operating", "Reserve"]);
    }

    #[test]
    fn a_leaf_has_no_children() {
        let chart = chart();
        let operating = chart.by_code_text("1000.100.10").unwrap().id();
        assert!(chart.children(operating).is_empty());
    }

    #[test]
    fn descendants_reach_every_depth() {
        let chart = chart();
        let assets = chart.by_code_text("1000").unwrap().id();
        let codes = chart
            .descendants(assets)
            .iter()
            .map(|account| account.code().as_str().to_string())
            .collect::<Vec<_>>();
        assert_eq!(codes, vec!["1000.100", "1000.100.10", "1000.100.20"]);
    }

    #[test]
    fn descendants_exclude_the_account_itself() {
        let chart = chart();
        let assets = chart.by_code_text("1000").unwrap().id();
        assert!(chart
            .descendants(assets)
            .iter()
            .all(|account| account.id() != assets));
    }

    #[test]
    fn descendants_of_an_unknown_account_are_empty() {
        let chart = chart();
        assert!(chart.descendants(AccountId::new(999)).is_empty());
        assert!(chart.children(AccountId::new(999)).is_empty());
        assert!(chart.path(AccountId::new(999)).is_empty());
    }

    #[test]
    fn roots_are_the_codes_with_no_parent() {
        let chart = chart();
        let codes = chart
            .roots()
            .iter()
            .map(|account| account.code().as_str().to_string())
            .collect::<Vec<_>>();
        assert_eq!(codes, vec!["1000", "2000"]);
    }

    #[test]
    fn the_path_runs_from_the_root_down_to_the_account() {
        let chart = chart();
        let operating = chart.by_code_text("1000.100.10").unwrap().id();
        let codes = chart
            .path(operating)
            .iter()
            .map(|account| account.code().as_str().to_string())
            .collect::<Vec<_>>();
        assert_eq!(codes, vec!["1000", "1000.100", "1000.100.10"]);
    }

    #[test]
    fn the_path_of_a_root_is_just_itself() {
        let chart = chart();
        let assets = chart.by_code_text("1000").unwrap().id();
        assert_eq!(chart.path(assets).len(), 1);
    }

    #[test]
    fn only_leaves_are_postable() {
        let chart = chart();
        let assets = chart.by_code_text("1000").unwrap().id();
        let operating = chart.by_code_text("1000.100.10").unwrap().id();
        assert!(!chart.is_postable(assets));
        assert!(chart.is_postable(operating));
    }

    #[test]
    fn posting_to_a_parent_is_refused_with_a_reason() {
        let chart = chart();
        let cash = chart.by_code_text("1000.100").unwrap().id();
        let error = chart.require_postable(cash).unwrap_err();
        assert!(error.to_string().contains("children"));
    }

    #[test]
    fn a_leaf_becomes_unpostable_once_it_gains_a_child() {
        let mut chart = chart();
        let reserve = chart.by_code_text("1000.100.20").unwrap().id();
        assert!(chart.is_postable(reserve));
        chart
            .open("1000.100.20.1", "Sub", AccountKind::Asset, Currency::USD)
            .unwrap();
        assert!(!chart.is_postable(reserve));
    }

    #[test]
    fn a_deactivated_account_is_not_postable() {
        let mut chart = chart();
        let operating = chart.by_code_text("1000.100.10").unwrap().id();
        chart.deactivate(operating).unwrap();
        assert!(!chart.is_postable(operating));
        assert!(chart.require_postable(operating).is_err());
    }

    #[test]
    fn an_account_can_be_activated_again() {
        let mut chart = chart();
        let operating = chart.by_code_text("1000.100.10").unwrap().id();
        chart.deactivate(operating).unwrap();
        chart.activate(operating).unwrap();
        assert!(chart.is_postable(operating));
    }

    #[test]
    fn deactivating_an_unknown_account_is_refused() {
        let mut chart = chart();
        assert!(chart.deactivate(AccountId::new(999)).is_err());
        assert!(chart.activate(AccountId::new(999)).is_err());
    }

    #[test]
    fn deactivating_a_parent_leaves_its_children_alone() {
        let mut chart = chart();
        let cash = chart.by_code_text("1000.100").unwrap().id();
        let operating = chart.by_code_text("1000.100.10").unwrap().id();
        chart.deactivate(cash).unwrap();
        assert!(chart.require(operating).unwrap().is_active());
        assert!(chart.is_postable(operating));
    }

    #[test]
    fn an_unknown_account_is_never_postable() {
        let chart = chart();
        assert!(!chart.is_postable(AccountId::new(999)));
    }

    #[test]
    fn the_digest_is_reproducible() {
        assert_eq!(chart().digest(), chart().digest());
    }

    #[test]
    fn the_digest_notices_a_new_account() {
        let before = chart().digest();
        let mut after = chart();
        after
            .open("3000", "Equity", AccountKind::Equity, Currency::USD)
            .unwrap();
        assert_ne!(before, after.digest());
    }

    #[test]
    fn the_digest_notices_a_deactivation() {
        let before = chart().digest();
        let mut after = chart();
        let operating = after.by_code_text("1000.100.10").unwrap().id();
        after.deactivate(operating).unwrap();
        assert_ne!(before, after.digest());
    }

    #[test]
    fn the_digest_of_an_empty_chart_is_the_empty_digest() {
        assert_eq!(Chart::new().digest(), Digest::EMPTY);
    }

    #[test]
    fn an_account_canon_names_its_fields() {
        let chart = chart();
        let account = chart.by_code_text("1000.100").unwrap();
        let record = account.canon();
        assert_eq!(record.tag(), "account");
        assert_eq!(record.get("code"), Some("1000.100"));
        assert_eq!(record.get("kind"), Some("asset"));
        assert_eq!(record.get("active"), Some("yes"));
    }

    #[test]
    fn looking_up_a_malformed_code_finds_nothing() {
        let chart = chart();
        assert!(chart.by_code_text("not a code").is_none());
    }
}
