---
profile: design
---

A named worker on another machine (`oc`, `mc`) receives its conversation input exactly once, with a receipt, even while the seat is disconnected and reconnects. The consumer is the commander, who sees on the same page whether a message to a remote worker is waiting, sent, or seen, and every session that receives remote input.

Provenance: `show` does not hold a commander original for this task. The task's `work_sources` coverage digest is absent (`unknown`), and the originating conversation's commander comments cover page layout, not delivery. This note therefore reads the requirements' verbatim quote, the earlier system's need for reliable addressed delivery ([coverage](<../Operating Coverage.md>)), and the record [`docs/Install.md`](../Install.md) “What does not exist yet” rolls up. Missing historical coverage is reported, not treated as empty.

## Existing practice

### ac today (local only)

The controller holds one address, `AC_OVERLORD`, and reads only that daemon's sessions every two seconds (`crates/ac-cli/src/workspace/delivery/store.rs:377-427`, `tick`), through the [delivery contract](<../../crates/ac-cli/src/workspace/delivery/Delivery Contract.md>). For each session with pending input, `serve` computes a `Receiver` from the local panes (`crates/ac-cli/src/journal/spec/Delivery.lean:66-77`), claims at most one attempt, and records the attempt and the per-message acknowledgements before asking overlord to type (`store.rs:189-288`, `claim`; `Delivery Contract.md:30-43`). A 409 removes the record and restores the held state (`store.rs:303-326`); any other failure leaves the attempt sent and not seen, and it is never typed again. Receipt is `seen_at`, set when a certainly identified pane of the session shows a `latest_request` naming the delivery id (`store.rs:357-375`). Lean proves when a receiver is ready, when input is sendable, and the acknowledgement and refusal rules (`Delivery.lean`, translated and compared); `Delivery.tla` checks, for one session, that no interleaving of controller stop, late answer, refusal, expiry, amendment and acknowledgement types one text twice, types before the record, or leaves two attempts in flight. Process tests in `crates/ac-cli/src/workspace/command_test/delivery.rs` drive a stand-in overlord.

`docs/Install.md` (“What does not exist yet”) records that typing a prompt into another machine's window does not exist: delivery reads only the overlord named by `AC_OVERLORD`, and remote handoff is done by hand with `tmux send-keys` on the new machine. Step 5 of the [Overlord adoption note](<Overlord Adoption.md>) anticipated other hosts through `/api/peers` at about thirty lines. Of the four gaps that table lists, only the delivery row is this task; remote `worker start`/`pass`, credential delivery, and the machine check stay with their own work.

A message's recipient in ac is the thread's assigned session (or main), never a free-form recipient name, so legacy's string-recipient rejects do not apply directly. The equivalent guard is pre-send: a send is claimed only for a ready receiver, and a provider session found on no host reads unmatched while one found on two hosts reads ambiguous; neither records an attempt. No attempt is recorded until a send.

Overlord already lists every machine: `GET /api/peers` answers `{"self": NAME, "peers": [{"name": NAME, "url": HTTPS_URL}]}` (observed on the running daemon on this host; the browser fetches each peer directly, `docs/design/Several Repositories.md:33`). Each peer serves the same `/api/sessions` and `/api/keys` routes with the same `X-Overlord` header, so a peer host is the local path with a different base address.

### Legacy (read-only)

The legacy runtime at `~/.cache/ceal-orchestration` solved the same problem with files; nothing of it was executed for this note.

- One ingest path, not a writable log. `bin/room.py:33-36` (`resolve`) maps recipient names to enabled seats; `bin/room.py:192` (`ingest`) resolves, validates, dedups by message id (conflicting identity rejected), and appends under a lock. The diagnosis preserved in `state/check.log` around `:35569` records main writing 97 rows straight into `log.jsonl`, skipping `ingest()`, so name resolution never ran on them; the goal added was one posting path that cannot skip ingest. About 70 rejects since 11-04 (50 “invalid recipients”, 19 “invalid message”) and `mailForSeat` matching the seat name against delivered room names (`seats/wake-key.mjs`) meant `Wn`, `Wn2`, `McA2`, `Mc3`, `Mc3b` were never woken by mail (same diagnosis).
- Durable queue with cursors. `bin/room-transport.py:385-388` computes a seat's pending rows from `log` since its `NAME.delivered` cursor; `:416` advances the cursor only after a successful exchange (and a wake attempt). `bin/room.py:238-244` (`post_once`) dedups the main outbox by `relay_identity`; the remote push in `room-transport.py:78-94` dedups by row id (`row['id'] not in existing`). `bin/room.py:335-341` (`usage`) reports per-seat delivered counts from the cursor, and `bin/room.py:364-383` (`unread`) reads the seat inbox from a read cursor.
- Wake failure is visible. A failed wake writes `방 전달 실패:` into `NAME.wake-reason` (`room-transport.py:411-415`); the delivered cursor is still written after the exchange, so the row is not resent, but the failure stays on the board.

