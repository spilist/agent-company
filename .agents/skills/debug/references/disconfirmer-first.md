Use this before turning partial evidence into a diagnosis conclusion (step 3 of the [debug skill](../SKILL.md)).
It fires on the claim, not on the host or repo.

## Claim triggers

Before stating one of these as confirmed, name and run the single cheapest check that would falsify it.

- absence: "nothing does X", "not wired", "doesn't exist", "zero callers".
- attribution: "caused by X", "this came from Y", "scheduled or manual did it".
- liveness: "running", "live", "applied", "delivered", "hook installed".
- frequency: "one-off", "recurring", "first time", "always".

Until that check runs, the statement is a candidate, not a conclusion.
If the falsifier is unavailable, say why and keep it a candidate.

## Probe preference

Prefer the probe closest to the claim.
For liveness, wired, applied or delivered claims, prefer runtime state over source inference: process lists, service status, logs, ledgers, host settings, provider state.
Source code proves it could; runtime state proves it does.
For absence claims, search the source most likely to contradict them before broadening the conclusion.
For attribution claims, look for a timestamp, actor, command, event source or provenance record that would make the plausible cause impossible.
For frequency claims, inspect the longest cheap time series available before calling a recent-window symptom one-off or recurring.

Record the claim, its cheapest falsifier and the result (`confirmed`, `disconfirmed` or `still-candidate`) in the debug record.
This rung does not demand exhaustive proof before every sentence; it applies when the claim would steer the diagnosis or the next move and a cheap falsifier exists.
