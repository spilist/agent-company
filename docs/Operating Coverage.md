ac replaces an earlier operating system that ran the company for a month before it.
This page answers one question: which of that system's responsibilities does ac own, which are left elsewhere on purpose, and which are still missing.
The [live board](../web/Workspace.md) owns the state of any work opened from it, and the [roadmap](Roadmap.md) owns the order.

The old system is the checkout at `~/.cache/ceal-orchestration`, which stays readable.
Read the old checkout but do not run it; nothing in it is recorded as retired, and some machines still run hooks from it.
Git keeps a comparison of its individual files: run `git log --diff-filter=D -1 --format=%h -- 'docs/Legacy Priorities.md'` and read `docs/Legacy *.md` at the parent of that commit.

## What ac owns

A limit names what the evidence does not cover, so do not promise it.

| Responsibility | Owner | Limit |
|---|---|---|
| Principles, decisions and vocabulary | [Principles](<Core Operating Principles.md>), [decisions](Decisions.md), [vocabulary](<Company Vocabulary.yaml>) | |
| Original words, edits and context | [Conversation contract](<../crates/ac-cli/src/conversations/Conversation Contract.md>) | Transcripts are imported from Codex and Claude Code only. |
| Delegation, roles and reserved decisions | [Workspace grants](<../crates/ac-cli/src/workspace/Workspace Contract.md#delegation-and-consumer-authority>) | Sessions share one OS user, so credentials separate records and not holders. |
| Goals, tasks, waits and acceptance | [Journal](<../crates/ac-cli/src/journal/Journal Contract.md>) | |
| Choosing work and starting members, here and on other machines | [Automatic rotation](<../crates/ac-cli/src/workspace/worker/Worker Contract.md#automatic-rotation>), [peer starts](<../crates/ac-cli/src/workspace/worker/Worker Contract.md#peer-starts>), [timed wakes](<Install.md#start-workers-automatically>) | Sustained running on two machines without main is a [mission](<Roadmap.md#progress-while-main-is-closed>). Real unattended starts on other machines, physical peer operation and two-device operation with main closed are unqualified. |
| Seeing machines, members, balances and stalls | [Machine evidence](<../crates/ac-cli/src/workspace/worker/Worker Contract.md#machine-evidence>) | A stall is a reason to look, never proof. |
| Changing main and recovering its context | The `relieve` skill and its [design](<design/Relief.md>) | Recovery after an arbitrary interruption is unverified. Nothing starts a closed main. |
| Delivering messages to the right session | [Delivery](<../crates/ac-cli/src/workspace/delivery/Delivery Contract.md>) | Typed input waits while the receiver is busy, ambiguous or closed; commander input can also enter a running turn through the session's own hook. A receipt after a remote connection drops, arbitrary queue depth and long human drafts remain unobserved. |
| Standing conditions and who was told | [Standing conditions](<../crates/ac-cli/src/workspace/Workspace Contract.md#standing-conditions>) | A condition nobody owns waits on the board, unless its check sets `notify_main_if_unowned`: then main is told while it reads attention or unknown. |
| Schedules, goal checks and the daily retro | [Daily retro](<../web/Workspace.md#daily-retro>), [goal premortem](<design/reviews/Goal Premortem.md>) | Reconcile each external trigger separately. |
| Promises, decisions and notifications | [Promises](<../web/Workspace.md#promises-and-outcomes>), [workspace guide](../web/Workspace.md) | Only its owner can resolve it by hand; a bound outcome closes it automatically. |
| Boards, conversations and wiki | [Workspace guide](../web/Workspace.md), [wiki contract](<../crates/ac-cli/src/workspace/wiki/Wiki Contract.md>) | The wider provider lifecycle of conversations is unqualified. |
| Connected chat clients | [Remote conversation entry](<../web/Workspace.md#remote-conversation-entry>) | A relayed quote does not prove who wrote it. |
| Formal issues | [Issue contract](<../crates/ac-cli/src/issues/Issue Contract.md>) | Edits made on GitHub bypass admission. |
| Review, CI, merge and installation of ac | [Landing](Landing.md) | The serial queue serves the ac repository only. |
| Releases of other products | [Repository releases](<../crates/ac-cli/src/workspace/Workspace Contract.md#repository-releases>) | ac records the request, one attempt and the readback; the product's executor releases. |
| Development checks and language | [Development](Development.md) | Whether stopping a background run ends all of it was observed for shell job control and Claude Code only, not for Codex, OpenCode, muse or agy. |
| Working copies and disk | [Slot contract](<../crates/ac-cli/src/slots/Slot Contract.md>), [disk rules](<Development.md#disk>) | |
| Installing, upgrading and restoring | [Install](Install.md), [upgrade](<../crates/ac-cli/src/workspace/Workspace Contract.md#upgrade>) | Removal is a manual procedure. |

## Left elsewhere on purpose

| Responsibility | Where it is, and why |
|---|---|
| Terminals, files and session detection | [Overlord](Install.md#overlord) already does this on every machine. |
| Building, deploying and smoke-testing a product | The product's own repository. ac covers the company's machinery, not product implementation. |
| Blocking a change for duplicated code | [Review](<Development.md#structural-review>) judges it; the finding is advisory. |
| Ceilings on total code size | A [limit on each file](<../crates/ac-cli/src/docs/Document Contract.md>); totals are only reported. |
| Asking for alternatives in every commit | A [design issue](<adr/Issue Admission and Structure.md>) carries them once. |
| The separate goal picker and watchers | An experiment that was stopped; ordinary work selection covers its purpose. |
| Chat messages for waiting decisions | Web push from the workspace. |
| A separate sign-in for the page | The [tailnet identity](<design/reviews/Tailnet Identity.md>). |
| Automatic tuning of prompts against an evaluation set | Deferred until observed cases justify it; keep policy and held-out cases away from the optimizer. Until then follow [the rule below](#adopting-an-instruction-change-on-test-results). |

Smaller devices were not carried over either: design atlas publishing, translated issue titles, repository repacking and log rotation.
Reopen one when somebody needs its result.

### Adopting an instruction change on test results

- Change one instruction, and fix the protected cases, the number of attempts and the acceptance rule before the first try.
- Run the old and the new wording on the same recorded failure and protected cases, with the same input, tools, repository state, acceptance procedure, model, account route and settings. A fallback or any other model or route change between the two makes the pair invalid; repeat an attempt only for a declared infrastructure fault.
- A paid run states one total budget in tokens and dollars, covering fallback, retries, judging and discarded attempts. Record the provider's price, the worker, the judge, both models and the route, and who stops the run and how.
- With an unknown price or no working way to stop it, a paid run does not start. Automatic fallback is off unless the budget names its model and route, and the run stops when the budget is reached or the model or route leaves those named. Do not use an explicitly named start that bypasses the automatic route checks; such a run does not count, and its usage is charged to the budget.
- Adopt only an improvement that was seen in a run, with no protected case worse. For a judgment of quality, a named accountable person decides on the kept outputs.
- Keep the cases used to write the wording out of the protected cases, and never tune the wording against them. Keep the old and new wording at a retrievable commit, every command or action with its result, and rejected or deferred results too.
- In a case that tests a stop, a change or another risky act, the target must be observed before the act. One act on a wrong or unknown target fails the case, and a later correction does not repair it. A model's score never replaces a direct observation.
- Separate incidents, goals, and time periods across learning and evaluation data.
- An experiment cannot silently weaken its own evaluation criteria, authority boundaries, or core principles.
- A pair speaks only for its own case. A case that did not run, or whose original is unavailable, proves nothing.

## Still missing

The order is a judgment of harm first, then lost time.

| Missing | What it did, for whom | Why it matters | It is done when |
|---|---|---|---|
| Command guards for every member | Stopped a member from discarding uncommitted work, acting on an empty path, rewriting the primary checkout's history or printing process arguments | Members run without permission prompts; only Claude Code on a machine still linked to the old checkout is guarded | Each member CLI refuses the four cases in a disposable slot, from hooks ac installs |
| Product health after release | Told main when a live product failed, slowed down or failed its smoke test | ac knows which revision was released, not whether it works | A failing product check becomes a condition with an owner and clears after recovery |
| Feedback triage | Read new user feedback for the commander, classified it and gave each item one owner | Each product needs somebody to remember to look | One item reaches one tracked outcome, and an interrupted run resumes without a loss or a duplicate |
| Regular independent look at the whole operation | A reviewer with fresh context named what main had stopped noticing | Reviews examine one change, never the operation | An overdue review stays visible until a new independent result and its answers are recorded |
| Landing for other products | Reviewed, checked and merged product pull requests without main | Every other product still needs a person at each step | A second repository's report reaches a verified release with no step typed by main. Each approval holds only for the exact revision reviewed, and a missing receipt counts as unknown, not as a pass |
| Closing a promise from the other side | Let the commander close a promise, and closed one when the named member replied | A finished promise bound to no outcome stays open and raises a false reminder | The commander closes one on the page, and a named session's reply closes the promise that waited for it |
| Versions across machines | Kept every machine on the same runner and rules, updated agent CLIs and recorded failed updates | A peer's build is invisible and the script behind its timer is outside the repository | Machines shows each build and CLI version, and a stale one is updated or says why not |
| Backup apart from upgrades | The original brief asks for backup with a proven restore | Copies are made only at upgrade, on the same disk, without evidence and sources | A daily copy on another disk or machine restores into a separate store |
| Limits and records for CI time and model cost | Kept CI and model spending in bounds for the commander | Load and quota guide starts and some CI time and token use are shown, but no budget is set for either cost | Operator wait and contention are measured, then a budget is chosen |
| Wider retrospectives | Added CI waiting time, product issues and machine use, was checked by a second reader, and had weekly and monthly editions | The daily retro reads only the workspace's own records, so trends stay unseen | A weekly edition traces each number to its source and names the sources it could not read |
| Warning about overlapping changes | Showed which files other open work was changing | Two members can finish conflicting work, and changes to different files may still conflict semantically | Starting or taking work names the open branch that changes the same files |
| Working preview of an unfinished screen | Served the candidate page so the commander could try it before deciding | ac shows photographs and a static page, which cannot be used | A decision opens the exact candidate, or says that it is not running |
| Product records for members elsewhere | Published a read-only copy of logs and product data to other machines | A member there cannot diagnose a product | An authorized member reads the needed record from another machine and sees its age |

Three more need the commander's answer before they count as work: members on Windows machines, a weekday progress report posted outside the workspace, and a page of each product demo's latest run and result.

The commander may also choose a release that carries the binary and the built page, so that a new machine needs neither Rust nor Node; today only `./install.sh` on the host itself produces one.

## Before retiring something old

1. Choose for each responsibility whether to reuse, port, replace, keep or drop it, with a reason, and name the new owner.
2. Settle unfinished work and uncertain effects.
3. Observe the new owner at the real caller, with a way back.
   Check each trigger separately, and show sustained operation, before retiring its old writer.
4. Before cutover, record the exact source revision, caller, state, installation, new owner, replay and recovery evidence, and the condition that shows the old writer has stopped.
5. Confirm that the old writer has stopped.
   A missing log line does not show that; an unknown state stays unknown.

Nothing on this page, including the missing list, permits changing the charter, installing remote effects or stopping a live trigger.
Before removing the old checkout, look for links into it in each machine's agent settings, because its command guards, compaction hooks, Stop hooks and mods are run from there.
