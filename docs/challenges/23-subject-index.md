# 23. Find everything about one subject quickly

*Area: `tallyard-audit`*

## Current behaviour

`AuditTrail::about` scans every record. On a trail with a hundred thousand records that is the slowest thing in any report that touches it.

## Desired behaviour

An index from subject to positions, kept as records are appended, with the same answers as the scan.

## Required edge cases

- A subject with no records answers empty.
- The index must survive a restore from records.
- Positions come back oldest first, as the scan does.

## Compatibility

`about` keeps its signature and its ordering.

## Acceptance invariant

The index and a full scan agree for every subject in the trail.
