Wiki publication connects an accepted workspace result to a reviewed Markdown revision and a durable adoption record.
[Design issue #22](https://github.com/spilist/agent-company/issues/22) compares immutable revision files, replacement of mutable files, and database-only knowledge against the [state ownership decision](<../../../../../docs/adr/State Ownership.md>).

## Proposal and publication

The assigned session or commander can propose a conclusion only for the current accepted task and delivered report.
The proposal freezes its task basis, report, previous adopted publication, title, exact content and digest.
Metadata in the Markdown identifies the source task, report, requirements, generation, author and consumer assessment.
The caller supplies the readable title and Markdown body; the controller supplies provenance metadata.
The original request and subsequent conversation remain in the [workspace record](<../Workspace Contract.md>).
Comments do not change requirements or adopt policy; reconsidering the result requires an explicit task revision.

```json
{
  "key": "conclusion-1",
  "actor": "worker",
  "command": {
    "operation": "propose",
    "task": "ws-request-1-task",
    "expected": {"mission_revision": 1, "revision": 1, "generation": 1},
    "report": "ws-report-1",
    "previous": null,
    "title": "Request recovery",
    "markdown": "Preserve original requests before interpreting them.\n\nReconsider this conclusion if the storage boundary changes."
  }
}
```

Use the observed current basis, report and previous publication ID from `ac workspace show STORE`; `null` means no prior adoption.
Apply the JSON with `ac workspace apply STORE REQUEST.json` as usual.
Only the commander can publish a proposal after reviewing its exact content:

```json
{
  "key": "publication-1",
  "actor": "commander",
  "command": {
    "operation": "publish",
    "task": "ws-request-1-task",
    "expected": {"mission_revision": 1, "revision": 1, "generation": 1},
    "proposal": "conclusion-1"
  }
}
```

A proposal can enter publication once.
New intended content, a changed basis or a resolved conflict needs a new proposal and request key.
Published files use `STORE/wiki/task-TASK/publication-PROPOSAL/Readable title.md`; IDs are validated request keys and titles cannot contain path separators or control characters.
Every revision has a distinct path and an existing file is never replaced.

## Durability and recovery

Preparation validates authority and basis, then commits the publication intent and immutable request receipt in SQLite before writing a file.
One pending publication per task prevents concurrent preparation from bypassing reconciliation.
A second immediate transaction checks the current mission, task, report and prior adoption, then observes the file.
`ac workspace rules` renders the recovery table generated from the [Lean publication definition](../../journal/spec/Publication.lean).

A missing file is written completely to a private temporary file, synced, and linked atomically to the final path without replacement.
The file and ancestor directories are synced before adoption; SQLite then commits the pointer and published state.
A process interruption after file creation leaves a pending intent and possibly an exact file, allowing the identical publication request to finish without rewriting it.
An uncertain storage or commit error returns HTTP 503 and retains the browser submission.
A new browser can reconstruct the same publication request from the pending record through **Recover publication**.

Different file bytes, a symlink or a non-directory ancestor cause conflict and preserve the existing path.
A changed mission, task, report or previous adoption resolves the publication as superseded without adopting its file.
These resolved outcomes return HTTP 409 with an explanation; retrying the same request cannot reopen them.
A successful replay returns the original preparation receipt; inspect the current projection to distinguish present validity from historical success.

The store belongs to a trusted local controller on a filesystem supporting atomic same-filesystem hard links and directory syncing.
The adapter detects existing symlinks but does not sandbox a hostile process running as the same OS user or prevent a concurrent external editor from changing bytes after an observation.
Adoption records the observed reviewed bytes, not a permanent filesystem lock.
Back up the SQLite database, original source archives and wiki files together with writers stopped; never restore only one side of a publication boundary.
The schema-3 migration preserves earlier records and older binaries reject further writes.

## Reading and reconsideration

The projection reports publication state, adopted head, current basis and file observation separately.
Only an adopted head with matching bytes and the current accepted task is marked current.
A requirement change makes earlier conclusions historical; missing, changed or unreadable files remain visible as unverified.
An external edit is never silently adopted, and a previously successful publish retry does not certify that today's file still matches.
The API offers an authenticated verified Markdown download for a published revision; the browser labels historical revisions separately.

Markdown is parsed by pulldown-cmark and sanitized by ammonia before display.
Raw scripts, active attributes, images, relative destinations and non-HTTP links are removed from the rendered view; exact source remains available as escaped text or a Markdown download.
This deliberately omits relative assets and general machine-file navigation, which belong to the [file-browser roadmap](../../../../../docs/Roadmap.md#machine-files).

## Verification boundary

[Workspace Lean rules](../../journal/spec/Workspace.lean) require commander authority, current accepted work, a matching proposal and the previous adoption for publication.
The publication definition proves that adoption requires the current basis and exact file, conflicting files are not written, and matching files can recover without a second write.
Both Rust recovery decisions and the TLA+ decision operator are generated from that definition; differential tests cover every generated decision and all 6,656 workspace authority cases.

The [bounded TLA+ model](../../journal/spec/Publication.tla) explores two competing publishers, requirement changes, external edits, interrupted preparation and adoption.
It checks one successor per prior adoption, adoption evidence and absence of overwrites across 2,996 distinct states.
It does not prove filesystem or SQLite implementations, power-loss behavior, cryptographic properties, the sanitizer or the generator itself.
[Process tests](../command_test.rs) inject a real SQLite adoption failure after file creation, restart through another CLI invocation, race publishers, preserve conflicting files and reject stale recovery.
[Browser tests](../../../../../web/tests/workspace.spec.ts) exercise draft persistence, explicit review, lost publication responses, verified downloads, external edits, another browser recovering a pending publication, and stale review after reopened work.
These tests use isolated synthetic requests and assessments, not production commander decisions.
