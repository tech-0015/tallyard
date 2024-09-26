//! End-to-end workflows across every book in the ledger.
//!
//! The unit tests in each crate check one thing in isolation. These check the
//! parts that only exist when the crates are put together: that a posting
//! lands in a period, that a hold changes what is spendable without changing
//! any balance, and that a whole session replays to the same fingerprint.

use tallyard::core::{AccountKind, Currency, Money, Reference, Side};
use tallyard::journal::{EntryDraft, Posting};
use tallyard::period::PeriodCode;
use tallyard::Ledger;

fn usd(minor: i128) -> Money {
    Money::new(minor, Currency::USD)
}

fn period(text: &str) -> PeriodCode {
    PeriodCode::parse(text).unwrap()
}

/// A ledger with a small chart, one rule, and one open period.
fn ledger() -> Ledger {
    let mut ledger = Ledger::new(period("2026-01"));
    ledger
        .open_account("1000", "Assets", AccountKind::Asset, Currency::USD)
        .unwrap();
    ledger
        .open_account("1000.10", "Cash", AccountKind::Asset, Currency::USD)
        .unwrap();
    ledger
        .open_account("1000.20", "Receivable", AccountKind::Asset, Currency::USD)
        .unwrap();
    ledger
        .open_account("4000", "Sales", AccountKind::Revenue, Currency::USD)
        .unwrap();
    ledger
        .open_account("5000", "Fees", AccountKind::Expense, Currency::USD)
        .unwrap();
    ledger
        .define_rule("sale", "1000.10", "4000", "a customer sale")
        .unwrap();
    ledger
}

fn cash(ledger: &Ledger) -> tallyard::core::AccountId {
    ledger.chart().by_code_text("1000.10").unwrap().id()
}

fn sales(ledger: &Ledger) -> tallyard::core::AccountId {
    ledger.chart().by_code_text("4000").unwrap().id()
}

fn fees(ledger: &Ledger) -> tallyard::core::AccountId {
    ledger.chart().by_code_text("5000").unwrap().id()
}

#[test]
fn a_fresh_ledger_is_consistent_and_empty() {
    let ledger = ledger();
    ledger.check().unwrap();
    assert!(ledger.journal().is_empty());
    assert!(ledger.trial_balance().unwrap().is_balanced().unwrap());
}

#[test]
fn posting_through_a_rule_moves_both_accounts() {
    let mut ledger = ledger();
    ledger
        .post_rule("sale", usd(10_000), "January sale", period("2026-01"), None)
        .unwrap();
    let balances = ledger.balances().unwrap();
    assert_eq!(
        balances.require(cash(&ledger)).unwrap().debits(),
        usd(10_000)
    );
    assert_eq!(
        balances.require(sales(&ledger)).unwrap().credits(),
        usd(10_000)
    );
    ledger.check().unwrap();
}

#[test]
fn a_posted_entry_is_filed_against_its_period() {
    let mut ledger = ledger();
    let id = ledger
        .post_rule("sale", usd(500), "sale", period("2026-01"), None)
        .unwrap();
    assert_eq!(ledger.periods().period_of(id), Some(period("2026-01")));
}

#[test]
fn a_closed_period_refuses_further_entries() {
    let mut ledger = ledger();
    ledger.close_period(period("2026-01")).unwrap();
    let error = ledger
        .post_rule("sale", usd(500), "late", period("2026-01"), None)
        .unwrap_err();
    assert_eq!(error.kind(), tallyard::core::ErrorKind::PeriodClosed);
    assert!(ledger.journal().is_empty());
}

#[test]
fn work_continues_in_the_period_after_a_close() {
    let mut ledger = ledger();
    ledger
        .post_rule("sale", usd(500), "early", period("2026-01"), None)
        .unwrap();
    ledger.open_next_period().unwrap();
    ledger.close_period(period("2026-01")).unwrap();
    ledger
        .post_rule("sale", usd(700), "later", period("2026-02"), None)
        .unwrap();
    assert_eq!(ledger.journal().len(), 2);
    ledger.check().unwrap();
}

#[test]
fn posting_into_a_period_that_was_never_opened_is_refused() {
    let mut ledger = ledger();
    assert!(ledger
        .post_rule("sale", usd(500), "stray", period("2026-09"), None)
        .is_err());
}

#[test]
fn a_reversal_cancels_the_entry_it_undoes() {
    let mut ledger = ledger();
    let id = ledger
        .post_rule("sale", usd(2_500), "sale", period("2026-01"), None)
        .unwrap();
    ledger.reverse(id, "cancelled", period("2026-01")).unwrap();
    let balances = ledger.balances().unwrap();
    assert!(balances.require(cash(&ledger)).unwrap().is_zero());
    assert!(!balances.require(cash(&ledger)).unwrap().is_untouched());
    ledger.check().unwrap();
}

