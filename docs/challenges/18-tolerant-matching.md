# 18. Match within a tolerance

*Area: `tallyard-recon`*

## Current behaviour

A statement line matches an entry only on an exact amount. A payment that arrived a few units light because of an intermediary fee stays unmatched forever.

## Desired behaviour

Matching accepts a stated tolerance, reports the difference on each match, and still prefers an exact match when one exists.

## Required edge cases

- A zero tolerance must behave exactly as matching does now.
- An exact match always beats a tolerated one.
- Two candidates inside the tolerance stay ambiguous.
- The tolerance is compared on magnitude, so it is symmetric.

## Compatibility

Reference matching is unaffected.

## Acceptance invariant

Every reported difference is within the tolerance.
