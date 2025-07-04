# Development

## The loop

```
cargo test --workspace
cargo clippy --workspace --all-targets -- -D warnings
cargo fmt --all -- --check
```

The workspace has no dependencies, so a clean build is fast and an offline
build works. If `cargo build --offline` ever stops working, something has
gained a dependency and should not have.

## Regenerating

Two directories are generated and must not be hand-edited:

```
python3 scripts/generate_corpus.py       # crates/tallyard-corpus/src/books
python3 scripts/generate_challenges.py   # docs/challenges
cargo fmt --all
```

The `cargo fmt` is part of the step, not an afterthought. `generate_corpus.py`
writes one struct literal per line and rustfmt expands each into six, so the
form in the repository is the formatted one and a bare regeneration always
looks like a four-hundred-thousand-line diff.

Both generators are seeded, so a regeneration with no source change produces no
diff at all. The `generated` workflow checks exactly that on every push — a
generator that is not reproducible makes every future diff unreadable.

## Test conventions

Unit tests live beside the code in a `mod tests`. Integration tests that need
more than one crate live in `crates/tallyard/tests/workflow.rs`.

Test names are full sentences with no `test_` prefix. The name is the failure
message, and it should say what the ledger is supposed to do, not what the test
does: `a_rejected_batch_does_not_consume_identifiers`, not
`test_batch_rejection`.

Each behaviour gets its own test rather than one test with six assertions. When
a change breaks four of them, four names tell you what you broke; one name
tells you nothing.

## Adding a crate

Sibling crates in the middle layer must not depend on each other — see
`docs/architecture.md`. If two of them need to know about each other, the thing
that needs both belongs in `tallyard`.

Module names must be unique across the workspace. `cargo test --workspace
--lib` puts every crate's unit tests into one flat namespace, so a module named
`entry` in two crates produces two sets of tests that are hard to tell apart.
Prefix where a plain name would collide: `chart_tree`, `journal_log`,
`stream_entry`.

## Before you add state to `Ledger`

Add it to `Ledger::digest` at the same time. The replay test compares digests
of two identical sessions, so state that is not in the digest is state the
replay test does not cover, and nothing will tell you.
