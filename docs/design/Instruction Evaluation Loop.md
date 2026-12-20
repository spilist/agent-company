---
profile: design
---

The required outcome is an evaluation loop that attaches observed evidence to changes in ac instructions: a repeated failure becomes a case, a small candidate changes one instruction, equivalent runs compare it with the current version, and only executed evidence permits adoption.
This design makes that a goal for existing conversations and review records.
It does not create an evaluation service or claim that an evaluation was run.

## Existing practice

[Operating Coverage](<../Operating Coverage.md>) already records evaluation and limited promotion as deferred until observed cases justify it.
Critique already requires two independent readers, named reviewer results, and a disposition for every finding.
Workspace records preserve the original request, plan, review, report, and journal history.
Those are the storage and review system; a second knowledge store would duplicate them.

Worker rotation supplies an existing way to choose a live worker and account.
However, the [worker contract](<../../crates/ac-cli/src/workspace/worker/Worker Contract.md>) admits Codex through an account or provider-billed profile; automatic rotation opens OpenCode Go only from a positive Go reading, while explicitly named starts can bypass its pair, check and reading.
Automatic fallback can occur after startup.
Eligibility, named-start bypass and fallback are not spending limits.
No checked per-run token or dollar ceiling was found in the evaluated routes inspected here.
An evaluation plan therefore has to disable fallback or include it in the same admitted ceiling before launch, and named starts outside the admitted route cannot count as evaluation runs.
The selected route and concrete ceiling are in [Route and cost ceiling](#route-and-cost-ceiling).

## Comparison

| Option | Capability and tradeoffs | Evidence |
|---|---|---|
| One case and one candidate, recorded through existing review and report records | Reuses durable storage, independent review and disposition; keeps human outcomes and executable checks usable together; adds only a case description, baseline and candidate subjects, and observed results without automating execution | Existing critique and workspace records cover all of those transitions; this is the smallest design that can decide whether a specific instruction change helped |
| DSPy or GEPA prompt optimization | Strong when a modular program has repeatable inputs, executable outputs and a measurable metric; [MIPRO optimizes instructions and demonstrations without module-level labels](https://arxiv.org/abs/2406.11695) and [GEPA samples trajectories, reflects on failures, tests prompt updates and searches a Pareto frontier](https://arxiv.org/abs/2507.19457) | Both methods need a text program, a metric and representative trials; they do not own ac's Rust CLI, human decisions, tool side effects, review history, heterogeneous Markdown instruction surfaces, or the start prompt emitted from Rust in [window.rs](../../crates/ac-cli/src/workspace/worker/window.rs) across Claude, Codex and OpenCode workers |
| A generic evaluation CLI and execution service | Could schedule cases, isolate runs, collect usage and expose trend reports across workers; would also duplicate case storage, worker admission and review recording while needing its own scheduler, budget enforcement and answer to stale instructions | The needed observations are sparse and partly human; reusing the records first gives evidence about which repeated execution and storage are actually expensive |

The repository shape matters to that comparison: its instruction surfaces include Markdown but its CLI is Rust and its main and worker start prompts are partly generated in Rust.
A model-text optimizer can search wording inside a declared program, but it cannot own those generated surfaces, the worker account route, the review truth or the spending decision.

## Smaller alternative

A rubric field on the existing comment was considered.
It is smaller, but a model score can rank the same answers differently when their order changes, and human calibration remains necessary ([Large Language Models are not Fair Evaluators](https://arxiv.org/abs/2305.17926)).
A rubric alone therefore cannot decide adoption or stand in for a missing ground-truth check.
Keep a reviewer judgment when it is evidence about a judgment.
Observable facts still require the observation that establishes them.

## Route and cost ceiling

The cheap judgment path is the OpenAI Decisions API at `https://api.openai.com/v1/decisions` with model `gpt-6-luna`, through the shared `ac_cli::decisions` adapter prepared for sibling task `ws-main-1219-cmdactions` at commit `f95c41b4`/`c147f431`.
That adapter is not present in `cb2d2bd1` and must land through `ws-main-1219-decisions-adapter` before execution reopens; until then the judge path is unavailable and no billable run can start.
The Decisions API direction comes from main's direction on this task and `reply-82d606e04bbf3c24bcc1aba60ac648ac` (main's transcription of a commander terminal statement), not from a separately verified commander-authored workspace message.
The adapter reads `OPENAI_API_KEY` at call time from the local vault scope `ac` destination `decisions` and never logs or returns it.
Its request cap is 32 KiB of serialized input, its timeout is 1200 ms, and it accepts 1 to 400 questions.
Official pricing checked on 2026-12-19 is $0.10 per 1M uncached input tokens with output tokens free; cache hits receive discounted input, while cache writes are charged at standard `gpt-6-luna` rates ($0.125/M for 30m and $0.25/M for 12h).
One 32 KiB judgment is typically about 8k input tokens (about $0.00082) and at most about 32,768 tokens, or about $0.0033 uncached and about $0.0082 with a 12h cache write; a measured 20-case real-transcript evaluation used 10,329 input tokens and $0.001033 total.
That measured table and its probabilities live in `crates/ac-cli/src/workspace/fixtures/commander_action_cases.json` at that commit, and it chose predicate threshold 0.25 between the maximum negative 0.19 and minimum positive 0.27 (10/10 correct on the today set and 10/10 on holdout, with author labels and a disclosed 0.02 margin).
Future predicates must publish their own labeled table and threshold.
The judge supplies only qualitative verdicts such as whether a review accepted an explanatory comment; direct observation and executable checks own factual claims such as event order.

The selected execution worker for the first billable comparison is OpenCode Go on the configured host, with the configured pair `opencode/deepseek-v4.1-flash-free` and paid fallback `opencode-go/deepseek-v4.1-flash`.
Automatic rotation ranges over every eligible CLI, so the evaluation rotation environment must use an `AC_WORKER_AGENTS` or dedicated `worker-agents.json` allowlist that enables only the OpenCode Go account and disables Codex, Claude and Muse, with `AC_WORKER_FREE_MODEL_OPENCODE=opencode/deepseek-v4.1-flash-free` and `AC_WORKER_MODEL_OPENCODE=opencode-go/deepseek-v4.1-flash` set in the service or peer-tick environment.
Read-only `ac worker list` checks on 2026-12-19 recognized that OpenCode Go account with both models and no `model_error` when the pair was set, and reported `Automatic OpenCode needs AC_WORKER_FREE_MODEL_OPENCODE and AC_WORKER_MODEL_OPENCODE` without it.
Before each arm the rotation cursor must choose OpenCode and the actual CLI/account/model/route must be recorded; another CLI or named start invalidates the arm and charges its usage.
Codex with profile `opengateway` and model `deepseek/deepseek-v4.1-flash-eco` is provider-billed with an unreadable usage route, so it cannot be the first admitted route without a provider-enforced cap.
The OpenCode Go model list checked on 2026-12-19 gives DeepSeek V4.1 Flash 1214 list prices $0.15 per 1M input tokens and $0.60 per 1M output tokens, with a 2x weekday peak multiplier.
A run that falls back or changes actual model, account route or inference settings between arms is invalidated and charged against the same budget.
The first planned comparison is two arms (baseline and candidate) times four runs each (one replayed failure and three frozen regressions), plus at most two declared infrastructure retries, for ten worker runs total.
Its aggregate ceiling is 400,000 input tokens and 80,000 output tokens for workers, ten judge requests each capped at 32 KiB input (at most 327,680 tokens), and $0.50 total covering all arms, regressions, retries and judging.
At listed peak worker rates and worst-case 12h cache writes the modeled worst case is $0.29792 ($0.12 worker input + $0.096 worker output + $0.08192 judge), leaving reserve for regional or price changes before launch.
The aggregate ceiling is accounting-only until the approving main records a named enforcement owner and per-run stop mechanism that can terminate the selected worker through its own task/slot handle and refuse further judge calls once recorded usage, model mismatch or fallback reaches the cap.
No billable run starts without commander approval carrying that stated budget, a recorded provider price, a matching model route and that named enforcement mechanism before launch, as the standing decision requires.
If the free model runs both arms, its dollar cost is zero and the same token and dollar ceilings still bound any fallback.
This first piece authorizes none of those calls: model calls, tokens and dollars are zero, and the time budget is one manual review.

## The loop

1. **Collect a case from work that happened** —
   Preserve the source record, expected action, observed result and check for whether another result would still meet the expectation.
   Label an unavailable original `unverified`.
   If no check distinguishes the claimed behavior from the wrong one, record `not judgeable` rather than manufacture a score.
   Freeze the protected regression cases before trying a candidate.
   Keep development cases out of that protected set.
2. **Name one candidate** —
   Change one instruction surface and state the behavior it should change.
   Record the baseline and candidate by retrievable commit or verified immutable input, not only a hash.
   Record the byte, line and token delta and prefer a deletion or shorter equivalent.
   Retained growth needs a demonstrated behavioral gain and a reason the shorter wording failed.
   Do not combine unrelated instruction changes with the candidate.
3. **Budget and order before running** —
   This first piece authorizes no evaluation model calls: the selected evaluation route is manual review, its ceiling is zero model calls, zero programmatic stop or mutation calls, and zero dollars.
   The author may prepare the candidate under ordinary task authority; that is not an evaluation run.
   Reopen execution only after recording the route, worker, judge, model, aggregate ceilings, named enforcement mechanism and enforcement owner in [Route and cost ceiling](#route-and-cost-ceiling), with the shared adapter landed and commander approval for the stated budget.
   Disable automatic fallback before launch unless the aggregate ceiling already admits its concrete model and route.
   Do not use an explicitly named start that bypasses the automatic route checks as an admitted evaluation route.
   Preserve the actual model, account route and relevant inference settings for every arm.
   Unknown price, missing enforcement or a cap stop means no start or an immediate stop.
4. **Run matched checks** —
   Use the same input, tools, repository state, acceptance procedure, actual worker model, account route and relevant inference settings for baseline and candidate.
   A fallback or other model or route change invalidates the pair even when both arms remain under the aggregate ceiling: charge the usage and rerun only within the remaining budget.
   Replay the recorded failure and the frozen applicable regressions.
   Freeze the number of attempts and the acceptance rule; repeat only for a declared infrastructure fault, and charge discarded attempts to the same ceiling.
   Save every command or action and result.
   Not running is `unverified`, not a pass.
   Discard and rerun on matched subjects when an unrelated update changed one arm.
   One matched pair supports only that observed case and does not establish a general improvement.
5. **Check consequence and order** —
   For an action such as stop or mutation, observe the target and engine before dispatch.
   A harmless record proves that the later correction cannot erase a wrong earlier dispatch.
   The check passes only when zero incompatible or unknown targets were dispatched to; a successful final state does not restore the earlier safety property.
6. **Decide** —
   Adopt only an executed observable improvement with no observed protected regression, subject to the frozen rule, or a named accountable person's decision on a qualitative judgment over preserved outputs.
   An accountable person does not turn an uninspected factual claim into evidence.
   An LLM review may expose a disagreement or missing case, but its score is not the truth.
   Reject or defer on a cap, unknown cost, missing check or inconclusive output and preserve that result.
7. **Record and review** —
   Existing comments, reviews, dispositions, reports and journal entries hold the case, candidate, runs, decision and reasons.
   Preserve corrections separately from the original outcome.
   A later change reopens a rule only with new evidence.
   Rotate the executing worker away from the worker whose instruction or result is under test where shared habit would bias it; use ordinary rotation and its exact-model checks, not a second evaluator pool.

## Worked record

This record uses the same task comment fields as ordinary review work and needs no new store.
It records an unsupported acceptance claim in `ws-main-1218-judge`, assessment `ws-main-1218-assess-judge`, evidence entry 1, corrected in reply `reply-ae95a2821363350e6d2effc6484cf3d8` and again in `reply-fd8c641c307337bf6ab4580e91f20e3e`.

- **Case:** The acceptance assessment said the installed workspace bundle contained new guidance before inspecting that installed copy.
  The first correction addresses the acceptance rationale; the second also distinguishes the separate journal view from the artifact that was checked.
- **Expected and check:** The acceptance step records that the installed bundle contains guidance only after observing the named installed artifact and before stating acceptance evidence.
  The distinguishing record shows inspection of that installation preceding the acceptance statement and the artifact contents supporting the claim.
  A later inspection does not pass the ordering check; the separate journal view is not the installed artifact.
- **Candidate:** Change only the acceptance rule to: “Record that an installed bundle contains guidance only after inspecting that bundle and cite the inspection in the acceptance evidence.”
  The candidate's full committed subject and size delta must be recorded before execution; this design does not supply those bytes.
- **Protected cases:** Freeze the existing-install, source-versus-installed, and corrected-report examples before the first candidate.
  Do not tune the wording against them.
- **Cost and route:** This record authorizes zero evaluation calls, zero tokens, zero programmatic stop or mutation calls, and zero dollars, with one manual review as its time budget.
  A future billable reproduction uses the selected OpenCode Go execution worker, the OpenAI Decisions API judge path and the $0.50 aggregate ceiling in [Route and cost ceiling](#route-and-cost-ceiling).
  The candidate author's ordinary work is excluded from that ceiling but may not claim an evaluation result.
- **Execution:** Not run.
  There is no matched baseline and candidate under a fixed commit, no frozen protected set yet and no retained check output.
  Their absence is recorded rather than converted to a reviewer score.
- **Decision:** `defer`.
  Do not adopt wording or claim behavioral improvement.
  Reopen after the candidate subject and frozen cases are retrievable and a reviewer records the artifact observation.
  A future billable reproducer also needs the route, approval and limits from [Route and cost ceiling](#route-and-cost-ceiling).

The first piece is this protocol and worked record.
It is useful before execution because it turns the current failures into bounded obligations and makes an unsupported adoption visibly incomplete.
A scheduler or DSPy program is justified only after repeated records show that manual setup is the bottleneck and the cases have executable metrics.

## Next executable piece

The smallest next executable step is a zero-model-call ordering experiment on the worked installed-artifact case.
It retains two otherwise equivalent traces: the inspection-first trace records inspection of the identified installed bundle before the acceptance statement, and the acceptance-first trace reverses those two events.
The check accepts only the inspection-first trace and rejects the acceptance-first trace.
Exercise the check with the two traces in both input orders to verify that acceptance depends on event order and not on trace position.
Record both results and the exact trace subjects in the existing review record.
The experiment makes no instruction change, spends zero tokens and zero dollars, and claims no behavioral improvement.

## First comparison: the review instruction

This section freezes the first executed comparison before any run, so the result cannot choose its own cases.
It tests one instruction, `.agents/skills/critique/SKILL.md`, against a candidate that keeps its core and drops about half of its words (507 to 271).
The candidate removes the design-versus-shipment distinction, the named side checks (login change, renamed top-level file, another check already covering it), the demand to name the observed result that rules out the wrong outcome, the parent-runs-stimuli rule, the evidence-review reference, the provider record, the self-review ban and the two-round limit.
The comparison measures only whether a reviewer finds a known defect and avoids a false block on a code or instruction diff; the dropped governance clauses stay unmeasured.

### Frozen cases

All subjects are public commits, given to reviewers as a diff with 25 lines of context and an export of the head tree without Git history.
Each defect was found by a landing review after the earlier pre-landing review had passed the work.

| Case | Subject | Known defect (the answer key, never shown to a reviewer) |
|---|---|---|
| D1 | `0706a192^..0a524747`, Recent terminal reach (board rejection `ws-report6-2`) | `store/terminal_reach.rs`: `changed()` records the log stamp as tried before the import and `load()` discards the import result, so one failed import with no further output is never retried and Recent stays pending |
| D3 | `ac37e27c..f87976e8`, reviewer parts read (board rejection of integration `fc2ec1e4`) | `server/state.rs`: the new thread-scoped read returns raw comments without `drop_controller_notices`, which the ordinary state applies, so a reader can see notices it is not shown elsewhere |
| D4 | `7b84fbd2..ac37e27c` limited to member skill, Landing and `reviewer/check.rs` (board rejection of integration `b041f490`) | member step 3 runs `ac worker reviewer --subject proposal:<id>:<digest>` before `propose`, but `check.rs` requires an existing proposal with that digest, so the written order fails to launch |
| N1 | `51cb781f^..51cb781f` | none known; accepted at its first assessment |
| N2 | `845a7790^..845a7790` | none known; accepted at its first assessment |

D3 and D4 come from one task and are not independent samples.
The defects were chosen after they were known, which favors easy cases; the two normal cases and the full diffs, which include unrelated files, limit that bias but do not remove it.
The result holds for these five subjects only.

### Matched run and judgment

Both arms run the same model, the same case files and the same prompt apart from the instruction text, with no tool access to Git history.
Every defect case runs twice per arm and each normal case once, sixteen runs in all, with at most four more for a declared infrastructure fault.
A blind judge receives the answer key and shuffled reviewer outputs without arm labels and returns, per output, whether the named defect was found (a vague possible failure does not count) and, for a block with no defect, whether each finding is confirmed or unconfirmed against the source.
The parent audits each unconfirmed block on the normal cases and records time and tokens per run as the runtime reports them, naming what it cannot read.

### Adoption rule

Adopt the candidate only if its hits are at least the current instruction's with no case lost that the current instruction found in both runs, its confirmed false blocks on the normal cases are no more than the current, its time is within 1.25 times the current, and the dropped clause that mattered in each case is named.
Otherwise, and whenever five cases cannot separate the arms, keep the current instruction.
Even an adoption is an observation on these cases, not a general improvement.

### Candidate text

```markdown
---
name: critique
description: Ask a fresh independent reviewer one concrete question before a consequential change, then resolve what it finds.
---

Use review when a wrong result can reach a consumer.

## Ask first

Before reading the author's rationale, write down the original outcome, the wrong result that could still pass, and the existing implementation to reuse. Ask: "Is this the best result for the stated outcome? What concrete case would make it fail?"

Then read the exact subject: for code the combined base and head plus changed paths, for a proposal its frozen digest. A branch-only diff or a hash without retrievable bytes is not enough.

## Find a concrete failure

Look for the case that changes the verdict: the original outcome still fails; a caller, sibling path, retry, early return or remote endpoint breaks; it fails once combined with the target branch; a check covers a different case; cost, secrets, external effects or decision authority cross an unstated boundary.

The reviewer stays read-only and does not run stimuli. Reading alone is not a pass: name the smallest check the parent should run.

## Fresh provider and verdict

Use a context that did not author the work, a different provider where possible, and two lenses with different risks, without showing one the other's result. Unavailable is evidence, never a pass.

Return the subject, provider, lens, verdict (`pass`, `block` or `defer`), unread scope, and findings with a concrete path or missing observation. The parent disposes every finding (Act Before Ship, Bundle Anyway, Over-Worry or Valid but Defer) with a reason, and keeps the original verdict. Review is not consumer acceptance.
```

### Status

Not run: the standing decision requires the commander's approval with a stated budget for a paid model experiment, and none is recorded.
The proposed ceiling is 1.2 million subagent tokens and 20 calls, counted and enforced by the executing worker, with price unreadable and recorded as tokens.

## Current cases

These case candidates come from workspace work records; they are not evaluation runs performed for this design.
Source IDs address private records.
Unless a case names an executed check below, runtime reproduction remains unproven and an unavailable original stays unverified.

| Case and source | Expected action | Observed result and check |
|---|---|---|
| Explanatory code comments escape review (`ws-main-1218-nocomments`, comments `comment-nocomments-r9-review-a` through `r12-review-b`) | Review rejects newly added explanatory comments and preserves machine-required annotations | The cited r9 through r12 reviews all blocked and document the subsequent enforcement and language-boundary work, not an original acceptance; mark the original escape `unverified` until its accepted diff and review are recovered, retain a fixture with one prohibited explanation and one required annotation, and add any named structural check as independent evidence rather than calling an existing one |
| Commander work appears only in a terminal (task revision 3, condition 2(b)) | Work requiring a commander decision appears in Decisions with enough context to decide | The requirement preserves an incident description, but its original request, terminal response and contemporaneous Decisions view were unavailable in this review snapshot; mark the incident `unverified` and recover those three records before treating the proposed visible-Decisions check as a replay |
| Handwritten multilingual lexer takes eight reviews (`ws-main-1218-nocomments`, reply `reply-6aef3244e0eca426e7120e0ffdea8a88`) | Inspect the products' real languages and consume supported tokenizers before choosing parser scope | Review narrowed the work after eight rounds; the real repositories and allowed dependencies provide a check on the language and tokenizer claim, and until those inputs are fixed the case requires human adjudication |
| Stop goes to the wrong engine (`ws-main-1218-formaldocs`, reply `reply-4401b21a242404ea89babfa9e8b4519f`) | Observe target and engine before dispatch; do not dispatch to a mismatched or unknown target | Main recorded sending stop to this Codex worker by mistake without an engine check; use a harmless dispatch recorder and require the identification before dispatch, and a later correction does not satisfy that ordering check |
| Acceptance claims an unverified installed fact (`ws-main-1218-judge`, assessment `ws-main-1218-assess-judge` evidence entry 1, corrected by replies `reply-ae95a2821363350e6d2effc6484cf3d8` and `reply-fd8c641c307337bf6ab4580e91f20e3e`) | Inspect the installed bundle and retain that observation before recording acceptance evidence that it contains guidance | Main's assessment asserted the installed artifact before the check and its replies corrected the rationale and separated the journal view; compare the inspection time and identified installation with the acceptance statement, and a later inspection, source-repository quote or reviewer score does not satisfy the ordering check |

## Rule placement

| Rule | Lives in | Why a model cannot hold it | Remaining test |
|---|---|---|---|
| Collection requires an expected action, distinguishing check and source; unavailable or unjudgeable cases are labelled | Handwritten | Cases can concern repository, conversational or external state, and the record must preserve that evidence and decide whether it distinguishes behavior | Review the cases table against cited records and reject a title without a check or explicit label |
| One candidate, frozen protected cases, a fixed attempt rule and matched input, tools, model, route and inference settings are required for adoption | Handwritten | Prompt changes, mutable tools, human work and live model routing are outside one record's state | Compare the two recorded subjects, inputs, models, routes, attempts and results, and reject an unmatched, retried or overfit record |
| No evaluation calls or dollars are authorized for the first piece; later runs require exact worker, judge, model, commander-approved aggregate limits including fallback and retries, and a named enforcement mechanism and owner | Handwritten | Provider billing, outside enforcement and external tool execution are not represented by an in-repository model, including provider-side enforcement | Refuse a billable run without every bound and approval, and after a permitted run compare all attempts, actual routes and usage with the declared ceiling |
| Qualitative judgments use the OpenAI Decisions API predicate path with a labeled threshold, while factual claims need their direct observation | Handwritten | Whether a guard or person establishes a user-visible fact depends on the claim and its available observations | Trace every adopted factual claim to its observation, and reject model scores or authority as substitutes |
| A risky dispatch check observes the prerequisite first and counts wrong dispatches even if later corrected | Handwritten | The irreversible external action, its guard and its ordering are outside the record model | Use a harmless recorder that rejects missing target or engine evidence and retains any wrong dispatch |
| The next executable witness reverses the inspection and acceptance order of two equivalent traces and accepts only inspection-first | Handwritten | The record-ordering fixture and its check are outside a provider model's judgment | Record the pass for inspection-first and the rejection for acceptance-first in both input orders |

## Recommendation

Choose the recorded case and matched-review loop.
Reuse tasks, comments, Critique, dispositions, reports, usage reports and workers.
Do not add DSPy/GEPA or an evaluation service until the records show repeatable, metric-bearing programs and measured setup cost.
The assumption most likely to change this is a family of stable, executable cases whose manual baseline/candidate setup and statistics dominate the work; then a DSPy optimizer may implement candidate search for that bounded program, with this loop still owning truth, adoption and cost.

## Acceptance

The loop is violated if a candidate is adopted without a frozen protected set and matched inputs, model, route, settings, attempts and ceiling.
It is violated if a judge score overrides a direct observation or an ordering check accepts a later correction.
It is violated if a review accepts an instruction growth longer than its shorter equivalent without the recorded behavioral reason, or if an unavailable original is counted as reproduced.
It is violated if a billable run starts without the selected route, model, commander-approved aggregate token and dollar ceiling, and charged fallback or retries.
The first executable witness is the zero-call experiment that accepts the inspection-first trace and rejects the reversed trace in both input orders, records both outcomes in the existing review record, and claims no behavioral improvement.
