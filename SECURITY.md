# Security

## Reporting

Mail security@tallyard.internal rather than opening an issue. We will confirm
receipt within two working days.

## What the audit chain is for

`tallyard-audit` gives tamper *evidence*, not tamper *proofing*. Anyone who can
rewrite the records can recompute the chain. What the chain buys is that a
partial edit — one amount, one subject, one record removed from the middle —
cannot be made to add up, and `AuditTrail::verify` will name the first record
that does not reproduce.

If you need proof against an attacker who controls the process, the head has to
be published somewhere they do not control. That is out of scope here.

## What the digests are not

`tallyard-core::digest` is FNV-1a. It is fixed forever so that a digest written
in 2024 reproduces in 2026, and it is not a cryptographic hash. Do not use it
where collision resistance matters.