#[test]
fn a_reversal_is_filed_against_the_period_it_was_made_in() {
    let mut ledger = ledger();
    let id = ledger
        .post_rule("sale", usd(2_500), "sale", period("2026-01"), None)
        .unwrap();
    ledger.open_next_period().unwrap();
    let reversal = ledger.reverse(id, "cancelled", period("2026-02")).unwrap();
    assert_eq!(ledger.periods().period_of(id), Some(period("2026-01")));
    assert_eq!(
        ledger.periods().period_of(reversal),
        Some(period("2026-02"))
    );
}

#[test]
fn a_multi_line_entry_balances_across_three_accounts() {
    let mut ledger = ledger();
    let draft = EntryDraft::new("sale less fee")
        .with(Posting::debit(cash(&ledger), usd(9_700), "net").unwrap())
        .with(Posting::debit(fees(&ledger), usd(300), "fee").unwrap())
        .with(Posting::credit(sales(&ledger), usd(10_000), "gross").unwrap());
    ledger.post(draft, period("2026-01")).unwrap();
    let trial = ledger.trial_balance().unwrap();
    assert_eq!(
        trial.total(Currency::USD, Side::Debit).unwrap(),
        usd(10_000)
    );
    assert!(trial.is_balanced().unwrap());
}

#[test]
fn an_unbalanced_entry_never_reaches_the_journal() {
    let mut ledger = ledger();
    let draft = EntryDraft::new("wrong")
        .with(Posting::debit(cash(&ledger), usd(100), "").unwrap())
        .with(Posting::credit(sales(&ledger), usd(90), "").unwrap());
    assert!(ledger.post(draft, period("2026-01")).is_err());
    assert!(ledger.journal().is_empty());
    assert!(ledger
        .periods()
        .require(period("2026-01"))
        .unwrap()
        .is_empty());
}

#[test]
fn a_repeated_reference_is_refused_and_changes_nothing() {
    let mut ledger = ledger();
    let reference = Reference::new("invoice/1").unwrap();
    ledger
        .post_rule(
            "sale",
            usd(500),
            "first",
            period("2026-01"),
            Some(reference.clone()),
        )
        .unwrap();
    assert!(ledger
        .post_rule(
            "sale",
            usd(600),
            "again",
            period("2026-01"),
            Some(reference)
        )
        .is_err());
    assert_eq!(ledger.journal().len(), 1);
    ledger.check().unwrap();
}

#[test]
fn a_hold_reduces_what_is_available_without_touching_the_balance() {
    let mut ledger = ledger();
    ledger
        .post_rule("sale", usd(10_000), "funding", period("2026-01"), None)
        .unwrap();
    let before = ledger.balances().unwrap().digest();
    ledger.place_hold(cash(&ledger), usd(4_000), None).unwrap();
    let view = ledger.available(cash(&ledger)).unwrap();
    assert_eq!(view.balance(), usd(10_000));
    assert_eq!(view.reserved(), usd(4_000));
    assert_eq!(view.available(), usd(6_000));
    assert_eq!(ledger.balances().unwrap().digest(), before);
}

#[test]
fn capturing_a_hold_frees_the_reservation() {
    let mut ledger = ledger();
    ledger
        .post_rule("sale", usd(10_000), "funding", period("2026-01"), None)
        .unwrap();
    let hold = ledger.place_hold(cash(&ledger), usd(4_000), None).unwrap();
    ledger.capture_hold(hold, usd(3_500)).unwrap();
    assert_eq!(
        ledger.available(cash(&ledger)).unwrap().available(),
        usd(10_000)
    );
}

#[test]
fn releasing_a_hold_frees_the_reservation_too() {
    let mut ledger = ledger();
    ledger
        .post_rule("sale", usd(10_000), "funding", period("2026-01"), None)
        .unwrap();
    let hold = ledger.place_hold(cash(&ledger), usd(4_000), None).unwrap();
    ledger.release_hold(hold).unwrap();
    assert!(ledger
        .available(cash(&ledger))
        .unwrap()
        .reserved()
        .is_zero());
}

#[test]
fn a_hold_against_a_parent_account_is_refused() {
    let mut ledger = ledger();
    let assets = ledger.chart().by_code_text("1000").unwrap().id();
    assert!(ledger.place_hold(assets, usd(100), None).is_err());
}

#[test]
fn a_rule_pointing_at_a_parent_account_is_refused_when_defined() {
    let mut ledger = ledger();
    assert!(ledger.define_rule("bad", "1000", "4000", "").is_err());
}

#[test]
fn every_action_leaves_a_trail_record() {
    let mut ledger = ledger();
    let before = ledger.trail().len();
    let id = ledger
        .post_rule("sale", usd(500), "sale", period("2026-01"), None)
        .unwrap();
    let hold = ledger.place_hold(cash(&ledger), usd(100), None).unwrap();
    ledger.release_hold(hold).unwrap();
    ledger.reverse(id, "undo", period("2026-01")).unwrap();
    assert_eq!(ledger.trail().len(), before + 4);
    ledger.trail().verify().unwrap();
}

