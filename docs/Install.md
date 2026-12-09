This page connects one new machine to a running ac workspace, and an agent can follow it from this page alone.
It ends with a coding CLI session in a tmux window on the new machine that takes a task from the workspace over the tailnet, reports it and exits, while the new machine's overlord and the workspace host's overlord list each other as peers.
It was walked on 2026-12-10 from the workspace host `ceal-dev-linux` to the machine `vinc` (Ubuntu 22.04, aarch64, two cores), reached as `ssh oc`, and every command below is one that ran there.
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

Stop at each of these, write "Commander to do: …" with the exact command on the task's conversation, send `wait`, and resume when the commander says it is done.
Never copy a token, key or login from `MAIN` to `NEW`.

| Point | Why an agent stops | What the commander does |
|---|---|---|
| `NEW` is not on the tailnet | Joining needs an account approval. | Run `sudo tailscale up` on `NEW` and approve it in the Tailscale admin console. |
| `NEW` cannot read the private repositories | Git needs a credential that belongs to a person. | Run `gh auth login` on `NEW`, then `gh auth setup-git`. |
| The coding CLI is not logged in | The login is the person's account. | Run the CLI on `NEW` and log in; `codex login` for Codex. |
| The CLI asks whether to trust the repository | The answer is written into the CLI's own configuration file. | Accept it once by hand, or tell the agent to. |
| Tailscale refuses `tailscale serve` | Serving needs root or an operator account. | Run `sudo tailscale serve --bg --https=7377 http://127.0.0.1:7378` on `NEW`, or `sudo tailscale set --operator=$USER` once. |
| The workspace must learn the new session | Only the commander's credential registers a session or mints its key. | Run the commands of [Register the session](#register-the-session) on `MAIN`. |

## Check the machine

Run on `NEW`.

```sh
tailscale status | head -3
git --version; tmux -V; node --version; jq --version; cargo --version
gh auth status
```

- Tailscale must show `NEW` and `MAIN` and a MagicDNS suffix; HTTPS certificates must be enabled for the tailnet.
- tmux must be 3.2 or newer; Ubuntu 22.04's 3.2a is enough.
- `gh auth status` must show a login that can read `corca-ai/overlord` and `spilist/agent-company`, which are private.
- Install what is missing with the system's package manager and [rustup](https://rustup.rs); change nothing that is already there.
- Allow about 6 GB for the two builds.

## Overlord

Overlord is how ac finds and types into the coding CLI in a tmux window; it runs once per machine.

```sh
mkdir -p ~/src && cd ~/src
git clone https://github.com/corca-ai/overlord.git
cd overlord
npm ci --ignore-scripts --no-audit --no-fund && npm run build && cargo build --release
OVERLORD_SKIP_BUILD=1 OVERLORD_ALLOWED_LOGINS=COMMANDER_LOGIN scripts/install.sh --no-statusline
```

`COMMANDER_LOGIN` is the commander's Tailscale login, the one `tailscale status` prints beside `NEW`.
The build took 2 minutes 14 seconds on two cores.
`--no-statusline` leaves the coding CLI's settings alone.
The script installs `~/.local/bin/overlord` and the user service `dev.overlord.daemon`, which listens on `127.0.0.1:7378`, and then runs `tailscale serve --https=7377`.
If that last step prints `serve config denied`, take the fourth row of the table above; nothing else is left to run.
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

On `NEW`:

```sh
mkdir -p ~/.config/systemd/user/dev.overlord.daemon.service.d
cat > ~/.config/systemd/user/dev.overlord.daemon.service.d/peer-MAIN.conf <<EOF
[Service]
ExecStart=
ExecStart="$HOME/.local/bin/overlord" daemon --listen 127.0.0.1:7378 --peer NEW=https://NEW.TAILNET:7377 --peer MAIN=https://MAIN.TAILNET:7377
EOF
systemctl --user daemon-reload && systemctl --user restart dev.overlord.daemon
```

On `MAIN`, copy the `ExecStart` line of the unit and its existing drop-ins as they are, add `--peer NEW=https://NEW.TAILNET:7377`, and write it as `peer-NEW.conf` in the same folder.
On the walk `MAIN`'s line was `--listen 127.0.0.1:7378 --name ceal-dev-linux --peer ceal-dev-linux=https://ceal-dev-linux.tailb7cd23.ts.net:7377` and gained `--peer vinc=https://vinc.tailb7cd23.ts.net:7377`.

Check on each machine that both names appear:

