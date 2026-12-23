Wiki publication adopts immutable Markdown conclusions from preserved conversations with explicit authority, review evidence and recovery.
The [workspace contract](<../Workspace Contract.md>) owns identity and delegation; the [state ownership decision](<../../../../../docs/adr/State Ownership.md>) explains the SQLite/Markdown boundary.

## Proposal basis and message coverage

A registered participant or commander may propose a conclusion for the observed conversation basis.
Task conclusions stand in one of two ways, which the server derives from the task's phase when the proposal is made and nobody states.
A task that is not yet accepted gives a conclusion in progress: what the participants have decided from the conversation so far, readable at once in Knowledge and marked "In progress".
An accepted task with its delivered report gives a settled conclusion; it follows the one in progress as its previous adoption, so the two steps are one chain and settling never needs a different record.
A cancelled task holds neither, and a document or mission discussion requires no invented task.
Authority is the same for both: any participant proposes, and publication needs the scoped publish grant.
The proposal freezes exact content, digest, author/context, target-context revision, complete message coverage, relevant task or mission revisions and previous adoption.
Metadata identifies that basis and any task assessment, while the original request remains in the workspace source record.

Coverage includes the last message ID, count and SHA-256 digest of the entire ordered prefix, including source digests and conversation identity.
The caller copies the basis it considered from the thread projection; the server never advances it to newer input on the caller's behalf.
Considering every message does not mean accepting every suggestion: the conclusion must explain unresolved matters and rejected suggestions.
A new message invalidates proposal adoption and displayed conclusion currentness even when task requirements are unchanged.
A conclusion in progress is outdated in the same way, so a commander's later word that differs from it shows as "In progress · Outdated" until a new one covers it; acceptance, a report or a task revision does the same, and the settled proposal made after acceptance replaces it.
The file's front matter records the standing.
Receipt acknowledgement does not establish incorporation.

Submit `propose` with `thread`, `basis`, readable `title`, `markdown` and `critique` through `ac workspace apply ENDPOINT CREDENTIAL_FILE REQUEST.json`.
A critique selection has `required` (zero, one or two), a reason, and an explicit exception explanation for one perspective.
Zero is a routine conclusion with critique not selected, not a passing independent review.
One requires an explanation of why a second perspective cannot supply independent evidence.
Two distinct independent contexts and lenses are the default for consequential judgment.
A changed content or basis creates a new immutable proposal and needs new reviews.

## Delivered review and parent disposition

`review` names the thread, proposal, exact digest and full basis, independent context, lens, source evidence, original verdict (`pass`, `block`, `defer`), completeness, availability, unread scope and identified findings.
The authenticated recorder may preserve an external native-agent result; its provenance is explicit and does not pretend that the reviewer is a registered live CLI session.
The adapter checks subject equality, structural completeness and context independence from the proposal's provider context.
It does not cryptographically attest a model's identity, actual reading or judgment.
Duplicate recordings from the same context are rejected; eligible reviews count only distinct contexts and normalized lenses.
A `block` verdict must name at least one finding, so that every block can be settled.
A review on a task's conversation names in `commit` the full head it read, which may be a candidate no report has named yet; it counts once the task's report names that head, and a head that a report named and that is no longer expected is refused.
A `receipt` points to the saved delivered result, such as a message ID or a review URL, and no other review of that proposal may cite it; beyond its presence, only that uniqueness is checked. Comparison ignores surrounding whitespace and preserves case.
Where the task's report expects a head, a review counts only when it names that head and carries a nonblank receipt; where no report expects a head and the review names none, no receipt is needed.
For historical duplicates, only the first citation in storage order can earn credit, even across different commits of the same proposal.
All findings remain visible and unresolved findings still block.
A message posted after the proposal changes the coverage it froze, so a conclusion meant for publication keeps its receipts outside its conversation or posts them before proposing.
Eligibility is computed when read, in one transaction, so a review recorded before its report adds no interleaving to the publication model.
Incomplete, unavailable or deferred observation cannot satisfy required critique.

The proposal's author, who delegated the reviews, or a holder of the publish grant records `dispose` with the review ID and finding dispositions.
Each disposition names a delivered finding, one of the critique skill's four decisions, rationale and resolution evidence.
Dispositions are append-only records, separate from the original delivered review; later resolution cannot replace its verdict or erase earlier disposition history.
Missing dispositions and unresolved Act Before Ship or Bundle Anyway findings block adoption even when enough other reviewers pass.
A passing vote cannot outvote an unresolved finding.
Over-Worry and Valid but Defer require an explicit reason; the author remains responsible for a concrete deferral owner or next observation.

The browser displays original verdicts, availability, reviewed head and receipt, delivered evidence, identified findings and their sources, unread scope, parent dispositions, disposition history and technical assessment separately; a review of a head other than the task's latest report commit is marked as not the reported head.
Drafts and published articles both show “reported head unknown” when a review names a commit but the latest report commit is unavailable.
Each report card shows the status the server computes for its own commit: blocked while any finding on any review of the task's proposals is unresolved, unknown below the critique selection or without a commit, overruled when a delivered block was settled without a new head, otherwise pass.
An open adoption panel follows the current review projection for its immutable proposal ID, including after reload; later findings or resolutions update both the evidence and adoption readiness.
Independent review is not consumer acceptance or authority to publish.

