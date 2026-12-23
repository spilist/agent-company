Review of branch `worker-launch-fixes` at `db574dc` against `origin/main`, written for the task `ws-open-worker-launch-20261210-task` and read as a change of authority first.

Verdict: merge after named fixes.
Fixes 1 and 2 decide whether the authority part may merge at all; without them, merge only the launch behaviour and leave the commander key in place.

One independent reviewer read the diff, the designs it followed, the worker contract and the two Lean files, then ran probes as extra process tests in a claimed slot: a throwaway store, a server on a free port, its own runtime folder and the stand-in overlord.
The probes were removed afterwards and are not on the branch.

## Findings

Ordered by consequence.

1. The new principal passes `assign`, which an earlier proposal that was not built refuses to administration.
   That proposal says administration "passes exactly register, grant, revoke, commission, revoke commission and bind" and that "context, assign, revise, cancel and hold need `manage` and are likewise refused".
   The [workspace contract](<../../../crates/ac-cli/src/workspace/Workspace Contract.md>) passes only register, grant and revoke.
   The branch lets `controller` assign any conversation to any session or to nobody.
   Observed with `controller.key`: the task's conversation was taken from the session that held it, then unrouted, and a conversation whose target is `main` was assigned to a session the same key had just registered; each returned 0.
   It does so by overwriting the `manage` fact in handwritten code (`operations.rs`, `manage: generated::assignment_authority(...)`), so the Lean table, `RULES` and `COMMAND_DESCRIPTIONS` still print `assign | manage` while an actor with no `manage` grant passes.
   Each such assignment also stores a task revision whose actor is `controller`.
2. Nothing bounds the principal, in proof or in test.
   `grant` and `revoke` are unbounded: the key granted `create, work, manage, assess, publish` at company scope and revoked a grant the commander had issued.
   A session it registered, granted and keyed with `ac workspace key` then opened a conversation.
   `register` under an existing name is refused only by the table's uniqueness error.
   Commission, comment, open, discuss, revise, cancel, hold and take were refused, as claimed, but three mutants that remove those limits pass every test (M1 to M3 below), and two Lean mutants build: commission moved to the administrator's row, and `assignmentAuthority` returning `administrator || manage` for every action.
   No theorem mentions `assignmentAuthority` or `nameAvailable`.
3. The name `controller` is already the server's own.
   The duty rule posts into main's conversation with actor `controller` (`duty/mod.rs:203`), and that proposal reserves `administration` for the key holder as a separate name.
   A grant now reads "issued by controller" whether the server or any holder of the file made it, and the proposal's "names the registered session that is acting" is absent, so the record still does not say who started the worker.
4. The key separates names, not holders.
   `controller.key` is created by the server beside `commander.key`, both mode 600 in a 700 store, owned by the user every agent runs as.
   The worker's prompt names `STORE/credentials/NAME.key`, so the store path is known to it; neither key is in the prompt or the kept environment, and both are one folder above the worker's own credential.
   `ac workspace key STORE controller` now prints the credential where `main` answered "Reserved credential identity".
   The relieve skill still uses `commander.key` for commission and bind, so agents now hold two administration credentials.
   The token forms do not cross: the commander's secret under the `controller:` prefix and the controller's secret without it were both refused.
   The identity route still hands out only the commander's credential; a `controller` token is accepted by every authenticated route as any credential is, including `state` (full view) and image upload, and is refused `hook-claims` and source observations.
   No schema changed and the version stays 12; an older or restored store gets the file at the next server start, and until the server is restarted a new `ac worker` fails on the missing file.
5. A start silently takes a task that another session is working.
   With the conversation assigned to a session that had taken the task and had unread input, `start` then `pass` reassigned the conversation, revised the task from `running` to `ready`, and the first session's report was refused; `start` said nothing.
6. A daemon that is not running counts as uncertain.
   With `AC_OVERLORD` at a closed port, `start` answered "Window creation is uncertain; slot remains held: io: Connection refused" and kept the slot.
   After any uncertain start, `pass` answers "Look: the pane is gone and no exit was typed" with status 2 every time, and a restart answers "already holds a slot; follow it with pass".
   A person must find the window, close it and release the slot by token; the contract says only that the claim "remains for investigation".
   Overlord already answers a repeated `request_id` with the first pane (`viewport/layout.rs:149-154`), and the request is in `worker.json`, so a repeat of the same create resolves the case without a new rule.
7. Two starts with one NAME at once both proceed.
   Both passed the name check, both claimed a slot and both asked for a window; `pass` and `enter` find only the first slot, so the second slot and its window are orphaned.
   The check is a read by the client before it acts; `main` has the same race, and the branch's "single-use" does not close it.
8. The behaviour claims that held: `take` was accepted after `pass` alone; a restart under an ended name was refused in plain words; a refused window released its slot; a `pass` repeated after the credential file was removed re-registered idempotently and wrote it again.
9. The identity failure was not reproduced: six parallel runs of the workspace process tests, about twenty-five more during the mutants and 48 copies of the identity test twelve at a time all passed.
   The branch changes nothing in the identity route, the port choice or the start lock, so no race was found that it introduced.
   Unverified guess: the route reads `/proc/net/tcp`, which is not a snapshot, and misses the connection under host load.

