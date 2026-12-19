# OpenCode historical free-limit attribution

A worker could start on paid Go using a prior login's free-limit 429. The correct outcome after an account change is free-first until the new session itself reports exhaustion, followed by the existing verified Go recovery or a visible reason.

The rejected implementation's cheapest disconfirmer was a selection with a different active credential after retaining the old credential's typed 429. The process regression `previous_account_limit_does_not_start_new_account_on_go` failed on the old query at `free_exhausted` and passed after the input became unknown. This does not establish the provider's quota scope, nor reproduce an actual paid provider call.

The 429 producer stores an error in the shared home database without a verified login identity; the old reader matched only type, status and day. Rotation and peer survey interpreted that event as current exhaustion; selection could then record `free_exhausted` and entry chose Go first with a positive current Go balance. The missing invariant was that historical exhaustion must be attributable to the current login before it can authorize paid-first selection. The producer boundary is covered by the account-switch fixture; the final consumer is the selected worker configuration in that fixture. Actual session recovery remains separately covered by worker-limit and prompt tests.

An older saved worker record is a second consumer of the same unproven flag. Entry clears it before both modern configuration and legacy command construction. Tests exercise both. Old peer surveys can conservatively deny a route, but do not themselves launch a paid model; current surveys do not derive exhaustion from this database. Already running old executables are outside this change.

The removed date and JSON parsing checks protected a query that no longer runs. The account-switch process test catches the original fault at the consumer, and the saved-record tests cover the independent entry boundary. Lean still checks the selection functions for supplied booleans; it does not prove external event attribution. Independent critique was used for the repair's paid-start risk.
