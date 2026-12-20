This page is the shared review lens: workers apply the boundary self-check to their own diff before reporting, and the built-in landing provider sends it verbatim to its reviewer with each diff. It also holds the fixed lens for screen defects that no DOM measurement can decide.

## Answer

For every condition of the requirements, judge the diff and the verification record by what was observed rather than what was claimed.
Answer in structured form with a verdict of pass, blocker or unknown and a one-line detail.
Give each condition its own entry with the condition, its verdict and its basis.
The boundary self-check below does not replace the reviewer's own reading of the diff and verification record.

## Worker boundary self-check

Apply an item only when the diff can change that boundary.
If no item applies, say so once in one sentence with the reason.
If one observation covers several classes, name every class it covers.
For each applicable class, record the class, the concrete test name or command and input or boundary value, the observed output or file result, and the falsifiable expected result.
A generic statement that boundaries were checked is not an observation.
Reusing an existing check must cite its test name or command and the boundary value it exercises; do not add another review round.
Workers exercise these cases directly while verifying the final candidate, before committing it for handoff or freezing the first delivered-result round; after a repair commit, reassess the boundaries that repair changes and refresh the affected observations.

- Time boundary: exercise two events at the same instant or second, the first and last tick, a clock rollback, and start equal to finish. Observe that the boundary selects once, in the intended direction, and never double-counts or drops the tied event.
- Side and failure surface: make the baseline and candidate fail separately, and compare old and new where applicable. Observe which side and which check failed, not only that one failed; connection or input failures must name their actual surface.
- Cutoff, cancellation and exit: exercise the exact limit and limit+1, a partial final line or missing newline, truncation, Ctrl-C or close during a wait, hidden or resumed input, and agent or process exit. Observe the bounded result, preserved state and cleanup, or name the unread case.
- Contention and locking: pause inside the remote or slow call while another request tries to write; exercise concurrent and retried requests, lost replies and stale snapshots. Observe the lock scope, that no effect is lost or duplicated, and that a lost reply stays unknown rather than being guessed.
- Scope, identity and currency: exercise a neighboring task, row, record or conversation, lookalike display text or position, and a corrected or superseded request. Observe that only the exact target by ID is read or changed, that a corrected request is used instead of its original, that a blocked report is not shown as the queue head, and that no other body or row ID leaks or confirms success.
Classes outside these five remain with existing critique and verification.

## Fixed lens for screens

Answer each item below with pass or blocker and a reason.
An item belongs here only when a measurement cannot decide it, so the automatic screen rules own every other screen defect class.

- Unused control: name a button the commander would not use or that repeats a nearby control, and say which one should go.
- Unclear name: name a region or screen label in words the commander has not used, and propose a plainer one.
