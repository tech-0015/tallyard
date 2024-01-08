# tallyard

A double-entry ledger and settlement core, in Rust, with no dependencies.

Tallyard is the accounting engine behind our settlement stack. It holds a chart
of accounts, an append-only journal, authorization holds, settlement
instructions, accounting periods and an audit trail, and it answers the
questions those things exist to answer: what is this account's balance, what is
actually spendable, does the statement the bank sent us agree with what we
think happened, and can we still prove it a year later.

## What it is not

It is not a database and it does not talk to one. Everything lives in memory
behind plain values, and persistence is the caller's problem. That is
deliberate: the hard part of a ledger is the arithmetic and the invariants, and
mixing those with storage is how both end up wrong.

## The three rules

Everything in the workspace holds to three properties, and most of the design
falls out of them.

**No floating point.** Amounts are an integer count of minor units with the
currency attached. A ledger that cannot say whether two balances are equal is
not a ledger.

**No clocks.** Nothing reads the wall clock or a random number source. When
something has to be ordered, it carries a sequence number; when something has
to belong to a month, the caller says which month. Two ledgers fed the same
calls produce the same fingerprint, which is how the replay tests work.

**No hash maps.** Every collection that is iterated is a `BTreeMap` or a `Vec`.
A trial balance that comes out in a different order on two machines is worse
than useless.

## Layout

| Crate | What it holds |
| --- | --- |
| `tallyard-core` | Money, currencies, identifiers, rounding, digests |
| `tallyard-chart` | The chart of accounts and named posting rules |
| `tallyard-journal` | Postings, entry drafts, the journal, reversals |
| `tallyard-balance` | Balance accumulation and the trial balance |
| `tallyard-fx` | Exchange rates and integer-exact conversion |
| `tallyard-hold` | Authorization holds and the spendable balance |
| `tallyard-settle` | Settlement instructions and batches |
| `tallyard-recon` | Matching external statements against the journal |
| `tallyard-period` | Accounting periods and closing them |
| `tallyard-audit` | The audit trail and its hash chain |
| `tallyard-corpus` | Generated chart and rule shapes, for coverage |
| `tallyard` | The assembled `Ledger` |
| `tallyard-cli` | A line-oriented front end |

## Getting started

```
cargo test --workspace
cargo run -p tallyard-cli -- docs/examples/january.tal
```

The CLI reads a session script and prints what it did. `docs/examples` has a
couple of them; they are the worked examples from `docs/ledger-model.md`.

## Working on it

`docs/architecture.md` explains how the crates fit together and
`docs/determinism.md` explains the three rules above in more detail — read that
one before adding a dependency or a cache.

`docs/challenges/` is a list of gaps we have already run into and written down.
If you are looking for something to pick up, start there.
