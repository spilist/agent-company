---
profile: design
---

A worker needs the commander's actual words, including every part of a multi-topic message, without relying on main to copy or select them. In the observed task `ws-open-originals-20261210-task`, delegated `open` cited the main commission's older source instead of the terminal request. The request was event `bc790c26-0b54-4b83-827e-e44a5a942d18` in Claude session `036fee75-d4c8-4406-a018-c8bf51aee459`; the preserved mission cited a different 2026-12-08 event. These are different facts: a source may authorize main without explaining a particular job. This note proposes a path; it does not claim the path is implemented or that the quoted task is satisfied.

## Existing practice

The legacy orchestration checkout at `~/.cache/ceal-orchestration` uses worker orders and composed seat prompts; its `design/charter-review-20261105.md` describes the order in the prompt and multiple prompt compositions. Its `design/evidence/comment-audit-20261130.md` manually maps operator comments to responses, jobs and missing promises. That audit exposes omissions but is not automatic causal capture; we take its distinction between original words and their destinations, not its manual copying.

Here, the [conversation archive](<../../crates/ac-cli/src/conversations/Conversation Contract.md>) imports provider logs and classifies origins and workspace deliveries, but does not automatically import sessions. The context hook records submitted text, provider session, turn and transcript path locally, including inputs whose origin is not established. The [workspace](<../../crates/ac-cli/src/workspace/Workspace Contract.md>) `work` operation records its source conversation and fenced message coverage. `open` instead cites a creation grant or commission for a delegated author; it carries no source conversation or active provider turn. No existing field establishes which terminal input caused that call.

## Comparison

| Option | Capability and tradeoffs | Evidence |
|---|---|---|
| Captured provider prefix and fenced work context | Preserve an ordered, verified human-input prefix and automatically associate it with work created in its bound execution context; unrelated prior input may also be included and must remain distinguishable. Missing context is explicit. | `statements` classifies imported inputs; `work` already records a conversation basis. |
| Main selects or quotes original text | Small change and compact briefs, but depends on memory and can omit a clause or choose the wrong message. | The reported icon-toggle omission and this mission's older commission source. |
| Pick the latest text in the main session | Simple but cannot establish causation across queued input, multiple work items, continuations or earlier relevant instructions. | The wrong-source case and multiple submitted inputs sharing a turn in the hook contract. |
| Send the entire unverified hook log | Avoids selection, but mixes automated deliveries, unknown senders and possibly other branches; the hook alone cannot attest human authorship. | The archive's provider and delivery classification is a separate boundary. |

## Smaller alternative

Read the originating workspace conversation for `work`, retaining every commander message rather than selecting a sentence. This is useful for already linked conversations, and worker orientation can do it today, but it neither captures terminal messages nor establishes a link for delegated `open`. Calling the commission source the request would hide that gap.

## Proposed path

1. Capture the provider's session, turn and distinct prompt identity at submission, retaining exact text and the active transcript/head reference. Reuse the provider adapter and archive rather than classifying hook text independently. Reconcile captured inputs against archived provider events and recorded workspace deliveries; preserve each original event and its provenance. A missing event, ambiguous lineage, incomplete transcript or unknown origin remains unknown and is visible, not attributed to the commander. Replay must be idempotent and a log rewrite must not overwrite prior bytes.
2. Bind a compact, unforgeable-in-normal-operation execution context to the authenticated main session at the tool boundary, carrying the exact capture receipt and prefix head automatically to creation calls. A session or turn ID alone is insufficient: multiple submissions can share a turn, an input can queue while a tool runs, and a stale process can use the same session. The particular provider integration must demonstrate how the current execution receives and carries this context; if it cannot, creation remains unlinked. Do not pick the latest source by wall clock.
3. On delegated creation, atomically attach the ordered whole verified human-input prefix through that head and identify the authority source separately. This is causal context, not a claim that every earlier input is relevant or still binding. Keep later and revised inputs separately visible, and make a missing or unresolved prefix explicit to the worker. Conversation-first `work` retains its existing exact fenced conversation basis. Reconstruct a historical basis only when the stored coverage digest verifies the recovered versions; otherwise show unknown. Never use a newer amendment as though it was present at creation.
4. A worker receives the linked whole messages with source identities before planning. Search on the board uses the same stored originals. For each multi-topic input, record an explicit, reviewable partition into work, answer, promise, not done, or unknown; preserve the original and indicate uncovered text. The partition is an interpretation, not a machine proof of semantic completeness. A new or amended source invalidates any assertion that the old partition covers it.

Bound retained data and the retrieval window without silently truncating the stated prefix; paginate the full history and report a missing source. Treat provider logs and adapter fields as external boundaries: validate actual provider behavior, session lineage, origin classification and concurrent submission before enabling automatic linkage. A local hook receipt is not, by itself, proof of a human or workspace authority. Existing grants, source attestations and consumer acceptance continue to have their own meanings.

## Rule placement

| Rule | Lives in | Why a model cannot hold it | Remaining test |
|---|---|---|---|
| Prefix membership, source classification and unknown states | Lean | | Adapter and archive tests against real provider-shaped records. |
| A creation binds the authenticated session's current receipt and never substitutes authority as task input | Lean | | Controller test with unrelated commission source, replay and unavailable receipt. |
| Input capture, concurrent submission, creation, restart and replay ordering | TLA+ | | Process test across the hook, provider transcript and workspace transaction. |
| Partition coverage and invalidation after amendment | Lean | | Controller and page test showing untouched and unknown spans. |
| Parsing provider logs and authenticating the local session boundary | Handwritten | Files, provider versions and operating-system processes are external to the model. | Adapter and real-session boundary tests including spoofed, queued, rewound and incomplete input. |

## Recommendation

Use the prefix and causal-context path, starting with an adapter experiment proving that both supported providers can carry an exact active input context into workspace creation. If either cannot, expose unknown and use the linked workspace conversation path until its integration exists. The key assumption is that the provider exposes enough stable identity and lineage at the point a creation call executes; test that before promising automatic linkage. This follows the [conversation workspace contract](<Conversation Workspace Contract.md>) while keeping original source, delegated authority and interpretation distinct.

## Acceptance

In a real main session submit a single message containing two requests, including the omitted icon-toggle wording; create separate work without selecting or copying either sentence. A fresh worker must receive the whole exact source and the board must find it and show where each part went. Repeat with an unrelated older commission source, an earlier still-relevant instruction, a queued later prompt, a source amendment and a restart. Compare stored identities and bytes with the provider transcript. Missing or ambiguous capture must appear as unknown rather than a different request. Verify the same journey for browser-originated input, and use a phone to inspect the board. No synthetic test alone establishes this operating behavior.
