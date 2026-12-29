---
profile: design
---

One direct invocation of the `relieve` skill by the commander assigns the current Codex or Claude Code session as main, the replaceable [operations officer](<../adr/Company and Conversations.md>).
The incoming session completes registration and the change of holder, checks who can receive input and reads what it inherits.
The invocation counts once the imported log holds it as the commander's statement; a Claude Code slash invocation does when its row carries a human origin, and where a CLI version records none the skill asks for one plain designating line.
The commander needs to know who holds the role, whether messages can reach that session and whether the landing queue can continue.

## Existing practice

The legacy runtime kept one main in one locked file with a fresh generation per selection (`bin/main_carrier.py`).
Its `start-orch-main` skill required checking the receiver before claiming readiness.
We retain one holder, replacement of the previous holder's authority and an explicit receiver check.

First use adds three independent checks.
An unregistered session needs a verified identity before revocation.
A running landing queue can temporarily fence revocation.
An approximate receiver match leaves delivery pending even when authority has transferred.

## Comparison

| Option | Capability and tradeoffs | Evidence |
|---|---|---|
| One shared skill composing existing requests | Supports first use and preserves the commander's exact assignment, scope and capabilities. A vacancy lasts from revocation until binding. | The [workspace contract](<../../crates/ac-cli/src/workspace/Workspace Contract.md#identity-and-writer-ownership>) supports credential bootstrap while serving and replay after a lost reply. A dry run measured a 224 ms vacancy. |
| One atomic `relieve` operation | Removes the vacancy. Registration, the provider pane and the service configuration remain separate. | An earlier implementation had its own command and models. |
| Enroll all candidates in one commission and use `bind` alone | Avoids a vacancy for an enrolled candidate. A new provider session can fall outside the fixed set and the bind carries no assignment source. | [Lifecycle implementation](../../crates/ac-threads/src/threads/lifecycle.rs) |

## Smaller alternative

The original skill left registration to the commander and checked for unrouted threads only.
That interrupted first use and allowed a thread routed to the wrong session to pass.
The existing registration and authenticated reads cover both gaps.

## Rule placement

| Rule | Lives in | Why a model cannot hold it | Remaining test |
|---|---|---|---|
| Current main may cite a commander answer subject to question state, option identity, explanation, subsequent choices and release constraints | Lean | | |
| Read authenticated sources, ordered follow-ups and version digests together and protect citations | Handwritten | The transaction reads durable receipts and earlier serialized evidence. | Try an edit after upgrading and race a new message against review. |
| Recover a Codex terminal on a held writer: wait up to 90 seconds for its release, recheck binding and panes, then open with `--no-daemon`; never attach main to the shared server | Handwritten | Only the host can inspect the writer lock and the tmux panes. | `cargo xtask main-receiver-test` for the busy, release and launch arguments; after the first turn `main-receiver check` reports one pane with `approximate` false and delivery is verified independently. |

## Authority and concurrency

The [workspace rules](../../crates/ac-threads/src/threads/spec/Workspace.lean) own operation authority.
The [unique index](../../crates/ac-journal/src/journal/schema/conversation.sql) limits unrevoked main commissions to one.
Revocation names the commission and bind checks generation, so a previously revoked commission cannot be revoked again and a stale bind fails.
A holder change within the same commission can race the preflight because revocation checks no generation.

## Recommendation

Keep `.agents/skills/relieve/SKILL.md` shared through the `.claude/skills/relieve` symlink.
Prepare the incoming identity, verified credential, preserved source, exact requests and landing handoff before vacating the post.
The commander credential authorizes registration, revocation and commission.
The incoming session binds and sets any missing hold under its own name.
Before a holder is replaced, it posts its remaining work as a handover comment with `handover: true` on a main-routed conversation; the successor reads it in `main_brief.handover`, with the previous tenure's last standalone main-authored comment written on a main-routed conversation as fallback for unmarked notes, classified by its write-time route.
No peer setting or operator file needs to name a main credential: `ac worker pull`, the resume tick and the landing supervisor read the current main's key from the store on each run.
The [landing supervisor](../../crates/ac-landing/src/landing/supervisor.rs) can temporarily fence main even during a queue observation.

