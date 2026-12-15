A waiting worker could block its replacement after main revised the task during startup.
The [worker contract](<../../../crates/ac-cli/src/workspace/worker/Worker Contract.md#whose-authority>) describes how a pass now distinguishes this from a successful handoff.

## Reproduction and cause

The isolated process test in `revised_wait.rs` starts the real AC supervisor with a temporary HOME, PATH `/guard:/usr/bin:/bin` and a simulated Overlord.
Run `cargo xtask rust-test --test workspace-command revised_wait`.
With the original pass, the second pass still failed with “Waiting report or restart trigger changed; read it again”.
The task had returned to ready and the grant existed without a credential.

1. The restart reservation in `resume.rs:151` precedes the window, so revision can intervene before registration.
2. The assignment fence in `operations.rs:442–456` correctly rejects the old waiting report after revision.
3. The original `pass.rs:147–175` retried registration because credential issuance followed assignment.
   With neither assignment nor an exit mark, even a vanished pane could not release the claim under `Worker.lean`.
4. The check in `seat.rs:376` excludes the still-held task.
   A refusal test alone missed the missing transition from partial registration to release.

## Observation and limits

A displaced registration can still have an active turn or an unsent draft.
In the accepted repair fixture, the previous implementation closed the busy Claude pane.
The Lean theorem `restart_cleanup_needs_exit` covers all combinations of pane presence, child exit, rest and an outstanding request.
The process fixture checks the remaining boundary. Overlord refuses the session-bound exit on a draft.
An exclusive file in the slot prevents another send even after the service forgets its recent request IDs.
Only a 409 clears it. Even a successful request followed by an empty pane listing keeps the grant until the child status arrives.
The process fixture observes the close command and exercises recovery from committed requests whose replies are unavailable to the next pass.
It observes a replacement starting in the same slot, receiving its key and taking the revised requirements.
Further revisions before or after the close still release the slot, and the replacement takes the latest requirements.
A claim after the wait starts another work generation, so a later return to ready keeps the old slot held for main.
A successful assignment followed by a returned route, another provider, another conversation, a credential and a dirty tree each prevent the stale cleanup.
Disabling automatic revoke failed the live grant assertion.
Bypassing credential validation failed the retry after a revision that kept the same route.
Treating every generation as the same made the stale pass close the pane after a claim and reopen.
The fixture models lost replies at operation boundaries and makes no claim about a real terminal or atomicity across Git, Overlord and the journal.

The existing seat-loss path requires an unregistered worker.
Manual launches have no restart reservation and peer workers use their own reservation protocol.
These boundaries remain separate.

## Reported repairs

An automatic repair of a delivered report held its slot in the same way when main rejected the report, and revised it, just after the repair worker registered.
The assignment fence refused the stale repair, and the waiting-only proof never released it.
`Worker.lean` now judges both kinds with `overtaken`: a wait needs a later revision, while a repair is overtaken at the same revision as well.
Its theorems show that leaving reported for ready at the same revision is exactly a reject, and that a step keeping the generation leaves an idle task idle.
The second is proved for one step; together with the handwritten assignment fence, which needs the restart's report to be latest, it is why an overtaken attempt is not assigned.
Both cases release the same way, so a reject at the same revision is recognised from the revision alone, without reading assessments.
A slot whose checked-out commit is unreachable from any Git ref is never released this way, because releasing would strand the commit after the pane closed.
Run `cargo xtask rust-test --test workspace-command revised_repair`.
The real supervisor starts the repair for a failed check; after a reject alone or a reject and a revision, a pass closes the shell after the child exits, a later one revokes the grant and releases the slot, and one other seat worker takes the latest requirements.
A repair still owed, a claim by another session after the reject, a committed own assignment, local changes, another provider session, an unconfirmed pane and a commit unreachable from any Git ref each keep the slot.
Comparing a repair as a wait, requiring a later revision, dropping the assignment receipt check or the Git reachability check, and ignoring uncertain waits each fail these tests.
The production slot that showed the defect is not observed here; it is expected to release through its own pass after installation.
Independent review is warranted because closing a pane or revoking a grant on an ambiguous observation can interrupt work.

A consumer can also accept a delivered result or cancel the task after the restart registered and before assignment.
The assignment fence then refuses the operation, while the old recovery path required a ready task.
In both cases the next pass kept attempting an impossible assignment.
The two finished_repair cases in revised_repair.rs follow the refusal through a guarded exit, grant revocation and the actual slot inventory.
The Lean idle rule covers these phases and the generation proof excludes a later claim.

A restart can run in the checkout itself (Claude) or its parent (Codex).
Deriving the checkout by appending `tree` to the working directory made a retained Claude commit look unreachable and repeated the refused assignment.
Both observations now use the checkout from the slot claim and require the recorded directory to match one of the two launch locations.
The accepted repair case replays a Claude launch record, with a second pane in the parent. Cancellation exercises a Codex launch under a symlinked slot root.

## Observing a landing hold

The landing regression test could fail before the enabled seat loop made its first decision.
In an isolated run, delaying the enabled tick in `worker/seat.rs` by six seconds reproduced the missing reason at the five-second read in `command_test/seat_holds.rs`.
That explains how the assertion can fail without a bad scheduling decision.
The cause of the original delay is unknown.

The switch acknowledges activation before the loop reads the board and stores a reason.
The fixture checks that the reason starts empty, then uses `delivery::until` to read the first observable decision.
Every sample checks the simulated Overlord's cumulative terminal creations, and the observed reason must name landing.
Waiting for a particular reason could hide a wrong decision because the store keeps only the latest one.
Polling cannot recover a reason overwritten between samples.

With the same delay the revised test passed.
Temporarily recording a wrong reason one second before the landing reason failed the reason assertion.
With two ready reports and a runnable fixture repository and account, the controller created a terminal and the zero-start assertion failed.
The adjacent full-slot test also uses timed reads, but its key replacement must distinguish a new decision from an existing one.
The idle-loop tests exercise changes across multiple decisions.
Neither is evidence of the original delay.
