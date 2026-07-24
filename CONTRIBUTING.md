# Contributing

## Before you open a pull request

```
cargo fmt --all -- --check
cargo clippy --workspace --all-targets -- -D warnings
cargo test --workspace
```

All three are enforced. Clippy runs with warnings denied because a warning
nobody fixes is a warning everybody learns to scroll past.

## House rules

**No dependencies.** The workspace has none and we would like to keep it that
way. If you genuinely need one, open an issue first and say what it buys us
that fifty lines would not.

**No floating point, no clocks, no hash maps.** See `docs/determinism.md`.
These are not style preferences; the replay tests and the audit chain both
depend on them.

**Test names are sentences.** `a_rejected_batch_does_not_consume_identifiers`,
not `test_batch_2`. When a test fails at three in the morning the name is the
first thing anybody reads.

**Errors say what happened.** `LedgerError` variants carry the detail —
which account, which reference, how much it was out by. A bare
`InvalidInput` with no message is not acceptable.

## Generated code

`crates/tallyard-corpus/src/books` and `docs/challenges` are generated. Change
the generator in `scripts/`, run it, then run `cargo fmt --all`, and commit the
result. A hand-edit will be overwritten the next time somebody regenerates.

The formatting step is not optional. The corpus generator emits compact struct
literals and rustfmt expands them, so the committed form is the formatted one.
Skip it and the `generated` workflow will tell you the generator no longer
reproduces its own output, which is true but not for the reason it sounds
like.
