# 02. Deactivate a whole branch at once

*Area: `tallyard-chart`*

## Current behaviour

`Chart::deactivate` touches the named account only. Closing a business line means deactivating each leaf under it by hand, and missing one leaves a postable account under a dead parent.

## Desired behaviour

Deactivating a parent stops its whole subtree accepting postings, and reactivating reports what it brought back.

## Required edge cases

- Deactivating a leaf behaves exactly as it does now.
- A subtree already deactivated is not counted twice.
- Reactivating a parent must not revive a child that was deactivated on its own beforehand.

## Compatibility

`is_postable` keeps its current meaning for leaves.

## Acceptance invariant

After deactivating a root, no account under it is postable.
