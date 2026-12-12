A valid quota snapshot can contain providers that have no row in the [Tokens table](../../../web/Workspace.md).
Those accounts must leave the readings for configured providers intact, even when two accounts share an ID.

## Reproduction

In isolated Chromium at 390 × 844 on `84df60e8`, changing only the Muse provider name in the phone fixture to an unfamiliar string changed a working table to `Tokens: not connected`.
The [test launcher](../../../tools/isolated.rs) supplied a temporary home and a restricted executable path.
The fixture served a successful response in both runs.

The [collector](../../../vendor/overlord/src/quota_collect/mod.rs) builds an account with a string provider at line 167 and appends extension accounts before limiting the list.
At the tested revision, [parseQuotaAccounts](../../../vendor/overlord/web/src/quotas.ts) rejected a provider outside its list at line 35.
That exception cancelled the entire array conversion.
The [sidebar](../../../web/src/Sidebar.svelte) caught it as a poll failure at line 67 and showed the connection message at line 88.
The parser had made a display choice a requirement for accepting data.

## Detection and scope

The [phone fixture](../../../web/tests/frame-currency.spec.ts) at line 141 of the old revision used a provider already on the parser list.
A single unfamiliar name exposed the missing case.
The new test checks local Codex and shared Claude usage, adds fields at three levels and gives a newer unknown reading the same ID as Codex.
Both readings changed on refresh, from 75% to 63% and from 42% to 31%.
Checking the named rows rules out a cached table masking a failed refresh.

Local accounts, shared accounts and the [dashboard cache](../../../vendor/overlord/web/src/host-state.ts) use the same decoder.
It accepts provider names as text and still validates the required account and window fields.
The existing display table determines which readings compete by ID before row selection.
The separate [daemon cache](../../../vendor/overlord/src/quota.rs) filters individual accounts for sharing and keeps its own admission rules.
The fixture exercises the browser with a simulated response and makes no claim about a live provider.
