The workspace connects authenticated browser requests to assigned interactive sessions and explicit consumer review in the same journal database.
[Design issue #20](https://github.com/spilist/agent-company/issues/20) compares this boundary with independent CLI calls and terminal-first orchestration.
The [Lean definition](../journal/spec/Workspace.lean) generates command shapes, action selection and authority predicates; the [journal contract](<../journal/Journal Contract.md>) owns task transitions and acceptance.

## Shared record

`ac workspace show STORE` and the browser API return the same consistent snapshot.
`ac workspace inbox STORE SESSION [WAIT_SECONDS]` filters it to that session's assignments; a wait of up to 60 seconds returns when ready work or an unacknowledged commander comment exists.
Reading an inbox does not claim work, acknowledge a comment, start a model, or establish that its terminal is online.
Run `ac workspace rules` for the authority table and `ac workspace --help` for the CLI surface.

Native intake preserves the exact body as an immutable conversation event with a SHA-256 digest and a task parent.
The interpreted acceptance criteria remain separate from that source.
One SQLite transaction creates the source event, mission, task, assignment and receipt.
Comments, acknowledgements, assignments and journal transitions also commit with their request receipts.
A failed receipt insertion rolls back the entire change; a lost receipt is recovered by retrying the same key and typed payload.
A reused key with changed input is rejected.

Schema 3 adds wiki proposals and publication records to the schema-2 workspace tables to `journal.sqlite3`; existing journal objects and receipts are preserved.
Older schema-1 and schema-2 binaries must not write after migration.
Back up the store with writers stopped before upgrading and retain the matching binary and static assets.
The server or first workspace write initializes the schema; `show` and `inbox` then use read-only database connections.

The browser keeps drafts and unconfirmed submissions in local storage, including each submission's immutable request key.
A retry sends the saved payload, even after reload.
The access key stays in session storage and is not included in URLs or browser drafts.
A suspended or disconnected page refreshes on return; the last observation remains visibly disconnected while a refresh fails.
Polling every three seconds while visible supplies a small-workspace live view, without assuming a mobile worker runs indefinitely.

## Sessions and authority

The local CLI trusts the filesystem owner, as the journal already does.
Register an existing interactive Codex or Claude Code session with an explicit provider identity:

```json
{
  "key": "register-worker",
  "actor": "controller",
  "command": {
    "operation": "register",
    "session": "worker",
    "engine": "codex",
    "provider_session": "ACTUAL_PROVIDER_SESSION_ID",
    "label": "Operations officer"
  }
}
```

Apply every request file with `ac workspace apply STORE REQUEST.json`.
The session record is an immutable controller assertion, not a provider login check or heartbeat.
A replacement provider session receives a new registry identity, then an explicit reassignment.
`commander` and `controller` are reserved identities.

The browser server binds only to loopback and serves a fixed `/agent-company` base path.
A 256-bit random local capability authenticates the browser as commander; `ac workspace key STORE` prints it for the operator.
It is stored in a private file under the private store directory.
Possession of this capability authorizes commander operations; this is one-commander access, not individual-user identity or multi-user delegation.
The JSON endpoint does not accept a caller-supplied actor, and a commander cannot register sessions or submit a worker report through it.
A worker can take work, report, wait, comment and acknowledge only on its current assignment; it cannot assess its own report as commander.
Direct local journal commands retain their trusted-controller boundary and must not be exposed as browser operations.

All API reads require the capability; writes additionally require the exact configured browser origin and JSON content.
The server supplies no CORS permission, returns no-store responses, serves only the built asset directory and limits request bodies.
Svelte escapes original content, and evidence links activate only HTTP or HTTPS destinations.
The [web operations guide](../../../../web/Workspace.md) owns startup, tailnet exposure, key rotation and recovery.

## Request to assessment

Browser intake supplies a title, exact body, acceptance criteria and registered session:

```json
{
  "key": "request-1",
  "actor": "commander",
  "command": {
    "operation": "open",
    "title": "Recover original intent",
    "body": "Keep my exact request readable after restart.",
    "requirements": "Compare the recovered request with the original after restarting the server.",
    "session": "worker"
  }
}
```

This creates mission `ws-request-1-mission` and task `ws-request-1-task` with commander as consumer.
Local actor `commander` must represent an actual human action; use isolated, explicitly synthetic stores for automated browser qualification.
Workers read their inbox and take a task against its observed basis:

```json
{
  "key": "pickup-1",
  "actor": "worker",
  "command": {
    "operation": "take",
    "task": "ws-request-1-task",
    "expected": {"mission_revision": 1, "revision": 1, "generation": 0}
  }
}
```

The result identifies sortie `ws-pickup-1` and the new generation.
Use that basis and sortie in `report` or `wait` with the same payload fields documented by the journal.
The workspace prefixes journal receipt identities with `ws-`; take the returned identity from the receipt rather than reconstructing it.
`comment` takes `task` and `body`; `acknowledge` takes `task` and `comment` and records only that session's explicit acknowledgement.
Acknowledgement does not imply adoption, execution or acceptance.

The commander inspects the delivered report and records an assessment with its report ID, basis, verdict, observations and evidence.
The browser freezes the report and basis when a review starts; a later report or requirement change disables that draft until the reader starts another review.
`revise` changes title and requirements with a reason and expected basis while retaining commander as consumer.
`assign` takes the expected basis, new session and reason; it reopens the task with a new revision and releases any previous sortie in the same transaction as reassignment.
Old workers and old review drafts cannot mutate the new revision.
`cancel` releases the active sortie with an explicit reason.
All prior requirements, reports and assessments remain readable.

## Verification and scope

Lean proves that successful operations check all required authority facts, assessment requires commander, and pickup requires a registered assigned session.
Generated-command parsing, authentication, database facts and identity assertions remain outside that proof.
The generated authority predicate is compared with Lean for every action and every combination of its nine facts.
The existing journal proofs and bounded TLA+ model continue to govern revisions, generations and acceptance.

[CLI process tests](command_test.rs) exercise independent claim races, wrong actors, reassignment, stale reports and reviews, lost receipts and rollback of every intake object when receipt insertion fails.
[Browser tests](../../../../web/tests/workspace.spec.ts) exercise the actual HTTP server and CLI, two browser connections, server restart, lost HTTP responses, draft recovery, stale review, escaped source text, mobile layout, API authority and base-path isolation.
Their provider session identities and human actions are synthetic fixtures; they do not prove autonomous model delivery.

The receiver boundary is a durable CLI inbox for an already-running interactive agent.
Automatic terminal wakeup, keyboard injection, busy-composer arbitration, SSH delivery, session liveness, main handoff and trigger migration remain separate adapter work.
The workspace never marks queued work as delivered or starts a replacement headless model.
[Wiki publication](<wiki/Wiki Contract.md>) connects accepted results to reviewed Markdown files with an explicit recovery boundary.
File browsing and terminal rendering remain in the [roadmap](../../../../docs/Roadmap.md).
