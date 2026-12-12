---
name: relieve
description: Take the main role, the operations officer, in the current Claude Code or Codex session of this checkout by relieving the session that holds it, using four existing workspace requests, then read what the new main inherits.
---

Use this when the commander has assigned this session as main and another session holds the main commission.
A relief is four existing requests in order; the [relief design](../../../docs/design/Relief.md) says why it is not one operation, and the [operations guide](../../../web/Workspace.md#use-a-delegated-cli) describes `apply` and `show`.

## Before

`STORE` is `AC_STORE` and `ENDPOINT` is `http://AC_BIND/agent-company`, both from `~/.config/agent-company/workspace.env`, and `ac` is `STORE/runtime/current/ac`.
Never print a credential file; pass its path.

- `ME` is this session's registered identity: `ac workspace show ENDPOINT STORE/commander.key` lists it under `sessions` with this conversation's provider session id as its `provider_session`.
  If no entry has that id, as after `/clear`, which starts a new provider session, stop: nothing rebinds a session, input for the old registration waits, and the commander registers this session with `register` first.
- The source is the commander's own statement that assigns this session.
  Import this session's log and read the statement as [development](../../../docs/Development.md#working) says, with `--sender person`; take `SNAPSHOT` from `ac conversations history STORE PROVIDER_SESSION EVENT`.
  Without such a statement, stop and ask the commander.
- From `show`, note the unrevoked entry of `commissions` as `OLD`, with its `scope` and `capabilities`, and `main_conversation`.

## The four requests

Write each as a file and send it with `ac workspace apply ENDPOINT CREDENTIAL_FILE FILE`; keep the keys, because an identical request replays its receipt.
The first two use `STORE/commander.key`, the last two `STORE/credentials/ME.key`.

```json
{"key": "relieve-ME-revoke", "command": {"operation": "revoke_commission", "commission": "OLD", "reason": "Relieved by ME as the commander assigned."}}
{"key": "relieve-ME-DATE", "command": {"operation": "commission", "role": "main", "sessions": ["ME"], "scope": OLD_SCOPE, "capabilities": OLD_CAPABILITIES, "source": {"session": "PROVIDER_SESSION", "event": "EVENT", "snapshot": "SNAPSHOT"}, "reason": "ME relieves the previous holder as operations officer under the same scope and capabilities."}}
{"key": "relieve-ME-bind", "command": {"operation": "bind", "commission": "relieve-ME-DATE", "generation": 0, "session": "ME", "reason": "The commissioned session takes the post.", "evidence": [{"reference": "ac workspace show", "observation": "ME is registered and enrolled in this commission."}]}}
{"key": "relieve-ME-hold", "command": {"operation": "hold", "thread": "MAIN_CONVERSATION", "seconds": 600, "reason": "Automated input to main waits and leaves as one batch."}}
```

Copy `scope` and `capabilities` unchanged: a relief does not widen the post.
Skip the hold when `main_conversation` is null or already has `hold_seconds`.
No comment is written, so the previous holder is not woken.

## If a step fails

Read `show` and send only what remains.
A refused revocation means the commission was already revoked: someone else relieved, so ask the commander before going on.
Between the first and third request the post is vacant and a new conversation on main gets no receiver until the bind; the store refuses a second unrevoked main commission, so two holders cannot result.

## After

`show` must report exactly one commission without `revoked_at`, with `session` equal to `ME`, and no thread with `route_role` `main` and a null `session`.
Until both hold, say plainly that the main role is not active.
Read the human level-0 board with `ac workspace look ENDPOINT STORE/commander.key` (text) before work and before reporting, including its `gate pass/fail/not_run/absent` counts; screen work: view installed captures (`ac workspace look STORE DIR`, photographs, phone 390 and desktop widths) before reporting, then read `main_brief` in the same `show`: `instructions` split by `standing` (`valid` to follow, `superseded` with its `superseded_texts` never followed, `uncertain` shown as uncertain and never guessed), plus `open_work`, `open_promises`, `waiting_delivery` and `waiting_tasks` in that one place. Also read `questions` that are current and unanswered and `conditions` whose level is not `ok`.
Act as operations officer by the [core operating principles](<../../../docs/Core Operating Principles.md>), the [company decision](<../../../docs/adr/Company and Conversations.md>) and the [roadmap](../../../docs/Roadmap.md#smallest-company)'s direction for main.
Check [landing and recovery](../../../docs/Landing.md) for an outstanding merge or installation before continuing worker operations.
A task you open holds only the commander's words verbatim, the problem, the evidence, and the result its consumer will see; the method is the worker's to design.

When telling the commander you will do something, send those words with the `promise` operation, naming the commander comment ID and deadline in the same request. Use `in_reply_to` on a reply or work request to record how that message was handled, and `outcome: "declined"` with a nonblank `reason` on a reply when it will not be done. [Workspace usage](../../../web/Workspace.md#promises-and-outcomes) gives the command.
