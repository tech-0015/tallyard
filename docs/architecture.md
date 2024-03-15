# Architecture

The workspace is a stack. Each crate depends only on the ones below it, and the
dependency edges are the whole design: if a change makes you want to add an
edge that points sideways or upward, the change is in the wrong crate.

```
                      tallyard-cli
                           |
                        tallyard
      _____________________|______________________
     |        |        |        |        |        |
  settle    hold     recon   period    audit     fx
     |        |        |        |        |        |
     +--------+--- balance ----+--------+        |
                     |                           |
                  journal                        |
                     |                           |
                   chart                         |
                     |___________________________|
                                |
                              core
```

## What each layer knows

**core** knows about money and nothing else. It has no idea what an account is.
Everything above it uses its `Money`, `Currency`, identifiers, `Rounding` and
`Digest`, and nothing in it can be made to depend on anything above.

**chart** knows which accounts exist and how they nest. It is the only place
that decides whether an account may be posted to — `require_postable` is the
single gate, and journal, hold and settle all go through it rather than each
having an opinion about parents and inactive accounts.

**journal** knows how entries are built and recorded. It validates against the
chart and refuses anything that does not balance per currency. Once an entry is
in, it is never edited; a correction is another entry.

**balance** knows how to fold entries into figures. It caches nothing. Asking
for a balance replays the journal, which is slower than keeping a running total
and removes the entire class of bug where the total and the entries disagree.

**fx**, **hold**, **recon**, **period** and **audit** are siblings. None of
them depends on another, which is why they can be reasoned about one at a time.
`hold` reads balances, `recon` reads the journal, `period` records which entries
were filed where, and `audit` records that any of it happened.

**tallyard** is the only place that knows about all of them at once, and the
only place that enforces rules spanning two books — an entry lands in an open
period, a capture leaves a trail record. `Ledger::check` is the assertion that
those cross-book invariants still hold.

## Why the sibling layer is flat

An earlier arrangement had `period` depend on `hold` so that a close could
sweep expired holds. It meant a change to hold expiry could break period
closing, and the two have nothing to do with each other in anyone's mental
model. Anything that genuinely needs both goes in `tallyard`, where the
coupling is visible.

## Where the corpus fits

`tallyard-corpus` sits off to one side and nothing depends on it except its own
tests. It is a body of generated chart and rule shapes, and its job is to run
the chart and rule loaders against combinations nobody would think to write by
hand — every account class, every minor-unit exponent, every rule direction.
