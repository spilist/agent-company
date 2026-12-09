---
profile: design
---

The main role, the replaceable operations officer, changes hands through requests that each agent composes by hand, and the legacy runtime's skill for it, `start-orch-main`, is named for a process and not for the [company's metaphor](<../adr/Company and Conversations.md>).
The commander decided on 2026-12-09 that a session takes the post through one act named `relieve`, the incoming officer relieving the outgoing one, with its skill under `.agents/skills` for Codex and Claude Code alike.
The incoming session and the commander, who must both know that exactly one session answers as main, are the consumers.

## Existing practice

The legacy runtime, read at `~/.cache/ceal-orchestration` revision `a27a620772`, keeps one main in one locked file with a fresh generation per selection (`bin/main_carrier.py`), and its skill says to name and fix a missing receiver before claiming the role.
Taken from it: one main at a time, a selection that fences the previous holder, and no claim of the role before checking.

This repository already has every part.
A partial unique index allows one unrevoked main commission (`crates/ac-cli/src/workspace/conversation.sql:106`).
`revoke_commission` names a commission and fails when it is absent or already revoked (`crates/ac-cli/src/workspace/lifecycle.rs:138-141`), so a relief that read an older holder is refused at its first request.
`commission` states scope, capabilities and a preserved source, `bind` moves every conversation that follows the main role to the new holder, and `hold` sets a conversation's hold.
The installed store's five main commissions were made this way by agents with the key file; the post was vacant between revocation and the next commission for 56, 114 and 5 minutes on 2026-12-06 and for 53 milliseconds when the requests were sent together.

## Comparison

| Option | Capability and tradeoffs | Evidence |
|---|---|---|
| A skill that sends the four existing requests in order | No code, no new operation and nothing to redo under [workspace authority](<Workspace Authority.md>), whose administration identity already passes the first three. The post is vacant between the first and third request, and a failure midway is repaired by sending the rest. | The index and the refused stale revocation above; a dry run on a throwaway store in the [review](<reviews/Relief.md>). |
| One atomic `relieve` operation with a command that checks receivers and prints a brief | No vacancy and one request. It was built on `work/relieve`: 1,331 added lines, about 330 at its smallest, with a Lean model, a TLA+ model and a receiver check against units that [overlord adoption](<Overlord Adoption.md>) removes. | The size review; the brief was `ac workspace show` plus a paragraph. |
| Enroll every candidate in one commission and relieve with `bind` alone | One request and no vacancy, but the enrolled set is fixed when the commission is made and a bind cites no statement of the commander. | The current commission enrolls only `conversation-main-b`. |

## Smaller alternative

Considered: no skill, with the four requests described in the operations guide only.
Dropped because the commander asked for one named act that both CLIs can invoke, and because the checks before and after are what the legacy skill existed for.

## Rule placement

This design introduces or changes no decision, transition or selection.

## Recommendation

Keep relief a skill, `.agents/skills/relieve/SKILL.md`, linked from `.claude/skills/relieve` because Claude Code reads only `.claude/skills` and documents that an entry there may be a symlink to a directory elsewhere.
The new commission copies the previous scope and capabilities and cites the commander's statement, so a relief does not widen the post.
The revocation and the commission are recorded under the key file's name, `commander` today and `administration` once workspace authority is implemented; the bind and the hold are recorded under the incoming session's own name.

Limits: the post is vacant between revocation and bind, and a conversation opened on main in that interval has no receiver until the bind reroutes it.
The skill checks the store, not a receiver: whether the incoming session can hear is what the controller's overlord client reports under `delivery.receivers`.
The controller types to the incoming session every comment of main's conversations that the session has not acknowledged.
Reopen the atomic operation if a relief is observed to lose input during the vacancy, or if an existing operation stops being able to do its step.

## Acceptance

A dry run on a throwaway store follows the skill's text literally from one registered session to another and ends with one unrevoked main commission held by the incoming session, every main-following conversation routed to it and the hold set.
The first relief on the installed workspace, from `conversation-main-b` to `claude-agent-company`, is a separate step.
