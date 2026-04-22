# 08. Show parents in the trial balance

*Area: `tallyard-balance`*

## Current behaviour

The trial balance lists leaves. Anyone reading it has to know the chart to see which leaves belong together, and the totals line is the only aggregate on the page.

## Desired behaviour

An optional rolled-up rendering that shows each parent with the sum of its subtree, indented under its own parent, with leaves still shown.

## Required edge cases

- A parent row must not be double-counted in the totals.
- Indentation follows code depth, not row order.
- A chart of only leaves renders exactly as it does now.

## Compatibility

The flat rendering stays available and unchanged.

## Acceptance invariant

The totals line is the same in both renderings.
