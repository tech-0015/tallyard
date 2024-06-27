//! The ledger, assembled.
//!
//! Each crate underneath does one thing and knows nothing about the others.
//! [`Ledger`] is where they meet: it holds a chart, a journal, a hold book, a
//! calendar of periods and an audit trail, and it enforces the rules that span
//! them — an entry lands in an open period, a capture is recorded before its
//! posting, everything that happens leaves a trail.
//!
//! Nothing here reads a clock or a random number source. Two ledgers fed the
//! same calls in the same order produce the same [`Ledger::digest`], which is
//! what the replay tests lean on.

use tallyard_audit::{AuditKind, AuditTrail};
use tallyard_balance::{BalanceBook, TrialBalance};
use tallyard_chart::{Chart, RuleBook};
use tallyard_core::{
    AccountId, AccountKind, Currency, Digest, EntryId, Hasher, HoldId, LedgerError, Money,
    Reference,
};
use tallyard_hold::{availability, Availability, HoldBook};
use tallyard_journal::{EntryDraft, Journal, JournalEntry, Posting};
use tallyard_period::{PeriodBook, PeriodCode};

pub use tallyard_audit as audit;
pub use tallyard_balance as balance;
pub use tallyard_chart as chart;
pub use tallyard_core as core;
pub use tallyard_fx as fx;
pub use tallyard_hold as hold;
pub use tallyard_journal as journal;
pub use tallyard_period as period;
pub use tallyard_recon as recon;

/// A whole ledger.
#[derive(Clone, Debug)]
pub struct Ledger {
    chart: Chart,
    rules: RuleBook,
    journal: Journal,
    holds: HoldBook,
    periods: PeriodBook,
    trail: AuditTrail,
}

impl Ledger {
    /// A ledger with one period open and nothing in it.
    pub fn new(first: PeriodCode) -> Ledger {
        let mut trail = AuditTrail::new();
        trail.append(AuditKind::PeriodOpened, &first.to_string(), "first period");
        Ledger {
            chart: Chart::new(),
            rules: RuleBook::new(),
            journal: Journal::new(),
            holds: HoldBook::new(),
            periods: PeriodBook::starting(first),
            trail,
        }
    }

    /// The chart of accounts.
    pub fn chart(&self) -> &Chart {
        &self.chart
    }

    /// The posting rules.
    pub fn rules(&self) -> &RuleBook {
        &self.rules
    }

    /// The journal.
    pub fn journal(&self) -> &Journal {
        &self.journal
    }

    /// The hold book.
    pub fn holds(&self) -> &HoldBook {
        &self.holds
    }

    /// The calendar of periods.
    pub fn periods(&self) -> &PeriodBook {
        &self.periods
    }

    /// The audit trail.
    pub fn trail(&self) -> &AuditTrail {
        &self.trail
    }

    /// Open an account.
    pub fn open_account(
        &mut self,
        code: &str,
        name: &str,
        kind: AccountKind,
        currency: Currency,
    ) -> Result<AccountId, LedgerError> {
        let id = self.chart.open(code, name, kind, currency)?;
        self.trail
            .append(AuditKind::AccountOpened, &id.to_string(), code);
        Ok(id)
    }

    /// Stop an account accepting postings.
    pub fn deactivate_account(&mut self, id: AccountId) -> Result<(), LedgerError> {
        self.chart.deactivate(id)?;
        self.trail
            .append(AuditKind::AccountDeactivated, &id.to_string(), "");
        Ok(())
    }

    /// Define a named posting rule.
    pub fn define_rule(
        &mut self,
        name: &str,
        debit: &str,
        credit: &str,
        memo: &str,
    ) -> Result<(), LedgerError> {
        self.rules.define(name, debit, credit, memo)?;
        self.rules.resolve(name, &self.chart)?;
        Ok(())
    }

    /// Open the period after the latest one.
    pub fn open_next_period(&mut self) -> Result<PeriodCode, LedgerError> {
        let code = self.periods.open_next()?;
        self.trail
            .append(AuditKind::PeriodOpened, &code.to_string(), "");
        Ok(code)
    }

    /// Close a period.
    pub fn close_period(&mut self, code: PeriodCode) -> Result<(), LedgerError> {
        self.periods.close(code)?;
        let filed = self.periods.require(code)?.len();
        self.trail.append(
            AuditKind::PeriodClosed,
            &code.to_string(),
            &format!("{filed} entries"),
        );
        Ok(())
    }

