# 19. Match one line against several entries

*Area: `tallyard-recon`*

## Current behaviour

Every match is one line to one entry. A daily sweep that lands as a single statement line covering fourteen entries cannot be matched at all.

## Desired behaviour

A line may claim a group of entries whose movements sum to it, with the group reported so it can be checked.

## Required edge cases

- One-to-one matching is tried first and still wins.
- A group must be minimal: no proper subset may also sum to the line.
- Groups must resolve deterministically when several exist.
- An entry may belong to at most one group.

## Compatibility

Existing one-to-one matches keep the same basis.

## Acceptance invariant

Every group's movements sum exactly to its line.
