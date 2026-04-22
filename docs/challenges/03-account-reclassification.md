# 03. Move an account to a new code

*Area: `tallyard-chart`*

## Current behaviour

An account's code is fixed when it is opened. A misfiled account has to be closed and reopened, which breaks every report that compares two periods.

## Desired behaviour

An account can be moved to a free code, taking its descendants with it, keeping its identifier and its history.

## Required edge cases

- Moving onto an occupied code is refused.
- Moving an account under a parent of a different class or currency is refused.
- Moving an account under one of its own descendants is refused.
- The journal is not rewritten: entries reference identifiers.

## Compatibility

Identifiers never change, so balances survive a move.

## Acceptance invariant

A move followed by the inverse move leaves the chart digest where it started.