During a vacancy main-following conversations have no receiver until bind reroutes them.
Delivery has its [own evidence](<../../crates/ac-delivery/src/delivery/Delivery Contract.md>), including pending input, uncertain pane identity and provider observation of sent text.
Reopen atomic replacement if input is lost during a vacancy, a concurrent bind defeats the preflight or an existing request can no longer complete the handoff.

## Acceptance

On a disposable controller start with one bound main and an unregistered provider session.
Use the commander's invocation from its imported log and verify that the session credential authenticates before revocation.
After binding check the sole active holder, unchanged scope and capabilities, every main-following route, preserved fixed routes and existing positive holds, and no added comment.
Check that the successor's `main_brief.handover` carries the previous main's handover note with its latest digest, that other viewers and a vacant seat see none, and that a new main's own note does not appear to itself.
Replay uncertain requests and repeat the invocation as the holder without replacing the commission again.

On an enabled queue, a temporary fence must leave authority intact until the controller releases it.
With an approximate receiver, report the pending messages and explain how to restore delivery while preserving new input and corrections; `delivery.pending[].messages` and `main_brief.waiting_delivery` name each pending ID with its latest text and digest, `delivery.receivers[].action` and `home.stalled.main_receiver` state the reason and needed action, and manual `acknowledge` of the latest digest verifies recovery without typing into the approximate pane or bulk-acknowledging history.

## Coordinate an existing session

A session already working on a related repository can supply an observation or deliver its own commit without taking over main.
Use the existing assigned conversation and [delivery](<../../crates/ac-delivery/src/delivery/Delivery Contract.md>) for a registered worker.
Confirm its route, latest input and outstanding attempts. A delayed receipt can still arrive.
Keep the same request ID across recovery.

For an outside session that the commander has specifically authorized main to contact, main can coordinate directly as an operator.
This grants no commission, project credential or standing permission to type into other terminals.

Choose the timing from the work that depends on the message.

| Intent | Action | Evidence |
|---|---|---|
| Change work already in progress, especially who may publish | Steer the active turn through a supported channel for that exact conversation. Hold the dependent action until acknowledged. | The receiving agent cites the request ID and changed plan before acting. |
| Independent follow-up | Queue independently and check back. The CLI controls consumption timing. | A queue entry proves only that the request is waiting. |
| Start a new turn | Submit to a verified idle session with an empty input and no open question. | Verify receipt and then check the result independently. |

Confirm the machine, pane, foreground agent, conversation and actual repository together.
Use one request ID. Include the desired result, deployment owner, revision and limits.
Preserve existing drafts, pending questions and other queued inputs.
If the intended channel is unavailable, record the outstanding handoff and keep checking it.
Never depend on a person to promote a queued request.
Before any retry check the transcript and the workspace for the original ID.

In a live Codex trial, Tab left the request queued while the agent worked.
The agent independently discovered its local guide before the request arrived.
The operator pressed Enter and the agent then acknowledged the ID in the same turn.
Attribute that promotion to the operator. A queued item and a related reply without the ID are insufficient evidence of steering.
Key meanings depend on the CLI and its current mode. For a supervised terminal handoff use the [worker adapter](<../../crates/ac-worker/src/worker/Worker Contract.md#coordinating-active-work>). Never automate Enter against a busy screen.
See [busy receivers](<../../crates/ac-delivery/src/delivery/Delivery Contract.md#the-hook-channel>).

Record timing, sender, acknowledgement and result in the [owning conversation](../../web/Workspace.md#use-a-delegated-cli).
Keep private terminal details out of public changes. Verify the actual revision and running service independently.

A live trial joined two checkouts after independent releases had replaced one another. Both commits survived the merge. The second session confirmed the integrated revision and browser behavior on its machine. Main checked the public and private views separately and recorded the observations in the original goal. A follow-up used a new ID and verified the new release on both machines.

## First-use checks

Isolated HTTP trials with synthetic Codex and Claude Code logs exercised the skill's request templates against the same controller code as the checkout.
Both preserved two main routes, one fixed route and the incoming source across a restart before bind.
One set a 600-second hold and the other kept a 315-second hold.
A fixture fence refused revocation without changing the holder.
An approximate pane from a stand-in Overlord received no typing.
While reading by hand, acknowledging an earlier text left its correction and a new message pending.
The trials used a simulated fence and restarted disposable controllers directly, leaving natural queue release and the installed service manager outside their coverage.
