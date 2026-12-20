The Google quota collector in [google.rs](../../../vendor/overlord/src/quota_collect/google.rs) reads the signed-in account from `agy login --status` before running `agy usage --json`. The [worker contract](<../../../crates/ac-cli/src/workspace/worker/Worker Contract.md>) relies on the same signed-in identity. The 1.6.0 usage payload has no account field; main classified its 42 fields on 2026-12-20. A previous candidate attributed successful usage windows only to that earlier status account, so a synthetic CLI that returned account B's 86% remaining while the status said A, or lost or failed the later status, made A usable for rotation.

## Boundary

The collector now calls `agy login --status` again after parsing usage. Only equal non-empty identities keep the windows. A changed, missing, or failed post-status returns an empty windows array with `error: "usage unavailable"` under the pre-status account row. [`rotation::observed`](../../../crates/ac-cli/src/workspace/worker/rotation.rs) rejects any non-null error before reading windows, so assignment remains blocked; the next observation with matching pre/post status recovers. The row keeps the fixed error string and never includes an email or token.

## Cost and limits

Each Google collection adds one `agy login --status` invocation (existing 5s timeout, in the parallel provider thread), so the worst case for that thread rises from 25s to about 30s; a normal collection adds one short CLI call. Two endpoint checks do not distinguish an account that changes A to B to A between them; the collector claims only that the account was confirmed unchanged at both observations. A pre-fix cached snapshot with no error can be assigned until the first new collection; this candidate was not installed, and the new collector replaces the row on its first observation. After the fix, retaining old windows keeps the new error, so assignment stays blocked.

## Evidence

Synthetic CLI tests in [quota_collect/tests.rs](../../../vendor/overlord/src/quota_collect/tests.rs) cover matching status, a change during usage, a missing post-status, a failed post-status and recovery, with a secret printed by the failing fixture and asserted absent from the JSON. The workspace rotation test in crates/ac-cli/src/workspace/worker/rotation_tests.rs checks the Google-shaped unusable sample is refused and a fresh matching sample is assigned. Real three-host login and display remain main's installed check; no real user login or settings were changed.
