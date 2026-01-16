#!/usr/bin/env python3
"""Regenerate docs/challenges from the table below.

Every entry names a gap somebody has already run into and written down. The
generated pages are the shape we agreed on in review: what happens now, what
should happen, the edge cases that have bitten us before, what must not move,
and the one invariant that decides whether it is done.

Deterministic: no clock, no randomness. Run from anywhere:

    python3 scripts/generate_challenges.py
"""
import os

HERE = os.path.dirname(os.path.abspath(__file__))
ROOT = os.path.dirname(HERE)
OUT = os.path.join(ROOT, "docs", "challenges")

CHALLENGES = [
    {
        "slug": "subtree-rollup",
        "title": "Roll balances up the chart",
        "area": "tallyard-balance",
        "current": "`BalanceBook` keys everything by account and nothing sums a "
                   "subtree. A caller that wants total assets has to walk "
                   "`Chart::descendants` itself and add the leaves up, which "
                   "several callers now do slightly differently.",
        "desired": "A rolled-up figure for any account: its own movement plus "
                   "every descendant's, in one call, with the class and "
                   "currency checks that make the sum mean something.",
        "edges": [
            "A leaf rolls up to exactly its own balance.",
            "A parent with no children rolls up to zero, not to an error.",
            "Rolling up an account that is not in the chart is refused.",
            "A subtree spanning two currencies has no single total and must "
            "say so rather than adding minor units together.",
        ],
        "compat": "Per-account balances keep their current values. Nothing "
                  "that reads `AccountBalance` today should have to change.",
        "invariant": "The rollup of every root, added together, equals the "
                     "total of every leaf.",
    },
    {
        "slug": "cascading-deactivation",
        "title": "Deactivate a whole branch at once",
        "area": "tallyard-chart",
        "current": "`Chart::deactivate` touches the named account only. "
                   "Closing a business line means deactivating each leaf under "
                   "it by hand, and missing one leaves a postable account "
                   "under a dead parent.",
        "desired": "Deactivating a parent stops its whole subtree accepting "
                   "postings, and reactivating reports what it brought back.",
        "edges": [
            "Deactivating a leaf behaves exactly as it does now.",
            "A subtree already deactivated is not counted twice.",
            "Reactivating a parent must not revive a child that was "
            "deactivated on its own beforehand.",
        ],
        "compat": "`is_postable` keeps its current meaning for leaves.",
        "invariant": "After deactivating a root, no account under it is "
                     "postable.",
    },
    {
        "slug": "account-reclassification",
        "title": "Move an account to a new code",
        "area": "tallyard-chart",
        "current": "An account's code is fixed when it is opened. A "
                   "misfiled account has to be closed and reopened, which "
                   "breaks every report that compares two periods.",
        "desired": "An account can be moved to a free code, taking its "
                   "descendants with it, keeping its identifier and its "
                   "history.",
        "edges": [
            "Moving onto an occupied code is refused.",
            "Moving an account under a parent of a different class or "
            "currency is refused.",
            "Moving an account under one of its own descendants is refused.",
            "The journal is not rewritten: entries reference identifiers.",
        ],
        "compat": "Identifiers never change, so balances survive a move.",
        "invariant": "A move followed by the inverse move leaves the chart "
                     "digest where it started.",
    },
    {
        "slug": "idempotent-posting",
        "title": "Make posting safe to retry",
        "area": "tallyard-journal",
        "current": "`Journal::post` refuses a reference it has already seen. "
                   "A caller whose network dropped between sending and hearing "
                   "back cannot tell a retry from a genuine duplicate, so it "
                   "either risks a second entry or gives up.",
        "desired": "Reposting an identical draft under a reference already "
                   "recorded returns the original entry and records nothing "
                   "new. A draft that differs under the same reference is "
                   "still refused.",
        "edges": [
            "Identity has to cover every line, in order, and the memo.",
            "A retry must not consume an identifier.",
            "A retry must not add an audit record.",
            "A reference used by a reversal is still taken.",
        ],
        "compat": "A first posting behaves exactly as it does now.",
        "invariant": "Posting the same draft twice leaves the same journal "
                     "digest as posting it once.",
    },
    {
        "slug": "atomic-entry-batches",
        "title": "Post several entries as one unit",
        "area": "tallyard-journal",
        "current": "Entries go in one at a time. A payroll run that fails "
                   "halfway leaves the journal half-written, and the only way "
                   "back is a reversal per entry.",
        "desired": "A batch of drafts is validated as a whole and either every "
                   "entry is recorded or none is.",
        "edges": [
            "An empty batch succeeds and changes nothing.",
            "A rejected batch consumes no identifiers.",
            "Two drafts in one batch sharing a reference are refused.",
            "The batch is validated against the chart as it is at the start.",
        ],
        "compat": "Single posting keeps its current signature and behaviour.",
        "invariant": "After a refused batch the journal digest is unchanged.",
    },
    {
        "slug": "partial-reversal",
        "title": "Reverse part of an entry",
        "area": "tallyard-journal",
        "current": "`reverse` mirrors every line. A customer who returns half "
                   "an order has to have the whole entry reversed and a new "
                   "one written, which loses the link between the two.",
        "desired": "A reversal for a stated amount, mirroring the entry "
                   "proportionally, with the original left partly in force and "
                   "still reversible for the remainder.",
        "edges": [
            "Reversing the full amount behaves exactly as `reverse` does now.",
            "Reversing more than remains is refused.",
            "The proportional split must sum back to the amount reversed.",
            "An entry may be partly reversed several times.",
        ],
        "compat": "Existing full reversals keep their shape and their status "
                  "transitions.",
        "invariant": "The reversed amounts of an entry never exceed it.",
    },
    {
        "slug": "period-scoped-balances",
        "title": "Ask for a balance as at a period",
        "area": "tallyard-balance",
        "current": "`BalanceBook::of` folds the whole journal. Every report is "
                   "therefore a report of today, and comparing March with "
                   "February means rebuilding a ledger with fewer entries.",
        "desired": "Balances folded from only the entries filed against "
                   "periods up to and including a given one.",
        "edges": [
            "A period with nothing filed against it repeats the period "
            "before.",
            "A period before anything was filed gives zeroes, not an error.",
            "An entry never filed against a period must not be counted.",
            "The latest period must agree with the unfiltered fold.",
        ],
        "compat": "The unfiltered fold keeps its current signature.",
        "invariant": "Folding to the last open period equals folding "
                     "everything.",
    },
    {
        "slug": "rollup-trial-balance",
        "title": "Show parents in the trial balance",
        "area": "tallyard-balance",
        "current": "The trial balance lists leaves. Anyone reading it has to "
                   "know the chart to see which leaves belong together, and "
                   "the totals line is the only aggregate on the page.",
        "desired": "An optional rolled-up rendering that shows each parent "
                   "with the sum of its subtree, indented under its own "
                   "parent, with leaves still shown.",
        "edges": [
            "A parent row must not be double-counted in the totals.",
            "Indentation follows code depth, not row order.",
            "A chart of only leaves renders exactly as it does now.",
        ],
        "compat": "The flat rendering stays available and unchanged.",
        "invariant": "The totals line is the same in both renderings.",
    },
    {
        "slug": "comparative-reporting",
        "title": "Put two periods side by side",
        "area": "tallyard-balance",
        "current": "A trial balance covers one span. Comparing periods means "
                   "producing two reports and diffing them by eye.",
        "desired": "A report carrying two columns per account — the period "
                   "asked for and the one before — plus the movement between "
                   "them.",
        "edges": [
            "An account that only exists in the later period shows zero, not "
            "a missing row.",
            "The earliest period compares against zeroes.",
            "Movement is the difference, computed once, not two subtractions "
            "that can disagree.",
        ],
        "compat": "Single-period reports are unchanged.",
        "invariant": "The movement column sums to the difference between the "
                     "two totals lines.",
    },
    {
        "slug": "cross-rate-triangulation",
        "title": "Convert through a base currency",
        "area": "tallyard-fx",
        "current": "`convert` uses the direct pair or its inverse. A table "
                   "quoting everything against USD cannot convert EUR to JPY, "
                   "even though it plainly knows enough to.",
        "desired": "A conversion that goes through one intermediate currency "
                   "when no direct pair is quoted, reporting the path it took.",
        "edges": [
            "A direct pair is always preferred over a path.",
            "Two candidate paths must resolve deterministically.",
            "Rounding happens once, at the end, not at each leg.",
            "No path may visit a currency twice.",
        ],
        "compat": "Direct and inverted conversions keep their current results "
                  "to the unit.",
        "invariant": "A triangulated conversion and the same rate multiplied "
                     "out by hand agree exactly.",
    },
    {
        "slug": "effective-dated-rates",
        "title": "Keep a rate's history",
        "area": "tallyard-fx",
        "current": "A pair may be quoted once. Loading tomorrow's rates means "
                   "throwing yesterday's away, so a conversion done last month "
                   "cannot be reproduced.",
        "desired": "A pair carries a run of rates, each effective from a "
                   "period, and conversion takes the period it is being done "
                   "for.",
        "edges": [
            "A conversion before the earliest rate is refused.",
            "A rate effective in the same period as another replaces it "
            "rather than sitting alongside.",
            "Rates are looked up by the latest effective period not after the "
            "one asked for.",
        ],
        "compat": "A table with one rate per pair behaves as it does now.",
        "invariant": "Converting for a past period reproduces exactly what "
                     "that period produced.",
    },
    {
        "slug": "balance-revaluation",
        "title": "Revalue foreign currency balances",
        "area": "tallyard-fx",
        "current": "Accounts are kept in one currency each and nothing brings "
                   "them together. A ledger with EUR and USD accounts has two "
                   "trial balances and no answer for what it is worth.",
        "desired": "A revaluation that converts every balance into one "
                   "reporting currency at a stated rate table, and reports the "
                   "difference from the last revaluation as a gain or loss.",
        "edges": [
            "An account already in the reporting currency is not converted.",
            "A currency the table cannot reach is reported, not skipped.",
            "The gain and the loss must not both be non-zero for one account.",
        ],
        "compat": "Nothing about single-currency reporting changes.",
        "invariant": "A revaluation at the same rates twice reports no second "
                     "gain.",
    },
    {
        "slug": "hold-expiry",
        "title": "Age holds out",
        "area": "tallyard-hold",
        "current": "A hold stays active until somebody captures or releases "
                   "it. An authorization nobody followed up on reserves funds "
                   "forever.",
        "desired": "A hold carries a lifetime in sequence positions, and a "
                   "sweep closes every hold that has outlived it, reporting "
                   "how many and how much it freed.",
        "edges": [
            "A hold expiring exactly at the sweep position is expired.",
            "A sweep with nothing to do succeeds and frees nothing.",
            "An expired hold can no longer be captured.",
            "Sweeping twice at the same position frees nothing the second "
            "time.",
        ],
        "compat": "Holds without a lifetime never expire, as now.",
        "invariant": "After a sweep, no active hold is older than the "
                     "lifetime.",
    },
    {
        "slug": "incremental-capture",
        "title": "Capture a hold more than once",
        "area": "tallyard-hold",
        "current": "`capture` closes the hold and returns the rest. A "
                   "shipment that goes out in three parts needs three "
                   "authorizations for what the customer thinks is one.",
        "desired": "A hold can be captured repeatedly up to its amount, "
                   "staying active while anything remains and closing when "
                   "the caller says it is finished.",
        "edges": [
            "The captured total may never exceed the hold.",
            "A capture of the exact remainder closes the hold.",
            "Finishing a hold with something uncaptured releases the "
            "remainder.",
            "The reserved figure must fall as captures land.",
        ],
        "compat": "A single full capture behaves exactly as it does now.",
        "invariant": "Captured plus returned always equals the hold amount "
                     "once it is closed.",
    },
    {
        "slug": "capture-posting",
        "title": "Post a capture into the journal",
        "area": "tallyard-hold",
        "current": "Capturing a hold changes the hold book and nothing else. "
                   "The entry that records the money actually moving is "
                   "written by the caller, and the two can drift apart.",
        "desired": "Capturing takes a rule name and a period and writes the "
                   "entry itself, linking the hold to the entry both ways.",
        "edges": [
            "A capture into a closed period is refused and captures nothing.",
            "A capture whose rule does not resolve is refused and captures "
            "nothing.",
            "The entry amount is the captured amount, not the hold amount.",
        ],
        "compat": "Captures without a rule keep working and write no entry.",
        "invariant": "Every captured hold with a rule has exactly one entry, "
                     "and that entry's amount matches the capture.",
    },
    {
        "slug": "multilateral-netting",
        "title": "Net a batch down to what must move",
        "area": "tallyard-settle",
        "current": "A batch reports gross receivable and gross payable. Ten "
                   "instructions with one counterparty settle as ten "
                   "movements, when one would do.",
        "desired": "A batch produces one net obligation per party — who pays "
                   "whom and how much — with parties that net to nothing left "
                   "out.",
        "edges": [
            "A party whose instructions cancel exactly is omitted.",
            "Obligations are reported in a deterministic order.",
            "A batch with one instruction produces one obligation.",
            "The direction must be stated, not inferred from a sign the "
            "caller has to interpret.",
        ],
        "compat": "Gross totals stay available and unchanged.",
        "invariant": "The net obligations sum to the batch's net.",
    },
    {
        "slug": "settlement-posting",
        "title": "Post a settled batch",
        "area": "tallyard-settle",
        "current": "Settling a batch marks instructions settled. Turning that "
                   "into entries is left to the caller, so a settled batch and "
                   "the journal can disagree about what happened.",
        "desired": "Settling writes one entry per party obligation into a "
                   "stated period, all or nothing.",
        "edges": [
            "A closed period refuses the whole settlement.",
            "A party that nets to nothing produces no entry.",
            "A failure part way through must leave every instruction open.",
        ],
        "compat": "A batch settled without a period keeps its current "
                  "behaviour.",
        "invariant": "The entries written by a settlement net to the batch's "
                     "net on the settlement account.",
    },
    {
        "slug": "tolerant-matching",
        "title": "Match within a tolerance",
        "area": "tallyard-recon",
        "current": "A statement line matches an entry only on an exact amount. "
                   "A payment that arrived a few units light because of an "
                   "intermediary fee stays unmatched forever.",
        "desired": "Matching accepts a stated tolerance, reports the "
                   "difference on each match, and still prefers an exact "
                   "match when one exists.",
        "edges": [
            "A zero tolerance must behave exactly as matching does now.",
            "An exact match always beats a tolerated one.",
            "Two candidates inside the tolerance stay ambiguous.",
            "The tolerance is compared on magnitude, so it is symmetric.",
        ],
        "compat": "Reference matching is unaffected.",
        "invariant": "Every reported difference is within the tolerance.",
    },
    {
        "slug": "grouped-matching",
        "title": "Match one line against several entries",
        "area": "tallyard-recon",
        "current": "Every match is one line to one entry. A daily sweep that "
                   "lands as a single statement line covering fourteen "
                   "entries cannot be matched at all.",
        "desired": "A line may claim a group of entries whose movements sum to "
                   "it, with the group reported so it can be checked.",
        "edges": [
            "One-to-one matching is tried first and still wins.",
            "A group must be minimal: no proper subset may also sum to the "
            "line.",
            "Groups must resolve deterministically when several exist.",
            "An entry may belong to at most one group.",
        ],
        "compat": "Existing one-to-one matches keep the same basis.",
        "invariant": "Every group's movements sum exactly to its line.",
    },
    {
        "slug": "closing-entries",
        "title": "Sweep income into retained earnings at close",
        "area": "tallyard-period",
        "current": "Closing a period marks it final and nothing else. Revenue "
                   "and expense accounts carry their balances into the next "
                   "period, so a year's income statement is the sum of every "
                   "year that came before.",
        "desired": "Closing writes the entries that take every temporary "
                   "account to zero against a stated retained earnings "
                   "account.",
        "edges": [
            "A temporary account already at zero produces no line.",
            "A period with no temporary movement writes no entry at all.",
            "The closing entry is filed against the period being closed.",
            "Permanent accounts are untouched.",
        ],
        "compat": "Closing without a retained earnings account keeps its "
                  "current behaviour.",
        "invariant": "After a close, every temporary account's balance up to "
                     "that period is zero.",
    },
    {
        "slug": "opening-balances",
        "title": "Carry balances into a new period",
        "area": "tallyard-period",
        "current": "Periods are only a filing label. Opening one starts no "
                   "balances, so a period-scoped report has to re-read every "
                   "entry ever written.",
        "desired": "Opening a period records the closing balance of every "
                   "permanent account as its opening balance, and reports "
                   "them.",
        "edges": [
            "The first period opens with nothing.",
            "Opening a period before the previous one is closed is refused.",
            "Temporary accounts open at zero.",
            "An account opened mid-period has no opening balance.",
        ],
        "compat": "Filing and closing keep their current behaviour.",
        "invariant": "A period's opening balances equal the previous period's "
                     "closing balances for every permanent account.",
    },
    {
        "slug": "trail-export",
        "title": "Write the audit trail out and read it back",
        "area": "tallyard-audit",
        "current": "`AuditTrail::restored` takes records that must have come "
                   "from somewhere, and there is no supported way to get them "
                   "there. In practice the trail cannot leave the process.",
        "desired": "A canonical text form for the whole trail, and a reader "
                   "that rebuilds it and verifies the chain as it goes.",
        "edges": [
            "An empty trail round-trips.",
            "A record whose subject contains a separator round-trips.",
            "A truncated export is refused rather than half-read.",
            "A record with a link that does not reproduce is refused at that "
            "record, naming it.",
        ],
        "compat": "The in-memory trail and its head are unchanged.",
        "invariant": "Export then import reproduces the same head.",
    },
    {
        "slug": "subject-index",
        "title": "Find everything about one subject quickly",
        "area": "tallyard-audit",
        "current": "`AuditTrail::about` scans every record. On a trail with a "
                   "hundred thousand records that is the slowest thing in any "
                   "report that touches it.",
        "desired": "An index from subject to positions, kept as records are "
                   "appended, with the same answers as the scan.",
        "edges": [
            "A subject with no records answers empty.",
            "The index must survive a restore from records.",
            "Positions come back oldest first, as the scan does.",
        ],
        "compat": "`about` keeps its signature and its ordering.",
        "invariant": "The index and a full scan agree for every subject in the "
                     "trail.",
    },
    {
        "slug": "posting-rule-templates",
        "title": "Let a rule describe more than two lines",
        "area": "tallyard-chart",
        "current": "A rule is one debit and one credit. A sale that also books "
                   "tax and a processing fee needs three rules and a caller "
                   "that knows to use all three together.",
        "desired": "A rule may carry several legs, each with a share of the "
                   "amount, and produce a balanced draft in one call.",
        "edges": [
            "Shares must be split exactly, with no unit lost.",
            "A rule whose legs do not balance is refused when defined.",
            "A two-leg rule behaves exactly as rules do now.",
            "The remainder from an uneven split goes somewhere stated, not "
            "wherever the iteration happened to end.",
        ],
        "compat": "Existing two-leg rules keep their current definition "
                  "syntax and resolution.",
        "invariant": "A draft built from a rule always balances.",
    },
    {
        "slug": "entry-search",
        "title": "Query the journal without walking it",
        "area": "tallyard-journal",
        "current": "`entries_for` filters every entry, and every other "
                   "question — by reference prefix, by amount, by period — has "
                   "no answer at all except a loop at the call site.",
        "desired": "A small query describing what to look for, applied in one "
                   "pass, with results in journal order.",
        "edges": [
            "An empty query matches everything.",
            "Conditions combine as an and, not an or.",
            "A query matching nothing returns empty rather than failing.",
            "Results stay in journal order whatever the conditions.",
        ],
        "compat": "`entries_for` and `postings_for` keep working.",
        "invariant": "Any query's results are a subset of the journal, in the "
                     "same relative order.",
    },
]

