# 17. Post a settled batch

*Area: `tallyard-settle`*

## Current behaviour

Settling a batch marks instructions settled. Turning that into entries is left to the caller, so a settled batch and the journal can disagree about what happened.

## Desired behaviour

Settling writes one entry per party obligation into a stated period, all or nothing.

## Required edge cases

- A closed period refuses the whole settlement.
- A party that nets to nothing produces no entry.
- A failure part way through must leave every instruction open.

## Compatibility

A batch settled without a period keeps its current behaviour.

## Acceptance invariant

The entries written by a settlement net to the batch's net on the settlement account.
