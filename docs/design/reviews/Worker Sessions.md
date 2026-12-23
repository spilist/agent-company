Independent review of the [worker sessions](<../../../crates/ac-cli/src/workspace/worker/Worker Contract.md>) design at its design boundary.

## Worker sessions

Two fresh reviewers examined commit `4f7606c`, one for shape against the legacy's own evidence and one for facts against the code; both said adopt with changes.
Fresh-Eye Satisfaction: parent-delegated.

- The legacy loop mostly spun: finished sessions ran a median of 1.2 minutes and 232 of 257 opened no pull request. Act Before Ship: existing practice says so, and the start and end are ported while the schedule is not.
- An untakeable list bought a session at every wake. Act Before Ship: a session that takes nothing has an exit path and makes that list ineligible until it changes; the list comparison was chosen over the seats' doubling rest because it needs no clock.
- The note claimed that two requests to a peer start a worker on another host. Act Before Ship: deleted; each machine runs its own pass, since the slot, prompt and credential are files on the deciding host.
- Capacity bounded only the host. Act Before Ship: no start while more than two reports await assessment.
- Manual start carried the check and the concurrency model. Act Before Ship: both move to scheduled runs with the timer.
- Every pass read the workspace and imported transcripts. Act Before Ship: following reads slots and overlord's sessions only, a start is tried at most every 15 minutes or on a changed list, and the transcript is imported once at exit.
- What main hears, and what long-lived means, were unstated. Act Before Ship: stated.
- The legacy's three `--add-dir` were dropped, so a sandboxed worker could not commit in a slot. Act Before Ship: the argv adds the Git directory and scratch, and manual start accepts only with a commit.
- Typing and closing went by pane id alone, which restarts with the tmux server. Act Before Ship: pid, start time and working directory are recorded and must match.
- A failed start was told from a dead one by the screen, and the typed line could run twice or in another pane once overlord's memory was lost. Act Before Ship: `enter` runs once by an exclusive mark with its pid, only in the recorded pane, by an absolute path, exporting nothing from the store, and writes the exit status; a retry first looks for the shell pane of the slot.
- Whether `enter` replaces itself with the CLI. Act Before Ship: it runs the CLI as a child for the exit status, since overlord detects an agent below the pane's process, and Codex runs inline so its last lines survive.
- One typed line had no session guard. Act Before Ship: it fails closed by the rules above, so the upstream request asks only for a session name and a command stays optional.
- A taken task is never offered again, because only `assign` unroutes it. Act Before Ship: the check reports such a task for main, and the table row no longer overstates.
- Authority was softened. Act Before Ship: the acting identity is named, the grant is scoped to the offered tasks and revoked at release, the check flags a grant no held slot accounts for, and the trust boundary is stated without a fix.
- Trust dialogs could stop a first start. Act Before Ship: stated per CLI from help output, to be observed on a manual start.
- The state "registered and then died leaving its shell" was missing. Act Before Ship: named in the check.
- Decided by main and no longer open: the narrower Claude Code mode, bounds reported and never acted on, and a new registered session per start.
- Not verified by the author: the reviewer's figure of about 6.5 minutes from claim to report, and zero open pull requests, where two were open at the author's reading.