    /// Record an entry against a period.
    ///
    /// The period is checked before the entry is built, so a closed period
    /// leaves the journal exactly as it was rather than recording an entry
    /// that then cannot be filed.
    pub fn post(&mut self, draft: EntryDraft, period: PeriodCode) -> Result<EntryId, LedgerError> {
        self.periods.require_open(period)?;
        let id = self.journal.post(draft, &self.chart)?;
        self.periods.file(id, period)?;
        self.trail
            .append(AuditKind::EntryPosted, &id.to_string(), &period.to_string());
        Ok(id)
    }

    /// Record an entry built from a named rule.
    pub fn post_rule(
        &mut self,
        rule: &str,
        amount: Money,
        memo: &str,
        period: PeriodCode,
        reference: Option<Reference>,
    ) -> Result<EntryId, LedgerError> {
        let resolved = self.rules.resolve(rule, &self.chart)?;
        let mut draft = EntryDraft::new(memo)
            .with(Posting::debit(resolved.debit(), amount, "")?)
            .with(Posting::credit(resolved.credit(), amount, "")?);
        if let Some(reference) = reference {
            draft = draft.with_reference(reference);
        }
        self.post(draft, period)
    }

    /// Reverse an entry into a period.
    pub fn reverse(
        &mut self,
        id: EntryId,
        memo: &str,
        period: PeriodCode,
    ) -> Result<EntryId, LedgerError> {
        self.periods.require_open(period)?;
        let reversal = tallyard_journal::reverse(&mut self.journal, id, memo, None)?;
        self.periods.file(reversal, period)?;
        self.trail.append(
            AuditKind::EntryReversed,
            &id.to_string(),
            &reversal.to_string(),
        );
        Ok(reversal)
    }

    /// Reserve part of an account's balance.
    pub fn place_hold(
        &mut self,
        account: AccountId,
        amount: Money,
        reference: Option<Reference>,
    ) -> Result<HoldId, LedgerError> {
        self.chart.require_postable(account)?;
        let id = self.holds.place(account, amount, reference)?;
        self.trail
            .append(AuditKind::HoldPlaced, &id.to_string(), &amount.to_string());
        Ok(id)
    }

    /// Settle a hold.
    pub fn capture_hold(&mut self, id: HoldId, amount: Money) -> Result<Money, LedgerError> {
        let captured = self.holds.capture(id, amount)?;
        self.trail.append(
            AuditKind::HoldCaptured,
            &id.to_string(),
            &captured.to_string(),
        );
        Ok(captured)
    }

    /// Give a hold up.
    pub fn release_hold(&mut self, id: HoldId) -> Result<Money, LedgerError> {
        let released = self.holds.release(id)?;
        self.trail.append(
            AuditKind::HoldReleased,
            &id.to_string(),
            &released.to_string(),
        );
        Ok(released)
    }

    /// Every account's balance, folded from the journal.
    pub fn balances(&self) -> Result<BalanceBook, LedgerError> {
        BalanceBook::of(&self.journal, &self.chart)
    }

    /// The trial balance.
    pub fn trial_balance(&self) -> Result<TrialBalance, LedgerError> {
        TrialBalance::of(&self.journal, &self.chart)
    }

    /// What is spendable on one account once holds are taken off.
    pub fn available(&self, account: AccountId) -> Result<Availability, LedgerError> {
        let balances = self.balances()?;
        availability(&balances, &self.holds, account)
    }

    /// One entry.
    pub fn entry(&self, id: EntryId) -> Result<&JournalEntry, LedgerError> {
        self.journal.require(id)
    }

    /// A fingerprint of the whole ledger.
    pub fn digest(&self) -> Digest {
        let mut hasher = Hasher::new();
        hasher.write_digest(self.chart.digest());
        hasher.write_digest(self.rules.digest());
        hasher.write_digest(self.journal.digest());
        hasher.write_digest(self.holds.digest());
        hasher.write_digest(self.periods.digest());
        hasher.write_digest(self.trail.head());
        hasher.finish()
    }

    /// Check every invariant that spans more than one book.
    ///
    /// This is what a caller runs after a batch of work, and what the tests
    /// run after everything: the audit chain reproduces, the trial balance
    /// balances, and every entry sits in exactly one period.
    pub fn check(&self) -> Result<(), LedgerError> {
        self.trail.verify()?;
        if !self.trial_balance()?.is_balanced()? {
            return Err(LedgerError::conflict("trial balance does not balance"));
        }
        for entry in self.journal.entries() {
            if self.periods.period_of(entry.id()).is_none() {
                return Err(LedgerError::conflict(format!(
                    "entry {} was never filed against a period",
                    entry.id()
                )));
            }
        }
        Ok(())
    }
}
