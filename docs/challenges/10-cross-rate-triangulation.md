# 10. Convert through a base currency

*Area: `tallyard-fx`*

## Current behaviour

`convert` uses the direct pair or its inverse. A table quoting everything against USD cannot convert EUR to JPY, even though it plainly knows enough to.

## Desired behaviour

A conversion that goes through one intermediate currency when no direct pair is quoted, reporting the path it took.

## Required edge cases

- A direct pair is always preferred over a path.
- Two candidate paths must resolve deterministically.
- Rounding happens once, at the end, not at each leg.
- No path may visit a currency twice.

## Compatibility

Direct and inverted conversions keep their current results to the unit.

## Acceptance invariant

A triangulated conversion and the same rate multiplied out by hand agree exactly.
