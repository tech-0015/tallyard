# 22. Write the audit trail out and read it back

*Area: `tallyard-audit`*

## Current behaviour

`AuditTrail::restored` takes records that must have come from somewhere, and there is no supported way to get them there. In practice the trail cannot leave the process.

## Desired behaviour

A canonical text form for the whole trail, and a reader that rebuilds it and verifies the chain as it goes.

## Required edge cases

- An empty trail round-trips.
- A record whose subject contains a separator round-trips.
- A truncated export is refused rather than half-read.
- A record with a link that does not reproduce is refused at that record, naming it.

## Compatibility

The in-memory trail and its head are unchanged.

## Acceptance invariant

Export then import reproduces the same head.
