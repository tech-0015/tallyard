# 09. Put two periods side by side

*Area: `tallyard-balance`*

## Current behaviour

A trial balance covers one span. Comparing periods means producing two reports and diffing them by eye.

## Desired behaviour

A report carrying two columns per account — the period asked for and the one before — plus the movement between them.

## Required edge cases

- An account that only exists in the later period shows zero, not a missing row.
- The earliest period compares against zeroes.
- Movement is the difference, computed once, not two subtractions that can disagree.

## Compatibility

Single-period reports are unchanged.

## Acceptance invariant

The movement column sums to the difference between the two totals lines.
