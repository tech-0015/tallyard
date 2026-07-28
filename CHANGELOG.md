# Changelog

## 0.11.0

- Reconciliation matches on references before amounts, and reports ambiguity
  rather than guessing between two candidates of the same size.
- Periods must be closed in order.
- `Money::split` and `rounding::allocate` guarantee the parts sum to the whole.

## 0.10.0

- Authorization holds, and `available` as the only answer to "is there enough".
- Settlement instructions carry signed amounts so a batch can report both
  directions.

## 0.9.0

- Audit trail with a hash chain, and `verify` naming the first divergence.
- Accounting periods, and entries filed against them.

## 0.8.0

- Exchange rates as exact ratios; conversion is one integer division.
- Trial balance covers leaves only.

## 0.7.0

- Reversals record the opposite entry rather than editing the original.
- The journal became append-only in earnest: no entry is ever mutated.
