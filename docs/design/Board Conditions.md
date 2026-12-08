Standing conditions appear on the board as current levels and start no turn.
The [workspace contract](<../../crates/ac-cli/src/workspace/Workspace Contract.md#standing-conditions>) owns the implemented rule; this page records the basis, the choice and what it leaves open.

## Basis

The legacy watch loop printed a line for each change it noticed and a gate started a turn on main for most of them.
In the seven days before 2026-12-08 it passed 2,570 lines to main, of which 207 were the commander's comments.
About 700 of the rest reported a condition that holds for a while: a pull request waiting on main, a red main branch, a stalled deployment, a stale runner, a failed unit, a refused publication or synchronization.
Each of those has a current level that can be read without side effects from a state file, `systemctl` or `git`; the loop turned the level into edges and kept a file per kind to remember what it had already said.
The legacy page drew one of them, the stalled deployment, as a level, and showed the others only as counts of past wakes.

The commander's problem was that main was busy with these when comments arrived, and the direction on 2026-12-08 was that main's first duty is conversation with the commander.
A condition is not a message: nobody has to answer it, it can be read again at any time, and repeating it adds nothing.

## Choice

- A registered identity reports its whole set of readings with `observe`; each reading is a subject, a level of ok, attention or unknown, and one summary line.
- The controller keeps one row per source and subject, with the time the level last changed and the time of the last report.
- A report replaces the source's set, so a subject it no longer names disappears.
- The source declares how long its report is valid; after that every reading it holds is shown as unknown, whatever it last said.
- Readings appear in the snapshot that the page and `ac workspace show` both read, above the boards on the page.
- A reading writes to no conversation, changes no coverage, grants no authority and is never delivered.
- `ac workspace watch` is the reporter: it runs commands named in a host file and maps exit status 0, 1 and anything else to ok, attention and unknown.

A person and an agent read the same rows.
A reading is not [evidence](<../Company Vocabulary.yaml>): evidence is a retained observation of one revision that supports a claim, while a reading is the present state of a subject and is replaced by the next report.
What is specific to a product or a host, such as which repository's main branch or which deployment, lives in the checks file and not in this repository.

## Alternatives

Posting each change as a comment in a conversation was built first, for failed units, and removed: it starts a turn for something nobody has to answer, and a level then has to be reconstructed from messages.
A hold on that conversation batches the turns and still delivers a history where a present state is wanted.

Reading the legacy state files from the controller would bind the controller to one product's paths and formats.
A check command keeps that knowledge in host configuration and lets any source report, including one on another host.

Keeping levels only in the watching process, as the legacy loop did, hides them from the page and from other agents and loses them on restart.

A reading for each subject in its own request would need a request per subject per heartbeat; one set per source keeps one receipt per report and makes disappearance explicit.

## Not covered

- Nothing notifies anyone, so a row that needs attention waits until a person or an agent looks.
- Nothing acts on a reading. An event with no owner is to get one noninteractive run that fixes it, hands it to an owner or raises it to main; that run would start from a change to attention here and is the next design.
- A reading has no owner or link to a conversation yet, so the board cannot say who is dealing with it.
- Level history is kept only as the current row and the request receipts; no view shows how long something was red last week.
- The checks for this host are host configuration; a tracked, installable manifest for them is part of the unfinished installation work.
- Every report is kept as a request; a reporter whose summaries change every minute adds about 1,440 rows a day, and nothing prunes them.
- No legacy line is stopped by this change, so the legacy loop still wakes main for the same conditions.
