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
| The Mac worker has no graphical login | The LaunchAgent needs the worker’s GUI session. | Sign in to the Mac desktop as the worker and stay signed in. |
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

Run the [installer](../vendor/overlord/scripts/install.sh) from the shell where the CLIs and their interpreters work.
Both the Linux user unit and the macOS LaunchAgent inherit the absolute directories on that shell's PATH.
Use a trusted PATH since these directories persist across restarts.
If **Machines** shows **CLI not found by the service**, check the named command and its interpreter in the service environment.
For example, a Node-based Codex installation needs both `codex` and `node`.

On macOS, run `launchctl print "gui/$(id -u)" >/dev/null` as the worker **before installing**.
If it fails, stop before writing any files and have the worker sign in to the Mac desktop. Repeat the check from the worker shell.
An SSH session alone cannot provide the graphical login. Logging out of the desktop stops the LaunchAgent.

For a new Mac worker, run `export PATH="$HOME/.cargo/bin:$PATH"` before building and in the worker shell.
macOS ships a different `/usr/sbin/ac`.
On a new Mac only, before running the installer below, set `export OVERLORD_HOSTS="NEW MAIN"` in that shell.
Substitute the actual MagicDNS short names and include any other required peers.
The installer writes the complete peer list into the LaunchAgent. Its default list contains only the local host.
Use the installer only for a new service. For an existing service preserve its configuration and follow the [handoff procedure](<design/reviews/Native Worker Observations.md#installed-source-and-upgrade>).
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
`--no-statusline` leaves the coding CLI's settings alone.
The script installs `~/.local/bin/overlord` and the user service `dev.overlord.daemon`, which listens on `127.0.0.1:7378`, and then runs `tailscale serve --https=7377`.
If that last step prints `serve config denied`, take the Tailscale serve row of the table above; nothing else is left to run.
The first request to `https://NEW.TAILNET:7377/` waits up to a minute while Tailscale issues the certificate.

On macOS check `launchctl print "gui/$(id -u)/dev.overlord.daemon"` for a running service.
Skip the Linux checks and the Linux `NEW` drop-in below. Continue with the peer on `MAIN`.
On Linux check that the service is running and lingers past logout:

```sh
systemctl --user is-active dev.overlord.daemon
loginctl show-user "$USER" -p Linger
```

An agent whose shell lacks `XDG_RUNTIME_DIR` runs `export XDG_RUNTIME_DIR=/run/user/$(id -u)` before any `systemctl --user`.

## Make the two overlords peers

Each overlord needs the other's address. On Linux use a service drop-in.
A drop-in resets `ExecStart` and repeats the whole line, and files apply in name order, so the name sorts after `name.conf` if one exists.
Restart each Linux service you change. A restart keeps tmux servers alive.

On a Linux `NEW`, inspect the effective `ExecStart` using `systemctl --user cat dev.overlord.daemon`.
If the MAIN peer is missing, write a new drop-in which resets `ExecStart`, repeats that effective line with every existing flag and peer intact, and adds `--peer MAIN=https://MAIN.TAILNET:7377`.
Ensure it sorts after other drop-ins that set `ExecStart`, then run `systemctl --user daemon-reload` and `systemctl --user restart dev.overlord.daemon`.
On the walk the new service had its own `vinc` peer and the added line also named `ceal-dev-linux`.

On the Linux `MAIN`, skip the change if the NEW peer is already configured. Otherwise inspect the effective `ExecStart` with `systemctl --user cat dev.overlord.daemon`, preserve all existing flags, add `--peer NEW=https://NEW.TAILNET:7377`, and write a new drop-in as `peer-NEW.conf` in the same folder.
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
export PATH="$HOME/.cargo/bin:$PATH"
ac --help
```

`rust-toolchain.toml` makes rustup fetch the pinned toolchain first.
`ac` lands in `~/.cargo/bin`, which must be on `PATH` in the tmux window that starts the CLI.
`NEW` needs only the CLI; the page's packages and `cargo xtask bootstrap` are for changing ac itself.
The clone is also the repository the first task works in, and it carries the `member` skill that an ac worker's prompt names.
On macOS, [check the Mac](#check-the-mac) now.
Before starting workers, stop the coding CLIs and ask the commander to run the following on `NEW` under the same OS account that runs them. Do the same before changing or withdrawing consent: a CLI writing its configuration concurrently can overwrite or be overwritten by setup.

```sh
ac slot trust setup
```

It asks separately for Codex and Claude Code, including the slot root, and records the decision maker, time, machine, CLI and decision in `AC_SLOTS/trust.json` (default `~/.cache/agent-company/slots/trust.json`). The current decision and up to 100 previous decisions per CLI are retained. An unanswered prompt makes no decision; a no leaves the CLI configuration alone. Consent covers all supported slot directories and tree paths under that root, including future slots, according to each CLI adapter. Setup can be retried after an interruption; recorded decisions are not asked again. Use `ac slot trust status` to inspect the record. To change a decision, run `ac slot trust grant codex` or `ac slot trust grant claude`; to withdraw, run `ac slot trust revoke codex` or `ac slot trust revoke claude`. Revocation removes only entries ac recorded as its own and whose trust value remains unchanged. Existing entries are left alone. Use the same `HOME`, CLI configuration overrides and `AC_SLOTS` as the worker; a different account or slot root requires its own decision. If interrupted after a CLI configuration write but before its ownership record is saved, an entry can remain unowned and revocation will leave it in place. Inspect the CLI configuration and remove that entry manually only after confirming it was created by ac.

Check that slots work there:

```sh
ac slot list
```

## Supervise a local MCP entry

On Linux install the [MCP user unit](../deploy/agent-company-mcp@.service) alongside the [watch unit](../deploy/agent-company-watch@.service) in `~/.config/systemd/user/`.
For each approved entry copy its existing arguments into `~/.config/agent-company/mcp/NAME.env` with private permissions.
Use absolute file paths and preserve the existing mode, session and loopback address.

```ini
AC_MCP_ADDRESS=127.0.0.1:4819
AC_MCP_TOKEN_FILE=/path/to/token
AC_WORKSPACE_ENDPOINT=http://127.0.0.1:4817/agent-company
AC_SESSION_CREDENTIAL=/path/to/session.key
AC_MCP_THREAD=THREAD
AC_MCP_MODE=read
```

After approval for the cutover, retire the old listener once, run `systemctl --user daemon-reload` and `systemctl --user enable --now agent-company-mcp@NAME`.
The [upgrader](../crates/ac-cli/src/workspace/upgrade.rs) cycles active units with this prefix on each release.
A manually launched bridge can keep running a deleted executable.
Add this check to the existing [watch configuration](../web/Workspace.md#show-standing-conditions) and restart its watch unit to load it.
Replace the example command path with the absolute path through `runtime/current/ac` on the same host, and substitute the matching address, token file and thread.
Use the existing reporter credential and choose a registered owner with a conversation, or omit `owner` for main.
`mcp-check` also accepts an HTTPS fixed address ending `/mcp` (or a loopback HTTP URL in an isolated route), an optional `read|write` entry mode and an optional expected session after the mode; the session compares the status viewer, and a fixed-address check proves only that checking host's approved path.

```json
{"every_seconds":120,"valid_seconds":600,"checks":[
  {"subject":"Local MCP status","owner":"OWNER","notify_main_if_unowned":true,
   "command":["/path/to/runtime/current/ac","workspace","mcp-check","127.0.0.1:4819","/path/to/token","THREAD"]}
]}
```

Run the check after each cutover and confirm the condition returns to OK through the watch settlement interval.
If the executable differs, check the unit and its arguments, then have the operator restart only that entry from the current release.
During a cutover a refused initial connection shows as unknown until the listener answers.
A sustained refusal reaches the owner after the existing watch unknown deadline (900 seconds by default) on a subsequent check.
Confirmed failures still raise attention immediately. Each open occurrence posts once, so use the latest board diagnosis before acting.
If the entry never starts listening, check its unit log. It verifies the connected read before binding, except that a controller lacking compact status leaves the authenticated endpoint available to report the upgrade diagnosis.
When that log or the local check reports compact status unavailable, upgrade the workspace controller, restart the bridge and retry with the same entry settings.
A 16 MiB check limit leaves the local read unverified. Inspect the response size separately from any workspace read limit reported by the tool.
Keep the token private and preserve the approved route.
A local pass confirms one read by the monitor. Confirm a remote read separately by asking the connected client to return a known current thread fact.
A request log, account setting or Bot-side 404 cannot establish that result.

## Remote MCP by farm name and board-approved access

The HTTP MCP entry stays `ac workspace mcp-http` on a loopback port with its token, thread and `read`/`write` mode. To reach it through a tailnet without tying the client to a machine name, use a Tailscale Service (`svc:NAME`) and let the board apply the access rule:

```sh
ac workspace mcp-http 127.0.0.1:4819 TOKEN_FILE http://127.0.0.1:4817/agent-company SESSION_CREDENTIAL THREAD read
```

1. Open the service setup decision so the service definition, tagged host, serve command and fixed URL are recorded on the board:

   ```sh
   ac tailscale service propose ENDPOINT KEY THREAD svc:ac 10000 TAILNET
   ```

   Follow its exact steps: define Service `svc:ac` with endpoint `tcp:10000` in the Tailscale Services page (or the services API with `services` scope); prepare the candidate host's approved tag identity; start and check the candidate MCP entry before advertising a handler (see **Take over the fixed address on another host** below); then on the host run the serve command below to advertise it, and approve the pending advertisement as a service host if the tailnet does not auto-approve it:

   ```sh
   sudo tailscale serve --bg --service=svc:ac --https=10000 --set-path /mcp http://127.0.0.1:4819/mcp
   ```

   The client address is always `https://ac.TAILNET:10000/mcp` (`ac tailscale url svc:ac 10000 TAILNET` prints it). Changing the serving machine does not change this address.

2. Apply the access rule through the board. The first `acl propose` with no vault credential opens an exact one-time OAuth setup decision: in Tailscale Trust credentials create an OAuth client with scopes `policy_file` (Write), `devices:posture_attributes` (Write) and `devices:core:read` (Read), then on the workspace host run the setup card's `read -rsp` recipe to send `TAILSCALE_OAUTH_CLIENT_ID` and `TAILSCALE_OAUTH_CLIENT_SECRET` on stdin to `ac vault import ac tailscale`. Answering `했다` with the vault populated opens the ACL rule decision automatically.

   ```sh
   ac tailscale acl propose ENDPOINT KEY THREAD tag:grokbot svc:ac 10000
   ```

   The decision card shows the changed policy lines before anything is sent. Selecting `적용` applies the grant `src: tag:grokbot`, `dst: svc:ac`, `ip: tcp:10000` while preserving existing `acls`, `tagOwners`, groups and the existing `tag:grokbot` rule. The update is sent with the approved ETag and `If-Match`; if another change wins first, ac does not overwrite it and opens a new decision with the newly computed diff. The OAuth secret and access token never enter the journal or board; only the vault and the API request hold them. `나중에` applies nothing.

3. Give the client the fixed URL and the token header `Authorization: Bearer TOKEN`. Keep the token in a file readable only by its owner; removing it closes the entry. From the client side check that no header and a wrong token return `401` and the right token returns the result. The existing machine-name Serve path in the operations guide remains valid for existing deployments.

### Take over the fixed address on another host

A fixed URL does not by itself make every host a provider. The serving host must have an already-approved tagged identity and service-host approval, the `tailscale serve --service=svc:ac` handler above, and a running `ac workspace mcp-http` entry with a `TOKEN_FILE` whose contents equal the client token, a credential for the same registered session, an `AC_WORKSPACE_ENDPOINT` that reaches the one authoritative workspace controller (the controller's HTTPS tailnet address when it runs on another host; loopback only when the entry runs on the controller host), and the same `AC_MCP_THREAD` and `AC_MCP_MODE` as the active entry. If the token file is absent on the new host, `mcp-http` creates a new token and the existing client gets `401`; if the endpoint points at loopback on another host, the controller is unreachable; if the thread, mode or session differs, clients read another conversation, lose tools or write as another actor.

Never copy a token, key or login from `MAIN` to `NEW` as an onboarding agent. Providing the matching token file and session credential on an additional serving host is a commander/operator step through the approved secret channel; without it the host cannot take over.

Prepare the candidate host's approved tag identity without publishing a handler, then start its entry and check it before advertising it. Tailscale may require the advertisement before a pending service host can be approved, so the order is: loopback check, then `tailscale serve --service` advertises the handler, then approve the pending advertisement if needed. Run on the candidate host with the client's expected token file, thread, mode and session (not the candidate's own newly created token); this verifies the effective session from the status viewer:

```sh
ac workspace mcp-check 127.0.0.1:4819 EXPECTED_TOKEN_FILE THREAD read|write EXPECTED_SESSION
```

Only after that passes, run the `tailscale serve --bg --service=svc:ac ...` command and approve the host in Services if your tailnet does not auto-approve it.

<!-- service-takeover -->
1. On the old host run `sudo tailscale serve drain svc:ac` to stop new connections. Keep the handler, entry and token intact.
2. From a host already authorized for the service, open a fresh connection with `ac workspace mcp-check https://ac.TAILNET:10000/mcp EXPECTED_TOKEN_FILE THREAD read|write EXPECTED_SESSION`. Choose the expected mode. Check that the candidate handled the request if other providers could answer.
3. On failure or uncertainty, restore the old host with `sudo tailscale serve advertise svc:ac`, drain the candidate, repeat the fixed-address check and stop here.
4. Only on confirmed success, wait for existing connections on the old host to finish. If unsure, defer cleanup.
5. On the old host run `sudo tailscale serve clear svc:ac`. Confirm removal in `tailscale serve status` and the Services page. Remove any separate machine-name handler with `sudo tailscale serve --https=10000 --set-path /mcp off`, then stop the old entry and remove its token copy.
<!-- /service-takeover -->

The fixed-address check sends real `initialize`, `tools/list` and `status` requests and, with the expected session, compares the status viewer. It proves that the checking host's existing path reaches an entry configured for the expected token, thread, mode and session; it cannot identify the serving host or prove another client’s path. Without the expected session argument the check does not identify the effective session; pass it for takeover. Service definitions, tags, grants, unit files and `ac tailscale url` are configuration, not connectivity. A stopped entry, a Tailscale Serve error, an unreachable controller and a policy denial can all appear as no answer; read the serving host's entry startup standard error and local watch check to separate an unreachable controller that prevented startup from a stopped entry or handler. The isolated repository tests use a loopback HTTP router; run the fixed-address command from an allowed host to observe the HTTPS/Tailscale path.

Use one authoritative workspace controller and journal. Do not point two providers at copied stores: the check cannot verify controller identity, and copied stores can split writes and request-key replay receipts. If the controller host itself stops, this procedure does not make another host provide the same journal. Rotate a token by replacing it on every serving host and updating the client; rollback requires checking every remaining handler, token copy and entry.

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

## Wake members on a timer

Install the [member service](../deploy/agent-company-member@.service) and [member timer](../deploy/agent-company-member@.timer) in `~/.config/systemd/user/`, then run `systemctl --user daemon-reload`.
Each instance is one wake that starts at most one member; enable one instance per work slot, for example `systemctl --user enable --now agent-company-member@{1..16}.timer` with `AC_SLOT_COUNT=16`.
An instance starts a member only while a slot is free and the ready tasks outnumber the members still starting (a started member has taken its task off the ready list), so a machine runs as many members at once as it has slots and ready work.
A started member counts as starting only until it takes one of the tasks it was woken for or five minutes pass, so a new ready task never waits a full cycle behind a member that already has its own.
A wake that cannot get the cron lock within a minute prints `act: lock_busy` and ends; every other wake prints how many ready and `stopped` tasks it saw (running or waiting for a correction under the wake's account, including ones a live member is working on) and how many members are `live` or still `pending`.
Stopped work is resumed only while no member is live, so a `stopped` count that stays above zero while `live` is zero means the resume itself is failing.
Set `AC_SLOT_COUNT` in `~/.config/agent-company/member.env` (the service reads it) when the machine's slot count differs.

To move a machine from the old single timer to the instances, in this order, with zsh or bash from the repository root (the braces do not expand in dash), and with `AC_SLOT_COUNT=N` as a line in `member.env` when N is not 16:

```bash
systemctl --user disable --now agent-company-member.timer
systemctl --user stop agent-company-member.service # or wait for a running wake to end
rm ~/.config/systemd/user/agent-company-member.service ~/.config/systemd/user/agent-company-member.timer
cp deploy/agent-company-member@.service deploy/agent-company-member@.timer ~/.config/systemd/user/
systemctl --user daemon-reload
systemctl --user enable --now agent-company-member@{1..16}.timer
systemctl --user list-timers 'agent-company-member@*'
```

## Let NEW start workers itself

Enroll `NEW` once for [peer starts](<../crates/ac-cli/src/workspace/worker/Worker Contract.md#peer-starts>): an SSH key on `NEW` restricted on `MAIN` to `ac worker pull … --host NEW`, and a timer on `NEW` that runs `ac worker peer` every thirty seconds.
Main installs both; after that the commander's seat switch turns pickup on and off for every machine, and no key or login leaves `MAIN` except each started worker's own key.
For OpenCode on `NEW`, put the [model pair](<../crates/ac-cli/src/workspace/worker/Worker Contract.md#automatic-opencode-model-pair>) in that timer's environment; without it the controller never lets `NEW` pick OpenCode.
The steps below remain the manual fallback and the way to try a machine before enrolling it.

## Start the session and register it

`ac worker start` and `ac worker pass` start a window through the overlord of the machine they run on and write the credential into that machine's workspace store, so they cannot start a session on `NEW` from `MAIN`; [peer starts](#let-new-start-workers-itself) do it from `NEW`, and the steps below do by hand what they do.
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
On `MAIN`, `ac workspace reach ENDPOINT KEY NEW` shows the same session as not registered, with its provider session and whether its identity is exact enough to receive input.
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

Write the ac part of the prompt that `ac worker start` would write (the member skill carries the rest), then type one line to the idle session.

```sh
mkdir -p "$TREE/.worker"
cat > "$TREE/.worker/prompt.txt" <<EOF
You are worker session SESSION of the workspace of the repository checked out at $TREE, started for task TASK. AC is $HOME/.cargo/bin/ac, ENDPOINT is ENDPOINT, KEY is $HOME/.local/share/agent-company/credentials/SESSION.key and TASK is TASK.
Write request files in $TREE/.worker.
Carry it out with the member skill, .agents/skills/member/SKILL.md in this checkout.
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

## macOS and the seat loop

A Mac can be a worker while the workspace controller stays on `MAIN`.
The Mac runs Overlord as a LaunchAgent.
The controller reads the [peer survey](<../crates/ac-cli/src/workspace/worker/Worker Contract.md#peer-readings>) and owns the journal.
A fresh survey shows availability. An enrolled Mac starts its own workers through [peer starts](<../crates/ac-cli/src/workspace/worker/Worker Contract.md#peer-starts>).

### Check the Mac

Run these checks in the worker's tmux shell with the installed CLIs and their runtimes on PATH.
If you use a Node version manager, select the version before installing the LaunchAgent.
An SSH shell may have a different PATH.

```sh
export PATH="$HOME/.cargo/bin:$PATH"
export AC_OVERLORD=http://127.0.0.1:7378
command -v ac
command -v codex
command -v node
command -v opencode
launchctl print "gui/$(id -u)/dev.overlord.daemon" | grep -E '^[[:space:]]+(program|state|path) ='
curl -fsS -H 'x-overlord: ac' "$AC_OVERLORD/api/peers" | jq '{self, peers: [.peers[].name]}'
ac worker survey | jq '.agents | {codex, opencode} | map_values({profile, observer, configured})'
```

Expect the user-built `~/.cargo/bin/ac`, a running user service and the intended peer.
Check the reverse peer listing on `MAIN`.
Use the actual service label throughout if the installation overrides the default.

If a recognized CLI has `configured: false`, check its enabled flag, local account selection and model in [automatic rotation](<../crates/ac-cli/src/workspace/worker/Worker Contract.md#automatic-rotation>).
A manual start can work while automatic selection is disabled.
Keep account choices local and preserve explicit exclusions.
`ac slot trust status` describes folder trust for Codex and Claude Code.
[OpenCode](<design/Worker Sessions.md>) has no folder trust entry.
Verify actual work through the session's take, report and slot release.

### If the Mac hosts the controller

The seat loop runs inside the workspace server and needs no separate timer.
Use a user LaunchAgent for that server with its own store.
Set `AC_SEAT_KEY` and `AC_WORKER_RESUME_KEY` to the current main credential path on that controller.
Set `AC_SEAT_TARGET` and `AC_WORKER_RESUME_TARGET` to a live local tmux pane and set `AC_SLOT_COUNT` to the agreed capacity.
Check the target again after restarting tmux.
The commander controls automatic starts in **Settings → Seat loop**.
Check for `seat_start: true` on a real task for that machine and CLI, then follow the worker through its report and slot release.
**In use** also requires current fitness and a recent successful loop check. A manual start or a test report alone cannot establish it.

### Undo on macOS

Follow the [session and slot cleanup](#undo) first.
If this installation created the LaunchAgent, unload only that agent with `launchctl bootout "gui/$(id -u)/dev.overlord.daemon"` before removing its plist and installed binary.
For an upgrade, restore the previous binary and any changed plist from the saved installation.
Reload a restored plist with `launchctl bootstrap "gui/$(id -u)" "$HOME/Library/LaunchAgents/dev.overlord.daemon.plist"` after unloading its changed version.
For a binary-only rollback, use `launchctl kickstart -k "gui/$(id -u)/dev.overlord.daemon"`.
Repeat the service and peer checks above and confirm the other machine still sees the intended peers.

## What does not exist yet

These gaps required the manual steps named below for the remote handoff.

| Missing | Bridge used | Where |
|---|---|---|
| `ac worker start` and `pass` for another machine's window: they use the local `AC_OVERLORD`, local tmux, local slots and the local store's `administration.key` | Enroll the machine for peer starts, or start the CLI by hand and register it as the commander with `register`, `grant` and `assign` | [Let NEW start workers itself](#let-new-start-workers-itself) |
| Delivering a credential to another machine | Peer starts return each started worker's key over the enrolled SSH command; by hand, the commander pipes a key minted for that one session over `ssh` | [Start the session and register it](#start-the-session-and-register-it) |
| One command that checks a machine against this page | `ac workspace init --check` reports each drifted or missing setting with where it is written and the exact fix | [Check the machine](#check-the-machine) |

The delivery itself needs no bridge: the controller reads overlord's peer list and types into another machine's window through that peer's overlord, so the task prompt above still goes by hand once for a hand-started session, and later input to it is delivered.

## Undo

First record which paths, service, serve mapping and trust entry this installation actually created; do not remove pre-existing files or shared resources.
After the session finishes, close only its tmux session, release its slot by token, and have main revoke the session's grant.
Remove the session's newly minted credential on `NEW`.

On macOS, use [Undo on macOS](#undo-on-macos) for the service steps.
On Linux, if this walk created the overlord service and its executable, disable that service and remove only the unit, peer drop-in and executable it created; reload systemd.
Remove the `7377` Tailscale serve mapping only if this walk created it and it is not shared.
Remove the new clones, `ac` binary and slot data only after checking they contain no later work or data in use.
If the commander approved Codex trust, remove only the corresponding checkout's trust table from `~/.codex/config.toml` after confirming it is the entry this walk added.
On a Linux `MAIN`, remove only the new peer drop-in, reload systemd and restart overlord; retain existing drop-ins and do not restart the workspace.
The pinned rustup toolchain and npm cache may be shared and should stay unless their owner confirms they are unused.

A later `./install.sh` also replaces the executable resolved as `ac` on PATH, using a same-directory atomic rename. The prior executable and its PATH location are saved in the upgrade backup as `path-ac` and `path-ac-location`; the account running the upgrade must be able to write that directory. If PATH has no executable `ac`, install one before relying on the reply hook.