What is taken, and why the mechanism differs: the invariants are taken — a durable record before any send, deduplication by message identity, cursor/receipt advance only after success, and an uncertain or failed step staying visible instead of silently rerouting. The mechanism differs because ac already records attempts and per-message acknowledgements in SQLite (`workspace_deliveries`, `workspace_acknowledgements`) with `seen_at` receipt and 409 undo, which subsume legacy's `.delivered` file cursor and outbox offset; SSH file sync and per-seat files would duplicate the store for no consumer benefit. Legacy's `all` broadcast, reset generations, and snapshot publishing are not taken: ac addresses one thread's named session, and no reset flow is asked for.

## Comparison

| Option | Capability and tradeoffs | Evidence |
|---|---|---|
| Proposal: per-tick address resolution over overlord peers | The controller lists peers from its own overlord, reads each host's sessions, and sends to the one host where exactly one certain pane runs the registered provider session; zero holders with some host unanswered reads waiting/uncertain, more than one holder reads ambiguous, and nothing is recorded until a send. No schema change, no new setting, existing attempt/seen/undo machinery reused for local and remote alike. Costs one extra sessions read per peer per tick while input is pending. | `/api/peers` observed; `Overlord Adoption.md:179` step 5; `Install.md` gap table; `Delivery.lean:66-77` |
| Pin a host on each session at registration | Registration records where a session lives; the controller reads only that host. Stale the moment the session is restarted elsewhere, needs a migration and a commander act to move it, and a same provider id registered twice on two hosts would be decided by decree rather than observed. | Registration today stores no host (`provider.sql`); `Install.md` registers by provider id alone |
| One controller per machine | Each new machine runs its own workspace controller and store, and the commander gathers across stores. That multiplies services, keys and stores for a delivery fact, and the page would still need a cross-store read; several-repositories analysis rejected the shape for the same gathering cost (`Several Repositories.md:46-47`). | `Several Repositories.md` options (b) and (c) |
| Legacy-style file transport | Durable and proven, but reintroduces files beside the store, SSH writes, and a second receipt (`usage`) beside `seen_at`; the consumer would see two states for one delivery. | `room.py:335-341`, `room-transport.py:385-416` |

## Smaller alternative

Considered: a pre-configured peer list (`AC_OVERLORD_PEERS`) instead of reading `/api/peers`. Dropped because overlord already lists peers with their URLs, and a second configured list would drift from the daemon's own view of its peers — exactly the misrouting this task must make impossible to do silently. The peer list is read each tick from the daemon ac already trusts.

## Rule placement

| Rule | Lives in | Why a model cannot hold it | Remaining test |
|---|---|---|---|
| A session is delivered to only through the one host where exactly one certain pane runs it; with no holder and some host unanswered it reads uncertain, with more than one holder ambiguous, and with none anywhere unmatched ([Delivery.lean](<../../crates/ac-cli/src/journal/spec/Delivery.lean>)) | Lean | | Handwritten item tests build per-host facts for each branch |
| Only a ready receiver is sent to, and a send needs the holding host answered | Lean | | Existing rule comparison covers the single host; new theorems cover the multi-host cases |
| No interleaving of disconnect, reconnect, refusal, restart and late answers types one message twice, and nothing is typed while its host is down ([Delivery.tla](<../../crates/ac-cli/src/journal/spec/Delivery.tla>)) | TLA+ | | Extended model plus a broken variant that sends while down |
| Reading a peer's sessions, resolving the holding host, recording the attempt with its host, and posting `/api/keys` to that host | Handwritten | HTTP, DNS, clock and TLS are outside the model | Process test with two stand-in overlords: local and remote |

## Recommendation

Deliver through overlord peers with per-tick address resolution and reuse of the local attempt/seen/undo machinery. The assumption most likely to change it is the peer URL stability: if a peer moves address, `/api/peers` changes with it and resolution follows, whereas a pinned host would go stale; if peer lists grow large, reading every peer every tick needs a bound and this design is revisited.

The delivery records the sending host in the attempt document (optional, no schema change) so the page and `show` can name the machine that owns the receipt. No new page surface is added: the existing delivery line and receiver observation carry the host name, which is how “visible for reconciliation” is read.

The single-cycle judge test stands for repeated disconnects because the same invariant covers every cycle; a second cycle is not a separate case.

This change grows the codebase by the new path (Lean rules, TLA+ variant, peer reading in the store, one process test, this note); the alternative of no remote path keeps the `Install.md` hand bridge. `command_test/delivery.rs` and `delivery/store.rs` pass the 500-line gate through exact records in `docs/design/length-baseline.txt`.

## Acceptance

One process test with two stand-in overlords (one local, one named remote): while the remote does not answer, a message to the remote worker records nothing and reads waiting with the host named; when the remote answers with one certain idle pane, the controller records one attempt and posts exactly one `/api/keys` to the remote; the remote's `latest_request` naming the id marks it seen; a controller restart records no second post. A pane with the same provider session id on both hosts reads ambiguous and gets no post. Plus `make verify`.
