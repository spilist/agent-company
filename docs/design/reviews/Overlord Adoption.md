Independent review of the [overlord adoption](<../Overlord Adoption.md>) design before any implementation.

## Overlord adoption

Two fresh read-only reviewers examined commit `7baf34d`; both accepted it with changes.
Fresh-Eye Satisfaction: parent-delegated for both.
The facts reviewer read overlord's source on branch `linux-support` and the sessions and tmux servers of this host, and ran nothing against overlord; the second reviewer looked for what else could be deleted and counted the installed store's attempts.
The author's dispositions below are in the revised note; the line estimates of the second review were checked against the source and are marked exact or estimate there.

### Facts and use

- The note argued that overlord needs no authentication because local agents can already run `tmux send-keys`; the machine has nine accounts and the tailnet two user identities, and whoever reaches the port gets a shell as the commander's OS user. Act Before Ship: a connection check by socket owner and `Tailscale-User-Login` is required before install, multi-host waits for it, and the note relates it to workspace authority.
- Overlord sees only the default tmux server and only CLIs that hold their own rollout, so two of six registered sessions resolve and main does not. Act Before Ship: the note states both limits, lists the host's sessions, moves main to the Claude Code pane and retires the app-server sessions.
- The typed line embeds the receiver's credential path, which came from the env files the runbook deletes. Act Before Ship: the typed text is now the message and names no credential.
- The input box guard was one upstream change among four, and "one typist" was false. Act Before Ship: the check is a stated precondition of the step that types into a person's pane, the claim is corrected, and the note says who clears ac's leftover text.
- Every `/api/keys` request suppresses phone pushes for 12 s on the host. Bundle Anyway: proposed upstream, a request without `Origin` is not a person.
- The proposed guard would hold the global input lock across its screen reads. Bundle Anyway: the proposal names a per-pane lock.
- "Files are scoped to a pane's working directory", "up to 16 MiB" and "3,195 lines" were wrong. Bundle Anyway: corrected to host-wide paths, the three size limits and about 4,400 lines with tests.
- The runbook did not set the tailnet machine name, `NO_STATUSLINE` or `?watcher=1`. Bundle Anyway: all three are in step 2 and the boundary table.
- No polling cadence, no rule for `state_approx`, and nobody polling for acceptance. Bundle Anyway: two seconds while input is pending or an attempt is unseen, and an approximate state is not ready.
- A `"duplicate":true` answer has no consumer because ac never resends. Bundle Anyway: dropped, with the API version.
- The commander's questions were only in the report. Bundle Anyway: they are in the note, rewritten; two origins, main's session and the branch location are settled there.
- The Codex and Claude Code cases in which `session_id` is absent were not stated. Bundle Anyway: stated under existing practice.
- Delivering into a busy Claude Code pane through its own queue, and acceptance for queued prompts. Valid but Defer: ac sends only to an idle pane; a queued prompt reads sent and not seen until the archive import.
- Machine files replacement. Valid but Defer: a separate step with its own count and one question.
- Forged or colliding delivery ids, a pending tmux prefix from the page, and the id memory flushed by page typing. Over-Worry.

### Delete more

- Six phases, blocking, staleness, retry with two assertions and the conflict rule guard a case the installed store never showed: 24 attempts, 23 received, 1 stale, none uncertain, none retried. Act Before Ship: an attempt keeps `sent_at` and `seen_at`, is never sent again, and its messages are acknowledged when the send is recorded; the author checked that reassignment and separate acknowledgement already exit an unresolved attempt without retry.
- The receiver's `delivery read` and `received`, the batch digest and the receipt command exist because the typed line carries no message. Act Before Ship: the typed text is the message, recommended and left for the commander to confirm; the author added quoting of bodies and removal of control characters, so that a body can neither forge a header nor end the paste.
- The four-valued `Availability` and a modelled rule for when to ask overlord. Act Before Ship: one `ready` conjunction in Lean and an `if` in the loop.
- Overlord caches its scan for 800 ms, so a second send to one session could follow a stale idle. Act Before Ship: no second send to a session until the first is seen or 30 seconds pass.
- The deletion table said "web 0" and missed about 1,150 lines. Act Before Ship: recounted per category with confidence, net about −1,950 before machine files.
- The order of work began with the Linux port. Act Before Ship: step 0 deletes the native connector now, step 1 the retry path, and each code step removes more than it adds.
- Keep record before send, hold and due, `mention.rs` with `SourceOrigin.lean`, and `finish`. Accepted as written.

## Steps 0 and 1

