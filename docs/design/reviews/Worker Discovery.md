The [worker contract](<../../../crates/ac-cli/src/workspace/worker/Worker Contract.md#automatic-rotation>) requires positive usage and a matching local login at selection.
A saved skip must never enable a different account.

## Review and reproduction

Two independent design reviewers blocked the proposal on first-use prerequisites, timed recovery, lock ordering and login binding.
The revision retains the Overlord observer prerequisite, uses the existing cursor transaction and checks Muse against the worker's own local profile.
Two independent shipment reviewers blocked full acceptance of `2fc0efb0`.
The consumer review found a Claude folder-trust stop, a missing timer observation and inaccurate allowlist guidance.
The state review identified three hypotheses, each reproduced in a disposable controller with a simulated quota feed.

- A positive Google window with a string reset of `"1"` created a worker window.
  The reset parser in `worker/rotation.rs` lost the distinction between an absent value and a failed integer conversion.
  The revised parser rejects malformed and overflowing timestamps before selection.
  Repeating the same input produced no window.
- Skipping enabled account A, removing the file, clearing skip and installing disabled B for that CLI left B enabled.
  `worker/seat_skip.rs` saved only a CLI name and kept it after the file disappeared.
  The restore key now includes file, CLI and account, and discovery clears obsolete restore state.
  Repeating the sequence left B disabled.
- A skip committed while selection waited on the cursor still allowed a window.
  `worker/rotation.rs` read the journal before the cursor transaction, even though it reread the file inside it.
  Both are now read after acquiring the lock.
  Repeating the sequence created no window.
  The snapshot can still change after it is read, as the existing [rotation model](../../../crates/ac-cli/src/journal/spec/Rotation.tla) allows.

## Evidence boundaries

The translated rules cover eligibility, time bounds, skip and rotation.
Their samples receive decoded inputs and cannot detect a malformed provider response, a file replacement or a journal read occurring too early.
The Rust tests exercise provider decoding, replacement, cursor sharing and the child process arguments.
The same selector covers unnamed hand starts, retries and seat starts.
An explicit named start intentionally bypasses it.
In a separate run the cursor remained writable during a delayed usage command, exhaustion prevented a claim and a later positive feed allowed an automatic retry.
Changing the login before entry then produced a refusal without an entered mark or child.

The real Muse and Codex clients reported in a disposable workspace using a minimal pickup script.
Codex needed a hook choice, and Claude stopped at a trust decision for the disposable repository.
Those observations do not prove unattended startup on a new machine.
The OpenCode and agy checks used stand-in executables.
The commander's installation owner can confirm the remaining real pickups on trusted machines with those CLIs, logins and observers.
