Choose the delivery destination before writing files, committing changes or sending content to any external service.

## Workspace delivery

Keep wiki manuscripts, collections of the commander's words, private observations and raw evidence inside the workspace.
Deliver Markdown in a task comment or a [wiki proposal](<../crates/ac-cli/src/workspace/wiki/Wiki Contract.md>).
For larger material an authorized operator can retain a file in the store and give its evidence name and digest on the thread.
A worker's local request files disappear when the slot is released.
Check that the consumer can retrieve the content from the workspace.

For workspace-only work, skip the branch, commit, push, PR, repository checks and landing.
Record the workspace reference and observation in the report, omit the commit on reports and waits, and record the gate as `not_run` with the reason.
A delivered draft counts as work.
Keep the independent content review.
For mixed work, deliver private material here and use [worker publication](#worker-publication) only for the public changes.

A report or assessment can supersede an in-progress proposal.
After acceptance a participant reads the latest thread basis, proposes the settled Markdown and obtains the required reviews and dispositions.
The scoped publisher uses `publish` with the proposal ID and digest and checks in `workspace show` that the resulting publication is current and the obligation has cleared.

## Worker publication

For repository work, workers may push their own branch and open its PR unless the task forbids it.
Main merges and installs.
Before every push, review the branch name, author identity, outgoing commits, attachments and PR text for private names, addresses, internal paths, quotations and screenshots.
Use a public-safe Git identity.
The [public check](<../crates/ac-cli/src/docs/Document Contract.md#public-repository>) cannot recognize arbitrary quotations or personal names, inspect images, or review PR text.

Install the hooks as described in [development](Development.md#setup).
Even with custom hooks, run `cargo run --quiet --locked -- docs public COMMIT` in this checkout with the full object ID from `git rev-parse HEAD`.
Only on success push that same object with `git push origin COMMIT:refs/heads/BRANCH`.
The hook checks all pushed commit IDs again.
If refused, preserve workspace content privately, start a clean branch from current main and carry over only public edits.
Deleting the draft in a subsequent commit leaves the earlier version in history.
Leave already published history intact and tell main privately about any incident.

Open the PR and wait up to 15 minutes for the Independent review comment naming that exact head.
Resolve each Blocker or give evidence with `External answered:` and record Reviewed head, Blocker count and answers in the report.
State any missing review or task restriction on pushing so main can hold landing.
