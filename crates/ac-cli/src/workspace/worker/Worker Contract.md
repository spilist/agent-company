A worker session is one agent CLI started for one journal task in a [work slot](<../../slots/Slot Contract.md>), through the overlord daemon, and followed to its report.
The [design](<../../../../../docs/design/Worker Sessions.md>) ports it from the legacy runtime; this is its step 1, started and followed by hand, and `ac worker --help` owns the commands.

## Rules and proof

[Worker.lean](../../journal/spec/Worker.lean) defines when a session's work is over and what one pass does for it: wait, register, exit, close, release or keep.
Four theorems state exactly when a session is registered, when its exit is marked, when its pane is closed and when its slot is released.
The translated rules are compared with their definitions by the workspace's single rule comparison; calling overlord, reading the slot and matching the pane's facts are handwritten.

## Start, enter and pass

`start` claims a slot labelled with the session name and writes `prompt.txt` and the start record `worker.json` into its scratch folder before it asks overlord for a window: host, task, agent, request id and tree, and never a credential or a key path.
It records the returned pane with the pid, start time and directory overlord lists for it, and types the enter line, with the request id as its dedup id, only when that pane is listed as a shell in the slot's tree.
`enter` refuses unless `$TMUX_PANE` is the recorded pane, creates the `entered` mark exclusively with its own pid, runs the adapter's interactive command as its child in the tree, writes the child's pid as the `agent` mark and its exit status as `status`.
The adapter contract gained one method, `interactive`, which answers the argv for the writable directories and the prompt file, and the exit text.
A session is registered, given its credential and granted `work` on its task alone only when overlord shows an agent with an exact session id on its pane; `start` waits ninety seconds for that and `pass` does it later.
`pass` writes the `exit` mark and then types the exit text, guarded by the registered session id, once the session's report is recorded or its turn ended with nothing taken.
The pass after that closes the pane, and the next one revokes the grant, removes the credential and releases the slot unless it holds uncommitted work.
A pane counts as the recorded one while overlord lists its id with the recorded shell's pid and start time, or with the pid in the `agent` mark, and a line is typed or the pane closed only while its directory is the recorded one too.
A failed start, a pane that is gone without an exit mark and an agent that exited without a report keep their slot.

## Observed

One session per compiled-in agent was started on 2026-12-09 against the running overlord with a scratch store, a throwaway tmux session as `target` and a slot whose path neither CLI had seen.
The window joined the tmux session of `target` in both runs.
Overlord lists the agent process's pid and start time for a pane while an agent runs in it and the shell's again after it exits, which is why `enter` records the child's pid.
Codex started with no dialog, and overlord reported its exact session id although it is a grandchild of the pane's shell; its first turn began four seconds after the start.
Its sandbox left the worktree's own Git directory read-only, so `git switch` and `git commit` failed on `HEAD.lock`, and it committed through `git commit-tree` and `git update-ref` and left its file untracked in the slot.
It took the task, reported, was typed `/exit` and left status 0 with its last lines on the screen; the pane closed and, after the untracked file was removed by hand, the slot was released with the grant revoked.
Claude Code stopped at a dialog that asks whether to trust the added scratch folder, which it reads as part of a repository at the home directory, with "No, exit" selected; overlord listed it as running with no question and no session id, and the run was ended there.

## Not built

The timer, the offered list, capacity, the check and its occurrence, the transcript import, the retry that looks for the slot's shell pane, and the choice of an agent belong to steps 2 and 3.
An administration request does not name its acting session, because the [authority design](<../../../../../docs/design/Workspace Authority.md>) that adds the name is not built; the requests are made with the store's key.
