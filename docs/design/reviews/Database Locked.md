Debug: installed 'database is locked'

## Problem

Installed server drops work with `database is locked` 1-5x/min since 2026-12-11 19:26:45 KST. Exact symptom: `Agent Company could not ...: database is locked` and `Workspace outcome uncertain: Commit outcome unknown (database is locked); retry the identical request.` Capability that failed: main/worker requests and controller ticks (delivery, notifications, settle, retros) must complete, not be skipped.

## Correct behavior

Given concurrent readers (state polls) and writers (ticks, apply), when a writer runs then its commit must succeed or be retried to success, and a reader must not cause the writer to fail after 5s. The writer's work lands on this turn or the next retry, never silently skipped.

## Observed facts vs assumptions

- Facts: journalctl 19:00-21:00 holds 71 locked lines (20 notifications, 15 watch report Commit unknown, 14 delivery session-exit-3, 8 vinc-test-worker, 4 delivery, 3 retros, 2 ended-conditions-6, 2 claude-agent-company, 1 settle, 1 hook-marker, 1 rejected) in evidence/db-locked-20261211/journal-locks.txt. Duty fails every 6s (=5s busy wait +1s every sleep) after 20:35. Copies of journal.sqlite3 (54MB, 129 tasks, 149 threads, 1076 comments) `admin-show` direct takes 8.46s (evidence/db-locked-20261211/show-direct.err) and produces 11MB JSON. Own-store repro with same copy: DELETE 7s reader makes writer fail after 5.10s locked; WAL same load writer succeeds 0.10s (evidence/db-locked-20261211/repro.py).
- Assumptions kept as candidates until then: PR #205 timing (installed 19:25:42, first error 19:26:45) is coincidence; POSIX revision fix b777dd1 (195c353) predates the window.

## Disconfirmer first

Cheapest falsifier run before attribution: a second direct sqlite read of the installed journal succeeds (SELECT from sqlite_master, exit 0), so the file is not hard-locked at the OS level. The lock is SQLite busy_timeout expiry inside the server (delete-mode SHARED blocks writer EXCLUSIVE), not a stuck flock. Reader-writer repro above disconfirms writer-holds-write-lock as sole holder: a 7s SHARED reader alone reproduces the failure.

## Smallest honest reproduction

Copy installed journal.sqlite3 to own store (read-only original untouched). Python sqlite3 with busy_timeout 5000: one thread BEGIN (SHARED) sleep 7s; after 0.5s second thread BEGIN IMMEDIATE + commit. DELETE: fails 5.10s locked. WAL: succeeds 0.10s. This isolates reader-blocking-writer as the mechanism; writer-writer alone (short transactions) does not exceed 5s.

## Causes

Root (structural): journal.sqlite3 in DELETE mode. `storage::database`/`read_database` busy_timeout 5s (storage.rs:24,32); `store::show` (store.rs:126-390) holds one DEFERRED read transaction across thousands of queries + 11MB serialization (8.46s); writer commits need EXCLUSIVE and wait 5s then fail (store.rs:67-71 Commit unknown). Pollers: browser 3s, seat 2s state, resume 2s state+sweep (server.rs snapshot tag+show), each overlaps the 8s hold. Waiters: duty tick writer (duty/mod.rs:267-273), delivery claim writer (delivery/store.rs:189), schedule/retro/landing writers, HTTP apply writers. `every` (server/clock.rs:22-28) retries ticks next cycle (so tick delay is visible) but HTTP returns uncertain and needs client retry of identical key; load never drains because retries add more polls.

Five whys (file:line): user sees Commit unknown (store.rs:67) ← commit waited 5s on SHARED (storage.rs:24) ← SHARED held 8s by show transaction (store.rs:128) ← show does O(comments) queries + full JSON (store.rs:185-237, server.rs:343-355) ← no WAL, delete readers block writers ← no separation of read/write concurrency and no writer retry beyond busy_timeout.

Bottom: missing invariant that a writer must not be timed out by a reader; contract should state WAL reader/writer concurrency explicitly in Workspace Contract.

## Falsifiable hypothesis

If journal.sqlite3 is WAL, the same 7s reader will not block writers. Verified in own store above (DELETE fail, WAL ok). Will be locked by process test under `make test D=workspace` with concurrent load.

## Resolution

Adopt ceal WAL (state-database.ts:795 WAL+NORMAL, busy 5000 :100, slice retry 1000ms state-database-worker.ts:111-132, PASSIVE checkpoint state-database-wal-checkpoint.ts:21-37) adapted to Rust: WAL on read-write opens, revision via the stay-open connection data_version in WAL (metadata hash missed same-page commits erased by checkpoint close), WAL scope is journal, conversations and push-devices via storage::database while issues, worker-resume/rotation and codex-inputs on raw opens stay DELETE (low contention). No new retry loop: WAL writer hold (~7ms incl FULL fsync) is far below the 5s busy wait, and existing every next-cycle plus identical-key retry give next-turn success. Producer proof (writer succeeds in WAL repro) and final-consumer proof (HTTP apply with concurrent shows) recorded separately; 1h zero-lock after install is main's confirmation, not claimed here.

## Detection gap

No gate fired: busy_timeout expiry returns a generic error; `every` logs it but show latency is unmeasured. Smallest firing change: process test that runs concurrent show + writers and fails on database is locked (added with fix).

## Sibling scan

Same layer: duty/schedule/retro/landing/delivery HTTP writers share `journal::store::begin` — WAL conversion once in `storage::database` covers all. Abstraction up: journal, conversations and push-devices via `storage::database` become WAL; issues, worker-resume/rotation and codex-inputs on raw opens stay DELETE (no 8s reader). Specialization down: `read_database` read-only must not change mode — only `database()` converts. Mental-model sibling: POSIX close-drops-locks (195c353) is same class (SQLite lock misunderstanding) but not same bug; retained cache is still needed in WAL (read_header pread doesn't drop -wal locks). One symptom is not a pattern until a second boundary: HTTP apply + tick both reproduced via same begin path, so pattern holds.

## Handoff

Fix in storage.rs + store revision + test. Critique before closeout required (repair touches concurrency/workflow). Raw bytes in evidence/db-locked-20261211/ as cited.