## Mutants

24 on the handwritten and generated Rust, 13 survived; 2 on Lean, both built.
Survivors, verbatim:

- M1 controller counts as commander
- M2 controller is a participant
- M3 administrator passes manage for every action
- M7 name check ignores credential file
- M9 failed preparation keeps slot
- M10 no agent pre-check before claim
- M11 uncertain create releases slot
- M13 credential written before grant and assign
- M14 registered ignores credential file
- M15 408 treated as refusal
- M18 thread lookup ignores target
- M19 no authority text for controller
- M20 assign always sent even when already routed

Killed: controller not authenticated, issuer recorded as commander, name check ignores registration, refused window keeps slot, pass never assigns, server error treated as refusal, no `controller.key` at start, the controller path removed, and the three generated-rule mutants (by the differential test).
M11 and M13 are the claims the report leans on: that an uncertain create keeps its slot, and that the credential appears only after the assignment.

## Size

About 45 of the added lines can go.

- `overlord::create` re-implements `post`, which already returns a refusal apart from a transport error; matching on its inner result is about five lines for the 24 added.
- The agent pre-check and the release inside the preparation closure cover the same failure (M9 and M10 both survive); keeping the one-line pre-check removes the closure and most of the 71 lines of churn in `start`.
- `nameAvailable` is a conjunction whose credential half nothing can reach, since a credential needs a registered session; one condition in `start` replaces the Lean function, its emitted copy and the call.
- The target clause of the thread lookup, the `already routed` guard, the controller branch of `authority_text` and the credential half of `registered` are each unpinned.
- If assign leaves the principal, `assignmentAuthority`, its emitted copy and the fact override go with it.

## Fixes before merge

1. Decide assign with the commander or main: remove it from the principal and have the starter assign under its own name, or amend the authority rule and bound it to the task conversation of a worker this principal registered.
2. State in Lean what an administrator without capabilities passes, and add process refusals for commission, comment, open, revise, cancel and hold, so that M1 to M3 and both Lean mutants fail.
3. Use the proposal's reserved name, or record why `controller` is shared with the server's own posts, and carry the acting session in the request.
4. Refuse or announce a start on a task that another session has taken.
5. Treat a refused connection as nothing created, and retry an uncertain create with the recorded request; say in the contract what a person does otherwise.
6. Pin the uncertain case and the credential order with assertions that kill M11 and M13.

## Limits of this review

- The Lean mutants were only run through the proof build, not through regeneration and the Rust tests; the Rust equivalents (M1, M3) survive the tests.
- "About 45 lines" is an estimate from reading, not a measured rewrite.
- The fixture overlord answers a refused create with 400; the real overlord answers 409 for every create failure, including "tmux returned an invalid pane" after a window may exist, so "4xx means nothing was created" is an assumption about overlord that no shared contract states.

## Dispositions

Answered on `worker-launch-fixes` after `origin/main` was merged into it, by the worker session `worker-launch-2` for the same task.
The [worker contract](<../../../crates/ac-cli/src/workspace/worker/Worker Contract.md>) states the resulting behaviour and its limits.

By finding:

1. Assign left the principal.
   `assignmentAuthority`, its emitted copy and the handwritten override of the `manage` fact are deleted, and `ac worker start` and `pass` take KEY, the starting session's own credential file, with which `pass` assigns the conversation under that session's name and by its own `manage`.
   The journal of the process test names the starter and never `administration`.
2. The principal is bounded in proof and in test.
   `administration_passes_exactly_register_grant_and_revoke` in `Workspace.lean` states what an administrator that is no commander, session, participant, capability holder or party to a commission passes.
   One process test has the key refused comment, discuss, hold, take, assign, revise, cancel and open, then has the same eight requests accepted from the commander or the assigned session, so a refusal is not a malformed request.
   Commission stays the commander's, which is narrower than the proposal's six; its refusal is proved and not pinned by a process test.
   Grant and revoke are not bounded by scope or issuer, as that proposal leaves them; whether the reviewer's probes of a company-scope grant and of revoking a commander's grant should be refused was asked on the task's conversation and is not decided here.
3. The key's actor is `administration`, in `administration.key`; `controller` stays the server's own name, and the three reserved names are one Lean rule, `reserved`, used by registration and by credentials.
   A request made with the key may carry `acting`, which only that key may send and which must name a registered session; the receipt and the grant record it, and `pass` sends the session named by KEY.
4. The limit that the key separates names and not holders is unchanged and is in the contract.
   `ac workspace key STORE administration` prints the credential as it did for `controller`, and the relieve skill still uses `commander.key`.
5. `start`, and the `pass` that registers, refuse a task that is running under another session and name that session; the `pass` half is not pinned by a test.
6. A refused connection counts as nothing created and releases the slot.
   Any other failed create is sent once more with the recorded `request_id`; what a person does when that also fails is in the contract.