## Preparation and recovery

`publish` identifies `thread`, `proposal` and its exact `digest`.
The committing transaction checks publication authority, current object basis, complete prefix, ready critique, matching content and previous adoption.
Preparation persists the original publisher and authority, immutable basis and receipt before filesystem work.
One pending publication per conversation prevents a new attempt from bypassing reconciliation.
A proposal can enter publication once; resolved conflict or new intended content requires a new proposal and key.

The second immediate transaction repeats those checks using the original grant before file creation and adoption.
A replacement grant cannot silently authorize replay after the original grant is revoked.
The [Lean publication definition](../../journal/spec/Publication.lean) generates the Rust and TLA+ decision tables; `ac workspace rules` renders them.
A missing file is written to a private temporary file, synced and linked atomically without replacement; the file and ancestor directories are synced before committing adoption.
New paths use `STORE/wiki/thread-THREAD/publication-PROPOSAL/Readable title.md`; legacy paths remain unchanged.

An interruption after file creation leaves a pending attempt and potentially an exact file.
Retrying the same request as the original publisher can finish without rewriting the file; the browser exposes **Recover publication** only to that actor.
An uncertain storage or commit outcome returns HTTP 503 and retains the saved submission.
Changed basis, prefix, review readiness, prior adoption or original authority resolves a pending attempt as `superseded` without adopting its file.
Different file bytes, a symlink or non-directory ancestor resolve as `conflict`, preserving the path.
Resolved rejection returns HTTP 409; retry cannot reopen it.
A completed historical receipt remains replayable after later revocation, while the current projection separately reports present validity.

## Reading and storage limits

Current knowledge requires an adopted head, matching file bytes, current task/target basis, complete current prefix and satisfied review obligations.
The browser shows uncovered messages after the adopted prefix and distinguishes unknown legacy coverage.
Files remain historical when knowledge becomes outdated; changed, missing or unreadable files remain unverified.
The authenticated download checks stored bytes but does not claim that a historical revision is current.

A published page is addressed by publication ID. Only matching bytes of a published revision supply the article.
For the page’s decisions, the projection reads answers and question amendments in the source conversation before the proposal request.
Only an exact match of the generated appendix at the end of the reviewed file lets the browser replace that appendix with linked questions and answers.
Otherwise the article retains its original Markdown rendering. The verified download always retains the original bytes.
Later answers and amendments remain visible in the conversation.

Markdown uses pulldown-cmark and ammonia for rendering.
Scripts, active attributes, images, relative destinations and non-HTTP links are removed from the rendered view; exact source remains available as escaped text or a verified Markdown download.
In a published conclusion, Knowledge preserves the `language-mermaid` class on code and loads the local [diagram renderer](../../../../../web/src/wikiDiagram.ts) only for a marked code block.
The reader can zoom in and scroll within the diagram or fit it to the column again.
The renderer reads text, uses strict Mermaid and displays the result as a static image.
If loading, rendering or decoding fails, the reader sees a short note and the original code.
General filesystem browsing and relative assets remain separate roadmap work.

The store trusts its OS owner and requires atomic same-filesystem hard links and directory syncing.
It detects existing symlinks but does not isolate a hostile same-user process or prevent edits after observation.
Back up SQLite, original source archives and wiki files consistently with writers stopped; restore the complete boundary together.
The workspace contract owns schema-3 preservation and pending-attempt reconciliation.

## Verification boundary

Lean proves that adoption requires current, covered, authorized, reviewed evidence and an exact file; conflicting files are not overwritten and an exact file can recover without another write.
The [bounded publication model](../../journal/spec/Publication.tla) includes two competing publishers, one revision change, one appended message, authority revocation, unknown legacy coverage, file changes and one replacement proposal per publisher.
It distinguishes historical adoption evidence from current view state and explored 702,720 distinct states for the recorded specification.
It does not model a later review or disposition changing readiness after preparation, nor prove fairness, credential binding, prefix construction, review truth, filesystem behavior, power-loss recovery or cryptography.
The [publication proof](../../journal/spec/Publication.lean) covers the decision on supplied facts.
It cannot guarantee the SQL selection, the preceding head supplied by the reader or the contents of a file.

Deliberate removal of coverage and authority guards produces adoption counterexamples.
Within this model, removing review checks must affect preparation as well as recovery because its review state cannot change after preparation.
Runtime review readiness can change despite immutable content: a process observation interrupts adoption after file creation, records a new blocking review, then verifies recovery supersedes the attempt without adopting or changing its file.
A separate Rust fact-assembly mutation is required to qualify the real HTTP boundary rather than generated agreement alone.
[Process](../command_test.rs), [delegation](../command_test/delegation.rs), [migration](../command_test/migration.rs) and [browser](../../../../../web/tests/workspace.spec.ts) observations cross the adapters, including revocation plus replacement grant, new input after file creation, changed review bases and retained original review bytes.
These fixtures are synthetic observations; a live consumer flow is separate shipment evidence.
