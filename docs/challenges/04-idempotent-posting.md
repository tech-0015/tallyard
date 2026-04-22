# 04. Make posting safe to retry

*Area: `tallyard-journal`*

## Current behaviour

`Journal::post` refuses a reference it has already seen. A caller whose network dropped between sending and hearing back cannot tell a retry from a genuine duplicate, so it either risks a second entry or gives up.

## Desired behaviour

Reposting an identical draft under a reference already recorded returns the original entry and records nothing new. A draft that differs under the same reference is still refused.

## Required edge cases

- Identity has to cover every line, in order, and the memo.
- A retry must not consume an identifier.
- A retry must not add an audit record.
- A reference used by a reversal is still taken.

## Compatibility

A first posting behaves exactly as it does now.

## Acceptance invariant

Posting the same draft twice leaves the same journal digest as posting it once.
