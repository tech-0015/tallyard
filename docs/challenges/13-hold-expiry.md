# 13. Age holds out

*Area: `tallyard-hold`*

## Current behaviour

A hold stays active until somebody captures or releases it. An authorization nobody followed up on reserves funds forever.

## Desired behaviour

A hold carries a lifetime in sequence positions, and a sweep closes every hold that has outlived it, reporting how many and how much it freed.

## Required edge cases

- A hold expiring exactly at the sweep position is expired.
- A sweep with nothing to do succeeds and frees nothing.
- An expired hold can no longer be captured.
- Sweeping twice at the same position frees nothing the second time.

## Compatibility

Holds without a lifetime never expire, as now.

## Acceptance invariant

After a sweep, no active hold is older than the lifetime.
