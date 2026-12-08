Track the rebuild's operating responsibilities against the original request, accepted decisions and observed implementation.
This map distinguishes implemented behavior, narrowed behavior requiring correction, explicit deferral and responsibilities not yet migrated.
It is a decision and navigation aid, not a second executable specification or a claim that listed source files were fully audited.

## Basis and limits

The original rebuild brief dated December 3 defines ownership of all company machinery outside product implementation and product-owned E2E entry points.
The [initial discussion](<design/Initial Design Discussion.md>) and [decisions](Decisions.md) record later choices, including original-message preservation, delegated autonomy, live CLI sessions and early self-development.
The commander requested the gap audit on December 5 (`msg_01a2455c-24b2-7271-8cbd-162ab29ec918`) and authorized remediation (`msg_01a24568-aceb-7980-b7c5-42170686e1fc`).
The originals and their conversational context remain in the operational conversation archive; repository summaries do not replace them.

The earlier source inventory identified 67 declared owner rows in legacy `design/tool-drift.md` at commit `747509a32e05575207f4e12e459d3a516b8b8c87`.
That count is not 67 verified runtime mechanisms: some table rows were split incorrectly, and implementation, callers and installed state need separate inspection.
This map groups responsibilities without marking any legacy installation retired.
Each actual migration must add its exact source revision, caller, state, installation, new owner, replay/recovery evidence and old-writer shutdown condition before cutover.

## Coverage

| Responsibility and original basis | Existing owner or source | Current ac scope | Disposition and next evidence |
|---|---|---|---|
| Agent map, principles and ADRs; Kody 1–3 | Legacy charter; Ceal agent map and principles | [Entry map](../AGENTS.md), [principles](<Core Operating Principles.md>), [decisions](Decisions.md), [vocabulary](<Company Vocabulary.yaml>) | Implemented documentation; repair implementation bindings whenever behavior changes |
| Original intent, edits and context | Provider logs; legacy brief and comment readers | [Conversation contract](<../crates/ac-cli/src/conversations/Conversation Contract.md>) preserves snapshots and selected lineage | Implemented for Codex import; provider-wide import remains unqualified |
| Delegation, roles, reserved decisions | Legacy charter, `tool_policy.py`, `main_carrier.py` | [Workspace grants](<../crates/ac-cli/src/workspace/Workspace Contract.md>) bind registered identities, capabilities, scope and preserved instructions | Implemented through authenticated HTTP; observed technical assessment and adoption use the original grant. Role and assignment alone grant no authority |
| Goals, tasks, ownership, waiting and cancellation | Legacy completion and job records | [Journal](<../crates/ac-cli/src/journal/Journal Contract.md>) owns revision/generation transitions | Implemented locally; priority/dependency/resource selection not migrated |
| Stable main, handoff and context continuity | `main_carrier.py`, `main_events.py`, compaction hooks | [Conversation controller](<design/Conversation Workspace Contract.md>) implements finite commissions, generation-fenced binding and main-route replacement; the [local recovery hook](<design/Context Recovery Qualification.md>) preserves bounded input context | Controlled idle-provider takeover and a new repair were observed; separate Codex compact, prompt-edit and resume tests now observe bounded hook output. Automatic reconstruction of all open work, arbitrary interruption, sustained operation and legacy retirement remain unqualified |
| Live Codex and Claude execution, hosts and availability | `seats/run.sh`, remote runners, `side_wake.py` | [Local Codex delivery qualification](<design/Workspace Delivery Qualification.md>) records installed direct-start delivery and authenticated receipt in the same interactive session | Local enrolled Codex path observed; the installed workspace typed one delivery each into an enrolled Claude Code and Codex tmux pane, and isolated Claude Code background sessions woke through a hook. A successful SSH delivery, sustained operation, other engines and provider lifecycle remain unqualified |
| Event, comment and scheduled delivery | `wake_gate.py`, `main-watch.sh`, scheduled events, hooks | [Delivery connector](<../crates/ac-cli/src/workspace/delivery/Delivery Contract.md>) selects persisted input and retains submission, receipt, routing and recovery evidence | One installed browser/CLI input path observed, and one [failed-unit trigger](<design/Trigger Delivery.md>) event reached an enrolled pane on the installed workspace; delivery class, scheduling, the other triggers and every old-writer shutdown remain unmigrated |
| Install, update, drift and removal | `systemd/`, `install-units.sh`, runner publishing | Local workspace service installed manually with versioned release | Partial; product-owned manifest, uninstall and remote lifecycle not implemented |
| Shared conversations, decisions and knowledge | Legacy comments UI and decision records | [Workspace](../web/Workspace.md) has typed task, mission, document, session and main conversations; [wiki](<../crates/ac-cli/src/workspace/wiki/Wiki Contract.md>) binds adoption to complete message coverage | Task and document-only outcomes observed; new input invalidates currentness. [Conversation boards](<design/Conversation Completion Qualification.md>) now have actual local interpretation, same-task handoff and a continuing repair; wider provider lifecycle remains unqualified |
| Formal issues and PR context; Kody 5 | Legacy admission and issue writer | [Issue admission](<../crates/ac-cli/src/issues/Issue Contract.md>) and the expanded PR template at `.github/PULL_REQUEST_TEMPLATE.md` | Guidance restored for intent, reversibility, cleanup and structural recap; external GitHub writers remain outside local admission enforcement |
| Independent design, spec and release critique; Kody 6–7 | Ceal critique; legacy PR review, verdict and completion owners | Native critique skill at `.agents/skills/critique/SKILL.md`, [design](<design/reviews/Intent Restoration Design.md>), [specification](<design/reviews/Delegated Workspace Specification.md>) and [implementation](<design/reviews/Delegated Workspace Implementation.md>) judgments | Original verdicts and parent dispositions retained; runtime review binds exact proposal content/basis and unresolved findings block adoption. This is not trusted model attestation or GitHub branch protection |
| CI, review integration, ship and observed result; Kody 6–7 | `pr-review.py`, `pr_ci.py`, `gh_reads.py`, deployment readers | Pinned `make verify`, hosted CI and manual tested-head merge/deploy | Partial; executable shipment evidence and complete current-revision observation remain required |
| Product E2E and preview boundaries; Kody 4, 7 | Product-owned entry points; legacy pageshot and preview | Rust/HTTP/Playwright tests for ac itself | Product adapter not migrated; qualify a second repository and alternate origin/base path |
| Rust and web development checks | Legacy lint gate; Ceal toolchain | rustfmt, Clippy, Nose, cargo-shear, cargo-deny, awiki, Oxlint, rev-dep, TS/Svelte and browser checks | [Qualified scope and deliberate violations](<design/Development Tool Qualification.md>); tsrs and performance replacements have explicit deferral reasons |
| Concurrency and uncertain effects | Legacy completion/recovery; prior TLA+ experiments | Lean contracts, bounded journal/publication/delivery models, SQLite receipts and actual boundary failure probes | Local delivery uncertainty, routing, deliberate retry and revision-fenced idle-claim handoff observed; arbitrary interruptions and other external effects remain unqualified |
| Reversibility, flags and cleanup; Kody 8, 12 | Legacy release and follow-up owners | Versioned releases and preserved publication attempts | Partial; record irreversible effects and owned cleanup on each relevant change |
| Backup and actual restore; Kody 9 | Legacy state/snapshot paths | Complete stopped-writer store backups, exact preserved cells/files, old-binary restore and migration fixtures | Actual-store migration and old-binary restoration observed; fixtures resume adoption after restoration. Restore/reconcile later production work remains an explicit recovery operation |
| Useful work selection and triage; Kody 11 | Charter, seat prompts, goal and feedback triage | Manual ac work plus one independently arriving case selected and repaired by the standing main | Bounded useful continuation observed; broad triage/resource selection and legacy migration remain open |
| Feedback, daily use and maintenance; Kody 10, 13 | Feedback ledger, daily report, performance and gardening owners | Actual delegated ac self-development, independent findings, technical assessment and adopted evidence | One real shared flow qualified; recurring feedback classification and review remain manual |
| Evaluation and limited promotion | Product feedback, prior DSPy/GEPA proposal | No evaluation pipeline | Deferred until observed cases justify it; protect policy and holdouts from optimization |
| Machine and CI budgets, model cost | Legacy CPU/memory/seat/CI owners | Hosted CI and manual tool runs | Not migrated; measure operator wait and contention before choosing policy |
| Machine files and terminal views | Later accepted web requirements | [Read-only machine files](<design/Machine Files Qualification.md>) open original reports, screenshots, source and native media through the existing controller | One Linux host and declared Chromium desktop/mobile-emulation flow qualified; physical mobile, other hosts, writes and terminal rendering remain outside scope |

