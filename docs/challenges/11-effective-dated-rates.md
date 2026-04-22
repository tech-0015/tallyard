# 11. Keep a rate's history

*Area: `tallyard-fx`*

## Current behaviour

A pair may be quoted once. Loading tomorrow's rates means throwing yesterday's away, so a conversion done last month cannot be reproduced.

## Desired behaviour

A pair carries a run of rates, each effective from a period, and conversion takes the period it is being done for.

## Required edge cases

- A conversion before the earliest rate is refused.
- A rate effective in the same period as another replaces it rather than sitting alongside.
- Rates are looked up by the latest effective period not after the one asked for.

## Compatibility

A table with one rate per pair behaves as it does now.

## Acceptance invariant

Converting for a past period reproduces exactly what that period produced.