```sh
curl -s -H 'X-Overlord: ac' http://127.0.0.1:7378/api/peers
```

## Build ac

```sh
cd ~/src
git clone https://github.com/spilist/agent-company.git
cd agent-company
cargo install --locked --path crates/ac-cli
ac --help
```

`rust-toolchain.toml` makes rustup fetch the pinned toolchain first.
`ac` lands in `~/.cargo/bin`, which must be on `PATH` in the tmux window that starts the CLI.
`NEW` needs only the CLI; the page's packages and `make bootstrap` are for changing ac itself.
The clone is also the repository the first task works in, and it carries the `member` skill a worker's prompt names.
Check that slots work there:

```sh
ac slot list
```

## This machine's CLI and account

Write down, for `NEW`, which coding CLIs it can run and under which account, because a worker's CLI is chosen by what the machine has and a commander's account limits differ by machine.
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
`ac worker` and `ac worker enter` start the CLI through the pane's shell with only `PATH` and a few names kept, so the window must be started from an interactive shell, or `PATH` must be exported in the command that starts it.
Where this table lives for later machines is not decided; this page keeps it until a configuration file exists.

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

The first start in a repository asks `Trust this folder?` for the repository root, `~/src/agent-company`, and a `-c projects.…trust_level` override does not skip it.
Answering it writes one table into the CLI's own `~/.codex/config.toml`, so it is a commander's decision; `tmux send-keys -t factory Enter` accepts the selected `Trust and continue`.
Overlord lists the session's id after the first turn:

```sh
curl -s -H 'X-Overlord: ac' 'http://127.0.0.1:7378/api/sessions?watcher=1' | jq '.sessions[] | select(.tmux_session=="factory")'
```

Read the entry's `session_id`, `PROVIDER` below.
Tell the commander `SESSION`, `PROVIDER` and the task, and ask for the commands below, which run on `MAIN` because only the commander's credential registers a session:

```sh
echo '{"key": "register-SESSION", "command": {"operation": "register", "session": "SESSION", "engine": "codex", "provider_session": "PROVIDER", "label": "SESSION on NEW"}}' > register.json
ac workspace apply http://127.0.0.1:4817/agent-company STORE/commander.key register.json
```

Then grant the session `work` on the task and assign the task's conversation to it with the same two operations that `ac worker pass` sends (`ac workspace describe grant assign` lists their fields); the grant's `source` is copied from the task's conversation.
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

Follow it with `tmux capture-pane -p -t factory` and, on `MAIN`, `ac workspace show`: the task goes from `running` to `reported`.
When it has reported, close the window and free the slot on `NEW`, and revoke the grant on `MAIN`:

```sh
tmux kill-session -t factory
ac slot release TOKEN
```

## What does not exist yet

Each gap below was met on the walk and was bridged by the step named; none is built.

| Missing | Bridge used | Where |
|---|---|---|
| `ac worker start` and `pass` for another machine's window: they use the local `AC_OVERLORD`, local tmux, local slots and the local store's `administration.key` | Start the CLI by hand, register it as the commander with `register`, `grant` and `assign`, and let the commander mint its key | [Start the session and register it](#start-the-session-and-register-it) |
| Typing into another machine's window from `MAIN`: the delivery reads only the overlord named by `AC_OVERLORD` | Type the prompt with `tmux send-keys` on `NEW` | [Give the session its task](#give-the-session-its-task) |
| Delivering a credential to another machine | The commander pipes a key minted for that one session over `ssh` | [Start the session and register it](#start-the-session-and-register-it) |
| One command that checks a machine against this page | Run the check blocks by eye | [Check the machine](#check-the-machine) |

## Undo

Everything this page adds on `NEW` is new files; undo it in this order, and leave what was there before.

```sh
tmux kill-session -t factory
ac slot release TOKEN
rm -f ~/.local/share/agent-company/credentials/SESSION.key
systemctl --user disable --now dev.overlord.daemon
rm -rf ~/.config/systemd/user/dev.overlord.daemon.service ~/.config/systemd/user/dev.overlord.daemon.service.d
systemctl --user daemon-reload
sudo tailscale serve --https=7377 off
rm -f ~/.local/bin/overlord ~/.cargo/bin/ac
rm -rf ~/.overlord ~/.cache/agent-company ~/src/overlord ~/src/agent-company
```

On `MAIN`, delete `peer-NEW.conf`, reload and restart the service, and revoke the session's grant.
The trust table that Codex added to `~/.codex/config.toml`, rustup's pinned toolchain and the global npm cache stay; remove them only if nothing else uses them.
