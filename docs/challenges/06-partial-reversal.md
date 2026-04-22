# 06. Reverse part of an entry

*Area: `tallyard-journal`*

## Current behaviour

`reverse` mirrors every line. A customer who returns half an order has to have the whole entry reversed and a new one written, which loses the link between the two.

## Desired behaviour

A reversal for a stated amount, mirroring the entry proportionally, with the original left partly in force and still reversible for the remainder.

## Required edge cases

- Reversing the full amount behaves exactly as `reverse` does now.
- Reversing more than remains is refused.
- The proportional split must sum back to the amount reversed.
- An entry may be partly reversed several times.

## Compatibility

Existing full reversals keep their shape and their status transitions.

## Acceptance invariant

The reversed amounts of an entry never exceed it.
