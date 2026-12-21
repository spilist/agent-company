---
profile: design
---

A peer host reports its free local slots in the existing `discover`/`reserve` request and claims a slot for each worker it launches. This note allows more than one working worker on that host, bounded by those free slots, without adding a timer, a new operation or a new store.

## Required outcome

A registered or running worker no longer makes its host reply `busy` while another free seat exists. Two or more free seats receive independent tasks one each, and further tasks wait. The controller distinguishes known reservations the peer already holds, a lost reply or missing local slot, a cleanly released registered slot, old and new reservations of one task, and cancellation or termination recovery. An unconfirmed reservation stays `reserved`/`held`/unobserved instead of being reported as started. Existing worker settings and rotation stay unchanged; `fleet` owns the member roster and profiles and `wake` owns turns and termination. The original request is main's transcription of the 2026-12-19 commander terminal words about waking as many members as a machine's free seats with working rotation and recovery.

## Existing practice

[`ac worker peer`](<../../crates/ac-cli/src/workspace/worker/Worker Contract.md#peer-starts>) already follows every local worker and reads the free slot count before discovery; `window` claims a local slot and releases it on failure. The controller's `reserve` used `retire::occupies` plus `PeerReserve::Busy` to keep one worker per host, and `register` rejected a second worker while another occupied the host. Reservations live in `peer_starts` rows; `resume::held_all` exposes local slots and open peer rows to every starter. `authority::grants`/`lifecycle::all` and the journal write transaction already expose live work authority. `slots::snapshot()` now reads free count and local owners under one slot lock so a request carries one coherent `(free_slots, held)` pair. `peer pickup` (`pull.rs`) remains the separate opt-in existing-idle-session path with its documented one-routed-task-per-host contract; it does not open panes or claim slots.

## Comparison

| Option | Capability and tradeoffs | Evidence |
|---|---|---|
| Chosen: optional `held` owner snapshot, `U < free` bound, per-task authority fence and take guard, finish marker/orphan recovery | Reuses the existing requests, ledger, tick timer, local slot claim and rotation. Known unregistered reservations and registered workers no longer block remaining seats; unheld open rows consume only their own share; authority fence and atomic take guard replace the host-wide fence; failures are visible and recovered. | `machines/peer.rs`, `machines/host/offers.rs`, `machines/host.rs`, `machines/host/retire.rs`, `slots/mod.rs`, `Rotation.lean`, `PeerHost.tla` |
| Per-host slot accounting in a new controller store | Would enforce capacity independently of the peer but duplicates `AC_SLOT_COUNT` and local slot state, drifting on restart, cancellation and lost finish, and adds state the request does not need. | `slots/mod.rs`, `Worker Contract` trusted input |
| Start all free seats in one tick | Fills slots immediately but changes the one-result tick response and concentrates partial failure, network hold and pending-reservation error handling; existing consumers and tests read one reserve result per tick. | `machines/peer.rs`, `command_test/peer_*.rs` |

## Smaller alternative

Considered: only deleting `busy`; dropped because unheld reservations could multiply beyond free slots, and v1's single host-wide pending rule blocked a second free seat while the first was unregistered. The chosen rule keeps one atomic observation and judges fresh issue by `unheld open rows < reported free slots`.

## Rule placement

| Rule | Lives in | Why a model cannot hold it | Remaining test |
|---|---|---|---|
| `peerRoom(unheld, free)` and `peerReserve(replayable, free, fresh, nominated)` in Rotation.lean generated to Rust | Lean | Pure decision table; ledger and transport are adapters. | Generated sample comparison plus peer process tests. |
| `peerStart(... room)` requires a free seat; another worker is not an input | Lean | The rule depends only on decoded facts; runtime observations are adapters. | Generated comparison and peer tests. |
| One window per task, live windows holding slots, open rows at most slots, atomic Observe free/held snapshot, Replay/ReplayLost, claim/window/early-release/orphan-release failures, controller finish before local release, stale cancellation revision | TLA+ | Interleavings of requests, lost replies, local claims and releases need a bounded concurrent model. | TLC main invariants and Substitute, Unguarded, Unfenced, Capacity, Bounded, Progress, Cancelled. |
| Atomic slot snapshot, unheld replay order, task-specific grant and bound commission fence, take task-mismatch/other-routed-row guard, durable recall map and peer_refusal, finish marker, orphan phase held and host finish, old-shape compatibility | Handwritten | SQLite ledger, local slots, Overlord and authority transactions are outside the model; same-task old/new rows and the trusted-old-peer orphan gap are boundary cases. | `peer_capacity` process tests, `machines/tests.rs`, slots snapshot checks. |

## Recommendation

Implement the chosen option. The most likely assumption to change is the old `held`-less peer protocol: a cleanly released registered slot from an old peer cannot be distinguished from a live holder, so orphan capacity safety is guaranteed only after peers are upgraded (controller first, as the contract already requires). Residual gaps not covered by this slice are process-crash windows between a local slot claim and a readable worker record or between pane creation and the pane-record write, live-pane slot release outside the safe release contract, missed pane observations, dishonest in-range snapshots and physical multi-machine qualification; those remain for a follow-up and main's qualification.

## Acceptance

- A second free seat is reserved while the first worker is still unregistered; two workers on one host rotate, take, report and return within capacity; a third waits and starts after seats return.
- One registered worker leaves remaining seats available; concurrent nominations and replays issue at most one fresh reservation per request and never exceed reported free seats.
- A cancelled or revised unheld reservation is finished without opening a window; lost finish replies recover through the slot control finish marker; clean registered orphans show `phase=held` and recover by host finish; extra work authority is fenced and a peer take outside its reserved task is refused. Standing company workers can coexist with peer starts but cannot take a peer reservation.
- `cargo xtask verify` runs Lean generation/comparison, TLC models, Rust and document checks on the final commit.

### Device boundaries

- A peer counts earlier high-numbered claims after a capacity reduction. The local seat and ordinary claims keep their configured prefix. A contradictory total above the slot protocol maximum cannot reserve work. The local slot claim settles races after nomination.
- Independent provider sessions may share one login. Two open reservations on the same host cannot use the same engine and provider session. Unconfirmed registration stays reserved and visible until the existing registration or host finish recovers it.
- Replaying a nomination respects current admission. Discovery recovers an eligible lost reservation before offering fresh work because the peer may have no checkout for any fresh offer. A lost finish reply cannot release a slot occupied by another observed pane, including a shell in a checkout subdirectory.