TEMPLATE = """# {number:02d}. {title}

*Area: `{area}`*

## Current behaviour

{current}

## Desired behaviour

{desired}

## Required edge cases

{edges}

## Compatibility

{compat}

## Acceptance invariant

{invariant}
"""


def main():
    if not os.path.isdir(OUT):
        os.makedirs(OUT)
    written = []
    for number, challenge in enumerate(CHALLENGES, start=1):
        edges = "\n".join("- %s" % edge for edge in challenge["edges"])
        body = TEMPLATE.format(
            number=number,
            title=challenge["title"],
            area=challenge["area"],
            current=challenge["current"],
            desired=challenge["desired"],
            edges=edges,
            compat=challenge["compat"],
            invariant=challenge["invariant"],
        )
        name = "%02d-%s.md" % (number, challenge["slug"])
        with open(os.path.join(OUT, name), "w") as handle:
            handle.write(body)
        written.append(name)

    index = ["# Challenges", "",
             "Gaps somebody has already run into, written down so the next",
             "person does not have to rediscover them. Generated by",
             "`scripts/generate_challenges.py`.", ""]
    for number, (name, challenge) in enumerate(zip(written, CHALLENGES), start=1):
        index.append("- [%02d. %s](%s) — `%s`" % (number, challenge["title"], name, challenge["area"]))
    index.append("")
    with open(os.path.join(OUT, "README.md"), "w") as handle:
        handle.write("\n".join(index))

    print("wrote %d challenges to %s" % (len(written), OUT))


if __name__ == "__main__":
    main()
