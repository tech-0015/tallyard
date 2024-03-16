# Determinism

Three rules hold everywhere in the workspace. They are load-bearing: the replay
tests, the audit chain and the reconciliation all assume them, and a change
that breaks one will not fail loudly, it will fail on somebody else's machine
next month.

## No floating point

Amounts are `i128` counts of minor units with the currency attached. There is
no `f64` anywhere and there is not going to be.

The obvious reason is that `0.1 + 0.2` is not `0.3`. The less obvious one is
that a ledger's central question is whether two numbers are equal — does this
statement agree with this journal, does this entry balance — and floating point
turns that from a question with an answer into a question about tolerances.

Division is where this gets real. Every operation that divides takes a
`Rounding` and none of them has a default, because the difference between
`HalfUp` and `HalfEven` on a million fee calculations is a number somebody will
eventually ask about. `Money::split` and `rounding::allocate` guarantee the
parts sum back to the whole; if you find yourself dividing by hand and hoping,
use them.

## No clocks

Nothing in the workspace reads the wall clock, and nothing reads a random
number source.

Ordering is carried by `SeqNo`, handed out by whichever log is doing the
recording. Belonging-to-a-month is carried by `PeriodCode`, which the caller
supplies — the ledger has no opinion about what month it is now, and asking it
would make every test depend on when it ran.

This is what makes `Ledger::digest` meaningful. Two ledgers fed the same calls
in the same order produce the same fingerprint, so a replay test is a single
`assert_eq`, and a bug that only shows up on the third run of the day is not a
thing that can happen here.

## No hash maps

Every collection that gets iterated is a `BTreeMap` or a `Vec`.

`HashMap` iteration order depends on the hasher seed, which is randomised per
process. A trial balance built from one would come out in a different order on
every run — and worse, a digest built from one would differ between two
processes holding identical data, which would make the audit chain useless.

Where an order has to be chosen and there is no natural one, it is stated
explicitly and tested: allocation remainders go to the largest discarded
fraction, ties to the earlier entry; reconciliation walks statement lines in
arrival order and candidates in journal order.

## Checking it

`Ledger::check` verifies the chain, the trial balance and the period filing in
one call. The workflow tests call it after every scenario, and the replay test
builds the same session twice and compares digests. If you add state to
`Ledger`, add it to `digest` too, or the replay test will silently stop
covering it.
