The [conditional state test](../../../crates/ac-cli/src/workspace/command_test/idle.rs) failed on CI run 50596420839 while the checkpoint changes did not touch that test or its tag inputs. This note belongs beside [Conditional State Reads](<Conditional State Reads.md>) and records the test precondition repair.

## Observation

The failed run is [50596420839](https://github.com/spilist/agent-company/actions/runs/50596420839): the `rust` job (`cargo test --locked`) failed in `delivery::idle::a_conversation_shows_the_one_certain_pane_of_its_receiver_and_the_state_tag_follows_it`, and the aggregate `verify` job failed with `Unexpected rust result "failure"`. The exact test excerpt is kept in the workspace evidence file `ws-main-1219-wake-ci-50596420839-rust.txt` (SHA-256 `e9ecef2b98204de6c4302e0eda324a4a1978335f5a4d42fa55a6038ab65734a0`):

```
thread 'delivery::idle::a_conversation_shows_the_one_certain_pane_of_its_receiver_and_the_state_tag_follows_it' panicked at crates/ac-cli/src/workspace/command_test/idle.rs:326:9:
assertion `left == right` failed
  left: 200
 right: 304
```

## Diagnosis

The test waits for the pane body to show the expected pane, then sends one request with the tag returned by the previous request (`state(&w, &next)`) and expects `304`. That expectation only holds if no other input to the state tag changes between the two requests. The tag includes the journal revision, readings/occurrences/promises, performance and device observations, catalogs, publication files and the local machine survey tag (`worker-local.json`).

Two unrelated asynchronous inputs can change it in this fixture:

- the controller's `every()` startup/periodic passes commit journal rows (`schedule::tick`, `retro::tick`, delivery/hook observations);
- `worker::machines::start` persists `worker-local.json` after asynchronous CLI probes and rewrites it on its refresh cadence (60 seconds on portable hosts, 300 seconds otherwise), with a new `observed_at` and load reading.

The CI log identifies the failed assertion but not which writer committed in that run. The structural cause is the test's unguarded comparison while unrelated observers write, not a defect in pane tag derivation.

## Reproduction and falsifier

A deterministic reproduction inserted one unrelated journal commit between the `assert_eq!(status, 200)` request and the following conditional request on the pre-fix test: it panicked at the expected assertion with `left: 200` and `right: 304` (`idle.rs:327` because the temporary probe added one line). Removing the probe restored the original tree. Reproducing the exact CI writer is not claimed; the probe proves the failure class.

## Repair

The pane test now:

- creates `worker-local.json` as a directory before server start, so the atomic `NamedTempFile::persist` fails benignly and `machines::tag` sees no local file; the fake Overlord roster stays valid so `delivery::host` still populates `panes`, `chosen`, `overlord` and `files`;
- holds the SQLite journal writer with `w.hold_revision()` across the baseline, pane loop and the strict `304` check after `stand.rounds()`, dropping it before the 13-second sleep and subprocess checks;
- waits for `push-devices.sqlite3` creation before baseline so the one-time push registry schema creation cannot transiently change `devices` in the tag;
- clears inherited `AC_WORKER_RESUME_KEY` and `AC_SEAT_KEY` in the fixture server start so seat/resume ticks cannot write another store.

No assertion was weakened: every conditional comparison still requires exactly `200` after a pane change and exactly `304` when unchanged. A mutation removing `chosen` from the state tag input (keeping the body panes) failed the test with `left: 304` and `right: 200` at `assert_eq!(status, 200)`.

## Sibling check

The same conditional-tag pattern is covered by `hold_revision()` in the first-read, decisions, drafts, device-read and odd-offer tests; those tests hold the journal writer. The other tag writers found in this investigation are absent or static in this fixture after the settle wait: no performance series exists, no publications or catalogs change, no push devices are registered, and the local machine survey, journal writers and inherited seat/resume keys are excluded deterministically. The Overlord watch's upstream timeout remains a theoretical tag input, as noted by the plan reviewers.

## Non-claims

The CI log does not prove which writer committed during run 50596420839. No product tag rule or Lean/TLA rule changed. The original task conditions 2/3 and the prior condition-1 unmet items remain unclaimed as recorded in report-wake-1220-a.
