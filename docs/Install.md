This page connects one new machine to a running ac workspace, and an agent can follow it from this page alone.
It ends with a coding CLI session in a tmux window on the new machine that takes a task from the workspace over the tailnet, reports it and exits, while the new machine's overlord and the workspace host's overlord list each other as peers.
A walk on 2026-12-10 connected `ceal-dev-linux` to `vinc` (Ubuntu 22.04, aarch64, two cores), reached as `ssh oc`.
The remote Codex session took and reported test task `ws-open-oc-hello-20261210-task`: `hostname` printed `vinc`, and commit `e7e3e0d56c6d10b5fbcd7226fbf55d1b7ca1077c` contains the requested file.
Its `make verify` stopped at the prerequisite check because Java was absent; the test task's report records that limitation.
[Installation](Installation.md) owns the first machine, where the workspace itself starts; the [operations guide](../web/Workspace.md) owns services, Tailscale and upgrades.

## Names used below

| Name | Meaning |
|---|---|
| `MAIN` | The machine that runs the workspace and the commander's overlord, such as `ceal-dev-linux`. |
| `NEW` | The machine being connected, such as `vinc`; run its commands on it, over `ssh` from `MAIN` when you are the agent on `MAIN`. |
| `TAILNET` | The MagicDNS suffix that `tailscale status --json` prints as `MagicDNSSuffix`, such as `tailb7cd23.ts.net`. |
| `ENDPOINT` | `https://MAIN.TAILNET/agent-company`, the workspace as `NEW` reaches it. |
| `SESSION` | A new session name for the coding CLI on `NEW`, such as `vinc-worker`. |

## What only a person can do

For a person-only step, write "Commander to do: …" with the exact command on the task's conversation, send `wait`, and resume when the commander says it is done.
For workspace registration, ask main to act under its authority and continue independent work before waiting.
Never copy a token, key or login from `MAIN` to `NEW`.

| Point | Why an agent stops | What the commander does |
|---|---|---|
| `NEW` is not on the tailnet | Joining needs an account approval. | Run `sudo tailscale up` on `NEW` and approve it in the Tailscale admin console. |
| `NEW` cannot read the private repositories | Git needs a credential that belongs to a person. | Run `gh auth login` on `NEW`, then `gh auth setup-git`. |
| The coding CLI is not logged in | The login is the person's account. | Run the CLI on `NEW` and log in; `codex login` for Codex. |
| A CLI asks whether to trust a folder without recorded consent | The answer changes the CLI's own configuration. | Decide whether to grant consent using the step below, or answer the CLI by hand. |
| Tailscale refuses `tailscale serve` | Serving needs root or an operator account. | Run `sudo tailscale serve --bg --https=7377 http://127.0.0.1:7378` on `NEW`, or `sudo tailscale set --operator=$USER` once. |

## Check the machine

Run on `NEW`.

```sh
tailscale status --json | jq '{MagicDNSSuffix, Self: .Self.HostName, Peers: [.Peer[] | {HostName, Online}]}'
git --version; tmux -V; node --version; jq --version; cargo --version
gh auth status
git config --get user.name; git config --get user.email
```

- Tailscale must show `NEW` and `MAIN` and a MagicDNS suffix; HTTPS certificates must be enabled for the tailnet.
- tmux must be 3.2 or newer; Ubuntu 22.04's 3.2a is enough.
- `gh auth status` must show a login that can read the private `spilist/agent-company` repository.
- Install what is missing with the system's package manager and [rustup](https://rustup.rs); change nothing that is already there.
- A task that commits needs a Git name and email configured on `NEW`.
- Allow about 6 GB for the two builds.
- Before installing, inspect the target clone directories, `~/.local/bin/overlord`, `~/.cargo/bin/ac`, user unit and drop-ins, and `tailscale serve status`.
  Do not overwrite an existing resource or serve mapping; ask its owner how to proceed if it conflicts.

## Overlord

Overlord is how ac finds and types into the coding CLI in a tmux window; it runs once per machine.

