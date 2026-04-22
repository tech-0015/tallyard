# 25. Query the journal without walking it

*Area: `tallyard-journal`*

## Current behaviour

`entries_for` filters every entry, and every other question — by reference prefix, by amount, by period — has no answer at all except a loop at the call site.

## Desired behaviour

A small query describing what to look for, applied in one pass, with results in journal order.

## Required edge cases

- An empty query matches everything.
- Conditions combine as an and, not an or.
- A query matching nothing returns empty rather than failing.
- Results stay in journal order whatever the conditions.

## Compatibility

`entries_for` and `postings_for` keep working.

## Acceptance invariant

Any query's results are a subset of the journal, in the same relative order.
