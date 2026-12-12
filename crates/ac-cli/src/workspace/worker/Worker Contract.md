A worker session is one agent CLI started for one journal task in a [work slot](<../../slots/Slot Contract.md>), through the overlord daemon, and followed to its report.

The [design](<../../../../../docs/design/Worker Sessions.md>) owns the choice and its later steps, [Worker.lean](../../journal/spec/Worker.lean) holds where a session stands and what a pass does for it, and `ac worker --help` owns the commands.

## What an operator needs

`start` claims its slot in the checkout of the repository its task belongs to, the task's own `repository`, else its goal's, else `ac`, as the starting machine's `~/.config/agent-company/repositories.json` maps it, so the directory it runs in does not matter; a machine that does not map the repository refuses before it claims anything and names the file.
With AGENT omitted, the seat loop, resume and hand starts use [automatic rotation](#automatic-rotation).
Naming AGENT explicitly bypasses rotation and its quota checks.
A slot is a worktree of that checkout detached at `HEAD`, so the checkout's own files and branches are not changed and only Git's record of its worktrees grows.
`start` writes its files into `.worker` inside the slot's tree, a folder that ignores itself, so nothing outside the checkout is added to an agent: the prompt, the start record with task, agent, request id and the pane's facts, and the marks `entered`, `agent`, `status` and `exit`.
The worker's credential is `credentials/NAME.key` in the workspace store, because the controller authenticates a session by reading that file; the prompt names that path and no other path in the store, and a worker running as the same user can still read the store.
The prompt gives the worker its name, task, credential path, endpoint and `ac`, and names the `member` skill in `.agents/skills/member`, which owns what a worker does from orientation to its report.
`pass` prints `standing`, a sentence in `says` and the act it took, and fails for a standing a person should look at.
For up to eight seconds after launch, `start` checks the recorded live agent pane for a recognized Codex or Claude folder trust dialog; `pass` checks again while the session is unregistered. On detection, it uses the starter’s manage authority to record one commander question on the task, shown in Decisions. A failed publication appears in `trust_notice` and can be retried with `pass`. A slow launch or an unrecognized dialog remains `unseen`; absence of a session alone does not establish why it stopped.
`enter` starts the CLI with only `PATH`, `HOME`, `USER`, `LOGNAME`, `SHELL`, `TERM`, `COLORTERM`, `TERM_PROGRAM`, `LANG`, `LC_*`, `TMUX`, `TMUX_PANE` and the names its adapter lists, `CODEX_HOME` or `CLAUDE_CONFIG_DIR`.
A pane is the recorded one while overlord lists its id with the recorded shell's pid and start time or, until the exit status is written, with the pid in the `agent` mark; overlord lists the agent's own pid and start time while one runs.
The exit mark is written only when overlord accepted the typed exit or the agent had already exited, and a pane is closed only after a second reading still shows it as recorded.

## Automatic rotation

Install and sign in to the CLIs the machine should use, put them on the workspace service's PATH and make sure Overlord can observe their sessions.
On a new machine ac needs no per-CLI configuration.
Use the company settings seat switch to turn on pickup and its **Skip CLIs** field to exclude names.
The skip list applies to every unnamed selection.
Codex and Claude may still require [slot trust](../../../../../docs/Install.md).
The [Muse](#muse-observation-installation) and [OpenCode](#opencode-observation-installation) observers are separate Overlord extensions.
They require Linux, and a missing, disabled or incomplete observer excludes its worker.

| Worker | Login and usage required for rotation |
|---|---|
| codex | Codex account ID under CODEX_HOME or the default profile, matching Overlord's codex account |
| claude | Claude account UUID under CLAUDE_CONFIG_DIR or the default profile, matching Overlord's claude account |
| muse | Default local profile and both allowance windows from `muse usage --json` |
| opencode | OpenCode Go login matching the go account in Overlord, with [Go model](https://opencode.ai/docs/console/go/) `opencode-go/kimi-k3` passed on automatic starts |
| agy | Active Google account in `~/.gemini/google_accounts.json` matching Overlord's google account |

When Pi and OpenCode use separate Go logins, install an Overlord daemon with [multi-account collection](https://github.com/corca-ai/overlord/pull/35).
Updating ac alone leaves the running daemon unchanged.
The collector queries each distinct nonblank key once per refresh, with concurrent requests for distinct profiles.
Each response belongs to its own account, including failures.
An older daemon can report only Pi, leaving OpenCode ineligible.
The existing Overlord cache limit is 32 accounts including extensions.

A local SQLite cursor serializes selections by CLI name in registry order, starting after the last choice and wrapping once.
An existing `~/.config/agent-company/worker-agents.json` or explicit `AC_WORKER_AGENTS` path instead sets the order and limits the choice to matching enabled entries, for example `[{"agent":"codex","account":"codex:ACCOUNT_ID","enabled":true}]`.
For feed-backed workers use the exact quota ID from Overlord.
Use discovery for Muse because its local profile fingerprint differs from Overlord's shared `muse:local` label.
The optional file saves previous enablement by path, CLI and account for skip restoration.
Removing the file during discovery discards that saved state.
An old saved value with no account does not authorize enabling a worker after upgrade.
If an old skip left a wanted entry disabled, re-enable it in the file or return to discovery.
A missing explicit file or invalid configuration stops automatic starts.
Remove the optional file and override to return to discovery.

Each choice checks local executables and login files and reads the local Overlord capabilities and quota cache before taking the cursor lock.
The worker uses the starter's executable, PATH, HOME and relevant provider directory.
It rechecks the login before spawning and records a refusal in `status` if it changed.
Only a unique, matching observation with positive remaining usage in every window qualifies.
Missing, failed, malformed or expired observations, timestamps over twenty minutes old or more than two minutes ahead, and a missing quota feed exclude affected accounts.
An expired reset time needs a new observation.
When none qualifies, no slot is claimed and the seat loop retries with its existing backoff.

On the enabled loop the seat timer also touches Overlord every five minutes while idle.
Its demand-driven collector normally refreshes every ten minutes and checks earlier near a reset.
Muse has no account identifier in its usage response, so ac probes under the worker HOME and PATH, checks the profile fingerprint around the probe and ignores shared `muse:local` readings.
The controller retains one Muse sample or failure for five minutes, invalidated by a different profile fingerprint.
The probe has a five-second timeout and a 64 KiB output limit.
A separate hand-start process does its own check.
An outage of the quota feed still permits independently observed Muse when the observer is available.

The [worker registry](../../../../ac-agents/src/worker.rs) owns the name, observation kind, profile and JSON pointer, quota provider, arguments and exit input.
Add a row for another CLI whose login file and quota follow these conventions.
A new usage protocol or session observer requires its own adapter.
Worker launch support alone does not implement transcript import or folder trust editing.

## Whose authority

`start` and `pass` take KEY, the credential file of the session that starts the worker, as an argument, the form `ac workspace apply` already has; nothing is stored or inherited, and both read the workspace with it.
`pass` registers the worker, grants it `work` on the one task and later revokes that grant with `STORE/administration.key`. Before closing the pane or releasing the slot, it returns conversations still assigned to the worker to the current main, using the starter’s manage authority and a generation check; the return changes no task revision or report. A changed route or a failed return leaves the slot held for another pass.
Those requests are stored under the actor `administration` and carry `acting`, the session named by KEY's own prefix, which the grant and each receipt record.
Each of those requests also carries KEY's credential, and the server refuses a request by the administration key that names no session, names one whose own credential does not accompany it, or names a reserved name; so `acting` is proved as far as holding that session's credential file proves it.
The [administration identity](<../../../../../docs/design/Workspace Authority.md>) passes no assignment, so `pass` assigns the task's conversation with KEY itself, under the starter's name and by its own `manage` on the task.
The order is register, grant, assign, then the credential file, so a worker that finds its credential can take its task at once.
A starter without `manage` leaves the worker registered and granted with no credential: each `pass` fails with the refusal, and the worker stops after its two-minute wait.
The same starter must repeat that `pass`, because the stored register and grant requests name it.

## What a start refuses

- A KEY that is the commander's or the administration's, before a slot is claimed; whether KEY's session has `manage` on the task is not checked until `pass` assigns.
- A NAME that is already registered, before a slot is claimed; a name is used once.
- A task that another session has taken and is working, in `start` and again in the `pass` that registers; nothing is assigned away from that session.
  After the refusal in `pass` nothing is registered and the slot stays held: the worker stops after its two-minute wait, each later `pass` then answers that the agent exited before it was registered, and the person who started it closes the window and runs `ac slot release` with the slot's token, after which NAME can be started again.
- An AGENT it does not know, before a slot is claimed.
- A window overlord refuses with 409, or an overlord that is not listening: nothing was created, and the slot is released.

Any other failure of the create, a timeout, another status or an answer without a pane, may have made the window.
`start` then sends the same create once more with the recorded `request_id`, which overlord answers with the first pane.
If that fails too, `start` says the creation is uncertain and keeps the slot and its record, and `pass` answers that the pane is gone with status 2.
A person then looks in overlord for a window whose directory is the slot `ac slot list` shows for NAME, closes it if it exists, and runs `ac slot release` with that slot's token; NAME was never registered, so it can be started again.

## Limits

- Two starts with one NAME at the same moment both pass the name check, which is a read by the client, and both claim a slot and ask for a window; `pass` and `enter` find only the first slot, so the second slot and its window are released by hand as above.
- `administration.key` and `commander.key` lie in the same store folder, mode 600, owned by the user every agent runs as, so an agent that is not sandboxed can read both; the keys separate names in the record, not holders. The slot tree is the same user's too, so the worker can write it; `ac slot release` sends nothing over the network and trusts nothing in the tree or in the slot record, while `pass` clears ended workers' board rows with its own address and key passed as its own arguments. A `pass` sweep reads its own board list once, keeps only rows whose `session` is its own starter, names the worker by the three subjects `Worker NAME ownerless change`, `Worker NAME exit blocked` and `Worker NAME live agent in slot`, and retracts a row only when its summary ends with the ` claim:{inventory}:{slot}.{generation}` stamp of an ended claim in this same inventory, re-reading the inventory right before each retract so a claim that landed in between is kept; two inventories on one board therefore keep each other's live rows even when the names and slot numbers match. The clearing is best-effort within one eight-second budget, so a claim that lands between the re-read and the retract can still lose its fresh row to the retract, which the next pass is expected to re-show; a late whole-set observe that brings one back is cleared by the next sweep. Rows without a stamp are never retracted. The resume timer runs the same sweep once per tick even when no holder remains, so a hand-released last worker still disappears without an explicit `pass`. A missing or unreadable `state.json` is not treated as an empty inventory; the sweep does nothing and `never_took` reports nothing rather than every confirmed start.
- That 409 means nothing was created is an assumption about overlord that no shared contract states; overlord also answers 409 when tmux returned an invalid pane, after which a window may exist.
- A store made by an older server gets `administration.key` when the server next starts; until then `pass` fails on the missing file.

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
The launchers use `claude --dangerously-skip-permissions`, `codex --dangerously-bypass-approvals-and-sandbox`, `muse --yolo --workspace TREE`, `opencode --auto --prompt` or [`agy --dangerously-skip-permissions -i`](https://antigravity.google/docs/learn/permissions-and-unattended-runs/).
These workers have the access of the local user.
To exit, ac sends `/exit` for Muse, Codex and Claude, `exit` for OpenCode and [Ctrl+D](https://antigravity.google/docs/cheatsheet/) for agy, with a matching idle session required.
The agy and OpenCode launch arguments have only been exercised with stand-in executables here.
What remains is the allowlisted environment above, the grant of `work` on the one task, and the member skill's rule to stop and raise an act that cannot be undone, which is an instruction to the worker and not an enforced bound.

## Decided (seat loop)

A timer is the controller's `every` clock, not an OS timer: the workspace server ticks `resume`, `landing` and `seat` in the same process, so no second service or environment can drift. `seat::tick` starts at most one interactive worker when this machine has a free slot and takeable work (`seatCandidate`), and nothing when the loop is off or more than two reports await assessment. In-flight workers keep passing through `resume` while the loop is off; seat off never closes a session main started. The loop needs both `AC_SEAT_KEY` and the resume key: a started worker whose resume key is absent would hold its slot forever, so the seat tick checks the resume key before starting and fails with the fix named. After a main rotation each tick follows the store's own copy of the current main key instead of erroring every tick. Hand starts and resume restarts do not write the seat ledger; only seat starts do, so a hand start never opens the ledger and a resume sortie is counted through sorties. The commander switch is the `seat_loop` command (`enabled`, full `skip` list, `reason`), shown on the company index with the last tick reason, and `worker-agents.json` mirroring only writes entries whose skip state changed, restoring only entries the loop itself disabled, by temp file plus rename. Wasted sessions are `wasted` in the company stats: a sortie with no report plus a ledger start that never took. A failure that never held a slot is refunded with backoff; a failure that held a slot keeps its reservation, so two failed starts sunset one basis instead of retrying forever.

## Open

The offered list, capacity, the check and its occurrence, the transcript import and the retry that looks for the slot's shell pane belong to the design's later steps.

## Muse observation installation

After reviewing the extension and adapter, install the repository's `extensions/muse` with `overlord ext add /path/to/agent-company/extensions/muse`, run `overlord ext check muse`, and enable it with `overlord ext enable muse`. Reload the daemon's extensions through `POST /api/ext/reload` or restart that daemon, then verify that `/api/capabilities` lists the enabled `muse` agent with no missing requirements. `ac worker start` refuses Muse before claiming a slot when that capability is absent. The extension needs Linux `/proc`, Python 3 and tmux, and observes Muse Code 1.4.28's local session registry and log. Recheck these assumptions after a Muse upgrade. Installation affects the selected overlord configuration; test with a separate `OVERLORD_CONFIG_DIR`, `OVERLORD_SOCK` and tmux server first. `make upgrade` syncs the two muse files from the installed revision onto machines that registered muse, and says when `extension.json` changed; the manifest change still needs the manual reload above, while `observe.py` reaches the daemon on its next poll.

## OpenCode observation installation

After reviewing the extension and adapter, install the repository's `extensions/opencode` with `overlord ext add /path/to/agent-company/extensions/opencode`, run `overlord ext check opencode`, and enable it with `overlord ext enable opencode`. Reload the daemon's extensions through `POST /api/ext/reload` or restart that daemon, then verify that `/api/capabilities` lists the enabled `opencode` agent with no missing requirements. `ac worker start` refuses OpenCode before claiming a slot when that capability is absent. The extension needs Linux `/proc`, Python 3, tmux and Python's `sqlite3`, and observes OpenCode 2.x's session database. Installation affects the selected overlord configuration; test with a separate `OVERLORD_CONFIG_DIR`, `OVERLORD_SOCK` and tmux server first. What it reads: the session database path resolves as `$OPENCODE_DB` else `$XDG_DATA_HOME/opencode/opencode.db`, else the first `opencode-*.db` in that folder; the session row is the top-level unarchived row whose `directory` is the pane's working directory, and it is exact only when an OpenCode process runs in the pane tree and exactly one row claims that directory. On the 2.x `session_v2` table, busy and idle come from `time_busy` and `time_idle` with OpenCode's own rule (a session runs while `time_busy` is after `time_idle`), idle also reports `task.finished_at`, and `pending_questions` is always 0. On the 1.x `session` table, which carries no busy or idle columns, the extension reports nothing, so such a session never registers.
What is not verified on any real OpenCode binary here, and what main must confirm on mc after the extension is connected: the process name the pane tree shows (`opencode` on `/proc`, or a runtime name); the channel database filename and whether the database and the pane directory match string for string; that `--auto` starts the TUI with no permission question and that no folder trust dialog appears (the pass reports an undetected dialog as `Unseen` forever, since no trust signal is wired); that the exit text `exit` leaves the TUI; and that the reported session id is the one `opencode export` names for the same slot. Only the Go login above is covered by rotation. Other OpenCode providers require a named start. No OpenCode exists on this machine, so the process test uses a fake `opencode` in the same argv shape and the unit tests build fake `session_v2`, `session` and missing databases; the real binary check above remains main's.

## Machine evidence

Open **Settings → Seat loop → Machines and CLIs**, or read `.seat.machines` in `ac workspace show`.
The controller samples its own CLI environment and the Overlord peer roster at startup and every five minutes when `AC_OVERLORD` is set.
It replaces `STORE/worker-local.json` atomically on success.
A failed roster read leaves the previous check time intact.
Missing or stale readings leave recognition unknown.
No verified report means the available evidence cannot establish delivery.
The page refreshes when the source data change or when a check or quota window expires, even without journal traffic.

Recognition requires an executable and a verifiable profile in the survey environment.
Fit requires recognition, an enabled matching configuration, an observer, a current positive quota and no skip.
The check and the quota sample each expire after twenty minutes, with at most two minutes of future clock skew.
A reset ends the quota sample earlier.
The board never invokes a coding CLI to obtain a quota.
Muse needs the running controller's cached usage sample, so a separate survey process reports its quota as unknown.
Fit describes rotation prerequisites at check time.
A free slot, an enabled controller and actual work still have to be observed separately.

### Peer readings

The operator runs `ac worker survey` on each peer under the worker's own environment and local `AC_OVERLORD`.
It returns a host name, source time in epoch milliseconds and CLI facts without paths, profile contents or account identifiers.
Keep these readings private.
The controller reads `STORE/worker-peers.json`, an object keyed by the exact peer names in the controller's Overlord roster.
Both the key and each survey's host must match.
An operator can schedule the following refresh every five minutes using the existing SSH routes with each worker's PATH and daemon address set on the peer.
Set `PEER` to the roster name and `REMOTE` to its SSH destination.
Serialize updates on the controller.

```sh
set -eu
umask 077
file="$STORE/worker-peers.json"
previous="$file"
if ! test -e "$file"; then previous=/dev/null; fi
next=$(mktemp "$STORE/worker-peers.XXXXXX")
reading=$(ssh -o BatchMode=yes "$REMOTE" 'ac worker survey')
jq -se --arg name "$PEER" --argjson survey "$reading" '
  if $survey.host == $name then (.[0] // {}) + {($name): $survey}
  else error("Unexpected peer") end' "$previous" > "$next"
mv "$next" "$file"
```

The controller never uses a survey to authorize a start.
Automatic pickup is off on remote rows because the current loop owns only local launches.
See [remote registration](../../../../../docs/Install.md#start-the-session-and-register-it) for manual work.
A separate loop on another store would have independent reservations and could exceed a shared seat limit.

### Work attribution

At registration, `pass` reads the host directly from the same Overlord that observed the session and records that host, CLI, session and task in the `worker_runs` table of `worker-rotation.sqlite`.
An observation failure is logged and does not stop an authorized worker.
The operator can mark a test or identify a manually registered or historical session in `STORE/worker-runs.json`.
Replace the complete array atomically and keep each input file below one MiB.
For example, a test and a subsequent real task can share one session.

```json
[
  {"host":"laptop","agent":"codex","session":"worker-a","task":"trial","test":true},
  {"host":"laptop","agent":"codex","session":"worker-a","task":"review","test":false}
]
```

Only the operator supplies manual host and test attribution.
Conflicting locations for one session suppress its evidence, and any test mark for a session and task wins.
An unreadable annotation file suppresses the history.
The registered engine, task, sortie owner, report actor, sortie ID and basis must agree.
Only a delivered report counts.
Tests display separately and never replace the latest real report.
A wait, an uncertain report, a new assignee or an open pane cannot supply a delivery.
The report link opens the task conversation.
A report does not establish acceptance or slot release.

Only a confirmed local seat start for the same session and task can establish automatic use.
Off takes precedence when the loop is disabled or a CLI is excluded.
An enabled loop needs a successful authenticated tick in this serving process for the current settings version within the last thirty seconds.
After a restart, failed preflight or stalled tick, pickup stays unobserved until the next successful check.
In use means currently fit with a real automatic delivery in the retained history.
Test only means only test deliveries have been observed automatically.
Other enabled combinations are unobserved.
Removing peer readings and annotations drops that evidence on the next page refresh.
Local registration history stays with the store.
The state tag counts immutable registrations and confirmed starts.
Only requested starts can be removed.
Changing a retained row or pruning either ledger would require a new invalidation rule.
Manual annotations remain editable and the tag covers their contents.
The [verification record](<../../../../../docs/design/reviews/Machine Evidence.md>) describes the checks and remaining operational limits.