Before installing, locate each CLI intended for automatic pickup and any interpreter it needs.
For example, run `command -v codex` and, for a Node-based installation, `command -v node` in the shell that will run the [installer](../vendor/overlord/scripts/install.sh).
On Linux the installer copies that shell's PATH into the user unit, so add any missing trusted absolute directories before running it.
On macOS the installer writes no PATH into the LaunchAgent, even if both commands succeed in the shell.
After installation, [check the daemon's search path and verify a local quota refresh](<design/reviews/Native Worker Observations.md#service-path-and-usage>) before enabling pickup on either platform.

```sh
mkdir -p ~/src && cd ~/src
git clone https://github.com/spilist/agent-company.git
cd agent-company
cargo xtask overlord-build
OVERLORD_SKIP_BUILD=1 OVERLORD_ALLOWED_LOGINS=COMMANDER_LOGIN vendor/overlord/scripts/install.sh --no-statusline
```

`COMMANDER_LOGIN` is the commander's Tailscale login, the one `tailscale status` prints beside `NEW`.
Use the Node version in `.node-version`.
The build embeds the dashboard and compiles the daemon from this checkout.
Run the service installer only for a new service.
For an existing service preserve its configuration and follow the [handoff procedure](<design/reviews/Native Worker Observations.md#installed-source-and-upgrade>).
`--no-statusline` leaves the coding CLI's settings alone.
The script installs `~/.local/bin/overlord` and the user service `dev.overlord.daemon`, which listens on `127.0.0.1:7378`, and then runs `tailscale serve --https=7377`.
If that last step prints `serve config denied`, take the Tailscale serve row of the table above; nothing else is left to run.
The first request to `https://NEW.TAILNET:7377/` waits up to a minute while Tailscale issues the certificate.

Check that the service is running and lingers past logout:

```sh
systemctl --user is-active dev.overlord.daemon
loginctl show-user "$USER" -p Linger
```

An agent whose shell lacks `XDG_RUNTIME_DIR` runs `export XDG_RUNTIME_DIR=/run/user/$(id -u)` before any `systemctl --user`.

## Make the two overlords peers

Each overlord needs the other's address, which a service drop-in supplies without touching the unit or the drop-ins already there.
A drop-in resets `ExecStart` and repeats the whole line, and files apply in name order, so the name sorts after `name.conf` if one exists.
Add the peer on both machines and restart each service; a restart keeps tmux servers alive.

On `NEW`, inspect the effective `ExecStart` using `systemctl --user cat dev.overlord.daemon`.
Write a new, non-existing drop-in which resets `ExecStart`, repeats that effective line with every existing flag and peer intact, and adds `--peer MAIN=https://MAIN.TAILNET:7377`.
Ensure it sorts after other drop-ins that set `ExecStart`, then run `systemctl --user daemon-reload` and `systemctl --user restart dev.overlord.daemon`.
On the walk the new service had its own `vinc` peer and the added line also named `ceal-dev-linux`.

On `MAIN`, inspect the effective `ExecStart` with `systemctl --user cat dev.overlord.daemon`, preserve all existing flags, add `--peer NEW=https://NEW.TAILNET:7377`, and write a new drop-in as `peer-NEW.conf` in the same folder.
Do not overwrite an existing file; reload systemd and restart only the overlord service.
Check for later-sorting drop-ins that would override the new line.
On the walk `MAIN`'s line was `--listen 127.0.0.1:7378 --name ceal-dev-linux --peer ceal-dev-linux=https://ceal-dev-linux.tailb7cd23.ts.net:7377` and gained `--peer vinc=https://vinc.tailb7cd23.ts.net:7377`.

Check on each machine that both names appear:

```sh
curl -s -H 'X-Overlord: ac' http://127.0.0.1:7378/api/peers
```

## Build ac

```sh
cd ~/src/agent-company
cargo install --locked --path crates/ac-cli
ac --help
```

`rust-toolchain.toml` makes rustup fetch the pinned toolchain first.
`ac` lands in `~/.cargo/bin`, which must be on `PATH` in the tmux window that starts the CLI.
`NEW` needs only the CLI; the page's packages and `cargo xtask bootstrap` are for changing ac itself.
The clone is also the repository the first task works in, and it carries the `member` skill a worker's prompt names.
Before starting workers, stop the coding CLIs and ask the commander to run the following on `NEW` under the same OS account that runs them. Do the same before changing or withdrawing consent: a CLI writing its configuration concurrently can overwrite or be overwritten by setup.

```sh
ac slot trust setup
```

It asks separately for Codex and Claude Code, including the slot root, and records the decision maker, time, machine, CLI and decision in `AC_SLOTS/trust.json` (default `~/.cache/agent-company/slots/trust.json`). The current decision and up to 100 previous decisions per CLI are retained. An unanswered prompt makes no decision; a no leaves the CLI configuration alone. Consent covers all supported slot directories and tree paths under that root, including future slots, according to each CLI adapter. Setup can be retried after an interruption; recorded decisions are not asked again. Use `ac slot trust status` to inspect the record. To change a decision, run `ac slot trust grant codex` or `ac slot trust grant claude`; to withdraw, run `ac slot trust revoke codex` or `ac slot trust revoke claude`. Revocation removes only entries ac recorded as its own and whose trust value remains unchanged. Existing entries are left alone. Use the same `HOME`, CLI configuration overrides and `AC_SLOTS` as the worker; a different account or slot root requires its own decision. If interrupted after a CLI configuration write but before its ownership record is saved, an entry can remain unowned and revocation will leave it in place. Inspect the CLI configuration and remove that entry manually only after confirming it was created by ac.

Check that slots work there:

```sh
ac slot list
```

## This machine's CLI and account

The seat loop discovers installed CLIs and their logged-in accounts on `NEW`.
[Automatic rotation](<../crates/ac-cli/src/workspace/worker/Worker Contract.md#automatic-rotation>) also requires an enabled Overlord observer and a matching positive usage reading.
Verify the [native observers](<design/reviews/Native Worker Observations.md>) before upgrading ac.
To list recognized CLI names without starting workers, run this in the workspace service environment.

```sh
AC_OVERLORD=http://127.0.0.1:7378 ac worker list | jq -r '.[] | select(.recognized) | .agent'
```

Inspect the complete output for observer and model errors.
The OpenCode inventory entry for `mc` does not establish automatic pickup on macOS.
Install a CLI only if the commander says to; most machines already have one.
Find where it lives, because a non-interactive `ssh` shell and a login shell may not have it on `PATH`:

```sh
ssh NEW 'command -v codex || echo not on PATH'
ssh NEW 'zsh -ic "command -v codex"'
```

| Machine | CLIs | Account |
|---|---|---|
| `MAIN` (`ceal-dev-linux`, narnia) | Claude Code, Codex | `codex1` |
| `vinc` (`oc`) | Codex 0.175.0 at `~/.npm-global/bin/codex`; no Claude Code | `codex2`, a different account from `MAIN` |
| `mc` | Codex, opencode | `codex2` |
| `mcair` | Codex | `codex1`, the same account as `MAIN` |

On `vinc` the `PATH` line for `~/.npm-global/bin` is only in `~/.zshrc` and `~/.bashrc`, so `command -v codex` finds nothing over plain `ssh`, while a tmux window's interactive shell finds it.
Automatic starts use the starter's PATH, while the Overlord daemon uses its own PATH to run usage probes.
Keep the executable and its runtime visible to both services and repeat the [local quota check](<design/reviews/Native Worker Observations.md#service-path-and-usage>) when a CLI or runtime moves.
`CLIS` and `ACCOUNT` in `workspace.env` are optional inventory labels and have no effect on rotation.

Use [machine evidence](<../crates/ac-cli/src/workspace/worker/Worker Contract.md#machine-evidence>) to refresh the peer reading and identify each manually registered trial on the board.

## Start the session and register it

`ac worker start` and `ac worker pass` start a window through the overlord of the machine they run on and write the credential into that machine's workspace store, so they cannot start a session on `NEW` from `MAIN` yet; the steps below do by hand what they do.
The session starts idle, is registered by its overlord id, and is typed its prompt only after its credential exists.

On `NEW`, claim a slot of the repository and start Codex in a tmux window there, with a first turn that does nothing, because overlord learns a Codex session's id only from its first turn:

```sh
export PATH="$HOME/.npm-global/bin:$HOME/.cargo/bin:$PATH"
SLOT=$(ac slot claim ~/src/agent-company SESSION)
TREE=$(echo "$SLOT" | jq -r .tree)
tmux new-session -d -s factory -c "$TREE" "codex --no-daemon --no-alt-screen --dangerously-bypass-approvals-and-sandbox -c 'tui.terminal_title=[\"spinner\",\"run-state\",\"thread-id\"]' 'Reply with the single word ready and do nothing else.'"
tmux capture-pane -p -t factory | tail -20
```

The first start in a slot may ask `Trust this folder?` for the checkout root, and a `-c projects.…trust_level` override does not skip it.
Answering it writes one table into the CLI's own `~/.codex/config.toml`, so it is a commander's decision; `tmux send-keys -t factory Enter` accepts the selected `Trust and continue`.
Overlord lists the session's id after the first turn:

```sh
curl -s -H 'X-Overlord: ac' 'http://127.0.0.1:7378/api/sessions?watcher=1' | jq '.sessions[] | select(.tmux_session=="factory")'
```

Read the entry's `session_id`, `PROVIDER` below.
Tell main `SESSION`, `PROVIDER` and the task.
The commands below run on `MAIN` using the workspace administration credential; `STORE` is its existing workspace store, and `commander.key` below stands for its administration key. Do not run land2.sh on `NEW`; landing runs on `MAIN` with `AC_LANDING_PROVIDER=builtin:github` as documented in the landing provider.
Replace uppercase placeholders in each example with the actual values before running it:

```sh
echo '{"key": "register-SESSION", "command": {"operation": "register", "session": "SESSION", "engine": "codex", "provider_session": "PROVIDER", "label": "SESSION on NEW"}}' > register.json
ac workspace apply http://127.0.0.1:4817/agent-company STORE/commander.key register.json
```

Then main grants the session `work` on the task and assigns the task conversation to it using `grant` and `assign`.
Run `ac workspace describe grant assign` for fields, read a fresh authenticated `workspace show` for the task thread generation and expected task revision, and use a preserved user source `{session,event,snapshot}` from the conversation or applicable creation grant or commission; an assistant message is not a source.
Persist each JSON request with its own stable key and send it with `workspace apply`.
For example, after setting `TASK`, `SESSION`, `THREAD` and `STORE`, and saving the source object from the task mission to `source.json`, main can construct these requests:

```sh
jq -n --arg session "$SESSION" --arg task "$TASK" --slurpfile source source.json \
  '{key:($session + "-grant"),command:{operation:"grant",session:$session,scope:{kind:"target",key:("task:" + $task)},capabilities:["work"],source:$source[0],reason:"Start a worker for this task"}}' > grant.json
ac workspace apply http://127.0.0.1:4817/agent-company "$STORE/commander.key" grant.json
ac workspace show http://127.0.0.1:4817/agent-company "$STORE/commander.key" > show.json
jq --arg thread "$THREAD" --arg session "$SESSION" \
  '.threads[] | select(.id==$thread) | {key:($session + "-assign"),command:{operation:"assign",thread:.id,generation:.generation,expected:.basis.task.expected,session:$session,reason:"Start a worker for this task"}}' show.json > assign.json
ac workspace apply http://127.0.0.1:4817/agent-company "$STORE/commander.key" assign.json
```

Use the actual administration key path in place of `commander.key` and a credential authorized to manage the thread for `assign` if needed.
The operations are the same ones `ac worker pass` sends.
Mint its credential and send it straight to `NEW` without storing it anywhere else:

```sh
ac workspace key STORE SESSION | ssh NEW 'umask 077; mkdir -p ~/.local/share/agent-company/credentials; cat > ~/.local/share/agent-company/credentials/SESSION.key'
```

The key is new, belongs to this one session and does only what its grant allows; no other credential of `MAIN` goes to `NEW`.
Check that `NEW` reaches the workspace with it:

```sh
ac workspace show ENDPOINT ~/.local/share/agent-company/credentials/SESSION.key | jq '.sessions[].id'
```

## Give the session its task

Write the prompt that `ac worker start` would write, then type one line to the idle session.

```sh
mkdir -p "$TREE/.worker"
cat > "$TREE/.worker/prompt.txt" <<EOF
You are worker session SESSION of the workspace of the repository checked out at $TREE, started for task TASK.
Carry it out with the member skill, $TREE/.agents/skills/member/SKILL.md, where AC is $HOME/.cargo/bin/ac, ENDPOINT is ENDPOINT, KEY is $HOME/.local/share/agent-company/credentials/SESSION.key and TASK is TASK.
Write request files in $TREE/.worker.
EOF
tmux send-keys -t factory -l "Read the file $TREE/.worker/prompt.txt and do what it says."
tmux send-keys -t factory Enter
```

Follow it with `tmux capture-pane -p -t factory` and, on `MAIN`, `ac workspace show`: confirm that the session takes the task and that it reaches `reported`.
On the walk the first Enter left the prompt in the input; checking the pane and sending Enter again started the turn.
After it has reported, wait for the CLI's turn to finish and exit the session; confirm the tmux target is the one created for this task before closing it. Free the slot on `NEW`, and revoke the grant on `MAIN`:

```sh
tmux kill-session -t factory
ac slot release TOKEN
```

## macOS (mc) and the seat loop

The seat loop runs inside the workspace server process (`every` tick), so there is no separate timer or unit to install on any machine: when the server runs, the loop is ready, and the commander switch (`seat_loop` operation) turns it on or off. On macOS the server itself must run under launchd, like overlord does on Linux under systemd:

- Keep the workspace under the user's home (`~/codes/agent-company`) and the store under `~/Library/Application Support` or `~/.local/share/agent-company`.
  [Automatic rotation](<../crates/ac-cli/src/workspace/worker/Worker Contract.md#automatic-rotation>) discovers workers without an agent list.
- Run overlord as a launchd user agent in `~/Library/LaunchAgents`, and the workspace server the same way. No `/usr/sbin/ac` binary is used; `ac` is the user-built `~/.cargo/bin/ac` on `PATH`.
- `ac workspace init` writes the machine file the same way as Linux. Deltas: launchd reaps `~/Library/LaunchAgents` instead of `systemctl --user`, and `tailscale serve` permissions follow the macOS operator model.

The loop needs both keys: `AC_SEAT_KEY` for starting and the resume key for following. A started worker whose resume key is absent would hold its slot forever, so the seat tick checks the resume key before starting and fails with the fix named. `ac workspace init --check` names a missing seat or resume key and an unreadable optional `worker-agents.json`. After a main rotation, each key file whose session is stale is followed by the store's own copy (`<STORE>/credentials/<main>.key`, minted with `ac workspace key STORE <main>`), so the loop follows the new main without a service restart. When that file does not exist yet, the tick states the reason and the check names it; run `ac workspace key STORE <main>` once, then restart the service. The launchd unit is `~/Library/LaunchAgents/com.agent-company.workspace.plist` running the workspace server the same way as the Linux service; nothing is installed on mc from here. Connecting mc is main's step; once connected, the same loop runs there under the launchd server. If `AC_SEAT_TARGET` goes stale, starts refuse and the loop backs off per task (8s, 1m, 5m, 15m); fix the target and the next tick after the backoff retries on its own — refusals are refunded, so no attempt is lost.

That is all mc needs for the same loop; enabling the loop itself is main's step (`AC_SEAT_KEY`/`AC_SEAT_TARGET` plus the resume key, then the commander switch), not this page's.

## What does not exist yet

These gaps required the manual steps named below for the remote handoff.

| Missing | Bridge used | Where |
|---|---|---|
| `ac worker start` and `pass` for another machine's window: they use the local `AC_OVERLORD`, local tmux, local slots and the local store's `administration.key` | Start the CLI by hand, register it as the commander with `register`, `grant` and `assign`, and let the commander mint its key | [Start the session and register it](#start-the-session-and-register-it) |
| Delivering a credential to another machine | The commander pipes a key minted for that one session over `ssh` | [Start the session and register it](#start-the-session-and-register-it) |
| One command that checks a machine against this page | `ac workspace init --check` reports each drifted or missing setting with where it is written and the exact fix | [Check the machine](#check-the-machine) |

The delivery itself needs no bridge: the controller reads overlord's peer list and types into another machine's window through that peer's overlord, so the task prompt above still goes by hand once for a hand-started session, and later input to it is delivered.

## Undo

First record which paths, service, serve mapping and trust entry this installation actually created; do not remove pre-existing files or shared resources.
After the session finishes, close only its tmux session, release its slot by token, and have main revoke the session's grant.
Remove the session's newly minted credential on `NEW`.

If this walk created the overlord service and its executable, disable that service and remove only the unit, peer drop-in and executable it created; reload systemd.
Remove the `7377` Tailscale serve mapping only if this walk created it and it is not shared.
Remove the new clones, `ac` binary and slot data only after checking they contain no later work or data in use.
If the commander approved Codex trust, remove only the corresponding checkout's trust table from `~/.codex/config.toml` after confirming it is the entry this walk added.
On `MAIN`, remove only the new peer drop-in, reload systemd and restart overlord; retain existing drop-ins and do not restart the workspace.
The pinned rustup toolchain and npm cache may be shared and should stay unless their owner confirms they are unused.

A later `./install.sh` also replaces the executable resolved as `ac` on PATH, using a same-directory atomic rename. The prior executable and its PATH location are saved in the upgrade backup as `path-ac` and `path-ac-location`; the account running the upgrade must be able to write that directory. If PATH has no executable `ac`, install one before relying on the reply hook.
