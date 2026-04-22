# 24. Let a rule describe more than two lines

*Area: `tallyard-chart`*

## Current behaviour

A rule is one debit and one credit. A sale that also books tax and a processing fee needs three rules and a caller that knows to use all three together.

## Desired behaviour

A rule may carry several legs, each with a share of the amount, and produce a balanced draft in one call.

## Required edge cases

- Shares must be split exactly, with no unit lost.
- A rule whose legs do not balance is refused when defined.
- A two-leg rule behaves exactly as rules do now.
- The remainder from an uneven split goes somewhere stated, not wherever the iteration happened to end.

## Compatibility

Existing two-leg rules keep their current definition syntax and resolution.

## Acceptance invariant

A draft built from a rule always balances.
