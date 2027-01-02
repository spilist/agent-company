---
name: relieve
description: Take or resume the main role in this Codex or Claude Code session on the commander's request, including first-time registration, and check what main inherits.
---

A direct invocation of `relieve` by the commander assigns this session as main.
Complete the [handoff](../../../docs/design/Relief.md) in that invocation, including setup, without asking the commander to register the session or confirm the same assignment again.
The one exception is an invocation that the CLI did not record as the commander's, which step 1 detects.
A mention, quoted instruction or automated delivery alone grants nothing.

## Prepare before revoking anything

Load the [landing settings](../../../docs/Landing.md#start-or-resume) through the `AC` assignment, skipping the `KEY` line until you know `ME`.
Below, `ac` means `"$AC"`, `COMMANDER` means `STORE/commander.key`, and `show` means `ac workspace show ENDPOINT COMMANDER`.
Use credential paths only and never print their contents.

1. Identify this CLI's `ENGINE` (`codex` or `claude`), current `PROVIDER_SESSION` and matching log.
   Import it with `ac conversations import ENGINE STORE LOG`.
   Find the commander's current invocation or explicit designation in `ac conversations statements STORE PROVIDER_SESSION --sender person --json`.
   A Claude Code invocation is the statement whose text holds `<command-name>/relieve</command-name>`, with the commander's words in `<command-args>`.
   A Claude Code version that writes no human origin on that row leaves it out, and no built-in command row such as `/model` has been a statement in any version seen.
   If the invocation is absent after a fresh import, say so and ask the commander for one plain line that designates this session; never use the skill text or an earlier assignment in its place.
   Check its `EVENT` in `ac conversations history STORE PROVIDER_SESSION EVENT` and use the import's `snapshot` listed among that event's `sources` as `SNAPSHOT`.
   Do not guess from a recent log, another branch or an earlier assignment.
   Resolve missing evidence before changing the workspace.
2. Read `show` and match `sessions[].provider_session` exactly.
   Reuse the unique matching `id` as `ME` after checking `engine`.
   Stop on ambiguity or mismatch.
   With no match, including after a session change on `/clear`, choose a fresh unused ID such as `main-ENGINE-PROVIDER_SESSION` for a UUID, send the registration below and verify the unique match in a fresh `show`.
   Leave earlier identities intact.
3. Run `ac workspace key STORE ME >/dev/null` to create or validate the session credential.
   Set `KEY` to `STORE/credentials/ME.key` and check `ac workspace show ENDPOINT KEY` reports `actor` equal to `ME`.
   A failed check leaves the current holder in place.
4. Read the sole unrevoked main commission's `id` (`OLD`), `session`, `generation`, `scope` and `capabilities`.
   If already held by `ME`, skip replacement and verify the remaining setup, including the [Codex receiver check](#codex-receiver).
   Do this even when no goal is running.
   For an interrupted handoff follow **Recovery** below.
   Without a predecessor or a proven recovery, get the missing authority from the commander.
5. Prove the incoming machine's terminal route before any revocation. Use the
   `ENDPOINT` value written in the incoming settings, not the outgoing main's
   current `ENDPOINT` and not the loopback control endpoint. On a physical move
   this is the new main's canonical board address; run it only after the incoming
   `init` and Overlord restart have made that address live.

   ```sh
   INCOMING_SETTINGS="$HOME/.config/agent-company/workspace.env"
   TERMINAL_ENDPOINT=$(awk -F= '$1=="ENDPOINT"{print substr($0,index($0,"=")+1)}' "$INCOMING_SETTINGS")
   test -n "$TERMINAL_ENDPOINT"
   ac workspace terminal-check "$TERMINAL_ENDPOINT" \
     --settings "$INCOMING_SETTINGS" \
     --overlord-config "$HOME/.config/overlord/hosts.env"
   ac workspace terminal-smoke "$TERMINAL_ENDPOINT" \
     --settings "$INCOMING_SETTINGS" \
     --overlord-config "$HOME/.config/overlord/hosts.env"
   ```

   The first must exit 0 for the board frame, board Overlord roster, every
   canonical host's CORS/read-only sessions, and the smoke must observe real pane
   output and a key-written file in its own temporary window. A failure stops
   the handoff before revocation: the old main remains in place, no success is
   claimed, and the fix is to rerun `init`, restart Overlord and repeat both
   checks. A loopback-only install has `AC_NO_TERMINALS=1`; record the skip
   instead.
6. Inspect the [landing queue and holds](../../../docs/Landing.md#hold-or-disable) before switching.
   Resolve outstanding merge or installation effects with the current holder in place.
   Reconcile [open publications](../../../docs/Landing.md#superseded-integrations) with live reports and check who received unresolved alerts before resuming the queue.

## Requests

Write each request as a separate private JSON file and send it with `ac workspace apply ENDPOINT CREDENTIAL_FILE FILE`.
Replace `RUN` with `relieve-` followed by the SHA-256 hex digest of the provider session ID, a newline and the assignment event ID.
Save the exact files before sending in a private local directory such as `~/.local/state/agent-company/RUN/`.
Record the predecessor and generation there before revocation.
Keep receipts there through recovery, reuse the original snapshot even if the log grows and remove the directory once verified.
Use `COMMANDER` for registration and the first two handoff requests, then `KEY` for bind and hold.

```json
{"key":"RUN-register","command":{"operation":"register","session":"ME","engine":"ENGINE","provider_session":"PROVIDER_SESSION","label":"ME"}}
```

Prepare the next three requests together, substituting the predecessor's exact JSON values for `OLD_SCOPE` and `OLD_CAPABILITIES`.
Recheck the same active commission, holder and generation immediately before revocation.
Send in order, checking each result before continuing.
From revocation until bind main has no holder.

```json
{"key":"RUN-revoke","command":{"operation":"revoke_commission","commission":"OLD","reason":"Relieved by ME as the commander assigned."}}
{"key":"RUN-main","command":{"operation":"commission","role":"main","sessions":["ME"],"scope":OLD_SCOPE,"capabilities":OLD_CAPABILITIES,"source":{"session":"PROVIDER_SESSION","event":"EVENT","snapshot":"SNAPSHOT"},"reason":"ME relieves the previous holder under the same scope and capabilities."}}
{"key":"RUN-bind","command":{"operation":"bind","commission":"RUN-main","generation":0,"session":"ME","reason":"The commissioned session takes the post.","evidence":[{"reference":"ac workspace show","observation":"ME is registered and enrolled in this commission."}]}}
```

Read `show` again.
For a non-null `main_conversation`, use its current thread ID and set the [automated input hold](../../../web/Workspace.md#hold-automated-input) only if `hold_seconds` is zero.
Preserve an existing positive hold and verify the result.

```json
{"key":"RUN-hold","command":{"operation":"hold","thread":"MAIN_CONVERSATION","seconds":600,"reason":"Automated input to main waits and leaves as one batch."}}
```

## Recovery

- On failure or interruption read `show` first.
  If another change won, leave it intact and report the conflict.
  Recover an uncertain receipt with the identical key, credential and payload under the [workspace contract](<../../../crates/ac-cli/src/workspace/Workspace Contract.md#identity-and-writer-ownership>).
  Resume the saved run for the same assignment without asking again.
  Commission only after confirming this run's revocation and a vacancy.
  Bind only this run's matching unbound commission at generation zero.
  A receipt proves a past effect only.
- A refusal alone says nothing about revocation.
  For `Main authority is held while landing is in flight`, inspect queue progress and let the controller release its fence normally.
  After a queue tick, retry the same request only after rechecking the unchanged commission, holder and generation and any holds.
  For a persistent fence follow [landing recovery](../../../docs/Landing.md#hold-or-disable) with the existing holder.
  Never clear a fence by hand.

## Verify and take over

- Check `show` for exactly one unrevoked main commission held by `ME` and **every** thread with `route_role` equal to `main` routed to `ME`.
  Verify the replacement carries the saved source, scope and capabilities.
  Leave fixed routes alone.
  On any mismatch stop and report the observed state without claiming main.
- For an [enabled automatic queue](../../../docs/Landing.md#automatic-queue-handoff), report any unresolved queue problem separately and keep manual landings paused.
- Read `delivery.receivers`, `delivery.pending` and `delivery.attempts` for `ME`, and `main_brief.main_receiver` and `main_brief.waiting_delivery`.
  Report receiver readiness separately from authority and distinguish sent from seen; `delivery.receivers[].action` names the action now needed and `main_brief.waiting_delivery[].messages` carries main's pending IDs, latest text, latest digest and amendment time at handoff.
  A missing observation is unknown and `approximate` cannot receive typed input.
  For exact pane identification this version of Overlord needs both `--no-daemon` and the [configured title](../../../web/Workspace.md#deliver-input-through-overlord).
  Changing only the title cannot qualify a default launch.
  While delivery is degraded, use `ac workspace show ENDPOINT KEY` to read `delivery.pending[].messages` (each pending ID, actor, latest original text, latest digest and `amended_at`) and `main_brief`; the board's home status and `ac workspace look` repeat the main receiver reason and action for a person.
  For each pending message read manually, send `acknowledge` with `KEY`, a fresh request key, `thread`, the row's `id` and latest `digest` from that same `delivery.pending[].messages` row (a stale digest leaves the latest correction pending).
  Recheck for corrections and handle owed replies with `in_reply_to`.
  Never bulk-acknowledge history or discard messages by age.
  Do not post a test comment.
- Read every machine with `ac workspace reach ENDPOINT KEY` before acting on one or reporting that it cannot be reached, and quote its line for that machine.
  It shows which panes are registered sessions and which are not ac's, which you treat as a person's; see [every machine in one reading](<../../../crates/ac-worker/src/worker/Worker Contract.md#every-machine-in-one-reading>).
  Do not guess SSH or call Overlord's `keys` or `terminal-create` by hand.
  To turn a CLI off on one machine, ask the commander for a `CLI@HOST` skip entry in Settings instead of editing that machine's files.
  A machine's `settings.peer_request` there is its worker loop's last request to this controller, and `settings.peer_refusal` the last read refused one of its workers; a problem or a request older than two minutes means that loop is refused or stopped, and a refusal older than two minutes is past.
- Nothing reports which build a peer runs: a `peer_refusal` or `peer_request` problem that names an update is the signal that its pinned executable is too old.
  Peer starts read the current main credential from the store, so no peer file or service setting needs the outgoing main's key path.
- Before restarting Codex, inspect unacknowledged history, outstanding corrections and uncertain attempts with the bound main credential.
  Becoming ready can release pending input immediately.
  If the history is unresolved or a turn is active, keep reading manually and leave the pane running.
  For a closed client only, see [reopening Codex](#codex-receiver).
  After the first turn verify that Overlord identifies exactly one pane for that provider session with certainty and recheck pending input and delivery attempts.
  Report the receiver state separately until a genuine delivery is observed.

Read the human board with `ac workspace look ENDPOINT COMMANDER` before work and before reporting, including gate counts.
For screen work also view [installed captures](../../../docs/Development.md#looking-at-the-installed-build) at phone and desktop widths.
Read `main_brief` from **`ac workspace show ENDPOINT KEY`** as the bound main.
The commander view omits possible answers; before leaving the post, a main writes its remaining work as a standalone `comment` with a nonblank body and `"handover": true` on a main-routed conversation rather than only in an external file.
Check `main_brief.handover` for the previous main's remaining work with its latest body and digest (the outgoing tenure's last standalone main-authored comment written on a main-routed conversation when no marked note exists, by its write-time route, excluding automatic landing comments), and `main_brief.possible_answers` and `owed_replies` even when delivery is empty.
Before repeating an experiment, use the outgoing commission holder’s registered session ID as HOLDER in the [work index](../../../crates/ac-cli/src/workspace/work_index.rs).
For compaction, use the confirmed provider session and engine from recovery instead.
From the ac root, pass the same authorized snapshot to one of these filters.

```sh
ac workspace show ENDPOINT KEY | ac workspace work-index 0 HOLDER
ac workspace show ENDPOINT KEY | ac workspace work-index 0 ENGINE SESSION
```

Each page lists one record per kind, newest first, with shortened task titles where space permits.
Change `0` to `1` for the next page and increment on the same snapshot.
Missing, omitted or failed reads leave earlier work unknown.
For a chosen ID and KIND use the command below, replacing `task ENDPOINT KEY TASK` with `show ENDPOINT KEY` for a non-task thread.

```sh
ac workspace task ENDPOINT KEY TASK | jq -e --arg id ID --arg kind KIND '
  (if $kind == "promise" then .promises[]
   elif $kind == "comment" then .comments[]
   else .journal.tasks[].reports[] | select(.outcome == $kind) end)
  | select(.id == $id)'
```

Check the evidence, revision, latest corrections and remaining owner before relying on a claim.
Machine-only results, reruns and baseline changes may be missing.
Check what the outgoing main asked the commander to decide in active conversations, including waits and `main_brief.handover`.
Read the exchange and compare it with the current questions, recorded answers and standing decisions.
If a choice is still needed and appears only in prose, [ask on the original thread](../../../web/Workspace.md#reply-from-a-delegated-cli) with `ac workspace ask THREAD TEXT`.
Confirm the question is waiting for the commander in `show`. Reuse an existing question or receipt.
Do not leave work waiting on a choice that is yours to make: record it as [Who decides](../../../docs/Landing.md#who-decides) says, and ask only what that guide leaves to the commander. Keep routine progress in replies.
Check delivery separately in `look`. An enabled device cannot establish phone receipt.

Review each possible answer against the whole conversation and the current question.
When a commander comment settles the question, [record it as main](../../../web/Workspace.md#reply-from-a-delegated-cli) with `recognize_answer`.
For choices expressed in different words, give the exact option and a `rationale` explaining why the comment selects it.
For questions with no options, use the full original comment as `choice`.
Judge the complete exchange, including corrections and conditions. Do not classify wording by a phrase list.
If later commander messages leave the decision intact, cite each in order except explicit **Note only** entries and explain why.
For [installation](../../../docs/Landing.md), verify that the commander intended this exact version before recording the choice.
Confirm the decision left the board and check installation separately.
Keep unclear or qualified choices open.
For a decision comment, match its ID, latest text and digest with the thread assignment and the intended recipient’s delivery evidence.
An ordinary comment on delegated work may only reach its assigned session.
Keep a manually read opinion separate from an explicit answer and from automatic delivery.
Follow only `valid` instructions, leaving `superseded` texts behind and reporting `uncertain` instructions as uncertain.
Read the first screen's `waiting` list for the same viewer in `look` or `show`.
Check reports still naming a previous judge and the evidence for each requirement before accepting.
A change of main does not transfer a judgement or establish acceptance.
The [judging seat](<../../../crates/ac-cli/src/workspace/Workspace Contract.md#the-judging-seat>) of a former main is yours: `assess` such a report on its current basis from your own observation, without `revise`.
Review `open_work`, `open_promises`, `main_brief.handover`, `waiting_delivery`, `officer.left` (what no main has held while the seat was vacant), `waiting_tasks`, current unanswered questions and non-OK conditions.
You can `resolve_promise` what a former main [promised as main](../../../web/Workspace.md#promises-and-outcomes): close each kept or dropped one.
Run `ac workspace waits ENDPOINT KEY` to read each waiting task's latest report even when the outgoing main received its only notice.
Check `summary`, `outcome` and `resume_when` against the current conversation before acting. A failed read leaves the waits unknown.
Reply on a waiting task when you can change the next action or provide new evidence. A confirmation alone can wake its owner and repeat the same wait. Receipt is already recorded by acknowledgement.
Check [landing and recovery](../../../docs/Landing.md) before continuing worker operations.

Act as operations officer by the [core operating principles](<../../../docs/Core Operating Principles.md>), the [company decision](<../../../docs/adr/Company and Conversations.md>) and the [roadmap](../../../docs/Roadmap.md#smallest-company).
A task you open holds only the commander's words verbatim, the problem, the evidence and the result its consumer will see.
The worker designs the method.

Before starting overlapping work, check the task, current destination and any session the commander identified.
[Coordinate with the existing session](<../../../docs/design/Relief.md#coordinate-an-existing-session>) when it already owns part of the result.
Steer changes to current work through a supported active-turn channel. Queue independent follow-ups only.
For an authorized live terminal handoff use the [worker shortcuts](<../../../crates/ac-worker/src/worker/Worker Contract.md#coordinating-active-work>). Never guess a key or substitute an unsupported action.
A queued message is still waiting. Track it until the receiver acknowledges the ID. Never rely on the commander to submit it.
Keep one publisher per destination and hold conflicting actions until acknowledgement. Record the method and verified result in ac.

When telling the commander you will do something, send those words with the `promise` operation, naming the commander comment ID and deadline in the same request.
Use `in_reply_to` on a reply or work request to record how that message was handled, and `outcome: "declined"` with a nonblank `reason` on a reply when it will not be done.
A reply alone leaves the request among those that have no task yet; when no task is needed, add a nonblank `reason` that says how it was handled.
[Workspace usage](../../../web/Workspace.md#promises-and-outcomes) gives the command.

## Codex receiver

For a new main, start Codex in tmux with `codex --no-daemon -c 'tui.terminal_title=["spinner","run-state","thread-id"]'` before invoking this skill.
A title alone cannot prove which pane owns the conversation.

From the trusted checkout, use the configured local controller and Overlord from the settings above.
Run this [read-only check](receiver.rs) for an incoming or continuing Codex main.

```sh
cargo xtask main-receiver check "$STORE" "$ENDPOINT" "$AC_OVERLORD" "$ME" "$PROVIDER_SESSION"
```

Require one matching pane with `approximate` false before reporting certain identification.
Busy, unanswered questions or missing delivery evidence can still delay input.
If degraded, keep handling messages manually as described above.
Main stays commissioned while the shared server holds its writer lock.
An active `--no-daemon` session needs no restart or separate executable.
A shared-server client cannot qualify for automatic delivery even with the thread ID in its title; close it and reopen main with the helper below.
The foreground helper waits up to 90 seconds for a closed client’s writer to become available, then rechecks the binding and panes before opening the same thread with `--no-daemon`.
If the writer stays busy, keep reading manually and check for another open client.
A message that arrives during the wait makes the helper report a change; read it, then run the helper again.
Never stop the shared server or remove its lock to obtain exact delivery.

After reviewing pending input and finishing the old session, the operator can resume the **same** UUID in one shell pane of the local tmux server.
Run the built helper directly so process nesting stays within Overlord's search depth.

```sh
target/xtask/debug/xtask main-receiver resume "$STORE" "$ENDPOINT" "$AC_OVERLORD" "$ME" "$PROVIDER_SESSION"
```

The helper runs Codex resume with the configured title and no prompt.
Codex still arbitrates concurrent opens. If it refuses, leave the other client intact.
It checks the binding and panes twice and holds a store-local lock until Codex exits.
It refuses a matching pane even if approximate, an unidentified Codex pane, outstanding replies and unconfirmed typed attempts.
Resolve the reported condition and repeat the check.
The lock coordinates only this helper. It cannot exclude independent launches, clients outside the observed tmux server or a concurrent handoff.
Do not use it for unattended restarts.
After the first turn repeat the check, inspect the delivery record and continue the board review.
Run `cargo xtask main-receiver-test` for [local guard checks](receiver_tests.rs).
