#!/usr/bin/env python3
"""Regenerate the tallyard-corpus book partitions.

The corpus is the set of chart-of-accounts and posting-rule shapes the ledger
is expected to cope with. It is generated rather than hand-written because the
interesting property is coverage, not authorship: every combination of account
class, currency exponent and rule direction should appear somewhere.

Seeded once, so regenerating produces byte-identical output. Run from anywhere:

    python3 scripts/generate_corpus.py
"""
import os
import random

HERE = os.path.dirname(os.path.abspath(__file__))
ROOT = os.path.dirname(HERE)
OUT = os.path.join(ROOT, "crates", "tallyard-corpus", "src", "books")

PARTITIONS = 764
BOOKS_PER_PARTITION = 3
SEED = 20240108

INDUSTRIES = [
    "retail", "wholesale", "freight", "brokerage", "custody", "lending",
    "leasing", "payroll", "treasury", "insurance", "clearing", "escrow",
    "merchant", "remittance", "factoring", "underwriting", "advisory",
    "servicing", "collections", "settlement",
]

REGIONS = [
    "north", "south", "east", "west", "central", "coastal", "inland",
    "metro", "regional", "overseas",
]

CURRENCIES = [
    ("USD", 2), ("EUR", 2), ("GBP", 2), ("CHF", 2), ("JPY", 0), ("KRW", 0),
    ("CLP", 0), ("ISK", 0), ("BHD", 3), ("KWD", 3), ("TND", 3), ("JOD", 3),
    ("CAD", 2), ("AUD", 2), ("SEK", 2), ("NOK", 2), ("BRL", 2), ("MXN", 2),
    ("ZAR", 2), ("INR", 2), ("SGD", 2), ("HKD", 2),
]

ROOTS = [
    ("1000", "asset", "Assets"),
    ("2000", "liability", "Liabilities"),
    ("3000", "equity", "Equity"),
    ("4000", "revenue", "Revenue"),
    ("5000", "expense", "Expenses"),
]

ASSET_LEAVES = [
    "Operating cash", "Reserve cash", "Settlement cash", "Trade receivable",
    "Accrued receivable", "Prepaid expense", "Clearing suspense", "Float",
    "Deposit at bank", "Card receivable", "Intercompany receivable",
]

LIABILITY_LEAVES = [
    "Trade payable", "Accrued payable", "Customer deposit", "Merchant payable",
    "Tax payable", "Deferred revenue", "Settlement payable", "Escrow held",
    "Chargeback reserve", "Interest payable",
]

EQUITY_LEAVES = [
    "Share capital", "Retained earnings", "Current year result",
    "Translation reserve", "Contributed surplus",
]

REVENUE_LEAVES = [
    "Interchange income", "Service fee", "Subscription revenue",
    "Interest income", "Foreign exchange gain", "Late fee", "Recovery income",
    "Commission earned",
]

EXPENSE_LEAVES = [
    "Processing cost", "Network fee", "Bad debt", "Foreign exchange loss",
    "Rent", "Salaries", "Software licence", "Bank charge", "Audit fee",
    "Insurance premium",
]

LEAVES = {
    "asset": ASSET_LEAVES,
    "liability": LIABILITY_LEAVES,
    "equity": EQUITY_LEAVES,
    "revenue": REVENUE_LEAVES,
    "expense": EXPENSE_LEAVES,
}

RULE_SHAPES = [
    ("customer_payment", "asset", "asset", "a customer settled an invoice"),
    ("invoice_raised", "asset", "revenue", "revenue recognised on invoice"),
    ("supplier_bill", "expense", "liability", "a supplier bill arrived"),
    ("supplier_paid", "liability", "asset", "a supplier bill was paid"),
    ("fee_charged", "asset", "revenue", "a fee was charged to a customer"),
    ("fee_incurred", "expense", "asset", "a fee was charged to us"),
    ("deposit_taken", "asset", "liability", "a customer deposit arrived"),
    ("deposit_returned", "liability", "asset", "a customer deposit went back"),
    ("write_off", "expense", "asset", "a receivable was written off"),
    ("recovery", "asset", "revenue", "a written-off amount came back"),
    ("accrual", "expense", "liability", "an expense was accrued"),
    ("release_accrual", "liability", "expense", "an accrual was released"),
    ("capital_injected", "asset", "equity", "capital was contributed"),
    ("interest_earned", "asset", "revenue", "interest was credited to us"),
    ("interest_owed", "expense", "liability", "interest was charged to us"),
]


