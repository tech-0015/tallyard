# 21. Carry balances into a new period

*Area: `tallyard-period`*

## Current behaviour

Periods are only a filing label. Opening one starts no balances, so a period-scoped report has to re-read every entry ever written.

## Desired behaviour

Opening a period records the closing balance of every permanent account as its opening balance, and reports them.

## Required edge cases

- The first period opens with nothing.
- Opening a period before the previous one is closed is refused.
- Temporary accounts open at zero.
- An account opened mid-period has no opening balance.

## Compatibility

Filing and closing keep their current behaviour.

## Acceptance invariant

A period's opening balances equal the previous period's closing balances for every permanent account.