#[test]
fn the_trail_records_the_subject_of_each_action() {
    let mut ledger = ledger();
    let id = ledger
        .post_rule("sale", usd(500), "sale", period("2026-01"), None)
        .unwrap();
    let about = ledger.trail().about(&id.to_string());
    assert_eq!(about.len(), 1);
    assert_eq!(about[0].kind(), tallyard::audit::AuditKind::EntryPosted);
}

#[test]
fn closing_a_period_records_how_much_was_filed() {
    let mut ledger = ledger();
    ledger
        .post_rule("sale", usd(500), "sale", period("2026-01"), None)
        .unwrap();
    ledger.close_period(period("2026-01")).unwrap();
    let closed = ledger
        .trail()
        .by_kind(tallyard::audit::AuditKind::PeriodClosed);
    assert_eq!(closed.len(), 1);
    assert_eq!(closed[0].detail(), "1 entries");
}

#[test]
fn a_whole_session_replays_to_the_same_fingerprint() {
    let build = || {
        let mut ledger = ledger();
        ledger
            .post_rule("sale", usd(10_000), "first", period("2026-01"), None)
            .unwrap();
        let hold = ledger.place_hold(cash(&ledger), usd(2_000), None).unwrap();
        ledger.capture_hold(hold, usd(1_500)).unwrap();
        ledger.open_next_period().unwrap();
        ledger.close_period(period("2026-01")).unwrap();
        ledger
            .post_rule("sale", usd(750), "second", period("2026-02"), None)
            .unwrap();
        ledger
    };
    let left = build();
    let right = build();
    assert_eq!(left.digest(), right.digest());
    left.check().unwrap();
}

#[test]
fn a_different_order_of_work_gives_a_different_fingerprint() {
    let mut forward = ledger();
    forward
        .post_rule("sale", usd(100), "a", period("2026-01"), None)
        .unwrap();
    forward
        .post_rule("sale", usd(200), "b", period("2026-01"), None)
        .unwrap();
    let mut backward = ledger();
    backward
        .post_rule("sale", usd(200), "b", period("2026-01"), None)
        .unwrap();
    backward
        .post_rule("sale", usd(100), "a", period("2026-01"), None)
        .unwrap();
    assert_ne!(forward.digest(), backward.digest());
}

#[test]
fn a_refused_call_leaves_the_fingerprint_alone() {
    let mut ledger = ledger();
    ledger
        .post_rule("sale", usd(100), "a", period("2026-01"), None)
        .unwrap();
    let before = ledger.digest();
    assert!(ledger
        .post_rule("sale", usd(100), "a", period("2026-09"), None)
        .is_err());
    assert!(ledger.place_hold(cash(&ledger), usd(0), None).is_err());
    assert_eq!(ledger.digest(), before);
}

#[test]
fn the_trial_balance_renders_a_line_per_leaf_plus_a_total() {
    let mut ledger = ledger();
    ledger
        .post_rule("sale", usd(1_234), "sale", period("2026-01"), None)
        .unwrap();
    let trial = ledger.trial_balance().unwrap();
    let rendered = trial.render();
    let lines: Vec<&str> = rendered.lines().collect();
    assert_eq!(lines.len(), 5);
    assert_eq!(lines[0], "1000.10 Cash 12.34 0.00");
    assert_eq!(lines[4], "total USD 12.34 12.34");
}

#[test]
fn a_reconciliation_matches_a_statement_against_the_journal() {
    let mut ledger = ledger();
    let reference = Reference::new("bank/77").unwrap();
    ledger
        .post_rule(
            "sale",
            usd(4_200),
            "deposit",
            period("2026-01"),
            Some(reference.clone()),
        )
        .unwrap();
    let mut statement = tallyard::recon::Statement::new(cash(&ledger), Currency::USD);
    statement
        .add(usd(4_200), "incoming wire", Some(reference))
        .unwrap();
    let report = tallyard::recon::reconcile(&statement, ledger.journal()).unwrap();
    assert!(report.is_clean());
    assert_eq!(report.matches().len(), 1);
    assert_eq!(
        report.matches()[0].basis(),
        tallyard::recon::MatchBasis::Reference
    );
}

#[test]
fn a_statement_line_the_ledger_never_saw_is_reported() {
    let ledger = ledger();
    let mut statement = tallyard::recon::Statement::new(cash(&ledger), Currency::USD);
    statement.add(usd(999), "mystery", None).unwrap();
    let report = tallyard::recon::reconcile(&statement, ledger.journal()).unwrap();
    assert!(!report.is_clean());
    assert_eq!(report.unmatched_lines().len(), 1);
}

#[test]
fn converting_between_two_ledger_currencies_uses_the_quoted_rate() {
    let mut table = tallyard::fx::RateTable::new();
    table
        .insert(tallyard::fx::Rate::new(Currency::USD, Currency::EUR, 9, 10).unwrap())
        .unwrap();
    let converted = tallyard::fx::convert(
        &table,
        usd(10_000),
        Currency::EUR,
        tallyard::core::Rounding::HalfEven,
    )
    .unwrap();
    assert_eq!(converted.to(), Money::new(9_000, Currency::EUR));
    assert!(!converted.was_inverted());
}
