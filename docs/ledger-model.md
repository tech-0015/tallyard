# The ledger model

## Accounts

An account has a hierarchical code — `1000`, `1000.100`, `1000.100.10` — and
the dots are load-bearing. A code's parent is its code with the last segment
removed, so the tree is implied by the naming rather than stored beside it and
the two can never disagree.

Only leaves may be posted to. A parent exists to be summed, and posting to one
would double-count it the moment anything adds a subtree up. `Chart::open`
enforces that a child agrees with its parent about class and currency, which is
what makes such a sum mean something.

Codes sort segment by segment, numerically when both segments are digits.
Plain string ordering puts `1000.10` before `1000.9`, and a trial balance in
that order looks broken to everyone who reads it.

## Entries

An entry is a memo, an optional reference, and two or more postings. A posting
carries a magnitude and a side, never a signed amount — a credit of five, not a
debit of minus five. It is the encoding accountants read, and it means the
ledger never has to guess whether a negative debit was a credit or a correction.

Entries balance **per currency**. A draft that debits ten dollars and credits a
thousand yen is not balanced merely because two amounts are present; there is
no rate at this layer, so the only entry that balances across currencies is one
that balances in each of them.

## Corrections

Nothing is ever edited or removed. Undoing an entry means recording a second
one with every line flipped, which cancels arithmetically — so no balance
calculation needs to know that anything unusual happened, and
`BalanceBook::of` has no special cases.

An entry may be reversed once, and a reversal may not itself be reversed. The
second rule is the one worth knowing: without it, a pair could be undone and
redone forever and "is this entry in force?" would stop being answerable by
looking at the entry.

## Balances

Balances are folded from the journal on demand and cached nowhere. Both sides
are kept apart rather than netted: a trial balance needs its own columns, and
an account that has moved a million in each direction is a different thing from
one that has never been touched.

`net` is debits minus credits. `natural` flips the sign for credit-side classes
so an asset with more debits and a liability with more credits both report a
positive figure. `natural` is what a statement prints; `net` is what arithmetic
uses.

## Holds

A hold reserves part of a balance without posting anything. Nothing has moved,
so the journal stays untouched until the hold is captured and the real entry is
written.

The number a caller may spend is not the balance — it is the balance less
outstanding holds, and `tallyard_hold::available` is the only place that
answers it. A hold is captured at most once; capturing less than the whole
amount releases the difference, because an authorization settled for less is
finished, not partly outstanding.

## Periods

A period is a calendar month, and the caller says which one an entry belongs
to. Closing a period makes it final; a correction then has to go into a later
period where it will be visible.

Periods close in order. Closing March while February is still open would leave
a hole that every later rule would have to reason about, and there is no
reading of the books in which that hole is useful.
