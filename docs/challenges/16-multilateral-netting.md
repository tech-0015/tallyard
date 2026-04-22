# 16. Net a batch down to what must move

*Area: `tallyard-settle`*

## Current behaviour

A batch reports gross receivable and gross payable. Ten instructions with one counterparty settle as ten movements, when one would do.

## Desired behaviour

A batch produces one net obligation per party — who pays whom and how much — with parties that net to nothing left out.

## Required edge cases

- A party whose instructions cancel exactly is omitted.
- Obligations are reported in a deterministic order.
- A batch with one instruction produces one obligation.
- The direction must be stated, not inferred from a sign the caller has to interpret.

## Compatibility

Gross totals stay available and unchanged.

## Acceptance invariant

The net obligations sum to the batch's net.
