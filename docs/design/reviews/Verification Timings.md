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
The native worker observer pass no longer requests an unrelated landing fixture build; it still runs the same ignored tests using the real Overlord executable.
The phone Look response keeps the board fields and reply obligations, but no longer calculates source history, statistics or the link directory it never returns.
