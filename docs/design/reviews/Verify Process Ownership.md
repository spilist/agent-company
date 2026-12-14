Debug record for the task in which a worker stopping its own verification ended, or could have ended, another slot's run; the repair is one sentence in the member skill, `.agents/skills/member/SKILL.md`.

## Problem

Workers in different slots run `cargo xtask verify` at the same time as one OS user.
Three workers stopped "their" run by picking processes by name, and each reported afterwards that it may have ended another slot's verification:

- Board comment 2755: `pkill -f "cargo xtask verify"` in slot 9 while slots 1, 4 and 6 were verifying; which process died is unknown because the command ended itself (exit 144).
- Board comment 3326: `pkill -f "xtask verify"` ended an older process that was not the worker's own.
- Board comment 4389: the worker's own run had already ended; it picked a six-second-old `xtask verify` by name and ended it without checking the owner.

Main matched the three reports and saw two verify runs alive in slots 1 and 5 at 08:14 on 2026-12-15; a 143 exit in slot 3 is not proven to be the process from comment 4389.

## Correct behaviour

Given several slots verifying, when a worker wants to stop its run, then only that worker's run and everything it started end, and every other run continues.
When the worker's wait times out or its run already ended, it asks its own handle, signals nothing else and starts no second run while its own still runs.
This restores parallel work without repeated reruns, which cost the disk and time the user asked to protect.

## Causes

1. Another slot's run ended because a signal was chosen by a name pattern or by a PID found by name and age, not by the stopping worker's own handle.
2. The worker reached for a name because it did not hold a live handle: the run had ended, or the handle was a number that outlived its process.
3. A name or a PID reaches every slot because all slots share one OS user and one PID namespace; that is an intentional boundary of the slot design, and documentation cannot close it.
4. The member skill said how to run verification (`member/SKILL.md`, the Work bullet beginning "Verify as development says") and nothing about stopping it or about a timed-out wait.
5. Bottom: the worker contract lacked an ownership rule for stopping a run at the place where the run starts; ac's own checks already follow one ([Workspace Contract](<../../../crates/ac-cli/src/workspace/Workspace Contract.md>), "A check runs in its own process group", from the [board conditions review](<Board Conditions.md>)).

Legacy orchestration stopped only the process group of the child it had spawned and still held, before reaping it (`bin/suite_guard.py:128`, `bin/gate_process.py:22`, read only); the repair adopts that rule for workers.

## Observations

All stimuli ran in slot 2 with harmless `sleep` children; raw bytes are in the workspace store's `evidence/verify-owner-1215`.

- A private PID namespace (`bwrap --unshare-user --unshare-pid --proc /proc --die-with-parent`) ran the whole scenario and aborted before any signal unless it saw at most six processes and no match for its nonce-tagged name.
  Host-side, the six matching `xtask verify` processes had the same PIDs and start times before and after (`run3.txt`, SHA-256 4ad4bfd1925c9a7cc1f3604318dd0e333da076c47eb064d4874c575030cd8cd8; scripts `inside.sh` 4da5b1193247c2a8495060603e7b749f0fcffb6c28db829c9e2364c5c97bc66c and `host.sh` 6653f3d939f5be5cd6d14e06ffa69da7d18b6f779b5734c5c8174b31725f1f5b).
- Both runs alive, stop through my job: my group of two ended, the other run stayed alive. My child did not carry the name, so a name stop would have orphaned it.
- My run already ended: the job table answered "Done" and no running job, so nothing was signalled and nothing started; a name lookup then returned only the other run, the trap of comment 4389.
  An earlier attempt sent `kill %1` to the finished job and the shell tried the old PID; it failed only because the number had not been reused, so the handle's state is asked first.
- Control: `pkill -f` on the shared name inside the namespace ended the other run, reproducing the incidents.
- Claude Code's own handle: stopping a background task ended its whole tree, including a grandchild started with `setsid` in its own session (six tagged processes before, none after), and stopping a task that had already ended answered "No task found" (`taskstop.txt`, SHA-256 6c5414ff90f2bc445f4f2776ac34522f284c037d0fb0a496bc0c80bfd6421d17).

## Repair and invariant

The first sentence of the member Work bullet on verification now starts the full gate as a background task or session of the CLI, stops a run only through that task or session, never by a name, pattern, age, working directory or a noted PID or group number, waits on the handle again after a timed-out wait, leaves other runs alone, starts another only once the handle shows the run ended, and reports `not_run` when the CLI no longer knows the handle.
Invariant: a worker signals only a run whose handle its CLI returned and still reports as running.
Producer proof: the sentence is in the file the worker prompt names (`crates/ac-cli/src/workspace/worker/window.rs`, the member skill path in the prompt), and a slot is claimed at the commit it works from.
Final-consumer proof: a fresh reader given only the sentence and the three incident situations chose the handle in each and never `pkill` or a `ps` selection (see the task thread).

## Non-claims

The sentence advises; nothing at the OS level stops a worker from signalling another slot's process.
Codex and OpenCode handles were not observed; the observation covers shell job control and Claude Code background tasks.
The link between the slot 3 exit 143 and comment 4389 stays unproven.
No daemon, gate or watcher was added.

## Detection gap

Only the workers that sent the signal reported it; a run ended by someone else shows an exit status the victim did not cause.
The smallest change that would have fired earlier is a victim's gate observation naming an exit it did not request; this stays diagnostic-only, since a watcher is out of scope.

## Siblings

- Same layer, other long commands a worker stops (browser suites, dev servers): same class, diagnostic-only; no incident names them, and the sentence's handle rule reads the same for them.
- Abstraction up, ac's own supervisors: intentional boundary; they already end the process group they started.
- Specialization down, the isolated test launcher: intentional boundary; its sandbox dies with its parent, so stopping the handle's tree reaches it.
- Mental model, releasing another worker's slot: the existing rule already asks the holder first ([Development](<../../Development.md#disk>)).

Two fresh reviews of the design and two of the result are recorded on the task thread.
