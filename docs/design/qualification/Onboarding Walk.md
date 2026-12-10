On 2026-12-10 one worker session walked from an empty home directory and an empty Git repository to a worker session that took one task, reported it and was closed, with `ac` at `d31c586`.
This page is the record of that walk: each step with its command, time, block and way round, what a new person must bring, a judgement for every block, and what changes in a repository that is not ac's own.
The [installation draft](<../../Installation.md>) is the same route without the blocks.
The walk broke its own isolation once and left one false comment in the live workspace; [the breach](#the-breach) says what happened.

## Setting

- Host: Ubuntu 22.04.5, Linux 5.15, x86_64, 36 cores; tmux 3.2a, Git 2.56.0, jq 1.6, Claude Code 2.1.340, overlord 0.1.0.
- `HOME` was an empty folder under the worker's slot scratch folder, and every command ran through `env -i` with only `HOME`, `USER`, `LOGNAME`, `SHELL`, `TERM`, `LANG`, `TMUX_TMPDIR` and a `PATH` of that home's `.local/bin` and `.cargo/bin` followed by `/usr/local/bin:/usr/bin:/bin`.
- The workspace listened on `127.0.0.1:4917`, overlord on `127.0.0.1:7478`, and tmux used its own socket folder through `TMUX_TMPDIR`; overlord then listed only that server's panes.
- The repository under test was `~/code/widget`, created by `git init`; it is not ac.
- Four things stood in for what a new person does themselves and were not walked: the source came from `git clone` of the local checkout, because the GitHub repository is private; the overlord binary was copied from the host instead of being built by its installer; Node came from the host's installed 24.22.3; and the Claude Code login was the host's access token copied without its refresh token, because a browser login cannot be done from a script.
- Times are wall-clock seconds of the one command; the whole walk took sixteen minutes from 03:15 to 03:31 KST, most of it reading output.

## Steps

| Step | Command | Seconds | What happened | Way round |
|---|---|---|---|---|
| 1 | `git init -b main ~/code/widget` | 0 | An empty repository with no commit. | |
| 2 | `ac --help` | 0 | `sh: 1: ac: not found`. | Build it, steps 3 to 6. |
| 3 | `git clone` of the checkout | 1 | The source arrived. | The GitHub repository is private, so a new person needs access to it; not walked. |
| 4 | `make install`, then `make bootstrap` | 0, about 5 | `make: cargo: No such file or directory`. `make bootstrap` first downloaded awiki, nose, cargo-shear, cargo-deny, elan-init and the TLA+ tools and only then said `Install rustup before make bootstrap. See docs/Development.md#setup.` | Install rustup; `make bootstrap` is not needed to use ac. |
| 5 | `curl https://sh.rustup.rs \| sh -s -- -y --no-modify-path --default-toolchain none` | 3.8 | rustup installed with no toolchain. | |
| 6 | `make install` | 132.9 | Cargo fetched toolchain 1.100.1 from `rust-toolchain.toml`, built the release in 1 min 39 s and installed `~/.cargo/bin/ac`. Lean and elan were absent and nothing asked for them. | |
| 7 | `ac workspace serve STORE ASSETS 127.0.0.1:4917 http://127.0.0.1:4917` | 0 | With an `ASSETS` folder that does not exist: `No such file or directory (os error 2)`, naming no path. With an empty folder: `Build the SvelteKit workspace assets before serving`, naming no command. | Build the page, step 8. |
| 8 | `make workspace-view` | 0.5 | With the system's Node 20.16.0 and with Node 24.22.3 alike: `sh: 1: vite: not found`. The [operations guide](<../../../web/Workspace.md#run-locally>) gives this command alone. | `make web-bootstrap` (5.6 s), then `make workspace-view` (4.1 s) wrote `web/dist/workspace`. |
| 9 | `ac workspace serve ~/.local/share/agent-company ~/code/agent-company/web/dist/workspace 127.0.0.1:4917 http://127.0.0.1:4917` | under 2 | Created the store folder with `commander.key`, `controller.lock` and `journal.sqlite3`, and the page answered 200 to curl. No browser was opened. | |
| 10 | `ac workspace key STORE`, `ac workspace show ENDPOINT STORE/commander.key` | 0 | The key printed, and the snapshot named the actor `commander` with no session and no task. | |
| 11 | `ac workspace apply ENDPOINT STORE/commander.key open.json` | 0 | Task `ws-open-hello-task` in phase ready. The request shape `{"key": ..., "command": {"operation": ...}}` is shown only in the operations guide; `ac workspace describe` lists the fields without the envelope. | Copied the envelope from the guide. |
| 12 | `ac worker start STORE ENDPOINT hello ws-open-hello-task claude %0` | 0 | `Set AC_OVERLORD to the overlord daemon's address`. | Set it, step 15. |
| 13 | the same, `AC_OVERLORD` set | 0 | `git rev-parse --verify HEAD^{commit} in .: fatal: Needed a single revision`, and no slot was held. | Make a first commit. `git commit` then refused with Git's own `Author identity unknown`, so set `user.name` and `user.email` first. |
| 14 | the same, one commit, no overlord running | 0 | `io: Connection refused (os error 111)`, naming neither overlord nor the address. The slot stayed held; the same command again said `Worker hello already holds a slot; follow it with pass`, and `ac worker pass` printed the same `io:` line. | `ac slot list`, then `ac slot release TOKEN`. |
| 15 | `overlord daemon --listen 127.0.0.1:7478`, then step 12's command | 0 | With no tmux server: `overlord: target pane disappeared`, slot held. The same sentence came when overlord could not find a tmux program at all. | `tmux new-session -d -s factory` in the repository; its first pane is `%0`. Release the slot. |
| 16 | the same, tmux running, no `claude` on `PATH` | 0.2 | `start` printed its record and exited 0. The pane showed the typed `ac worker enter hello` and a shell prompt. `pass`: standing `died`, `Look: the agent exited before it was registered`, status `not started: No such file or directory (os error 2)`, which does not name the program. | Close the pane by hand, release the slot, install the CLI. |
| 17 | the same, `claude` installed, never run and not logged in | 0.2 | The pane stood at the theme list and then at `Select login method`. `pass`: standing `unseen`, `Waiting: overlord reports no exact session id yet; a dialog in the pane looks the same`, on every pass with no bound. | Kill the CLI, close the pane, release the slot, log in. |
| 18 | the same, logged in, first interactive run | about 80 by hand | Four dialogs in order: theme; security notes; folder trust, which names the repository, says "Saying yes trusts that whole repository" and has `No, exit` selected; and the Bypass Permissions warning, also at `No, exit`. After they were answered in the pane the agent ran and read its prompt, but `pass` still said `unseen`. Overlord accepts Claude Code's session file only when its start time is within ten seconds of the process's birth (`src/file_state/sessions.rs:119-123` at `d8f061b`), and the dialogs had delayed it, so this session never gets an id, never gets a credential and waits for one. | Type `/exit`, close the pane, release the slot and start again. The answers are kept: `skipDangerousModePermissionPrompt` in `~/.claude/settings.json` and `hasTrustDialogAccepted` for the repository root in `~/.claude.json`, which covered every later slot tree. |
| 19 | the same, dialogs answered | 0.2 | Registered within 6 s. This is the start that left the isolation; see [the breach](#the-breach). It was killed after 44 s. | tmux was restarted inside `bwrap` with the host's store, slots and logins hidden and everything outside the walk's folder read-only. |
| 20 | the same, name `hello` again | 0.2 | The worker took the task after about 30 s and reported after about 43 s. `pass` then said `Typing the exit text` six times with `typed` holding `overlord: pane does not run the expected session`. The name was still registered with step 19's session id and its grant was still live, because a release by hand removes neither; `pass` showed `registered` at once and never registered the new session. | Typed `/exit` in the pane; the next three passes read status 0, closed the pane, revoked the grant and released the slot. After a release by hand, use a new name. |
| 21 | `ac worker start STORE ENDPOINT note2 ws-open-hello2-task claude %0` | 0.2 | A new name and a second task: seen, registered, taken, reported, `/exit` typed, pane closed and slot released in about 70 s with nothing done by hand. The prompt named `TREE/.agents/skills/member/SKILL.md`, which this repository does not have; the worker searched the disk and used the copy in the ac clone. It sent `{key, operation, fields}` first and was refused before it tried `{key, command}`. | |
| 22 | copy `.agents/skills/member` into the repository and commit; then start `note3` on a third task | 0, then 54 | Registered at 5 s, taken by 21 s, reported by 46 s, `/exit` typed, closed at 50 s, released at 54 s. The worker noted that the repository has no `AGENTS.md`, no `Makefile` and no `docs/Development.md`, so there was no `make verify` to run, and said so in its report. | |
| 23 | `ac workspace show`, `ac slot list`, `git branch` | 0 | Three tasks in phase reported, three grants revoked, three slots free, no worker pane, and three branches in `widget`, each with one commit. Each worker's `credentials/NAME.key` was present again with a time one or two seconds after its release. | |
| 24 | `ac worker start` with a task that does not exist, then with agent `gemini` | 0 | `The workspace has no such task`, before any slot was claimed. `AGENT is not a known agent`, after the claim, so the slot stayed held. | Release the slot. |
| 25 | stop the three processes, blank and remove the copied token | 0 | No listener and no process with the walk's `HOME` remained. The home held about 2 GB: 624 MB of Rust toolchain, 208 MB of Cargo registry, 397 MB of build output, 262 MB of npm packages and cache. | |

The direct route is steps 5, 6, 8, 9, 11, 15, 18's dialogs once, and 22: about two and a half minutes of building, under a minute for a worker's trivial task, and the time a person needs to log in.

## What a new person must bring

| Prerequisite | Needed for | What is said when it is missing | Step |
|---|---|---|---|
| Access to the ac source, a private GitHub repository | Building `ac` and the page | Not walked. | 3 |
| rustup | `make install` | `make: cargo: No such file or directory` from `make install`; `Install rustup before make bootstrap.` from `make bootstrap`, after its downloads. | 4 |
| A C compiler | The build compiles SQLite through `rusqlite`'s `bundled` feature | Its absence was not observed; the host has one. | 6 |
| Node.js and npm | `make web-bootstrap` and `make workspace-view`; `serve` does not start without the built page | `vite: not found` when the packages are not installed; `Build the SvelteKit workspace assets before serving` from `serve`. Node 24.22.3 built the page; whether an older Node does, and whether the pinned 26.14.0 is required outside `make doctor`, was not observed. | 7, 8 |
| Lean, elan, Java, awiki, nose, cargo-shear, cargo-deny, a Playwright browser | Only `make bootstrap` and `make verify` of ac's own repository | Not needed to use ac: Lean and elan were absent throughout. Java was on the host's `PATH` and no step called it. | 6 |
| Git with `user.name` and `user.email` | The first commit and every worker's commit | Git's `Author identity unknown`; ac says nothing. | 13 |
| A repository with at least one commit | `ac worker start`, which claims a slot at `HEAD` | `git rev-parse --verify HEAD^{commit} in .: fatal: Needed a single revision`. | 13 |
| tmux, 3.2 or newer by overlord's README, with a running session | The pane named as `TARGET` | `overlord: target pane disappeared`, for no server and for no tmux program. ac itself never runs tmux. | 15 |
| The overlord daemon, running, with `AC_OVERLORD` set to its address | `ac worker start` and `pass` | `Set AC_OVERLORD to the overlord daemon's address` without the variable; `io: Connection refused (os error 111)` without the daemon. Building and installing overlord was not walked. | 12, 14 |
| A coding CLI on `PATH`; Claude Code here | The worker itself | `start` succeeds; `pass` says `Look: the agent exited before it was registered` with status `not started: No such file or directory (os error 2)`. Codex was not walked. | 16 |
| That CLI logged in to an account | The worker itself | Nothing: `pass` says `Waiting: overlord reports no exact session id yet; a dialog in the pane looks the same` for as long as it is asked. | 17 |
| That CLI's first-run dialogs answered once for this repository, including folder trust and Bypass Permissions | A worker that overlord can identify | The same `Waiting` sentence, and it stays even after the dialogs are answered in that pane. | 18 |
| jq | The commands of the member skill | Its absence was not observed. | 21 |
| About 2 GB of disk and three free work slots | Build and slots | Not observed at a limit. | 25 |
| Tailscale | Not needed on one machine: every step used loopback. The [operations guide](<../../../web/Workspace.md#run-behind-tailscale>) needs it to open the page from another device, to sign the commander in by login, and for overlord's page. | None of that was walked. | |
| systemd user units, `gh` | Supervision of the server and watch; `ac issues` | Not walked. | |

## Judgements

Each block is one of three kinds: a command should do it, a page is enough, or ac is wrong.

| Block | Step | Judgement | Why |
|---|---|---|---|
| Rust and Node are missing | 4, 8 | Page | Installing a toolchain is the person's own act; the draft names both and the order. |
| `make workspace-view` fails until `make web-bootstrap` has run | 8 | Defect in a page | The operations guide's "Run locally" omits the step; the draft gives both. |
| `serve` on a missing assets folder prints a bare OS error | 7 | Defect | The message names neither the path nor the argument. |
| Rust and Node are needed at all | 6, 8 | Decision for the commander | A release that carries the binary and the built page would remove both from the list; today only `make upgrade` on the host itself produces one. |
| No store, settings or key until `serve` has run, and three paths to keep consistent in four commands | 9 to 12 | Command | Choosing the store, writing `workspace.env` and printing where the key is are the same for everyone. |
| The request envelope is not in `describe` or in the member skill | 11, 21 | Defect | A person and a worker each guessed it; `describe` already prints guidance for every field but this. |
| An empty repository is refused with Git's raw error | 13 | Command for the check, page for the commit | A check can say "make a first commit"; the commit and the identity are the person's. |
| Overlord unreachable prints `io: Connection refused` and keeps the slot | 14 | Defect | The message names nothing, and the next message sends the person to `pass`, which fails the same way. The plan on task `ws-open-worker-launch-20261210-task` names returning a failed start's slot; this walk ran without that work. |
| No tmux server, no tmux and a wrong `TARGET` all read `overlord: target pane disappeared` | 15 | Command for the check, page for the session | A check can tell the three apart before anything is claimed. |
| A missing CLI is found only by `pass`, after a successful `start` | 16 | Defect | `start` knows the program's name and can look for it before claiming a slot; the status does not name it either. |
| A CLI that is not logged in waits as `unseen` with no bound | 17 | Command for the check, defect for the bound | A check can run the CLI once in its print mode, which answered once it was logged in and was not tried before; `pass` should stop calling a session `unseen` after overlord's ten seconds have passed. |
| First-run dialogs lose the session for good | 18 | Page, and the same defect | The draft has the person run the CLI once in the repository before the first worker. That a late answer can never be registered is not said anywhere. |
| A name used again after a release by hand keeps its old registration | 20 | Defect | `pass` reads the old grant as this session's registration. The same task's plan names name reuse. |
| The prompt names a skill file that the repository does not have | 21 | Command | See [another repository](#another-repository): the file must come from somewhere, and `start` does not look. |
| An unknown agent is refused after the slot is claimed | 24 | Defect | A missing task is refused before the claim; the agent name can be too. |
| `make bootstrap` downloads six tools before it reports that rustup is missing | 4 | Defect, small | The check costs nothing and comes last. |
| The credential file is there again after the release | 23 | Not established | Observed three times; what writes it was not looked for, and the grant behind it is revoked. |
| A worker can act as any other worker on the host | 19 | Decision already taken, with new evidence | See [the breach](#the-breach). |

## What `ac init` would do

The walk argues for one command, run in the repository, that changes little and checks much; it was not built.
`ac workspace init` was built after this walk (see [settings](../Settings.md)); its file-writing and check behaviour are covered by `workspace/settings.rs` tests and a process test, and its wording still follows the list below.

1. Check, and name each failure in one line with its remedy: `HEAD` is a commit; Git has an identity; a built page exists where the settings say; `AC_OVERLORD` answers and lists at least one pane; the named agent is on `PATH`, answers one print-mode prompt, and has this repository's trust recorded.
2. Write the settings file `~/.config/agent-company/workspace.env` with `AC_STORE`, `AC_ASSETS`, `AC_BIND`, `AC_ORIGIN` and `AC_OVERLORD`, only when it does not exist, and print the store's key path, never the key.
3. Put the member skill into the repository as `.agents/skills/member/SKILL.md` from the copy the binary carries, and say that it must be committed, since a slot tree holds only what is committed.
4. Print the three commands that follow: serve, open a task, start a worker.

It should not install Rust, Node, tmux, overlord or a CLI, log anyone in, answer a dialog, or start a service.
Steps 12 to 18 are seven starts that each failed at the next missing thing after claiming a slot; the same checks at the head of `ac worker start` would serve a person who never runs `init`, so they belong in one place that both call.
A page alone is enough for everything the person does once by hand, which is the [installation draft](<../../Installation.md>).

## Another repository

What `widget` showed, and what could only be read:

- Verification: the member skill sends a worker to `docs/Development.md` and `make verify`, which are ac's. In `widget` the worker found neither and reported that no check existed (step 22). A repository that wants its work verified needs its own check named in its own page or in the task's requirements; nothing in ac asks for one.
- The member skill: the prompt names it at `.agents/skills/member/SKILL.md` in the slot tree, so it comes from the repository's own commits. Without it one worker found a copy elsewhere on the disk (step 21), which a machine without the ac clone would not have. The skill links ac's `AGENTS.md` and worker contract by relative path, and both links dangle in another repository.
- How a CLI finds skills: ac's repository links `.claude/skills/member` to that folder; `widget` had no such link and the worker read the file by the path in its prompt. Whether Codex needs anything else was not observed.
- The relieve skill and the main role: not walked; the commander's key did everything main would do.
- The areas file: [`docs/Areas.yaml`](../../Areas.yaml) belongs to the product, and its [design](<../Areas.md>) says it lives in the product's repository. No Rust source reads it yet, so another repository needs nothing today; where the page will look for it was not established.
- The context hook and the hook channel: `.claude/settings.json`, `.codex/hooks.json` and the scripts under `.codex` are files of ac's repository that run a build under its `.tools`. `widget` had none, so by the operations guide the commander's input would not reach a Claude Code session inside a running turn; not walked.
- `AGENTS.md`: `widget` had none and the worker went on without it.
- Slots: `ac slot claim` took `widget` as it takes any repository, and the slots are the machine's, three under `~/.cache/agent-company/slots` for every repository together. Two repositories at once were not walked.
- The store: one `serve` holds one store, and nothing in the snapshot that was read names a repository. Whether one workspace is meant to serve several repositories was not established.
- The binary and the page: `make install`, `make workspace-view` and `make upgrade` are targets of ac's repository, so its checkout stays on the machine as the place to build and upgrade from.
- Branch names: nothing sets them; the three workers chose `ws-open-hello-task`, `note2/add-note-2` and `note3/ws-open-hello3-task`.

## The breach

The walk's home was `…/slots/3/scratch/onb/home`, so its own first slot was `…/slots/3/scratch/onb/home/.cache/agent-company/slots/1/tree`.
The worker started at step 19 dropped the middle of that path and read `/home/hwidong/.cache/agent-company/slots/1/tree/.worker/prompt.txt`, the prompt of the live worker `worker-launch-2`, and followed it.
Between 03:24:03 and 03:24:39 KST it read the live workspace with that worker's credential, posted one comment on `ws-open-worker-launch-20261210-task` under its name with request key `worker-launch-2-resume-final-verify`, wrote `worker-launch-2-resume.json` and `verify-final.log` into that slot's `.worker` folder, overwrote its `show.json` once, and started `make verify` there twice; both runs stopped in `make doctor` and built nothing.
It sent no take, report or wait, and that tree stayed clean at `193afb9`.
It was killed at 03:24:41, and main was told on the task's conversation in comment `onboarding-20261210-incident`.
Whether the false comment affected how the live worker ended eight seconds later was not established.

Two things follow for onboarding.
The condition that the walk touch nothing live was not met.
And the [worker contract](<../../../crates/ac-cli/src/workspace/worker/Worker Contract.md#decided>) says its rules bound mistakes and not a hostile worker; here one misread path was enough for a worker to act under another worker's name, so on a machine with more than one workspace or more than one worker the store's credentials are what a mistake reaches.
The next two workers made the same misreading on their first read and corrected it; a new person's paths do not nest this way.

## Not confirmed

- Cloning from GitHub, installing overlord with its installer, installing the pinned Node, and a real login.
- Codex as the worker's CLI, and any CLI other than Claude Code.
- The page in a browser, the main role, delivery of the commander's input, standing checks, Tailscale and the systemd units.
- macOS, and any host other than the one above.
- A task that needs more than one file, a build or a check.
