# 07. Ask for a balance as at a period

*Area: `tallyard-balance`*

## Current behaviour

`BalanceBook::of` folds the whole journal. Every report is therefore a report of today, and comparing March with February means rebuilding a ledger with fewer entries.

## Desired behaviour

Balances folded from only the entries filed against periods up to and including a given one.

## Required edge cases

- A period with nothing filed against it repeats the period before.
- A period before anything was filed gives zeroes, not an error.
- An entry never filed against a period must not be counted.
- The latest period must agree with the unfiltered fold.

## Compatibility

The unfiltered fold keeps its current signature.

## Acceptance invariant

Folding to the last open period equals folding everything.
