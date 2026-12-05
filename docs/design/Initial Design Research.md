Research for the initial design used public documentation, selected source files, local reference repositories, and the operator's supplied material.
These observations informed the [discussion](<Initial Design Discussion.md>); they do not establish that candidate tools were installed, benchmarked, or production-qualified.

## Local references

The supplied Lauren Tan presentation material emphasized structural guidance, static checks, runtime evidence, and formal verification.
The Ceal repository supplied examples of a short agent guide, core operating principles, dependency checks, awiki integration, and formal-model selection.
Its existing orchestration repository supplied the company metaphor, shared-intent charter, main-role assignment, delivery, and recovery concerns.
These were reference implementations rather than dependencies to copy into ac's product contract.

The local awiki source established path-based identity, optional title and alias lookup, document graph operations, and rename behavior.
The tsrs repository established that it is a Rust implementation of the TypeScript compiler, distinct from the ts-rs type-export crate.
Later documentation review used Cortex's topic ownership and link-based guide, while choosing a much smaller index for ac.

## Engineering philosophy

| Source | Relevant idea | Limit of the inference |
|---|---|---|
| [Lauren Tan presentation](https://ai.engineer/talks/O_zcc6Xl12g-all-code-is-slop-except-mine) | Encode repeatable corrections in structure and checks; observe real behavior. | Its throughput and token ratios are not ac targets. |
| [Dune method](https://github.com/Dahhrk/dark-factory/blob/main/docs/dune-method.md) | Visible domain ownership, forbidden dependencies, one writer, isolated changes. | A public interpretation, not the internal Dune implementation. |
| [pstack](https://github.com/cursor/plugins/tree/main/pstack) | Reusable playbooks, verification, artifacts, and context management. | Does not require adopting every skill or ritual. |
| [Build the lever](https://github.com/cursor/plugins/blob/main/pstack/skills/principle-build-the-lever/SKILL.md) | Build tooling for nontrivial repeated work. | A persistent mechanism needs stronger justification than a one-off probe. |
| [Closing the Agentic Loop](https://kentcdodds.kody.run/closing-the-agentic-loop) | ADRs, primitives, verification, delivery, and cleanup loops. | Public materials do not expose the entire private factory. |

Reuse must preserve upstream version, license, and attribution.
The operator chose explicit domain boundaries, source-first formalization, and less but better over adopting a framework wholesale.
This comparison supports the [admission and structure choice](<../adr/Issue Admission and Structure.md>){rel="supports" scope="structural-guidance"}.

## Team management and information

| Source | Concept considered | Proposed application |
|---|---|---|
| [Theory of Constraints](https://www.goldrattresearchlabs.com/introduction-to-toc/) | Identify, exploit, subordinate to, and elevate the constraint. | Admit work according to the goal's actual bottleneck. |
| [Quality Software Management](https://www.dorsethouse.com/books/qsm1contents.html) | Consumer quality and feedback effects. | Observe rework, regression, intervention, and repeated workarounds. |
| [Scrum Guide](https://scrumguides.org/scrum-guide.html) | Shared goals, transparency, inspection, adaptation. | Use short loops with explicit acceptance; do not claim full Scrum adoption. |
| [Agile principles](https://agilemanifesto.org/principles.html) | Working software, technical excellence, simplicity. | Use ac early and remove work without required value. |
| [High Output Management](https://www.penguinrandomhouse.com/books/72467/high-output-management-by-andrew-s-grove-former-chairman-and-ceo-of-intel/9781101972366/) | Improve team output through management work. | Spend operator attention on context, authority, and constraints. |
| [Management 3.0 delegation](https://management30.com/empower-teams/delegation-empowerment/) | Scoped delegation and decision authority. | Avoid asking permission for every authorized action. |
| [Salas, Sims, and Burke](https://www.researchgate.net/profile/Shawn-Burke/publication/220041354_Is_there_a_Big_Five_in_Teamwork/links/5dc03fe3299bf1a47b125350/Is-there-a-Big-Five-in-Teamwork.pdf) | Shared mental models, mutual observation, backup, closed-loop communication. | Preserve assignment, receipt, handoff, and consumer confirmation. |
| [Engelbart viewspecs](https://dougengelbart.org/content/view/218/) | Select depth and presentation without changing the source. | Human and agent views share objects and evidence. |
| [Stephen Few](https://www.perceptualedge.com/articles/ie/dashboard_confusion.pdf) | At-a-glance information needed for the goal. | Put goals, bottlenecks, and required decisions before detail. |
| [Edward Tufte](https://www.edwardtufte.com/book/the-visual-display-of-quantitative-information/) | Comparable information and small multiples. | Use consistent board grammar and resource scales. |

QSM was provisionally interpreted as Weinberg's Quality Software Management.
The research used available primary text, tables of contents, and publisher descriptions rather than claiming to read every book.
Human-team findings are design hypotheses for agents, not evidence of identical effects.
The information-design comparison supports [shared views](<../adr/Shared Views.md>){rel="supports" scope="shared-evidence"}; it does not qualify the proposed interface's usability.

## Formal methods

| Candidate | Observed direction | Qualification needed |
|---|---|---|
| [Aeneas](https://github.com/AeneasVerif/aeneas/) | Supported Rust through Charon into functional proof-assistant models. | Supported subset, external functions, and refinement to the intended contract. |
| [lean-rs](https://docs.rs/crate/lean-rust-build/latest) | Lean IR to Rust with a runtime and proof-related tooling. | Version compatibility, runtime cost, and actual supported operations. |
| [Peregrine](https://peregrine-project.github.io/) | An intermediate layer with multiple proof-assistant frontends and backends. | Partial verification of the relevant frontend/backend path. |
| [Trust-Lean](https://github.com/lambdaclass/trust-lean) | DSL and intermediate representations with code-generation verification. | Expressiveness and the actual guarantees needed for ac. |
| [lean4-prod](https://github.com/auser/lean4-prod) | Lean LCNF to specialized Rust/Wasm paths. | Runtime types, compiler APIs, and preservation scope. |
| [Lean compiler](https://lean-lang.org/doc/reference/latest/Elaboration-and-Compilation/) | Native compilation through the supported compiler pipeline. | Tradeoffs against generated Rust or a foreign-function boundary. |

[Lean proof validation](https://lean-lang.org/doc/reference/latest/ValidatingProofs/) and [TLA+ specification/refinement](https://lamport.azurewebsites.net/pubs/spec-book-chap.pdf) distinguish stated properties from implementation correspondence.
Proof terms alone do not supply executable behavior; executable definitions and their properties must remain connected.
Generated documents must expose conditions, outcomes, invariants, and assumptions for comparison with intent.
Integer representations, foreign functions, generators, runtimes, and real I/O remain explicit trust boundaries.
These distinctions support [specification origin](<../adr/Specification Origin.md>){rel="supports" scope="proof-boundaries"}.
The operator subsequently selected a small ADR rule IL as the first concrete experiment, recorded in the [implementation contract](<../../crates/ac-cli/src/docs/Document Contract.md>).

## Sessions and shared memory

| Reference | Observation | Implication |
|---|---|---|
| [OpenClaw subagents](https://docs.openclaw.ai/tools/subagents) | Separate contexts and thread-connected sessions. | Reuse session capabilities without assuming policy-conflict resolution. |
| [OpenClaw memory wiki](https://docs.openclaw.ai/plugins/memory-wiki) | Sources, claims, and maintained knowledge. | Preserve provenance and separate source messages from summaries. |
| [Hermes delegation](https://hermes-agent.nousresearch.com/docs/guides/delegation-patterns) | Isolated child contexts and result delivery. | Examine direct human interaction and authority before choosing an adapter. |
| [Orca](https://github.com/stablyai/orca) | Agent, terminal, worktree, remote, and mobile integration. | A UX reference rather than an owner of ac's decisions and acceptance. |

The comparison was documentation-oriented, not an audit of each product's concurrency implementation.
The operator clarified that dots meant OpenAI dots and requested no further investigation.

## Conversation intake

Reviewed the earlier orchestration implementation at [607132fa](https://github.com/spilist/agent-company-old/tree/607132fa5799c5bef8434339959b82e7b7dc0527), particularly its shared CLI/MCP action, prompt reception, session reader, and boundary tests.
The useful contracts are durable pending input, identity-based replay, explicit uncertainty after a lost response, and unchanged source prefixes before advancing coverage.
Its request queue also normalizes whitespace and merges some edits; the [conversation archive](<../../crates/ac-cli/src/conversations/Conversation Contract.md>) preserves original records and distinct message identities instead.
The new implementation derives its intake predicates from Lean and uses SQLite transactions; no earlier implementation code was copied.

The operator's actual Codex 0.173.0 logs include a prompt edit with different message IDs and an explicit `session_meta.history_base` boundary.
The selected rollout retains 95 ancestor records through byte 601436; the old request and its replies remain in the excluded suffix of the original file.
Codex's thread-state row identifies the selected replacement file.
The local Codex source at `9f2b87495bf979f6c1953cf00c98143981664914` confirms this path in `tui/src/app_backtrack.rs` and `thread-store/src/local/revert_thread.rs`.
Searching only for repeated message IDs or legacy rollback records missed this information; the archive must follow physical rollout references to distinguish selected history from preserved originals.

## Live session delivery

The original operator request named tmux sessions, agent CLIs, per-host schedules, and SSH/tmux input; the [discussion record](<Initial Design Discussion.md#clarifications>) preserves that scope.
The earlier conversation-import review did not establish coverage of the orchestration runtime as a whole.
The following source paths were inspected at [64f0327b](https://github.com/spilist/agent-company-old/tree/64f0327b4dbcc310401c0c4131da6d2081ec7c1f).

| Existing responsibility | Inspected owners and call path | Contract to retain |
|---|---|---|
| Remote session input | `bin/room-transport.py` delivers the inbox, then calls `bin/side_wake.py`, which uses SSH and tmux input. | Preserve the target and delivered message; an interactive question or unavailable composer prevents blind Enter submission. |
| Claude Code wake | `mods/ceal-orch/hooks/register.tsx` submits decisions and batched watch events through `prompt.submit`. | Serialize delivery, retain deferred input, and distinguish active-turn delivery from idle wake. |
| Codex wake | `bin/main_codex.py`, its stdio/watch workers, and `bin/main_events.py` connect event identity to provider submission and reconciliation. | Preserve selected session identity and ownership generation; reconcile an uncertain send before repeating it. |
| Scheduled work | `bin/main_scheduled.py` derives a schedule occurrence identity and queues it through `bin/main_watch_delivery.py`. | Retrying schedule bookkeeping must not create another copy of the occurrence. |
| Watch and service lifecycle | `bin/main-watch.sh`, `bin/main_watch_runner.py`, `bin/wake_gate.py`, and `systemd/` connect observations, wake policy, workers, and periodic jobs. | Ac must own these responsibilities and their installation and recovery, including pending work and old-trigger shutdown. |

This is a source-path review, not a complete mechanism inventory or a verification of installed services and remote hosts.
No production session was injected, restarted, or migrated during this review.
The operator reports prior SSH/tmux delivery verification.
The subsequent [isolated CLI qualification](<Live CLI Delivery Qualification.md>) records same-session local responses from both engines, input hazards, and SSH delivery blocked by expired remote authentication.
The new ac adapter still requires end-to-end trigger and recovery evidence.

## Builds and resources

[SWC CI](https://github.com/swc-project/swc/blob/main/.github/workflows/CI.yml) supplied examples of change selection, stale-run cancellation, Clippy caching, dependency checks, and crate-scoped tests.
Its [Cargo configuration](https://github.com/swc-project/swc/blob/main/Cargo.toml) and [target configuration](https://github.com/swc-project/swc/blob/main/.cargo/config.toml) supplied build-profile, xtask, and linker ideas.

[Blaze](https://github.com/indexable-inc/blaze) was an ARM64-oriented candidate when inspected, not a selected default for the x86_64 research host.
[cargo-gc](https://github.com/leostera/cargo-gc) requires measuring cache reclamation against rebuild cost and active work.
[nextest](https://nexte.st/) was a separate candidate; the research did not establish that SWC used it.
Compare pinned tools on the same host, revision, and cold/warm/edit scenarios rather than importing upstream speedup claims.

## Network and browser constraints

[Tailscale Serve](https://tailscale.com/docs/features/tailscale-serve) provides tailnet service access; identity assumptions depend on the actual proxy path and node configuration.
Repository base paths must cover assets, APIs, callbacks, sockets, and worker scope.
[Service workers](https://w3c.github.io/ServiceWorker/#service-worker-lifetime) do not guarantee permanent execution, and [home-screen push](https://webkit.org/blog/13878/web-push-for-web-apps-on-ios-and-ipados/) does not imply an always-on socket.

[Official runners](https://docs.github.com/en/actions/reference/runners/self-hosted-runners) already provide job delivery; ac should coordinate resource ownership rather than reimplement that protocol.
[GitHub API guidance](https://docs.github.com/en/rest/using-the-rest-api/best-practices-for-using-the-rest-api) motivates shared observation, conditional requests, and backoff.
A tailnet-only server cannot assume direct public webhook ingress.
Account usage and remaining quota are different observations, and unavailable values must remain unknown.
