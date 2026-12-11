Use this when a critique input contains an observed failure or a review finding already treated as evidence.
It separates a report that sounds plausible from a failure the final consumer actually exhibits.
`critique` owns the typed dispositions; `debug` receives the reproduced findings and owns the causal record.

## Claim record

One record per reported finding. Dispositioned plus missing ids must cover the reported count.

- Finding: stable id, source, expected behavior in given/when/then form, smallest disconfirming stimulus, disposition `reproduced | disconfirmed | unproven | not-applicable`, observed final-consumer output, proof level `static scan only | local payload proof | executable fixture | runtime/provider roundtrip`, handoff, next move.

A `reproduced` or `disconfirmed` record needs the command run and its final-consumer output; without that observation it is `unproven`.
Never collapse missing, empty, unavailable, skipped, stale and passed into one boolean.

## Stimulus and isolation

Choose the cheapest stimulus that makes a false approval visible: corrupt or delete a required input, zero or skip a fixture, mutate a helper, schema or dependency, remove an exported anchor, replay a stale receipt or copied count.
The stimulus must reach the final consumer that decides success, refusal or readiness.
A producer log or exit code alone is not final proof.
Only `executable fixture` or `runtime/provider roundtrip` can be `reproduced`; static scan and local payload proof never are.
Run stimuli in a claimed slot (`ac slot claim` and `release`, its `scratch` folder), never in the shared checkout and never in a copied worktree elsewhere.
Put a temporary `HOME` and a sandboxed `PATH` on the stimulus and record both in the record; worktree isolation does not protect home or PATH state.
The parent (or debug execution) runs the stimulus; a read-only reviewer never does.
The parent may run it inside its own slot's `scratch` folder or claim another slot, never in the main checkout.
If isolation or the consumer channel is unavailable, record `unproven` and the host signal.

## Decision rules

- `reproduced`: the failure or false-green path is observed. Hand to `debug` for the causal record.
- `disconfirmed`: the stimulus reached the consumer and the claim did not occur. Retain the observation; do not invent a new bug.
- `unproven`: the consumer or host channel is unavailable. A non-claim; it cannot support approval.
- `not-applicable`: the report names a surface outside the change boundary. Cite the boundary.

Stop when every report has a typed disposition and every `reproduced` finding names a debug handoff and a next move.
After a repair, run one adversarial read of the repaired verdict surface only when the repair materially changes the reviewed risk.
