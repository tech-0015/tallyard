# 05. Post several entries as one unit

*Area: `tallyard-journal`*

## Current behaviour

Entries go in one at a time. A payroll run that fails halfway leaves the journal half-written, and the only way back is a reversal per entry.

## Desired behaviour

A batch of drafts is validated as a whole and either every entry is recorded or none is.

## Required edge cases

- An empty batch succeeds and changes nothing.
- A rejected batch consumes no identifiers.
- Two drafts in one batch sharing a reference are refused.
- The batch is validated against the chart as it is at the start.

## Compatibility

Single posting keeps its current signature and behaviour.

## Acceptance invariant

After a refused batch the journal digest is unchanged.
