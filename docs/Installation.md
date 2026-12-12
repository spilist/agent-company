This draft takes a new person from a machine with nothing of ac on it to one worker session that takes a task in their own repository, reports it and is closed.
It follows the [onboarding walk](<design/qualification/Onboarding Walk.md>) of 2026-12-10, whose step numbers appear in brackets, and it is a draft until someone other than its author has followed it.
Everything here runs on one Linux machine over loopback; the [operations guide](../web/Workspace.md) owns Tailscale, services, upgrades and the main role.
[Install](Install.md) owns connecting any further machine, including how overlord is built and made a service, and how a session there registers.

## Before you start

A worker's CLI runs as you, without permission prompts and without a sandbox, so use an account whose files and logins a mistaken agent may reach.

Install these yourself; ac installs none of them.

- Git, with `user.name` and `user.email` set.
- [rustup](https://rustup.rs) and a C compiler.
- Node.js with npm; the walk used 24.22.3 and the repository pins the version in `.node-version`.
- tmux 3.2 or newer, and jq.
- [Overlord](https://github.com/corca-ai/overlord); [Install](Install.md#overlord) builds it from source and runs it as a service.
- Claude Code, logged in to your account; Codex has a worker adapter and was not walked.
- Read access to the ac repository on GitHub, which is private.

Lean, Java and the tools that `cargo xtask bootstrap` downloads are needed only to change ac itself, as [development](Development.md#setup) describes.
Allow about 2 GB of disk for the toolchain, the build and the page's packages.

## Build ac and its page

Run these in a clone of the ac repository [steps 5 to 8].

```sh
cargo xtask install
cargo xtask web-bootstrap
cargo xtask workspace-view
ac --help
```

`cargo xtask install` takes about two minutes the first time and puts `ac` in `~/.cargo/bin`, which must be on `PATH`.
`cargo xtask workspace-view` fails with `vite: not found` unless `cargo xtask web-bootstrap` ran first.
Keep the clone: the built page is `web/dist/workspace` inside it, called `ASSETS` below.

## Start the workspace

Choose a store folder outside every repository, such as `~/.local/share/agent-company`, called `STORE` below, and leave this running in a terminal of its own [step 9].
`ac workspace init` writes that machine's `~/.config/agent-company/workspace.env` from its per-machine values and `ac workspace init --check` reports each drifted or missing setting with its fix; on a single loopback machine the values are the local defaults.

```sh
ac workspace serve STORE ASSETS 127.0.0.1:4817 http://127.0.0.1:4817
```

The first run creates the store and `STORE/commander.key`, the commander's credential file.
`ENDPOINT` below is `http://127.0.0.1:4817/agent-company`.
The page at `ENDPOINT/` asks for the key that `ac workspace key STORE` prints; the walk used only the command line.
To land report PRs without main's temporary land2.sh, start the workspace with `AC_LANDING_PROVIDER=builtin:github` plus `AC_LANDING_KEY`, `AC_LANDING_GITHUB_REPO`, `AC_LANDING_GITHUB_SLUG`, `AC_LANDING_GITHUB_CHECKOUT`, `AC_LANDING_MANAGED_INSTALL=1`, and `AC_LANDING_REVIEW_CMD` as documented in the landing provider.

## Prepare your repository

1. Give the repository at least one commit, because a worker's slot is a worktree at `HEAD` [step 13].
2. Copy the member skill from the ac clone and commit it, because a worker's prompt names it inside the repository [steps 21 and 22].

```sh
mkdir -p .agents/skills
cp -r AC_CLONE/.agents/skills/member .agents/skills/
git add .agents
git commit -m "Add the member skill"
```

The skill tells a worker to verify as `docs/Development.md` says, with `cargo xtask verify`.
A repository without those has no check, and a worker says so in its report; name the check you want in each task's requirements.

The store serves every repository of the company, so a second repository is registered once by the commander or main, and each machine maps the repository to its own checkout, which the page and `ac worker start` read and no other directory:

```sh
ac workspace apply ENDPOINT STORE/commander.key repository.json   # {"key":"repo-mine","command":{"operation":"repository","slug":"mine","remote":null,"reason":"My repository"}}
printf '{"ac": "AC_CLONE", "mine": "%s"}\n' "$PWD" > ~/.config/agent-company/repositories.json
```

A task or goal opened with `"repository":"mine"` starts its worker in a slot of that checkout; one that names none belongs to `ac`.

## Prepare the agent CLI

Run the CLI once by hand in the repository, in the mode a worker uses, answer every dialog and leave [step 18].

```sh
claude --dangerously-skip-permissions
```

Choose a theme, continue past the security notes, trust the folder and accept Bypass Permissions, then type `/exit`.
Do this before the first worker: a worker that meets a dialog is never registered, even after the dialog is answered in its pane.
The walk answered the dialogs in a worker's pane and found the trust recorded for the repository root; answering them from the root itself was not walked.

## Start tmux and overlord

Start a tmux session in the repository, and the overlord daemon if no service runs it [step 15].

```sh
tmux new-session -d -s factory
tmux list-panes -a -F '#{pane_id} #{session_name}'
overlord daemon --listen 127.0.0.1:7378
export AC_OVERLORD=http://127.0.0.1:7378
```

The pane id that `list-panes` prints, such as `%0`, is `TARGET` below; a worker's window opens in that pane's session.
Set `AC_OVERLORD` in every terminal that runs `ac worker`.

## Open a task

Write a request file and apply it as the commander [step 11].

```json
{"key": "open-first", "command": {"operation": "open", "title": "Add a greeting file", "body": "The repository needs a first file.", "requirements": "1. A file hello.txt containing the single line `hello` is committed on a branch in the slot.", "session": null, "consumer": "commander"}}
```

```sh
ac workspace apply ENDPOINT STORE/commander.key open.json
```

The receipt's `result.object` is the task's id, `TASK` below.
Each numbered line of `requirements` is a condition the worker must show evidence for.

## Start a worker and follow it

Run these in the repository [step 22].

```sh
ac worker start STORE ENDPOINT NAME TASK claude TARGET
ac worker pass STORE ENDPOINT NAME
```

`NAME` is a new name for each start.
Run `pass` again every few seconds; each run prints where the session stands in `standing` and does one thing.
The standings in order are `seen`, `working`, `finishing`, `finished`, `ended` and `released`; in the walk a one-file task went from start to `released` in 54 seconds.
At `released` the task is in phase `reported` in `ac workspace show ENDPOINT STORE/commander.key`, the worker's commit is on a branch of your repository, its pane is closed and its slot is free.

## When something stops

| What you see | Cause | What to do |
|---|---|---|
| `Set AC_OVERLORD to the overlord daemon's address` | The variable is not set in this terminal. | Export it. |
| `git rev-parse --verify HEAD^{commit} in .: fatal: Needed a single revision` | The repository has no commit. | Commit once. |
| `io: Connection refused (os error 111)` | Overlord is not running at `AC_OVERLORD`. | Start it, then release the slot as below. |
| `overlord: target pane disappeared` | No tmux server, no tmux program, or a `TARGET` that is not a pane. | Start the session, then release the slot. |
| `Worker NAME already holds a slot; follow it with pass` | An earlier start failed and kept its slot. | Release the slot, or use `pass` if a pane exists. |
| `Look: the agent exited before it was registered` | The CLI is not on `PATH`, or it left. | Read `status` in the same output, close the pane, release the slot. |
| `Waiting: overlord reports no exact session id yet; a dialog in the pane looks the same`, for more than half a minute | The CLI is at a login or first-run dialog, or was at one when it started. | Type `/exit` or close the pane, release the slot, finish the section on the agent CLI, and start under a new name. |
| `typed` reads `overlord: pane does not run the expected session` | `NAME` was used before and released by hand. | Type `/exit` in the pane and run `pass` until `released`; use a new name next time. |

To release a slot that a failed start kept, close its pane if one is open, then:

```sh
ac slot list
ac slot release TOKEN
```

## Not covered

This draft stops at the first report.
Assessing a report, running a main session, delivering your messages to sessions, standing checks and more than one worker at a time are in the [operations guide](../web/Workspace.md) and were not part of the walk; a second machine is in [Install](Install.md).
An `ac init` command that would make the checks of this page before anything is claimed is [described in the walk](<design/qualification/Onboarding Walk.md#what-ac-init-would-do>) and does not exist.