One fresh reviewer examined branch `overlord/step-0-1` at `16d67c1`, the deletion of the Codex app-server connector and of the retry path, and judged it mergeable after fixes.
Fresh-Eye Satisfaction: parent-delegated.
The reviewer ran mutants against the base and the branch; the parent counted the installed store read-only on 2026-12-09.

- An attempt stored as `retryable` no longer loads and would fail every snapshot. Act Before Ship, without code: the installed store holds 28 `received` and 1 `stale` attempts and no other phase, and the delivery contract states the precondition.
- The operations guide told the operator to disable the delivery units after upgrading and to delete their env files. Act Before Ship: the units are stopped and disabled before the upgrade, because the upgrade restarts active units and fails when `delivery watch` exits, and an env file is deleted only when no pane unit reads it.
- Deleting the app-server tests removed the only process test of an uncertain attempt across a controller restart. Act Before Ship: the pane test now fails a paste, reads `uncertain` with the step reached, restarts the controller and sees no second send; it fails when a submit failure returns an error without recording the uncertain outcome.
- The added theorem `a_replaced_route_allows_new_input` follows from the exact blocking equivalence. Act Before Ship: deleted.
- "Recovery evidence" remained in the operating coverage. Bundle Anyway: removed.
- Names with "native" remain in the store, the schema and the model. Valid but Defer: step 3 rewrites that store.
- Thirteen mutants survive on both the base and the branch, among them the identity checks at `delivery/store.rs:327` and `:380`. Valid but Defer: known and carried, because step 3 replaces that store.

## Step 3

Two fresh reviewers examined branch `overlord/step-3` at `18dc848`, the overlord client with the simplified delivery, and both judged it mergeable after named fixes.
Fresh-Eye Satisfaction: parent-delegated for both.
They found no double typing, since overlord answers 409 only before it sends; mutants of the generated rules were killed 18 of 18 and of the handwritten code 21 of 27; the migration on a copy of the installed store kept 29 attempts, 28 seen and 1 sent and not seen; the renderer resisted six forging payloads.

- A failed or interrupted attempt read "sent, not seen" with its reason only in the log, and a text read after thirty seconds was never marked. Act Before Ship: the failure is stored on the attempt and shown, the latest unseen attempt of each session stays watched, occupancy is its own waiting reason, and an unmatched session is told to register again.
- The byte budget, its heading, the oversize size and the expiry boundary were unpinned in handwritten code. Act Before Ship: the sampler cannot hold both constants of `selected`, so the composition moved into one function with a unit test, and tests of the quoted size and of whole-second ages were added; the four named mutants now fail.
- The core still listed two agent engines to decide which input is direct. Act Before Ship: inverted in Lean, an author is automated only when its engine is one of ac's reporter kinds.
- An unreachable overlord showed only beside pending input. Act Before Ship: a standing check in the operations guide, stated as required.
- The operator order set `AC_OVERLORD` before the backlog could be read, and the rollback text contradicted the one-way schema. Act Before Ship: upgrade first with it unset, then acknowledge, then set it; rollback is the backup or unsetting it.
- The `legacy` field, the unread request table, three definitional theorems, the stored label and pane, and repeated width checks. Bundle Anyway: removed.
- The delivery id was missing beside a sent message. Bundle Anyway: shown with each attempt.
- Why ac decides readiness before asking, the cost of a refusal loop, acknowledgements removed by an undo, a person typing the id, and the 240-character cut. Bundle Anyway: stated in the delivery contract as accepted.

## Step 4

The review of branch `overlord/step-4` at `9b02067`, the deletion of machine file viewing, judged it mergeable after one fix.
It found no leftover of the feature, nothing widened, since the page's content security policy is unchanged and now unconditional, and no test lost that covered remaining behavior; the count of the installed store was made read-only in review.

- Stored paths were left as text because overlord addressed a file only inside a pane, and overlord gained an address without a pane during the work. Act Before Ship: the page links an absolute path to `/f/<host>?file=` under the new `AC_OVERLORD_PAGE`, the controller learns the host name from overlord, and one server test and one page test cover it.
- The note, the operating coverage and the operations guide said that no such address exists. Act Before Ship: all three state how the link works, that `OVERLORD_FILE_ROOTS` must list the store's `evidence` folder, and that the device must reach overlord's page.
- The note carried the design's estimate of about 330 references, 163 of them `.json` or `.log` on a dot-path. Act Before Ship: replaced by the count of the installed store, 206 references with 118 paths under the `evidence` folder.
- The feature's specification, qualification, two reviews and two evidence indexes were deleted although the design listed only the contract and the guide section. Accepted as written: nothing else linked to them and git keeps them.