7. The race of two starts with one NAME is not fixed and is in the contract as a limit.
8. Kept, each still asserted by the worker process test: `take` after `pass` alone, the refusal of an ended name, the released slot of a refused window, and the rewritten credential.
9. The identity failure was not looked at again.

By mutant, each applied alone and run against the workspace process tests:

- Fail now: M1, M2, M3, M10, M11, M13, M14, M15 and M20.
- No longer expressible, because the code is gone: M7 (`nameAvailable`), M9 (the preparation closure), M18 (the target clause) and M19 (the `controller` branch of `authority_text`).
- Seven more on the new code fail: a create that is not asked again, a refused connection treated as uncertain, a start that ignores a running task, an `acting` name that is not checked, `acting` accepted from any actor, a grant without its `acting`, and a name check that ignores registration.
- Three Lean mutants fail the proof build at the theorem above: commission moved to the administrator's row, assign moved to it, and `participant` added to the administration facts.

Size, as lines against `origin/main` and beside the same count at `db574dc`:

| Kind | At `db574dc` | Now |
|---|---|---|
| Handwritten Rust outside tests | +109 −34 | +110 −35 |
| Lean | +20 −9 | +31 −9 |
| Generated Rust | +30 −7 | +20 −7 |
| Process tests | +70 −0 | +194 −10 |

The lines the review named are gone: `create` goes through `post`, the preparation closure, `nameAvailable`, `assignmentAuthority`, the target clause and the `controller` text.
The handwritten total did not fall, because the same number came back for what the fixes ask: the starter's key and the `acting` field, the refusal of a running task, and the repeated create.
The `already routed` guard and the credential half of `registered` stay, now pinned by M20 and M14.

Limits of these dispositions:

- The fixture overlord now answers a refused create with 409, as the real one does; that 409 means nothing was created remains an assumption, stated in the contract.
- The repeated create was observed against the fixture only, not against the real overlord.
- No worker was started through the real overlord with the new arguments.

## Recheck

Dated 2026-12-10, on `worker-launch-fixes` after `193afb9`; the reviewer's recheck left three findings and three smaller requests, answered here by another worker.

1. The worker process test failed in 8 of 13 runs of the workspace process tests, each time on a count of lines typed to the stand-in overlord that was one too high.
   The extra line is the server's delivery of the task's opening comment to the worker's pane once `pass` has assigned the conversation and the pane reads idle, which is accepted behaviour.
   The test now counts the lines whose id begins with the start's request id, and the close keys, which carry no id; every other accepted line must be that delivery, to pane `%5` with the worker's session id and the idle expectation, or the test fails.
   The three counts and the exact entry, exit and close lines are asserted as before.
   The workspace process tests then ran 30 times in a row, each run with its 56 tests in parallel as the suite runs them, and all 30 passed; how many of those runs met the delivery was not counted.
2. On a store where an older binary registered a session named `administration`, the administration key passed `comment`, and `acting: "administration"` was accepted on a grant.
   `sessionActor` in `Workspace.lean` now says a reserved name is never a session, with `a_reserved_name_is_never_a_session`, and is emitted through the translator; the server uses it for the actor and for `acting`.
   Two handwritten lines where the facts are computed keep the rest of the theorem's assumption: only the commander or a session holds a capability, and only they pass the lifecycle fact of a bind.
   Registration under a reserved name was already refused.
   The administration process test inserts that session into the store, has the commander grant it every capability and commission it, and then has the key refused comment, discuss, hold, take, assign, revise, cancel, open and bind with the authority refusal, and refused a grant that names `administration` as acting with the key itself as proof.
3. `acting` was a name the key holder chose.
   `actingStands` in `Workspace.lean` now says a request by the administration key stands only with a named acting session and proof, and no other request names one.
   The proof is the acting session's own credential in an `acting-authorization` header, which the server authenticates and compares with the name; `ac worker pass` sends KEY, and `ac workspace apply` takes the file as a last argument.
   A request by the key without a name, without the credential, with another session's credential, or naming the commander with the commander's key is refused, each in the administration process test.
   This cost 40 handwritten lines outside tests.
   It proves that the requester holds the session's credential file, not which process sent it: every key is readable by the user every agent runs as, which the contract already states as a limit.

Smaller requests:

- The refusal in `pass` of a task another session is working is pinned: the worker process test has the starter take the task, expects the registering `pass` to fail, and frees the task again.
- The contract says who releases the slot after that refusal.
- `start` refuses a KEY that is the commander's or the administration's before a slot is claimed.
  That KEY's session has `manage` on the task is not checked in `start`: it would repeat the server's grant and commission rules in the client in more than ten lines, so it is still found at `pass`, as the contract says.

Nine mutants, each applied alone against the two process tests, all fail: a reserved actor counted as a session, capabilities held without being a session, the lifecycle fact not gated, a reserved `acting` accepted, `acting` needing no proof, proof accepted from any session, `acting` not required, `pass` not refusing a working task, and `start` not checking KEY.
