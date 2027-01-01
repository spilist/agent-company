The operations journal connects preserved intent to missions, tasks, sorties, reports and explicit consumer assessments in a local SQLite store.
Its [Lean definition](spec/Contract.lean) derives the task transition code, readable rules and the transition table consumed by the concurrency model.
The [company vocabulary](<../../../../docs/Company Vocabulary.yaml>) owns the domain meanings; [design issue #18](https://github.com/spilist/agent-company/issues/18) compares this first slice with GitHub-only coordination and UI-first work.

## Use

Run `ac journal --help` for the command surface and recovery instructions, and `ac journal rules` for the derived state table and guards.
Choose the same persistent directory used by the [conversation archive](<../../../ac-sessions/src/conversations/Conversation Contract.md>), outside the source checkout.

Every write uses a JSON file containing `key`, `actor` and `command`.
The [request types](types.rs) own accepted fields; unknown fields and unknown operations are errors.
Keys identify both the intended operation and any object it creates.
Keep each request file for recovery; a changed intended operation gets a new key.

Import the original conversation first, then use an actual event ID and snapshot digest from its receipts and history:

```sh
ac conversations import codex "$STORE" /path/to/provider-log.jsonl
ac conversations history "$STORE" SESSION EVENT
ac journal apply "$STORE" mission.json
```

```json
{
  "key": "mission-1",
  "actor": "operations-officer",
  "command": {
    "operation": "mission",
    "title": "Recover original intent",
    "intent": "A reader can recover the exact request and its context after restart.",
    "source": {
      "session": "SESSION",
      "event": "EVENT",
      "snapshot": "SHA256_FROM_IMPORT_RECEIPT"
    }
  }
}
```

A mission stores interpretation separately from the exact user event and up to two preceding and following preserved events from that same immutable snapshot.
An imported snapshot must exist, match its SHA-256 digest and contain the referenced user event; the journal reads it only through the archive's [one reader](<../../../ac-sessions/src/conversations/Conversation Contract.md#stored-sources>).
Workspace sources instead identify a native user event and digest stored atomically in the same database; this does not fabricate a provider log.
Adoption does not select or change the provider's conversation head; an intentionally adopted historical request remains identifiable as that version.

Admit a task with requirements and an explicitly named consumer and authority:

```json
{
  "key": "task-1",
  "actor": "operations-officer",
  "command": {
    "operation": "task",
    "mission": "mission-1",
    "mission_revision": 1,
    "title": "Deliver the context reader",
    "requirements": "Read the original request and context after restarting the CLI.",
    "consumer": "reader",
    "authority": "The commander delegated this technical acceptance to reader.",
    "reference": "https://github.com/example/project/issues/1"
  }
}
```

Read current state before claiming work:

```sh
ac journal show "$STORE" task-1
ac journal apply "$STORE" claim.json
```

```json
{
  "key": "sortie-1",
  "actor": "worker",
  "command": {
    "operation": "claim",
    "task": "task-1",
    "expected": {"mission_revision": 1, "revision": 1, "generation": 0}
  }
}
```

The claim receipt contains generation 1; subsequent writes use that value and the sortie ID `sortie-1`.
Submit a report with observations and references that the consumer can inspect:

```json
{
  "key": "report-1",
  "actor": "worker",
  "command": {
    "operation": "report",
    "task": "task-1",
    "expected": {"mission_revision": 1, "revision": 1, "generation": 1},
    "sortie": "sortie-1",
    "summary": "The reader is available for assessment.",
    "evidence": [{"reference": "file:///path/to/observed.json", "observation": "The original event and snapshot were recovered."}]
  }
}
```

A report may also carry `commit`, the full lowercase 40- or 64-character Git object ID of the delivered commit. The journal preserves it with the report; older reports and reports without a commit remain valid but do not identify a commit for automated integration.
A workspace report may also carry `gate` with `status` `pass`, `fail` or `not_run` and a nonblank `observation`; the gate is stored in `workspace_report_gates` beside the report, never in the journal document, so the pre-change binary still opens the store. An omitted gate is stored as `not_run` with observation “gate result not supplied; execution unknown”, and a `gate` with a blank observation or any other malformed shape is refused with the shape; `wait` rows carry no gate row.
A controller from before `gate` refuses a report that carries it and a retry does not help, so upgrade the controller before its clients.

## Consumer assessment

The named consumer tests the delivered result against the original request and its corrections.
In the workspace, a consumer that held the main role was named as main, so its [judging seat follows the role](<../../../ac-cli/src/workspace/Workspace Contract.md#the-judging-seat>).
For `accept`, cite the check in an existing evidence reference.
Begin its observation with `Counterexample: <wrong outcome>` and on the next line write `Ruled out by <observed result>`.
For each numbered requirement starting with `Counterexample:`, copy the wrong outcome from that first line exactly, omitting the number.
Surrounding whitespace is ignored.
Creating or revising a task rejects a numbered marker with a blank or placeholder outcome.
For a malformed historical marker, acceptance asks for a revision that places the outcome on that same line.
Rejection remains available.
If none is marked, supply one from the original request.
Both parts must be nonblank and replace the example placeholders.
The journal checks coverage and wording, while the consumer judges whether the observation actually excludes that outcome.

```json
{
  "key": "assessment-1",
  "actor": "reader",
  "command": {
    "operation": "assess",
    "task": "task-1",
    "expected": {"mission_revision": 1, "revision": 1, "generation": 1},
    "report": "report-1",
    "verdict": "accept",
    "summary": "I restarted the CLI and recovered the exact request and context.",
    "evidence": [{"reference": "file:///path/to/consumer-observation.json", "observation": "Counterexample: Only a paraphrase survives restart.\nRuled out by matching the recovered bytes to the preserved source after restart."}]
  }
}
```

`verdict: reject` needs ordinary evidence and releases the sortie for another claim while preserving the assessment.
A `wait` command names the task, expected basis and sortie, with `reason`, `resume_when` and an `uncertain` boolean.
The member whose unrecorded wait was returned cannot take that handback again before another member takes it or the task is revised ([workspace rule](../../../ac-cli/src/workspace/Workspace Contract.md)); the claim guard `other` enforces this, and with no other member the task stays ready on its open route until a member takes it or a revision or cancellation reopens it. It stays waiting only with a recorded counterpart: tasks in `after`, the actor's own current open question about the task, its `commit`, the task's latest unaccepted saved commit (not the auto saved commit of a delivered report when reported), an earlier hold of the sortie, or an earlier unresolved uncertain wait of the sortie. Otherwise a wait from running or waiting is a `handback` unless `uncertain` is true: the state returns to ready with its owner cleared and the reason kept as a `returned` report, without a wait notice. A second handback at the same requirements revision waits for main. A wait from reported without a recorded counterpart or `uncertain: true` is refused so its delivered report stays for assessment; with one it replaces the latest report.
The server derives `question` from the actor's own current open question about this task; a client cannot cite another. It is kept on the report unless the wait is a handback or uncertain.
A plain `wait` may name up to eight other tasks in `after`. The journal records each at its current revision and refuses an uncertain wait, its own task, a missing, repeated or cancelled task, and a name that would make waits hold each other in a cycle.
A [prerequisite](prerequisites.rs) wait is released when every named task is accepted with the requirements, consumer and mission revision it had at the recorded revision. A later change of any, a rejection or a cancellation of a named task withdraws the release; an assignment or a new title alone does not.
A `claim` of a waiting task is a `resume`: it succeeds only while the current wait is released, reads the named tasks in its own transaction, and opens a new sortie generation, so the old sortie can no longer report.
Until every wait of that sortie that named tasks is released, its owner may wait again but cannot `report` on the sortie. A later wait with no `after` does not lift an earlier hold.
`cancel` takes the task, expected basis and a reason.
`revise` takes the task, expected basis, title, requirements, consumer, authority and reason; it creates a new requirement revision and releases the current sortie.
`revise_mission` takes the mission ID, expected mission revision, title, intent and a preserved source; it atomically reopens every associated task with a new revision.
Prior requirements, sorties, reports and assessments remain readable.

## Persistence and authority

The [store adapter](store.rs) serializes mutations with SQLite `BEGIN IMMEDIATE` and commits the changed records and request receipt together, using full synchronization and a five-second contention timeout.
Its one ordered migration list creates the tables of every workspace area too, so their [SQL](schema/workspace.sql) lies beside it.
[SQLite's transaction semantics](https://www.sqlite.org/lang_transaction.html) supply the single-writer boundary.
A retry with the same key and typed payload returns the original receipt, even after later work has changed current state.
Use `show` to observe current state; a replayed accepted receipt does not imply the task is still accepted.
A reused key with different input is rejected.
Failed validation and failed receipt insertion roll back the entire mutation.
After an uncertain commit or lost output, retry the identical request; the journal performs no external write that could be duplicated.

The local caller is a trusted controller operating under filesystem permissions.
The actor and authority fields are auditable assertions, not authenticated credentials or a delegation service.
The consumer identity must match the current task revision unless the workspace states who holds the judging seat, but the CLI cannot prove that its caller is that identity or that evidence is truthful.
Do not expose this write interface to untrusted callers without an authentication and delegation boundary.
An agent's technical assessment is distinct from commander approval; assigning the agent as consumer must state the actual delegated scope.

The database keeps current mission and task aggregates alongside append-only successful command records.
Source snapshots and the conversation database retain the full original context; mission revisions also preserve the selected source event and neighboring events for reading.
Back up the persistent directory, including both databases and `sources`, with writers stopped.
A cited snapshot digest names a length of an append-only container, so later imports never change what a citation reads.
The first schema targets a small local workspace; aggregates and `show` load their histories in memory.
The [workspace adapter](<../../../ac-cli/src/workspace/Workspace Contract.md>) adds authenticated browser/CLI intake, delegated authority and a durable session inbox on the same transaction boundary.
Direct journal mutation is trusted filesystem-owner administration and holds the same writer lock as the controller; it refuses while that controller runs.
The journal itself has no automatic failover or external-effect executor.

## Verification boundary

| Layer | Guarantee and qualification |
|---|---|
| [Lean](spec/Contract.lean) | Successful steps require current task tokens and every declared guard; waiting and cancelled work cannot be accepted; claiming advances generation; revision reopens work; intended claiming and acceptance can progress; only a released waiting task resumes, and two resumes cannot share a generation; a wait without a recorded counterpart becomes a handback. |
| [Translated rules](spec/Emit.lean) | The rule table, the refusal and its message, and the next state are translated from their Lean definitions and compared with them over every phase, action and guard combination and at the largest stored numbers by the workspace's single rule comparison. |
| [TLA+](spec/Journal.tla) | Two actors retain stale observations while operations commit atomically; the bounded model checks one grant per current generation and acceptance against current mission, task and report basis. |
| [CLI and SQLite](../../../ac-cli/src/journal/command_test.rs) | Independent processes exercise competing claims, identity and revision facts, latest-report checks, waiting and cancellation, history preservation, lost output, interrupted writers and rollback when receipt insertion fails. |

The [generated TLA+ rule table](spec/generated/JournalRules.tla) shares the Lean action definition; the surrounding model abstracts one task, local trusted actors and successful evidence observations, and does not count handback reports.
Receipt replay is a stuttering step in that model; SQL atomicity and identity deduplication are qualified at the actual process boundary.
The bounds and invariants live in [Journal.cfg](spec/Journal.cfg); this is bounded model checking, not a proof of SQLite, the generator, the operating system or arbitrary distributed execution.
A qualification mutation that disables claim generation advancement produces a `SingleGeneration` counterexample.

Use `cargo xtask generate` after changing the formal definition and `cargo xtask verify` for its consumers, proofs, concurrency model and adapter boundaries.
