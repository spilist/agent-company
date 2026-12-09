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
Requests for worker administration use the store's controller key.

## Observed

Codex was started twice on 2026-12-09 against the running overlord, with a scratch store and a throwaway tmux session as `target`; the window joined that tmux session both times.
That start was sandboxed to the slot directory and the Git directories a commit needs, which the start no longer is.
With the working root at the slot directory there was no trust or approval dialog, overlord reported the exact session id of the CLI, a grandchild of the pane's shell, within eight seconds of the start, and the reduced environment needed no addition.
The session took the task, committed, reported after 47 seconds, was typed `/exit`, left status 0 and its last lines on the screen, and three passes closed the pane, revoked the grant and released the slot.
The no-ask argv of each CLI was run once on 2026-12-10 in a throwaway tmux session with the reduced environment, Claude Code 2.1.340 and Codex 0.174.0, each in a plain folder under `/tmp`, which both CLIs already trust.
Each started without a dialog, read its prompt file, ran `date > made.txt` without asking, and left status 0 after `/exit`.
In a newly initialised Git repository under the same `/tmp` each stopped at its folder trust dialog instead, Claude Code's with `No, exit` selected, so the no-ask mode does not answer the trust question and a repository root is trusted on its own account.
Neither CLI has been started in a slot's tree with this argv, so whether a slot's worktree inherits the trust of its repository is unobserved; Codex keeps starting in the slot directory, where no dialog appeared.
Claude Code shows a confirmation for its no-ask mode unless the user's settings hold `skipDangerousModePermissionPrompt`, which this host's do; ac sets nothing there.

## Decided

A worker's CLI is always started in its no-ask mode, and what cannot be undone is raised as the commander's decision; in a product only the commander uses, such as ac developed with ac, anything else goes (workspace comment `fb12748a-e941-4059-9ee3-2649983791fd`).
So the start passes `claude --dangerously-skip-permissions` or `codex --dangerously-bypass-approvals-and-sandbox`, and the guard that went away is the Codex sandbox: a Codex worker could write only inside its slot directory and the Git directories a commit needs, and now can write wherever the user can; Claude Code no longer denies what settings do not allow.
What remains is the allowlisted environment above, the grant of `work` on the one task, and the member skill's rule to stop and raise an act that cannot be undone, which is an instruction to the worker and not an enforced bound.

## Open

The timer, the offered list, capacity, the check and its occurrence, the transcript import and the retry that looks for the slot's shell pane belong to the design's later steps.

A worker name is single-use: start refuses a name already registered, before claiming a slot. A confirmed window creation refusal releases its claim. If the creation response is uncertain, the claim and request record remain for investigation; pass cannot yet reconcile that case. Once a pass identifies the session, it registers and grants the worker, assigns the task conversation, and only then creates the credential, so the worker can take its task immediately. The member waits at most two minutes for the credential. Worker administration uses the separate controller key and records controller as grant issuer; the commander alone retains commission authority.
