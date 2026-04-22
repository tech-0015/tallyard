# 15. Post a capture into the journal

*Area: `tallyard-hold`*

## Current behaviour

Capturing a hold changes the hold book and nothing else. The entry that records the money actually moving is written by the caller, and the two can drift apart.

## Desired behaviour

Capturing takes a rule name and a period and writes the entry itself, linking the hold to the entry both ways.

## Required edge cases

- A capture into a closed period is refused and captures nothing.
- A capture whose rule does not resolve is refused and captures nothing.
- The entry amount is the captured amount, not the hold amount.

## Compatibility

Captures without a rule keep working and write no entry.

## Acceptance invariant

Every captured hold with a rule has exactly one entry, and that entry's amount matches the capture.
