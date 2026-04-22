# 14. Capture a hold more than once

*Area: `tallyard-hold`*

## Current behaviour

`capture` closes the hold and returns the rest. A shipment that goes out in three parts needs three authorizations for what the customer thinks is one.

## Desired behaviour

A hold can be captured repeatedly up to its amount, staying active while anything remains and closing when the caller says it is finished.

## Required edge cases

- The captured total may never exceed the hold.
- A capture of the exact remainder closes the hold.
- Finishing a hold with something uncaptured releases the remainder.
- The reserved figure must fall as captures land.

## Compatibility

A single full capture behaves exactly as it does now.

## Acceptance invariant

Captured plus returned always equals the hold amount once it is closed.
