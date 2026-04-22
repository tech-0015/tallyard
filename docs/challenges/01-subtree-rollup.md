# 01. Roll balances up the chart

*Area: `tallyard-balance`*

## Current behaviour

`BalanceBook` keys everything by account and nothing sums a subtree. A caller that wants total assets has to walk `Chart::descendants` itself and add the leaves up, which several callers now do slightly differently.

## Desired behaviour

A rolled-up figure for any account: its own movement plus every descendant's, in one call, with the class and currency checks that make the sum mean something.

## Required edge cases

- A leaf rolls up to exactly its own balance.
- A parent with no children rolls up to zero, not to an error.
- Rolling up an account that is not in the chart is refused.
- A subtree spanning two currencies has no single total and must say so rather than adding minor units together.

## Compatibility

Per-account balances keep their current values. Nothing that reads `AccountBalance` today should have to change.

## Acceptance invariant

The rollup of every root, added together, equals the total of every leaf.
