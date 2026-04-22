# 12. Revalue foreign currency balances

*Area: `tallyard-fx`*

## Current behaviour

Accounts are kept in one currency each and nothing brings them together. A ledger with EUR and USD accounts has two trial balances and no answer for what it is worth.

## Desired behaviour

A revaluation that converts every balance into one reporting currency at a stated rate table, and reports the difference from the last revaluation as a gain or loss.

## Required edge cases

- An account already in the reporting currency is not converted.
- A currency the table cannot reach is reported, not skipped.
- The gain and the loss must not both be non-zero for one account.

## Compatibility

Nothing about single-currency reporting changes.

## Acceptance invariant

A revaluation at the same rates twice reports no second gain.
