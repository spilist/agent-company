A worker session is one agent CLI started by hand for one journal task in a [work slot](<../../slots/Slot Contract.md>), through the overlord daemon, and followed to its report.
The [design](<../../../../../docs/design/Worker Sessions.md>) owns the choice and its later steps, [Worker.lean](../../journal/spec/Worker.lean) holds where a session stands and what a pass does for it, and `ac worker --help` owns the commands.

## What an operator needs

`start` writes its files into `.worker` inside the slot's tree, a folder that ignores itself, so nothing outside the checkout is added to an agent: the prompt, the start record with task, agent, request id and the pane's facts, and the marks `entered`, `agent`, `status` and `exit`.
The worker's credential is `credentials/NAME.key` in the workspace store, because the controller authenticates a session by reading that file; the prompt names that path and no other path in the store, and a worker running as the same user can still read the store.
The prompt gives the worker its name, task, credential path, endpoint and `ac`, and names the `member` skill in `.agents/skills/member`, which owns what a worker does from orientation to its report.
`pass` prints `standing`, a sentence in `says` and the act it took, and fails for a standing a person should look at.
A session that stays `unseen` is at a dialog or has no session yet, and overlord shows neither as a question.
`enter` starts the CLI with only `PATH`, `HOME`, `USER`, `LOGNAME`, `SHELL`, `TERM`, `COLORTERM`, `TERM_PROGRAM`, `LANG`, `LC_*`, `TMUX`, `TMUX_PANE` and the names its adapter lists, `CODEX_HOME` or `CLAUDE_CONFIG_DIR`.
A pane is the recorded one while overlord lists its id with the recorded shell's pid and start time or, until the exit status is written, with the pid in the `agent` mark; overlord lists the agent's own pid and start time while one runs.
The exit mark is written only when overlord accepted the typed exit or the agent had already exited, and a pane is closed only after a second reading still shows it as recorded.
Requests are made with the store's key as commander until the [administration identity](<../../../../../docs/design/Workspace Authority.md>) exists.

## Observed

Codex was started twice on 2026-12-09 against the running overlord, with a scratch store and a throwaway tmux session as `target`; the window joined that tmux session both times.
With the working root at the slot directory and only the worktree's own Git directory and the common `objects`, `refs` and `logs` added, `git switch -c` and `git commit` worked as ordinary commands, and Git printed `Unable to create '.git/packed-refs.lock': Read-only file system` three times without failing.
There was no trust or approval dialog, overlord reported the exact session id of the CLI, a grandchild of the pane's shell, within eight seconds of the start, and the reduced environment needed no addition.
The session took the task, committed, reported after 47 seconds, was typed `/exit`, left status 0 and its last lines on the screen, and three passes closed the pane, revoked the grant and released the slot.
The earlier run, with the common Git directory added whole, failed on `HEAD.lock` in the worktree's own Git directory.
Claude Code's interactive start is unobserved: its one run, with the scratch folder added, stopped at a trust dialog for that folder, and it has not been run without added directories.

## Open

Which tools a Claude Code worker may use without asking is the commander's decision: the start passes the mode that denies what settings do not allow and no allow list, and the legacy ran Claude Code in print mode with all permissions skipped (`bin/tool_policy.py`, `sonnet_command`).
The timer, the offered list, capacity, the check and its occurrence, the transcript import and the retry that looks for the slot's shell pane belong to the design's later steps.
