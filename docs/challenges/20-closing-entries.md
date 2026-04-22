# 20. Sweep income into retained earnings at close

*Area: `tallyard-period`*

## Current behaviour

Closing a period marks it final and nothing else. Revenue and expense accounts carry their balances into the next period, so a year's income statement is the sum of every year that came before.

## Desired behaviour

Closing writes the entries that take every temporary account to zero against a stated retained earnings account.

## Required edge cases

- A temporary account already at zero produces no line.
- A period with no temporary movement writes no entry at all.
- The closing entry is filed against the period being closed.
- Permanent accounts are untouched.

## Compatibility

Closing without a retained earnings account keeps its current behaviour.

## Acceptance invariant

After a close, every temporary account's balance up to that period is zero.
