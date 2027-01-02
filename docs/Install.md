Set up a machine to run ac workers, without changing ac itself.

| You have | Follow |
|---|---|
| No workspace yet | [Both machines](#prepare-the-machine), then [the first machine](#first-machine) |
| A running workspace and a new machine | [Both machines](#prepare-the-machine), then [another machine](#another-machine) |
| A plan to change ac | [Development](Development.md#setup) |

The [operations guide](../web/Workspace.md) owns running the workspace as a service, Tailscale access, upgrades and rollback.
[Remote MCP](<Remote MCP.md>) owns opening one conversation to a hosted client.

## Names used below

| Name | Meaning |
|---|---|
| `MAIN` | The machine that runs the workspace. |
| `NEW` | The machine being connected; run its commands on it, over `ssh` from `MAIN` when you are the agent on `MAIN`. |
| `TAILNET` | The `MagicDNSSuffix` that `tailscale status --json` prints. |
| `STORE` | The workspace's data folder, outside every repository, such as `~/.local/share/agent-company`. |
| `ENDPOINT` | `http://127.0.0.1:4817/agent-company` on `MAIN`; `https://MAIN.TAILNET/agent-company` from `NEW`. |
| `BOARD_ENDPOINT` | `https://MAIN.TAILNET/agent-company`, the canonical commander-facing board address used by `terminal-check` and `terminal-smoke`, including when run on `MAIN`. |
| `MAIN_KEY` | The credential file of main's session, `STORE/credentials/` and its name with `.key`. |
| `TARGET` | A live tmux pane ID, such as `%0`. |
| `SESSION` | A new session name for the coding CLI on `NEW`. |

## What only a person can do

When an agent reaches one of these points, it writes the exact command on the task's conversation, sends `wait`, and resumes when the commander says it is done.
For workspace registration, ask main to act under its authority and continue independent work before waiting.
Never copy a token, key or login from `MAIN` to `NEW`.
The only exception is a started worker's own new key, which [peer starts](#let-the-machine-start-workers) or the [manual start](#start-the-session-and-register-it) sends.

| Point | What the commander does |
|---|---|
| `NEW` is not on the tailnet | Run `sudo tailscale up` and approve the machine. |
| The private repositories cannot be read | Run `gh auth login`, then `gh auth setup-git`. |
| The coding CLI is not logged in | Run the CLI and log in. |
| A CLI asks whether to trust a folder without recorded consent, or an answer must change | Decide whether to grant consent using the [folder trust](#folder-trust) command, or answer the CLI by hand. |
| Claude Code shows its first-run dialogs | Run it once and [answer them](#folder-trust). |
| Tailscale refuses `tailscale serve` | Run `sudo tailscale serve --bg --https=7377 http://127.0.0.1:7378`. To let this account serve from now on instead, run `sudo tailscale set --operator=$USER`. |
| A Mac has no desktop session | Sign in to the desktop as the worker and stay signed in. |

## Prepare the machine

A worker's CLI runs as you, without permission prompts or a sandbox.
Use an account whose files and logins a mistaken agent may reach.
On a Mac use a machine with no other users' accounts: Overlord cannot refuse them there (`vendor/overlord/SECURITY.md`, "Limits of the peer check and login allowlist"), and whoever reaches its port can type into your agents.

Install what is missing and leave existing tools alone:

- Git with `user.name` and `user.email`, authenticated gh, jq and tmux 3.2 or newer.
- [rustup](https://rustup.rs) and a C compiler.
- Node.js at the version in `.node-version`, and [pnpm](https://pnpm.io/installation) on the same `PATH`.
- A coding CLI, logged in.
- About 6 GB of free disk for the builds.

### Build ac

An existing clone folder or `~/.cargo/bin/ac` belongs to somebody; ask its owner before replacing it.

```sh
git clone https://github.com/spilist/agent-company.git ~/codes/agent-company
cd ~/codes/agent-company
cargo install --locked --path crates/ac-cli
export PATH="$HOME/.cargo/bin:$PATH"
ac --help
```

`~/.cargo/bin` must be on `PATH` in the tmux window that starts the CLI.
For a new Mac worker, run that `export` line before building and in the worker shell, because macOS ships a different `/usr/sbin/ac`.
Keep the clone as well.
`cargo xtask install` is for ac developers and refuses without their approved tools.

### Overlord

Overlord finds and types into the coding CLIs in tmux.
It sees only the default tmux server.
It runs once per machine and listens on `127.0.0.1:7378`.

Before installing, look for an existing `~/.local/bin/overlord`, service, drop-in or `7377` mapping in `tailscale serve status`.
Use the installer only for a new service. For an existing service preserve its configuration and follow the [handoff procedure](<design/reviews/Native Worker Observations.md#installed-source-and-upgrade>).
Do not overwrite an existing resource or serve mapping; ask its owner how to proceed if it conflicts.

Without Tailscale, build it and leave it running in its own terminal:

```sh
cargo xtask install-overlord
~/.local/bin/overlord daemon --listen 127.0.0.1:7378
```

With Tailscale, install the user service.
Check the tailnet first:

```sh
tailscale status --json | jq '{MagicDNSSuffix, Self: {HostName: .Self.HostName, DNSName: .Self.DNSName}, Peers: [.Peer[] | {HostName, DNSName, Online}]}'
```

- Tailscale must show `NEW` and `MAIN` and a MagicDNS suffix; HTTPS certificates must be enabled for the tailnet. `NEW` and `MAIN` are the first label of `Self.DNSName`, which Overlord uses as its name; `Self.HostName` can differ. Use the DNS label for `--machine` and the terminal roster.

1. On a Mac, run `launchctl print "gui/$(id -u)" >/dev/null` as the worker. If it fails, stop: the service needs that account's desktop session, which SSH does not provide. Repeat the check from the worker shell.
2. Use a shell whose `PATH` finds the coding CLIs and their runtimes, such as `codex` and `node`. The service keeps its absolute directories across restarts, so the directories must be trusted.
3. Write the one canonical terminal contract, then run the [installer](../vendor/overlord/scripts/install.sh). `OVERLORD_HOSTS` in `hosts.env` lists the MagicDNS short names of every peer, including this machine; the installer and `ac workspace terminal-check` use that same list. `OVERLORD_BOARD_OVERLORD_ORIGIN` carries the board Overlord page's browser origin so every peer accepts its CORS. `COMMANDER_LOGIN` is the commander's Tailscale login, the one `tailscale status` prints beside `NEW`.

   ```sh
   ac workspace init "$HOME/.config/agent-company/workspace.env" \
     --machine NEW --tailnet TAILNET --login COMMANDER_LOGIN --main MAIN \
     --store "$HOME/.local/share/agent-company" \
     --assets "$HOME/.local/share/agent-company/runtime/current" \
     --bind 127.0.0.1:4817 --overlord http://127.0.0.1:7378 \
     --terminal-hosts "NEW MAIN" \
     --overlord-config "$HOME/.config/overlord/hosts.env"
   cargo xtask overlord-build
   OVERLORD_SKIP_BUILD=1 OVERLORD_ALLOWED_LOGINS=COMMANDER_LOGIN \
     vendor/overlord/scripts/install.sh --no-statusline
   ```

   For a custom Overlord port or a board Overlord page other than
   `https://MAIN.TAILNET:7377`, add `--overlord-port PORT` or
   `--board-overlord-page ORIGIN` to the same `init` invocation. Replacing a
   different existing `OVERLORD_HOSTS` requires the explicit
   `--replace-terminal-hosts`; there is no tailnet discovery or fallback.
   If Tailscale refuses to serve, the installer stops there. After the commander's one-time command, finish with `~/.local/bin/overlord install-pi-link`. After the lasting permission, run the installer again.

4. Check the service. On Linux it must be active and `Linger` must be `yes`; otherwise run `loginctl enable-linger`.

   ```sh
   systemctl --user is-active dev.overlord.daemon
   loginctl show-user "$USER" -p Linger
   ```

   On macOS, run `launchctl print "gui/$(id -u)/dev.overlord.daemon"` instead. On both, check the peers:

   ```sh
   curl -s -H 'X-Overlord: ac' http://127.0.0.1:7378/api/peers
   ```

   Use the actual service label throughout if the installation overrides the default.

5. For a terminal-enabled install, finish preparing the machine, then [make the Overlords peers](#make-the-overlords-peers) and [verify the terminal route](#verify-the-terminal-route).
   Both checks require the running board and the complete roster on every peer, including `MAIN`.

   A loopback-only install uses `ac workspace init --no-terminals` and skips the terminal checks.
   If that machine still runs an Overlord service, give the same init invocation `--overlord-config "$HOME/.config/overlord/hosts.env"` to write the local board and host for the daemon.
   Converting a remote roster to loopback-only also requires `--replace-terminal-hosts`.
   To re-enable terminals, use `--terminal-hosts ... --overlord-config ... --replace-terminal-hosts` to clear `AC_NO_TERMINALS` and replace the loopback-only roster.

6. [Check its search path and a quota refresh](<design/reviews/Native Worker Observations.md#service-path-and-usage>) before enabling automatic starts, and repeat this when a CLI or its runtime moves.

If a shell lacks `XDG_RUNTIME_DIR`, export `/run/user/$(id -u)` before using `systemctl --user`.
The first HTTPS request can wait a minute for its certificate.

### Folder trust

Codex and Claude Code ask before working in a new folder, and a worker stopped at that question never starts.
Only the commander gives, changes or withdraws this consent, once for all present and future slots.
Stop the coding CLIs first, because one writing its configuration at the same time can undo the change.
Then the commander runs:

```sh
ac slot trust setup
```

Anyone may read the answers with `ac slot trust status`.

- Use the same account, `HOME`, CLI configuration and `AC_SLOTS` as the workers.
- The commander changes an answer with `ac slot trust grant CLI` or `ac slot trust revoke CLI`, again with the CLIs stopped.
- Revocation removes only entries ac recorded as its own and whose trust value remains unchanged.
- Setup can be retried after an interruption; recorded decisions are not asked again.
- After an interrupted setup, inspect the CLI's configuration and remove an entry by hand only when you know ac wrote it.

For Claude Code, the commander also runs `claude --dangerously-skip-permissions` once in the repository and does the following by hand.
Choose a theme, continue past the security notes, trust the folder and accept Bypass Permissions, then type `/exit`.
Overlord accepts Claude Code's session file only when it starts within ten seconds of the process, so a session that waited at these dialogs never gets an id, and waiting longer does not help.

### Check what a worker will find

Run these checks in the worker's tmux shell with the installed CLIs and their runtimes on PATH.
On a fresh host without a default tmux server, run `tmux` as the worker to open that shell and keep it open through setup.
An SSH shell may have a different PATH.

```sh
export AC_OVERLORD=http://127.0.0.1:7378
ac worker list
ac slot list
ac worker survey | jq '.agents | {codex, opencode} | map_values({profile, observer, configured})'
```

Each CLI to be used shows `recognized: true`.
Inspect the complete output for observer and model errors.
If a recognized CLI has `configured: false`, check its enabled flag, local account selection and model in [automatic rotation](<../crates/ac-worker/src/worker/Worker Contract.md#automatic-rotation>).
Verify the [native observers](<design/reviews/Native Worker Observations.md>) before upgrading ac.

[Automatic rotation](<../crates/ac-worker/src/worker/Worker Contract.md#automatic-rotation>) also needs its enabled observer and a current positive usage reading.
Install another CLI only when the commander asks.
Find where it lives, because a non-interactive `ssh` shell and a login shell may not have it on `PATH`:

```sh
ssh NEW 'command -v codex || echo not on PATH'
ssh NEW 'zsh -ic "command -v codex"'
```

Keep account choices local and preserve explicit exclusions.

## First machine

This route is a draft until someone other than its author has followed it.
Everything here runs on one Linux machine over loopback.

Export these in every terminal you use below:

```sh
export PATH="$HOME/.cargo/bin:$PATH"
export STORE="$HOME/.local/share/agent-company"
export ENDPOINT=http://127.0.0.1:4817/agent-company
export AC_OVERLORD=http://127.0.0.1:7378
```

### Start the workspace

```sh
cd ~/codes/agent-company
cargo xtask web-bootstrap
cargo xtask workspace-view
ac workspace serve "$STORE" "$PWD/web/dist/workspace" 127.0.0.1:4817 http://127.0.0.1:4817
```

Leave it running and open `ENDPOINT/` in a browser.
Enter the key that `ac workspace key "$STORE"` prints.
`STORE/commander.key` is the commander's credential file.
A program that starts a temporary server can append `--exit-on-stdin-close` and hold the only write end of a pipe to its standard input.

### Add your repository

Commit at least once, because a worker gets a worktree at `HEAD`.
Say in the repository's `AGENTS.md` which check a change must pass.
Then register it and map it to its checkout on this machine:

```sh
echo '{"key":"repo-mine","command":{"operation":"repository","slug":"mine","remote":null,"reason":"My repository"}}' > repository.json
ac workspace apply "$ENDPOINT" "$STORE/commander.key" repository.json
mkdir -p ~/.config/agent-company
echo '{"ac": "/path/to/agent-company", "mine": "/path/to/mine"}' > ~/.config/agent-company/repositories.json
```

### Open a task

Save this as `open.json` and apply it the same way.
The receipt's `result.object` is the task ID, `TASK` below.

```json
{"key": "open-first", "command": {"operation": "open", "repository": "mine", "title": "Add a greeting file", "body": "The repository needs a first file. Register `starter` to start its worker.", "requirements": "1. A file hello.txt containing the line `hello` is committed on a branch in the slot.", "session": null, "consumer": "commander"}}
```

### Register who starts workers

A worker is started by a registered session that may `manage` the task; the commander's own key is refused.
This makes one for a person at a terminal.
Replace `TASK`, and replace `COMMENT` with the ID of the commander's message that asks for this starter, here `open-first`.
Each later task needs its own grant:

```sh
echo '{"key":"register-starter","command":{"operation":"register","session":"starter","engine":"terminal","provider_session":"starter-terminal","label":"Starts workers"}}' > register.json
ac workspace apply "$ENDPOINT" "$STORE/commander.key" register.json
ac workspace show "$ENDPOINT" "$STORE/commander.key" | jq '{key:"starter-manage-TASK",command:{operation:"grant",session:"starter",scope:{kind:"target",key:"task:TASK"},capabilities:["manage"],source:([.comments[]|select(.actor=="commander" and .id=="COMMENT")][0].source),reason:"Starts the worker for TASK"}}' > grant.json
ac workspace apply "$ENDPOINT" "$STORE/commander.key" grant.json
ac workspace key "$STORE" starter >/dev/null
```

### Start a worker

Pick a fresh `NAME` for each start and a CLI such as `claude`.
Codex has a worker adapter and was not walked.

```sh
tmux new-session -d -s factory
tmux list-panes -a -F '#{pane_id} #{session_name}'
KEY="$STORE/credentials/starter.key"
ac worker start "$STORE" "$ENDPOINT" "$KEY" NAME TASK claude TARGET
ac worker pass "$STORE" "$ENDPOINT" "$KEY" NAME
```

Repeat `pass` every few seconds; each run does one step and prints `standing`.
At `released` the task is reported, its commit is on a branch of your repository and the slot is free.
Reading and accepting the report is in the [operations guide](../web/Workspace.md).

## Another machine

### Make the overlords peers

Write the same complete canonical roster on both machines; do not add a one-off
`--peer` drop-in that disagrees with it. On `NEW` and on `MAIN`, run:

```sh
ac workspace init "$HOME/.config/agent-company/workspace.env" \
  --terminal-hosts "NEW MAIN" \
  --overlord-config "$HOME/.config/overlord/hosts.env" \
  --replace-terminal-hosts
```

Use every terminal host in the roster, not only the new pair. `--replace-terminal-hosts`
is required on `MAIN` when this changes its existing list; it is the explicit
permission to replace the canonical roster. Apply that same `hosts.env` to each
existing Overlord service; never add a one-off `--peer` that disagrees with it.
The installer rewrites the unit or LaunchAgent, so first record its existing
settings on that machine: on Linux `systemctl --user cat dev.overlord.daemon`,
on macOS `launchctl print "gui/$(id -u)/dev.overlord.daemon"`. Then rerun the
installer with those exact values and the canonical `hosts.env`:

```sh
OVERLORD_SKIP_BUILD=1 OVERLORD_ALLOWED_LOGINS=COMMANDER_LOGIN OVERLORD_PROXY_UID=EXISTING_VALUE OVERLORD_FILE_ROOTS=EXISTING_VALUE OVERLORD_PORT=EXISTING_VALUE OVERLORD_LOCAL_PORT=EXISTING_VALUE OVERLORD_LABEL=EXISTING_VALUE   vendor/overlord/scripts/install.sh --no-statusline
```

Omit `OVERLORD_SKIP_BUILD=1` when the binary must be rebuilt, and omit any
setting the existing service does not have. If the service has custom flags the
installer cannot express, stop and use the
[handoff][native-handoff] procedure instead. tmux keeps running. On `MAIN` this
step is required too: otherwise its board Overlord roster and CORS allowlist
stay stale and the gate below fails.

Repeat the [Overlord](#overlord) `api/peers` check on `NEW` and `MAIN`.
Each must list the complete roster, including both names.

### Verify the terminal route

Every listed host needs a running default tmux server under the account that runs Overlord.
Both terminal checks read the pane list before the smoke test can create a window.
An unavailable server or unreadable pane list leaves the result unknown (exit 2).

On both `NEW` and `MAIN`, set `BOARD_ENDPOINT` to the [current board address](#names-used-below) the commander opens.
Use the same HTTPS address on `MAIN` even when its control `ENDPOINT` is loopback.
Run both checks on each machine, as required for upgrade and handoff.

```sh
ac workspace terminal-check "$BOARD_ENDPOINT"
ac workspace terminal-smoke "$BOARD_ENDPOINT"
```

`terminal-check` is read-only and must report all canonical hosts.
It also asks every host's Overlord whether its `OVERLORD_ALLOWED_LOGINS`
allowlist admits `COMMANDER_LOGIN`, so a retained machine login cannot hide the
commander's changed login receiving 403.
`terminal-smoke` creates one temporary local window, reads its output, sends a key that writes a temporary file and confirms the pane disappears after exit.
Neither command sends keys to an existing worker or user pane.

Both checks must pass before declaring the install or handoff complete.
For a mismatch (exit 1), correct the configuration or the reported response and restart any affected service.
For an unknown result, restore access to the reported host or check the indicated stage.
Rerun both checks after correcting the cause.

### Let the machine start workers

Main enrolls `NEW` once for [peer starts](<../crates/ac-worker/src/worker/Worker Contract.md#peer-starts>): an SSH key limited to one command on `MAIN`, and a timer on `NEW`.
The commander's **Automatic starts** switch then covers every machine.
For OpenCode, put its [model pair](<../crates/ac-worker/src/worker/Worker Contract.md#automatic-opencode-model-pair>) in the timer's environment.

Enrollment is complete when a real task on `NEW`, started by its peer timer and not by hand, is taken, reported and its slot released.
Check for `seat_start: true` on that task; a manual start or a test report alone cannot establish it.
Read [machine evidence](<../crates/ac-worker/src/worker/Worker Contract.md#machine-evidence>) when a CLI is missing.

### Start the session and register it

This is the manual fallback and the way to try a machine before enrolling it; `ac worker start` opens windows only on its own machine.

1. On `NEW`, claim a slot and start the CLI idle. Codex gets an ID only after a first turn.

   ```sh
   export PATH="$HOME/.npm-global/bin:$HOME/.cargo/bin:$PATH"
   SLOT=$(ac slot claim ~/codes/agent-company SESSION)
   TREE=$(echo "$SLOT" | jq -r .tree)
   tmux new-session -d -s factory -c "$TREE" "codex --no-daemon --no-alt-screen --dangerously-bypass-approvals-and-sandbox -c 'tui.terminal_title=[\"spinner\",\"run-state\",\"thread-id\"]' 'Reply with the single word ready and do nothing else.'"
   tmux capture-pane -p -t factory | tail -20
   ```

   The first start in a slot may ask `Trust this folder?` for the checkout root, and a `-c projects.…trust_level` override does not skip it.
   If the pane shows a trust question, do not press Enter; see [Folder trust](#folder-trust).
   Overlord lists the session's id after the first turn:

   ```sh
   curl -s -H 'X-Overlord: ac' 'http://127.0.0.1:7378/api/sessions?watcher=1' | jq '.sessions[] | select(.tmux_session=="factory") | .session_id'
   ```

2. Give main the session name, that ID and the task. `ac workspace reach ENDPOINT MAIN_KEY NEW` on `MAIN` shows whether the ID is exact enough to receive input.
3. Landing runs on `MAIN`. On `MAIN`, main applies `register` with `engine` `codex`, a label and that ID as `provider_session`, `grant` with `work` on `{"kind":"target","key":"task:TASK"}`, then `assign` for the task's conversation. `ac workspace describe register grant assign` lists the fields.

   Send `register` and `grant` with `ac workspace apply ENDPOINT STORE/administration.key REQUEST.json MAIN_KEY`, naming main's session in the request's `acting` field beside `key`. Send `assign` with `MAIN_KEY` alone.
   The grant's `source` is a preserved user source `{session,event,snapshot}` from the conversation or applicable creation grant or commission; an assistant message is not a source.
   Persist each JSON request with its own stable key and send it with `workspace apply`.
   Copy `generation` and `basis.task.expected` for `assign` from a fresh `ac workspace show`.
4. On `MAIN`, mint the session's key and send it straight to `NEW` without storing it anywhere else:

   ```sh
   ac workspace key STORE SESSION | ssh NEW 'umask 077; mkdir -p ~/.local/share/agent-company/credentials; cat > ~/.local/share/agent-company/credentials/SESSION.key'
   ```

5. On `NEW`, check that `ac workspace show ENDPOINT ~/.local/share/agent-company/credentials/SESSION.key` answers. In the shell of step 1, write the prompt and type it:

   ```sh
   mkdir -p "$TREE/.worker" && echo '*' > "$TREE/.worker/.gitignore"
   printf '%s\n' \
     "You are worker session SESSION of the workspace of the repository checked out at $TREE, started for task TASK. AC is $HOME/.cargo/bin/ac, ENDPOINT is ENDPOINT, KEY is $HOME/.local/share/agent-company/credentials/SESSION.key and TASK is TASK." \
     "Write request files in $TREE/.worker." \
     "Carry it out with the member skill, .agents/skills/member/SKILL.md in this checkout." > "$TREE/.worker/prompt.txt"
   tmux send-keys -t factory -l "Read the file $TREE/.worker/prompt.txt and do what it says."
   tmux send-keys -t factory Enter
   ```

6. Check with `tmux capture-pane -p -t factory` that the turn started; press Enter again if the text is still in the input box and the pane shows no trust question.

After it has reported, wait for the CLI's turn to finish and exit the session; confirm the tmux target is the one created for this task before closing it.
Release the slot with its token on `NEW`; main revokes the grant with `revoke`, sent like `grant` in step 3.
Use [machine evidence](<../crates/ac-worker/src/worker/Worker Contract.md#machine-evidence>) to refresh the peer reading and identify each manually registered trial on the board.

## Start workers automatically

The workspace server's resume tick follows open workers and returns answered waits with the current main's credential. It opens no window.
The commander controls automatic starts, per-machine skips and each CLI's models in **Settings → Automatic starts**, which scheduled turns and peer starts obey.

To wake standing members on a timer, install the [member service](../deploy/agent-company-member@.service) and [timer](../deploy/agent-company-member@.timer) in `~/.config/systemd/user/`.
Set `AC_SLOT_COUNT` in the service when the machine's slot count differs, remove the old single `agent-company-member.timer` when switching, and then reload systemd.
Then enable one instance per work slot, for example with `AC_SLOT_COUNT=16`:

```sh
systemctl --user enable --now agent-company-member@{1..16}.timer
```

Each instance is one wake that starts at most one member, and only while a slot is free and the ready tasks outnumber the members still starting.
A value in `~/.config/agent-company/member.env` overrides the unit's.
After an upgrade that changes the unit, copy it again and run `systemctl --user daemon-reload`.
A skip entry that names a machine makes the wake ask Overlord for this machine's name, at `AC_OVERLORD`; set it in that file when Overlord does not listen at `http://127.0.0.1:7378`.
The unit expects the checkout at `~/codes/agent-company`.
The service reads the key of a registered `cron-HOST` session with a company-wide `work` grant; [cron wake](<design/Cron Wake.md>) describes it.
Known limitation: each cron turn leaves a `turn-*.log` in `~/.local/state/agent-company/member`, and nothing removes it.

## When something stops

| What you see | What to do |
|---|---|
| `Set AC_OVERLORD to the overlord daemon's address` | Export it in this terminal; for a timer wake, set it in `~/.config/agent-company/member.env`. |
| `nothing listens at` the Overlord address | Start Overlord. The slot is already released. |
| `Needed a single revision` | Commit once in the repository. |
| `Worker NAME already holds a slot` | Run `pass`, or release the slot if no pane exists. |
| `the agent exited before it was registered` | Read `status` in that output, fix the CLI, close the pane and release the slot. |
| `overlord: target pane disappeared` | Start the tmux session or correct `TARGET`. The slot is already released. |
| `overlord reports no exact session id yet` for over half a minute | Close the pane, release the slot, finish the CLI's login and [folder trust](#folder-trust), and start under a new name. |
| `pane does not run the expected session` | The name was used before. Type `/exit` in the pane, run `pass` until `released`, and use a new name. |
| **not found by Overlord** in **Capacity** | Repair the [service's search path](<design/reviews/Native Worker Observations.md#service-path-and-usage>). |

Close a failed worker's pane before releasing its slot with the token `ac slot list` prints:

```sh
ac slot release TOKEN
```

## Undo

First list what this installation created, and remove nothing else.

1. After the session finishes, close its tmux session, release its slot, have main revoke its grant and delete its key on `NEW`.
2. Stop the Overlord service you created: `systemctl --user disable --now dev.overlord.daemon` or `launchctl bootout "gui/$(id -u)/dev.overlord.daemon"`. Then remove its unit or plist, your drop-in and its executable. On Linux, reload systemd.
3. Remove the `7377` serve mapping only if you created it and nothing shares it.
4. On `MAIN`, restore the previous canonical `AC_TERMINAL_HOSTS` with `ac workspace init --terminal-hosts ... --overlord-config ... --replace-terminal-hosts`, apply the previous `hosts.env` by rerunning the installer with the same preserved service settings (or the [handoff][native-handoff] procedure for custom flags), and restart Overlord. Leave the workspace running.
5. Ask the commander to withdraw folder trust with `ac slot trust revoke CLI`. It leaves trust given by hand: remove only the corresponding checkout's entry from the CLI's configuration after confirming it is the one this installation added.
6. Remove the clone, `ac` and the slots after checking that they contain no later work or data in use. The pinned rustup toolchain and pnpm store may be shared and should stay unless their owner confirms they are unused.

To restore a changed Mac service:
For an upgrade, restore the previous binary and any changed plist from the saved installation.
Reload a restored plist with `launchctl bootstrap "gui/$(id -u)" "$HOME/Library/LaunchAgents/dev.overlord.daemon.plist"` after unloading its changed version.
For a binary-only rollback, use `launchctl kickstart -k "gui/$(id -u)/dev.overlord.daemon"`.
Repeat the service and peer checks above and confirm the other machine still sees the intended peers.

[native-handoff]: <design/reviews/Native Worker Observations.md#installed-source-and-upgrade>
