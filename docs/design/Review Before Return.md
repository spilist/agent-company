---
profile: design
---

The commander's original request is in the task's verbatim requirements: internal critiques miss sibling paths, retries, early returns, login changes, top-level filenames, remote endpoints and failures that appear only after combining with main; ready-PR external review then returns 17 of 30 reports and repeats integration, CI and review; full local verification duplicates remote CI; one provider is overused; and PR bodies omit the intent reviewers need. A smaller, faster review must therefore move useful correction before the landing queue, use independent providers, and keep the merged-tree, independence, commander-authority and secret boundaries unchanged.

The proof obligation is not “run more reviewers.” It is that a wrong result which still passes the other conditions is rejected by the new gate. Examples are a correct changed function that breaks a caller in main, a successful first attempt that corrupts a retry, a local tree that fails only after merge, and a public PR body that omits the counterexample. A shorter prompt that produces generic style comments does not meet the outcome.

## Existing practice

Reuse four existing boundaries instead of adding a review service:

- Critique at `.agents/skills/critique/SKILL.md` already requires two fresh contexts, independent judgment before seeing the author's rationale, exact reviewed subjects, named unread scope, a verdict per finding and a disposition. Its prior contract was 820 words and carried proof-system language into ordinary reviews.
- [Worker verification](<../Development.md>) selects affected checks only through focused `cargo xtask test DOMAIN`, while `cargo xtask verify` runs the full suite, and the [queue's built-in GitHub provider](<../../crates/ac-cli/src/workspace/landing/github_provider.rs>) already binds a report to a full commit, observes merged-tree CI on the exact pull request and refuses to merge an untested head. [Verification Efficiency](<Verification Efficiency.md>) also records why local and hosted runs differ.
- The worker [provider rotation](<../../crates/ac-cli/src/workspace/worker/Worker Contract.md#automatic-rotation>) already knows Codex, Claude, OpenCode and agy routes through the same worker records. It is reused for review runs rather than inventing credentials or provider discovery.
- The [GitHub provider](<../../crates/ac-cli/src/workspace/landing/github_provider.rs>) already makes the pull request and reads its review/CI state. The PR body is the only intent surface it currently supplies, and that body is about 261 bytes of automation text plus the shared friction notice.

The gap is placement and input. Internal critique runs before main is combined and its findings do not gate queue entry. Ready-PR review sees the workflow but not the original requirement, and the queue repeats CI work when review returns a report. Moving another opaque LLM step into that loop would duplicate the cause; the existing review record, worker slot, merged-tree check and queue remain the only owners.

## Comparison

| Option | Capability and tradeoffs | Evidence |
|---|---|---|
| **A. One merged-tree arrival gate, reused by worker finish and queue admission** | A small concrete reviewer checks the report against the isolated `main + report` tree before the report enters the landing queue; changed checks run there, remote CI remains authoritative on the PR merge tree, and a blocker prevents queue entry. Main movement reopens only the gate, not a full integration round. Reuses review records, worker providers and merged-tree CI. Cost is provider execution and an admission state. | It directly addresses all named missed defects, provider coverage and duplicate local/remote work. The first executable, independently measurable piece is the concrete cross-provider review contract, before adding state or a runner. |
| **B. Keep review only on a ready GitHub PR; run OG/Codex in Actions** | Strong independent placement outside the worker and can use parallel jobs and repository templates. But draft code must first be pushed and CI-started, and a blocker still returns the report through a worker round. Moving the gate later cannot reduce the observed 17/30 returns. | The task's queue measurement and the existing `pull_request` workflow show this geometry. It remains necessary for the final independent check, not as the only pre-return gate. |
| **C. Merge queue plus speculative batches** | Could test combined trees without additive work and would handle moving main. Unavailable for this repository, and the commander explicitly said a merge queue cannot be used. A custom speculative scheduler would duplicate the existing serial provider and make cancellation and exact-head proof materially harder. | The commander's recorded words and `docs/Landing.md`; the queue's provider is deliberately serial and reports an exact tested head. |

Choose A. It is the smallest architecture that can prevent a return instead of observing it later. Its first slice is the review contract, because a provider runner executing the current abstract 820-word contract would make the same expensive mistake with more machines. The review contract can be compared and reviewed without deploying a queue change; once its findings are concrete, the same contract can be executed by the existing provider route before admission.

## Smaller alternative

Only shortening the current critique text was considered. It is smaller, but by itself it leaves review after the combined tree and outside the queue gate, so a better comment cannot prevent a return. Keep the short contract as the first slice only because it is a reusable input to the chosen gate and has an immediate observable property: reviewers receive concrete paths, exact subjects and a bounded verdict shape instead of a general essay request. Do not claim that this slice alone changes the 17/30 rate.

## Designs for the remaining seams

### Placement and blocking

The worker prepares the combined candidate in its claimed slot and records the exact main and report commits. One cross-provider reviewer, distinct from the author when another configured provider is available, receives the original request, numbered requirements, report and the exact diff of `main + report`; it is asked the commander's short question, “Is this design the best result for the stated outcome?”, then checks callers, retries, early exits, authentication, names, remote boundaries and failures that need the combined tree. A blocker goes back to the worker before reporting. A pass lets the report enter the landing queue.

The queue repeats the same check only when its observed main differs from the reviewed main. It does not rerun an unchanged reviewed tree and does not trust a verdict for another commit. This reuses the worker provider execution record and the queue's exact-head observation. The existing external reviewer remains an independent final check; its pass is not replaced by the internal one. Two lenses remain required by the member skill and the review record check (`wiki/reviews.rs`); routine one-lens review is a later change to that check, not part of this slice.

### Verification

Workers run checks selected by the changed files and language boundaries while iterating. The merged-tree PR runs the complete suite remotely. The queue records the remote result for the exact merged candidate and uses it before merge; main still admits only an exactly tested merge tree. No Linux, macOS or small-host worker waits for a full local pipeline. Keep a local full run as an explicit diagnostic fallback, not the normal gate. Hosted verification can split independent test groups and reuse the existing batched caches; a speculative scheduler is deferred until real queue traces show one-second batch overlap rather than the current repeated full runs as the critical path.

Pull-request CI remains parallel across independent jobs. Drafts run ordinary CI but never the secret-bearing AI review. The secret-bearing job runs only when the PR is not a draft, its head repository is this repository and the opening/current author is `spilist`; it checks the event payload before any checkout and never executes untrusted PR code with the secret. `pull_request_target` alone does not establish that boundary. The job evaluates the exact base/head diff through the OpenGateway API, posts a non-authoritative finding comment, and cannot merge or approve. Fork PRs receive no secret because the workflow is guarded by repository and author and the secret is not available to the forked head. For defense in depth, the job also uses an environment whose secrets are limited to this repository and a least-privilege token.

### Proof-covered and browser checks

Formal proofs and generated implementations remain authoritative where they define the rule. A hand test is removed only when its named wrong result is already caught by that proof or generated execution, or by the one remaining boundary witness; a different failing value is not evidence that the old witness is covered. The first deletion batch names every test, theorem/generated function, consumer result and remaining witness before deleting anything, then records test count and full verify time. If replaying the fault after deletion still passes, restore the witness. Time-dependent intermittent failures remain owned by `ws-main-1218-gateflake`; this task records their effect instead of hiding it in an average.

Playwright runs locally only when the changed files or their generated dependencies reach the web or screen boundary. Select specifications by the screens or API consumers they exercise and fall back to the complete browser suite when selection is unknown. A review of the browser suite groups specifications that assert the same visible claim and keeps one at the strongest boundary; it does not delete a viewport, accessibility or failure-state claim merely because another page covers the same component. Count and duration come from the same run, with skipped and selected totals separate.

### Portable isolation and honest receipts

The platform sandbox currently proves that a test cannot see the real home, repository or network on Linux by using bubblewrap and strace. macOS cannot supply that proof, so its worker may defer only that isolation evidence to the Linux CI job and run the remaining affected checks; its report names the deferred check and does not call it passed. Compare that split with injecting controlled home, data and network endpoints into the product and detecting violations only in hosted CI. Prefer the injected boundaries where the product already owns the paths: they make the test contract portable and leave one detector to maintain. Keep the OS sandbox as defense in depth where available. A worker reports each check exactly once as passed, failed, deferred or unavailable.

Verification reuse is allowed only for checks whose complete inputs are in the key: tool version, executable identity where it can replace installation, browser executable and installed payload, inputs and the platform-specific scope. The #946 flow fingerprints only the Playwright CLI version and records Doctor in the macOS scope receipt without running it. That receipt is invalid; add the absent browser and content state to the key, exercise present-to-absent transitions, and generate receipts from the checks actually invoked. An unavailable input disables reuse rather than turning a skipped check into a pass.

### Provider coverage and non-interactive execution

Route review roles across the configured workers Codex, Claude, Muse, OpenCode and agy (`crates/ac-agents/src/worker.rs`); OpenGateway-backed Pi is not a worker name and reaches review only through an explicit non-interactive command until it is mapped. Selection is recorded, never inferred from a display name. A configured provider that cannot start is retained as unavailable and does not fall through silently to the author's provider. Routes and models are recorded with start time, elapsed time, result and which boundary each covered. A successful first slice records selected provider and actual route; later queue admission refuses an unrecorded or same-provider fallback when another provider was required. Paid runs require an explicit approved route and ceiling, so the first slice does not invoke them.

### Intent visible to reviewers

Work and design templates keep original words, numbered conditions, the smallest counterexample and the exact validation boundary. Public PR creation requires a worker-authored public intent block because workspace comments and task history may contain private material; it cannot automatically copy the task record into a public repository. The block is limited to outcome, counterexample, touched boundaries and verification already run, and is subject to the existing public-material check. The PR template makes missing sections visible to people and reviewers, while the publisher refuses an empty intent block. No secrets, private comments, internal paths or machine names enter the public body.

### Measurements and decision thresholds

Use the existing records; do not add estimates to a UI.

| Outcome | Today | Normal source after the change |
|---|---|---|
| Reports returned after ready review | 17/30 in #913–#942 | The same task/report verdict pair, reported as a rate over the same interval |
| Time from report to accepted queue result | Queue round about 12 minutes; 30–40 minutes after a return | Report `recorded_at` to terminal queue observation, split by first-pass and returned reports |
| Local verification wait | About 10 minutes, lane wait up to 21 minutes, 2-CPU host 37 minutes | The existing verification duration and lane wait records, with host CPU class |
| Remote verification critical path | Rust job about 5m51s | Job start/end and the first successful required aggregate for the exact head |
| Provider coverage | Mostly one provider | Chosen provider and observed start/result by role, including unavailable attempts |
| Review usefulness | Missed defects and generic comments | Named defect class caught before report, concrete finding count and disposition, plus unchanged generic-comment count |
| Prompt and handoff size | 820-word critique; 261-byte PR body | Fixed prompt bytes/words; public intent sections present and nonempty |
| Hand tests and full verify | About 1,010 Rust and 270 browser tests; the observed full local run spent 678 seconds | Test count, each removed test's remaining proof/witness, and wall time before/after the same host class |
| Browser selection and isolation | Every local run runs Playwright; Linux isolation waits for bubblewrap/strace | Selected/skipped browser counts and duration; Linux-isolated, portable, deferred and unavailable checks |
| Reused checks and receipts | #946 can accept a missing browser and reports unrun Doctor as passed | Input present-to-absent fixtures and exact check-to-receipt correspondence |

Success is fewer returned reports per accepted report and a shorter report-to-terminal time, without an unreviewed or untested merge, a reviewer from the author's provider when another was required, a secret boundary regression, or unapproved spend. A shorter prompt alone is not success. If provider coverage rises while concrete findings and returned-report rate do not improve, change the question or reuse boundary before adding machines.

## First slice

The first code repository change replaces the abstract critique contract with a short decision-focused prompt and states the provider-diversity and non-interactive route requirements in its adapter without pretending a runner exists. It contains one required pre-reading question, a bounded risk probe tied to the original intent, a concrete verdict format, and no proof-system shorthand for ordinary changes. It keeps exact subject, unread scope, evidence and disposition records. The arrival-gate state, merged-tree runner, CI split, GitHub secret workflow and publication template are designed above but not activated by this slice.

Measure the first slice by the fixed prompt's size and by fresh independent review of this design and candidate: whether each review returns the exact subject, original source, concrete boundary finding or explicit none, complete/unread scope and verdict. The delivered contract is 502 words and 3,249 bytes, down from 820 words and 5,622 bytes. The native reviewers failed before starting; two non-interactive reviews by Claude (Sonnet) and OpenCode (DeepSeek) then ran and their findings were applied. Provider execution, bounce rate and queue time remain unclaimed until the runner and gate are installed.

## Rule placement

| Rule | Lives in | Why a model cannot hold it | Remaining test |
|---|---|---|---|
| A review asks the original-outcome question before considering the author's rationale and returns exact subject, unread scope, evidence and verdict | Handwritten | Whether a prompt actually elicited the finding from an independent context is semantic judgment | Two fresh read-only reviews of the same frozen subject, recorded verbatim |
| A review cannot enter the queue for a different main or report than it examined | Handwritten | Git objects and provider observations are external to a repository model; the later implementation must encode the exact pair before admission | Fixture advances main and replaces a report; both stale verdicts are refused |
| A secret-bearing review runs only for a non-draft owned PR by `spilist` and cannot execute PR code | Handwritten | GitHub events, repository ownership and secret exposure are outside the repository model | Workflow payload cases for draft, fork, another author, closed and owned ready PR |
| Local verification uses changed checks and the exact merged PR runs the complete suite | Handwritten | Host CPU, job scheduling and exact-head remote observations are external | Existing exact-head CI fixtures plus a failed changed-file selector falling back to full remote CI |
| A proof or generated implementation replaces a hand test only when the same wrong result and remaining boundary witness are named | Handwritten | The relationship between a theorem, generated code and a consumer fault requires reviewed correspondence | Replay the named fault after deletion; the retained proof/witness catches it or the test returns |
| Browser tests run for a web/screen boundary change or unknown selection and duplicated specifications keep one strongest consumer claim | Handwritten | File impact, generated consumers and whether two UI assertions are one claim need repository and visual judgment | Changed-path selector cases, fail-closed override, and before/after Playwright claim map |
| A receipt contains only checks actually run, and reuse keys include browser executable/content and all platform inputs | Handwritten | Installed artifacts and process invocation are external file/OS observations | Remove Chromium between runs and assert no reuse; compare Doctor invocation with its macOS receipt |
| Linux-only isolation may be deferred to remote proof while portable product boundaries own home/data/network confinement | Handwritten | Bubblewrap/strace and product configuration have different platform capabilities | Linux violation fixture, macOS non-isolation run, and a missing-check receipt that never says pass |

## Recommendation

Adopt A and ship only its concrete review contract first. The assumption most likely to change the design is that one concise cross-provider review can catch most caller and merged-tree failures without repeating a full proof review. Measure concrete finding yield and returned reports before assigning more providers or duplicating the gate. Do not claim queue improvement from this slice; its honest gate is the measured prompt and independent review, while the installed outcome remains unverified until the runner and admission state exist.

## Acceptance

The later installed gate is accepted when reports returned after ready review fall per accepted report and report-to-terminal time falls, proof-backed test removals reduce the total while replay still catches each named fault, browser selection matches the changed boundary, macOS can report deferred isolation honestly, and reuse never accepts missing Chromium or lists an unrun check. No unreviewed or untested merge, required-provider substitution, secret leak or unapproved spend may occur. For the delivered first slice, the consumer receives a 502-word concrete review request instead of the 820-word contract, with provider and unavailable-route truthfulness stated in the adapter. The repository checks the documents; the two cross-provider reviews are recorded on the task thread. A shorter prompt alone is not acceptance of the queue or verification outcome.
