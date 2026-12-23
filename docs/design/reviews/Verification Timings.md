The [verification](<../../../tools/xtask/Verification Contract.md>) design reduces repeated builds and state reads. The measurements below distinguish command counts, hosted job durations and local response times.

## Hosted baseline

These are paired observations of the same job and phase names on two successful full runs, not measurements of a language port.

| Observed interval | #967 | #972 |
| --- | ---: | ---: |
| Rust job log span | 504 s | 488 s |
| AC test binary build (Cargo) | 104 s | 82 s |
| Running the workspace command test binary | 264 s | 255 s |
| Native daemon phase | 84 s | 67 s |
| Web job log span | 312 s | 286 s |
| Playwright phase | 179 s | 174 s |

See the Rust logs for [the worker recovery change](https://github.com/spilist/agent-company/actions/runs/50536574036/job/155934828063) and [the queue proof change](https://github.com/spilist/agent-company/actions/runs/50540112803/job/155945971995), and the corresponding browser logs for [the first run](https://github.com/spilist/agent-company/actions/runs/50536574036/job/155934828032) and [the second run](https://github.com/spilist/agent-company/actions/runs/50540112803/job/155945971975).
The native daemon phase overlaps the AC suite, so its elapsed time is not added to the Rust job.
Both Rust jobs restored the 1.77 GB workspace archive; both Web jobs missed the source cache but restored Chromium.
Changing a shell launch or Rust build is not a measured reduction in the 255–264 seconds of the workspace command suite.

## What is removed

Verification now displays starts and elapsed time in the GitHub run summary and in local logs without parsing previous stdout.
Web checks reuse one built AC binary across company rendering, notices and styles, and a full local pass reuses the binary that ran the documentation checks.
The native worker observer pass reuses the landing fixture that the full suite already built; the standalone observer command still prepares it and both run the same ignored tests using the real Overlord executable.
The phone Look response keeps the board fields and reply obligations, but no longer calculates source history, statistics or the link directory it never returns.

## Local observations

A one-pair launch trace saw three Cargo commands in the old web-check path and one in the new path.
The warm timing sweep did not complete, so this is a command-count observation, not a web wall-time estimate.
The new Web check completed separately with notices, styles, static checks, builds and type checking enabled.

On a synthetic store with 32 tasks and one checkout exposing 143 links, 150 warm persistent-HTTP Look requests per revision had median elapsed time of 61.07 ms before and 54.26 ms after.
Mean server process CPU per request was 63.87 ms before and 57.93 ms after, including background process work.
The 77,959-byte response was unchanged after excluding the volatile observation timestamp.
The two runs per revision interleaved and their distributions overlapped, so do not generalize these figures to production phones or hosted CI.

## Shared reads and long histories

The [state reader](../../../crates/ac-cli/src/workspace/store/snapshot.rs) uses one SQLite read transaction for the journal data in the validator and the projected body.
The revision monitor runs first. The HTTP handler separately reads pane routing, terminal openings and publication markers.
On a cache miss it reuses observed conditions, occurrence counts, installed performance, device counts and repository registrations instead of collecting them twice.
A matching validator still returns without building the body.
The catalog observation reuses its checkout mapping. The full link directory can still read that mapping independently.
Work-in-progress counts reuse the unfiltered goals.

Look loads current journal documents, not audit commands.
A visible interpretation frame needs old receipt times, so when the workspace has frames Look reads the receipts but not the request bodies.
The same generated frame rule still decides freshness.
The ordinary board and full state retain the records they need.
The test for a concurrent commit checks that the full body does not reflect a write that arrives between the validator and its projection.

| Synthetic local fixture | Before (ms p50) | After (ms p50) |
| --- | ---: | ---: |
| Look, 56 tasks and 4,112 audit entries, no frames | 136.24 | 73.40 |
| Look, 56 tasks and normal fixture history | 86.49 | 88.03 |
| Full state, normal fixture history | 104.11 | 112.42 |
| Not modified, normal fixture history | 2.84 | 3.02 |

The longer-history fixture adds 4,000 valid copies of an audit row with unique keys, changing history size without adding active work or frames.
Warm requests shared one SQLite store and persistent loopback HTTP connections, with runs in before/after/after/before order and writes held during sampling.
Each row uses 80 requests per revision.
The history fixture returned the same 135,055-byte Look payload, with equal fields apart from its observation clock.
Mean server-process CPU in that fixture was 146.75 ms per request before and 77.25 ms after, including server background work.
The ordinary store did not demonstrate a latency improvement; its individual batches varied.
Full responses' only observed differences in the parity check were live statistics window timestamps.
The comparisons use the earlier patch in this pull request as the baseline, not main or production.

## Verification work removed after the baseline

The scope self-test is already required by the Plan job.
The hosted Rust hook test now checks hooks only; local full verification invokes both checks as distinct phases inside the test isolation launcher.
The workspace harness posts expected refusals and deliberate publication interruptions directly to its existing local HTTP server.
It separates client refusals from uncertain publication responses, preserves the before/after state checks and retains CLI checks for both a refusal and an interrupted publication with an uncertain outcome.
There were 202 shared refusal-helper call sites before this change, each launching one extra CLI; that count is not a CI duration measurement.