## Migration decision rule

For each legacy responsibility, choose reuse, port, replace, preserve or retire with a reason and a new owning contract.
An inventory entry is not permission to change charter meaning, install remote effects or stop a live trigger.
No legacy path is retired until outstanding work and uncertain effects are reconciled, the new owner is observed at the real caller, rollback is concrete and the previous writer is confirmed inactive.
Unknown installation state stays unknown; an absent log line is not shutdown evidence.

## Next consumer outcome

The [intent-restoration](<design/Intent Restoration.md>) and [machine-file](<design/Machine Files Qualification.md>) results connect source-backed work to readable original artifacts in the workspace.
The [delegated workspace qualification](<design/Delegated Workspace Qualification.md>) records one actual improvement from preserved request through delegated verification, independent critique, technical assessment and an adopted conclusion.
The [workspace delivery qualification](<design/Workspace Delivery Qualification.md>) now records autonomous local Codex delivery and receipt, including busy/draft/question observations and uncertain-send recovery checks.
The [completion qualification](<design/Conversation Completion Qualification.md>) records actual local same-task takeover and a newly discovered repair chosen by the surviving main, with independent installed verification.
The proposed [session-recovery boundary](<design/Session Recovery.md>) is under specification review and does not yet establish autonomous restart or successor recovery.
The earlier [pilot](<design/Conversation Workspace Qualification.md>) and [recovery result](<design/Conversation Pilot Recovery Qualification.md>) retain their failed windows, counter/startup defects and measured costs.
Qualify sustained operation and each outstanding trigger before retiring its corresponding legacy writer.
Report its measured limits and remaining coverage; neither this repair nor its green checks complete the whole rebuild.
