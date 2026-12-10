---
profile: design
---

A single CI job runs all of verification in one wall clock, while ceal already splits scope classification, parallel shards and one stable aggregate.

## Existing practice

Ceal classifies a pull request by its changed paths before heavy work, runs unit shards in parallel matrices, aggregates them under one `unit` check, refuses branch dispatches a pull request already covers, and skips draft work. Agent Company runs one `verify` job for pull requests, merge queue and main pushes alike.

## Comparison

| Option | Capability and tradeoffs | Evidence |
|---|---|---|
| Split jobs with one aggregate, scope classification and duplicate skip | Retains every check and the `verify` check name; each job pays its own setup; docs-only pull requests run one job. | Hosted run 48588404226: one job, 6m38s wall; cache restore 46s, bootstrap 46s, verify 4m50s. |
| Keep the serial job | No setup duplication. | Same run: TLC 57s, Rust tests 104s and web 93s run back to back. |
| Bigger runners | Shorter wall clock, but each extra vCPU costs hosted minutes. | Not measured; left for the commander. |

## Hosted measurement

The hosted run 48588404226 (commit 2ad1b05, pull request, one job) measured these phases inside the verify step: doctor under a second, Lean proofs 12s, hook build under a second, generated freshness inside the same window, TLC models and broken variants 57s, format and clippy 6s, Rust tests 104s, Python observers under a second, documentation 1s, structural checks 1s, web builds 5s, web lint and check 3s, Playwright 86s. Cache restore took 46s and bootstrap 46s. The whole job was 6m38s.

Locally, the same commit measured 309s for a cold serial `make verify` (36-core host, mostly single-thread phases). Running the four job groups at once measured 116s for the slowest group (formal plus Rust plus docs) and 46s for web, and a warm serial run measured 147s. The local host hides part of the serial cost, so the hosted table stays the reference for the before-and-after judgment; the hosted split was not measured because the worker cannot push, so that table is filled after the change lands.

## Rule placement

This design introduces or changes no decision, transition or selection.

## Recommendation

Classify the change in a plan job; run formal proofs with model checks, Rust, documentation with the Python observers, and web in parallel jobs; aggregate them under the same `verify` check name; run only the documentation job for docs-only pull requests; skip draft pull requests; never cancel main runs; skip a main push whose commit a green pull-request run already verified; cache Playwright browsers by the package lock, installing only system libraries on a hit.

## Acceptance

A full `make verify` succeeds locally; each job group's commands pass in an isolated run; a docs-only diff classifies as docs-only and a code diff as full in the classification script's cases; an intentionally failing test fails its job group (verified locally: an injected failure in the docs test module produced one failed test and the test run exited non-zero; reverting restored green); the hosted before-and-after table comes from the same commit after the change lands.

## Smaller alternative

Timing steps alone. Dropped because observation would not reduce the serial wall clock the commander asked to cut.