def slug(text):
    return "".join(character if character.isalnum() else "_" for character in text.lower())


def build_book(rng, index):
    industry = rng.choice(INDUSTRIES)
    region = rng.choice(REGIONS)
    code, exponent = rng.choice(CURRENCIES)
    name = "%s_%s_%04d" % (industry, region, index)

    accounts = []
    by_kind = {}
    for root_code, kind, root_name in ROOTS:
        accounts.append((root_code, root_name, kind, code))
        picks = rng.sample(LEAVES[kind], min(len(LEAVES[kind]), rng.randint(2, 4)))
        leaves = []
        for offset, leaf in enumerate(picks):
            leaf_code = "%s.%02d" % (root_code, (offset + 1) * 10)
            accounts.append((leaf_code, leaf, kind, code))
            leaves.append(leaf_code)
        by_kind[kind] = leaves

    rules = []
    used = set()
    for rule_name, debit_kind, credit_kind, memo in RULE_SHAPES:
        debits = by_kind.get(debit_kind) or []
        credits = by_kind.get(credit_kind) or []
        if not debits or not credits:
            continue
        debit = rng.choice(debits)
        credit = rng.choice(credits)
        if debit == credit:
            continue
        if rule_name in used:
            continue
        used.add(rule_name)
        rules.append((rule_name, debit, credit, memo))

    return name, exponent, accounts, rules


def render_book(name, exponent, accounts, rules, currency):
    lines = []
    lines.append("    BookSpec {")
    lines.append('        name: "%s",' % name)
    lines.append('        currency: "%s",' % currency)
    lines.append("        exponent: %d," % exponent)
    lines.append("        accounts: &[")
    for code, account_name, kind, currency_code in accounts:
        lines.append(
            '            AccountSpec { code: "%s", name: "%s", kind: "%s", currency: "%s" },'
            % (code, account_name, kind, currency_code)
        )
    lines.append("        ],")
    lines.append("        rules: &[")
    for rule_name, debit, credit, memo in rules:
        lines.append(
            '            RuleSpec { name: "%s", debit: "%s", credit: "%s", memo: "%s" },'
            % (rule_name, debit, credit, memo)
        )
    lines.append("        ],")
    lines.append("    },")
    return lines


def main():
    rng = random.Random(SEED)
    if not os.path.isdir(OUT):
        os.makedirs(OUT)

    names = []
    for partition in range(PARTITIONS):
        module = "book_%03d" % partition
        names.append(module)
        lines = [
            "//! Generated by scripts/generate_corpus.py. Do not edit by hand.",
            "",
            "use crate::spec::{AccountSpec, BookSpec, RuleSpec};",
            "",
            "/// The books in this partition.",
            "pub const BOOKS: &[BookSpec] = &[",
        ]
        for slot in range(BOOKS_PER_PARTITION):
            index = partition * BOOKS_PER_PARTITION + slot
            name, exponent, accounts, rules = build_book(rng, index)
            currency = accounts[0][3]
            lines.extend(render_book(name, exponent, accounts, rules, currency))
        lines.append("];")
        lines.append("")
        with open(os.path.join(OUT, module + ".rs"), "w") as handle:
            handle.write("\n".join(lines))

    header = [
        "//! Generated by scripts/generate_corpus.py. Do not edit by hand.",
        "//!",
        "//! One module per partition, and one flat table listing them all.",
        "",
    ]
    for module in names:
        header.append("pub mod %s;" % module)
    header.append("")
    header.append("use crate::spec::BookSpec;")
    header.append("")
    header.append("/// Every partition, in declaration order.")
    header.append("pub const PARTITIONS: &[&[BookSpec]] = &[")
    for module in names:
        header.append("    %s::BOOKS," % module)
    header.append("];")
    header.append("")
    with open(os.path.join(OUT, "mod.rs"), "w") as handle:
        handle.write("\n".join(header))

    print("wrote %d partitions to %s" % (PARTITIONS, OUT))


if __name__ == "__main__":
    main()
