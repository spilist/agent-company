The live SvelteKit workspace connects the commander and delegated sessions to requests, target conversations, independent evidence, technical assessments and adopted knowledge.
Its [workspace contract](<../crates/ac-cli/src/workspace/Workspace Contract.md>) owns persistence, authority, session pickup and recovery semantics.

## Run locally

Build with the repository's pinned toolchain:

```sh
cargo xtask web-bootstrap # first time only; not while workers link to this checkout
cargo xtask workspace-view
cargo xtask install
ac workspace serve "$STORE" "$PWD/web/dist/workspace" 127.0.0.1:4817 http://127.0.0.1:4817
```

Open `http://127.0.0.1:4817/agent-company/` and enter the value printed by `ac workspace key "$STORE"`.
Register an existing session with the commander credential before routing work to it.
An unassigned request can be created first.
The browser keeps the capability for its tab.
Disconnect clears it while retaining drafts.
Keep commander and session credentials in private files.
Do not paste them into requests, issues, source files or URLs.

## Page updates

**About this page** in Settings shows the full Git revision of the loaded client.
A tab opened before these checks existed needs one manual reload.

## Writing

On a phone at root, **New request** works alongside Decisions before the company loads.
Confirmed requests show **Request received**, answers **Answer recorded**, and **Open it ↗** opens the recording conversation.
**Open goals and conversations** loads short forms to recover saved work or check uncertain delivery; Retry uses the original request key.
Inputs belong to what they write to: conversations have **Message**, report cards take replies, goal boards **New post-it**, and home, repository and area pages **New request**.
Answers accept images kept with the answer.

Every writing place uses one [frame](src/threads/ComposerFrame.svelte) with the same controls.
A conversation has one input targeting the conversation, one decision or one report.
Only the person changes it with **Answer the decision**, **Reply on this report…** or **Write a message**.
After the person's own answer or sending unsent words for a closed decision, an empty input returns to messages.
**Send** waits for a touch so a late second tap on **Answer** sends nothing.

An arriving, closing or replaced decision never turns it.
An input holding words or images stays and says its target is closed.
Reload and Back restore the last target, while newly opening a decision card or link turns it there.
When a decision closes, words and cursor stay, and nothing sends as answer.
The input offers **Send as a message** and, for a replaced decision, **Answer the new question** once images finish uploading.
Typed and attached text stays per target in this browser, and other target controls mark unsent text.

**Receipt unknown** keeps the original request for **Retry saved submission** only.
A 4xx other than 401 returns words as refusal.
Another tab settling the send ends it here too.
A receiver holding earlier text gets a correction once.
Closed goals stay under their owning product, and closure alone says nothing about achievement.

Text that is only typed can be lost when one input is open in two tabs.
Separate browser storage calls are not atomic, and simultaneous edits are not merged.

Writing, editing, drafts, send, status, scroll, attachment and keyboard details are owned by the [compose rules](<../crates/ac-cli/src/workspace/Workspace Contract.md>) and the [composer](src/threads/ComposerFrame.svelte) components.

## Phone layout

The [workspace shell](src/routes/+page.svelte) stays in document flow.
The notice takes its own row above the frame.
The frame anchors rail, composer, menu, file viewer and conversation.
On phones it gives the on-page keyboard one row below the frame.

| While using | What scrolls | What stays in place |
|---|---|---|
| Boards | The stage | The rail and a docked board composer |
| Conversation | The [reader](src/threads/ThreadPane.svelte) inside the pane | The header, tabs, [composer](src/threads/Composer.svelte) and on-page keyboard |
| Menu or files | The open list or file contents | The frame and the covered board |

Below 900 px a conversation covers and inerts the board.
The rail stays accessible beside it when quota usage is configured; otherwise the conversation is full width.
Closing returns to the same board position.
The menu covers the frame without changing width.
Tapping Links reveals it in one tap, and an attachment or saved text alone cannot summon the keyboard when the menu closes.

The [keyboard dock](src/shared/keyboard.svelte.ts) has one active field with `inputmode="none"` and commits pending composition before handoff.
Below 900 px every editor supplies keys to one shell row; desktop composers keep their own keys.

The field scrolls into view once.
Hide keyboard returns without submitting.
Covering the board releases its keyboard.

Browser tests, including WebKit on a Mac, cannot establish what the real system keyboard, changing visual viewport, safe areas or installed home-screen mode do on an iPhone.
iOS zooms the page into a focused field whose text is under 16 px and does not zoom back.
One rule in [the layout](src/routes/+layout.svelte) gives every field that size on a narrow or touch screen, including fields from Overlord.

## Reply from a delegated CLI

Main reviews possible answers with `ac workspace look ENDPOINT KEY` and reads them in `.main_brief.possible_answers` in `show` or `inbox`.
Save `ac workspace show "$ENDPOINT" "$KEY" > show.json` in a private scratch directory to review the question, grounds, alternatives and conversation.
When a comment clearly settles it, record with main's credential.
`CHOICE` is the exact option, or `RATIONALE` explains other words.
Without options, leave `CHOICE` unset to copy the full answer.
For [installation](../docs/Landing.md), confirm the exact version and commander intent in context.
List later commander comments in `REVIEWED` (excluding notes) and explain why it still stands.
Never infer consent from a status inquiry or proceed after withdrawal.

```sh
jq --arg q "$QUESTION" --arg c "$COMMENT" --arg choice "${CHOICE:-}" --arg rationale "${RATIONALE:-}" --argjson reviewed "${REVIEWED:-[]}" --arg key "$REQUEST_KEY" '
  . as $view | .main_brief.possible_answers[] | select(.question==$q and .comment==$c) |
  .thread as $thread |
  {key:$key,command:{operation:"recognize_answer",thread:$thread,question:$q,comment:$c,
    choice:(if $choice=="" then .body else $choice end),
    rationale:(if $rationale=="" then null else $rationale end),reviewed:$reviewed,
    basis:($view.threads[] | select(.id==$thread) | .basis),
    digest:($view.comments[] | select(.id==$c) | .source.snapshot)}}' show.json > REQUEST.json
ac workspace apply "$ENDPOINT" "$KEY" REQUEST.json
```

If the answer is conditional or ambiguous, keep the question open.
To end an obsolete question, use `withdraw_question` with thread, question ID and reason.
For a conversation assigned to main, the controller supplies the route through the runtime directory.
Alternatively set both `AC_WORKSPACE_ENDPOINT` and `AC_SESSION_CREDENTIAL`; ambiguous routes are refused.
`ac workspace reply THREAD "TEXT"` posts a comment.
`ac workspace ask THREAD "TEXT"` posts a level-0 decision.
`ask` takes `--option TEXT`, `--grounds TEXT` or `--grounds-file FILE`, `--evidence-file FILE` for HTML evidence, `--image` or `--image-file`, `--respondent SESSION` defaulting to commander, and `--supersedes QUESTION` to replace the open, stale or last answered question in that conversation.
An open question is replaced only when named with `--supersedes`; a different question without it is refused, while a stale one is replaced without naming it.
Use `ask` (needs manage) to ask the commander; otherwise use `reply`.
`ac workspace resolve THREAD COMMENT DIGEST "REASON"` records why text needs no reply and refuses if text changes.
If uncertain, repeat with `AC_REPLY_KEY` from the error.
Set the original endpoint and session credential explicitly if reassigned or main changed, and keep credentials private.
To request a reply from main, set `AC_WORKSPACE_ENDPOINT` and `AC_SESSION_CREDENTIAL` for your registered session and run `ac workspace reply --request THREAD "TEXT"` in a main-routed conversation.
Main answers from `owed_replies` with `ac workspace reply --to THREAD COMMENT DIGEST "TEXT"` or `ac workspace resolve THREAD COMMENT DIGEST "REASON"`.

## Use a delegated CLI

Ordinary commands use the same authenticated server as the browser:

```sh
ac workspace apply "$ENDPOINT" "$CREDENTIAL_FILE" request.json
ac workspace show "$ENDPOINT" "$CREDENTIAL_FILE"
ac workspace inbox "$ENDPOINT" "$CREDENTIAL_FILE" main-codex 30
ac workspace describe bind interpret work frame take revise report comment
```

The endpoint includes `/agent-company`.
Request JSON contains `key` and `command`, without actor field, and the server derives the actor from the credential.
Use the current thread basis from the snapshot when proposing knowledge, and the journal task basis for pickup or reporting.
`workspace admin-apply` and `journal apply` are explicit stopped-controller administration, not delegated flow.
A session takes main with the `relieve` skill in `.agents/skills/relieve`, sending `revoke_commission`, `commission`, `bind` and `hold` in order.
The [relief design](<../docs/design/Relief.md>) records why it is not one operation.

When main returns after interruption, `show` carries one `main_brief`.
`instructions` is split into `valid`, `superseded` and `uncertain`, each with commander message id.
Superseded is never delivered as current, and uncertain is never guessed.
It also carries `open_work`, `open_promises`, `handover`, `waiting_delivery` and `waiting_tasks`.
A main leaving the post records its remaining work as a standalone `comment` with `"handover": true` on a main-routed conversation; the next bound main reads it in `main_brief.handover` with the latest body and digest.
When the previous tenure has no marked handover, `main_brief.handover` shows its last standalone main-authored comment written on a main-routed conversation, using the route at write time (`origin: "last"`), excluding automatic landing comments; other viewers and a vacancy see none.

## Open-goal limit

At most five goals stay open by default.
The page says when that many are open and new goals paused.
At the limit `open` and new-mission `interpret` are refused with open count and limit.
`work` under an existing goal still opens.
The commander changes the limit in the company panel (gear) or with `{"key": "set-wip", "command": {"operation": "wip", "limit": 8, "reason": "…"}}`.
The limit is 1 to 100, and a reason is required.
`ac workspace show` carries the same numbers under `wip`.

## Daily retro

The daily retro appears first on the Everything else board.
It summarizes the window's accepted work, waiting reports, commander answers, open promises and goal capacity.
Legacy activity is estimated from task names until a migration ledger exists.
For each [PR friction cause](../docs/Landing.md#pr-friction) first recorded since the previous body, it lists cumulative distinct tasks and first comment IDs.
The first retro uses its stated window.
Later retros follow comment order.
A later observation supersedes an explicit smooth run.
Silence leaves outcome unknown.

When a cause reaches two tasks, main checks reproductions and records one change, owner, baseline and next comparable task on that retro.
When it reports, main adds the owner result with task/evidence IDs, before/after cost and recurrence, keeping unobserved results open.
For a redundant check, link the existing test review and result.

The commander changes schedule with `{"key": "set-retro", "command": {"operation": "retro", "hour": 9, "minute": 0, "period_hours": 24, "reason": "…"}}`.
Hour is 0 to 23 KST, minute 0 to 59, and period 1 to 168 hours.
A reason is required.
This is the only schedule-changing operation.
`show` carries schedule and latest retro under `retro`.

## Promises and outcomes

When main or a worker tells the commander they will do something, send the promise as the comment itself.
Prepare `promise.json` with unique `key`, `operation: "promise"`, `thread`, `body`, `source` (commander comment ID) and UTC `deadline` `YYYY-MM-DDTHH:MM:SSZ`.
The authenticated session is owner.

```sh
ac workspace apply "$ENDPOINT" "$CREDENTIAL_FILE" promise.json
```

This records words and promise together.
The first page orders open promises by deadline with overdue marked and lists closed promises with evidence or reason.
`show` exposes the same records.
A promise may bind one outcome with `outcome_kind` (`task`, `comment` or `commit`), `outcome_reference` (task ID, comment ID or full 40-character Git ID), and for `task` `outcome_phase`.
Page and `show` report `checkable` and `outcome_holds`.
An unjudgeable or wrong condition stays open showing `확인 불가`.
An exactly matching observed outcome lets the next write close the promise with matching ID as evidence.
Binding or rebinding never closes it.
A commit is judged in the promise repository checkout as an ancestor of `origin/main` via `git merge-base --is-ancestor`.
It stays open otherwise, and `확인 불가` without checkout or git answer.
For a bound promise, `resolve_promise` must carry the bound reference as `evidence`.
For an unbound promise, a person must judge cited evidence, since only commit ID form and task/comment existence are checked.
Send `resolve_promise` with `thread`, `promise` comment ID and either `evidence` (task/comment ID or full 40-character commit ID) or `reason` (withdrawal).
Resolution posts a comment under the resolving session.
Only the owner resolves, except that the live main also resolves a promise its author made while holding main.
For work that can start, create the task with `work.in_reply_to`.
For a wait, main can use `ac workspace reply --promise THREAD SOURCE YYYY-MM-DDTHH:MM:SSZ 'TEXT'`.
The schedule records an unbound promise once after deadline.
A main promise in a main conversation posts a reminder there for current main only.
Resolution or binding before claim suppresses it.
`notified_at` does not establish receipt.
The owner can fix a wrong condition with `rebind_promise`.
It stays open, keeps first notification and rejudges on next `show`.
A closed promise cannot rebind.
On a reply, supply `in_reply_to` with commander message ID, using `outcome: "declined"` and nonblank `reason` when not done.
`work` links the new task.
To link an already recorded result, use `message_outcome` with `thread`, `source`, `kind` (`answered`, `work`, `declined`, needing reason) and `reference`.
`ac workspace describe promise resolve_promise rebind_promise message_outcome` gives fields.

## Deliver input through overlord

The controller types unread input into the receiver CLI through the [vendored Overlord](../docs/Install.md#overlord) daemon on its host.
The [delivery contract](<../crates/ac-delivery/src/delivery/Delivery Contract.md>) owns rules and reasons.
Set `AC_OVERLORD=http://127.0.0.1:7378` in `~/.config/agent-company/workspace.env` and restart the controller.
Without it nothing is delivered and pending input reads "Not delivered: AC_OVERLORD is not set".
A receiver is a registered session whose `provider_session` is the id Overlord reports for its pane on the default tmux server.
No pane, host, unit or credential is configured, and Overlord alone knows each CLI.

Overlord lists Claude Code with its session id about two seconds after start.
Main authority survives a closed client.
A client attached to the shared Codex server stays approximate even when its title names the thread, so it never receives typed input.
To reopen main, use the resume helper of `.agents/skills/relieve`.
It waits up to 90 seconds for the shared server to release the writer, then opens the same UUID with `--no-daemon`.
While held, read the board manually.

For exact identification with a free writer, Overlord requires a Codex receiver started as `codex --no-daemon -c 'tui.terminal_title=["spinner","run-state","thread-id"]'`.
Every two seconds while input waits or typed text is unseen, the controller reads Overlord sessions.
It types only when exactly one pane runs the session, certainly identified, idle, with no open question and an empty input box.

Anything else leaves input pending.
The page and `delivery.receivers` say why, and `action` names what is needed.
On refusal `action` follows the cause (unclear input box, unreachable Overlord or its reason), and the controller asks again next reading.
When pending main input waits under an action-needed state, the home first screen and `look` show reason, pending count and action.
`delivery.pending[].messages` and `main_brief.waiting_delivery` list unread rows by ID, actor, latest text, digest and amendment time.
Read and acknowledged one by one, never in bulk.

The typed text is `Agent Company delivery ID`, conversation, then each unread message with author, time and id above quoted body.
It holds at most fifty messages and 12 KiB.
The receiver reads nothing back, and messages count delivered when recorded sent.
A session receives no second text until the first is seen in the provider record or thirty seconds pass.

The page says "Written; not sent" until sent.
Then it shows posted with no receiver, waiting delivery with reason, delivered not yet seen, or seen.
"Delivered; not yet seen" may not have arrived, so its sender or a person posts again.

Commander input also reaches a Claude Code session inside a running turn through the [hook channel](<../crates/ac-delivery/src/delivery/Delivery Contract.md#the-hook-channel>).
The session starts in a checkout whose `.claude/settings.json` carries the two hooks and whose `cargo xtask context-hook-build` has run.
The controller needs `XDG_RUNTIME_DIR`, which a systemd user unit has.
The page says when off.

`/clear` starts a new Claude Code session id.
The registered session reads "the session id changed or its pane closed", its input waits, and nothing rebinds until someone registers the new id.
`/compact` and resume keep the id.

Upgrade in this order:

1. Run `systemctl --user disable --now agent-company-pane@NAME` for every name from `systemctl --user list-units 'agent-company-pane@*'`. Active `agent-company-*` units restart, and one staying down fails the upgrade. `delivery pane` no longer exists.
2. Upgrade with `AC_OVERLORD` unset so nothing types and pending input reads "Not delivered".
3. Read `delivery.pending[].messages` and acknowledge with latest digest each text read that must not be typed. Unread input types once its receiver is ready.
4. Add the Overlord check below to host standing checks. An unreachable Overlord otherwise shows only beside pending input.
5. Set `AC_OVERLORD`, restart `agent-company-workspace`, and reload open pages.
6. Delete `~/.config/systemd/user/agent-company-pane@.service` and env files under `~/.config/agent-company/delivery/`, read by nothing.

The store upgrade is one-way: going back restores the backup and loses later records.
Unsetting `AC_OVERLORD` and restarting stops typing without going back.

## Show standing conditions

A lasting condition such as a red main branch or stalled deployment belongs above boards as a current level, not in a conversation.
As commander, register a reporter with an engine naming its kind and create its credential with `ac workspace key`.

```json
{"key": "register-host-watch", "command": {"operation": "register", "session": "host-watch", "engine": "watch", "provider_session": "HOST:watch", "label": "Checks on HOST"}}
```

Write checks for that host to a file.
Each command prints at most one summary line, exits 0 for fine, 1 for attention and anything else for unknown.
It must only read.
It gets ten seconds after which it and its children end.
`valid_seconds` is at least twice `every_seconds` plus ten seconds per check.
The file example below feeds a real check list.

```json
{"every_seconds": 60, "valid_seconds": 600, "unknown_seconds": 900, "settle_seconds": 300, "checks": [
  {"subject": "failed units", "owner": "SESSION", "command": ["sh", "-c", "out=$(systemctl --user list-units --failed --no-legend --plain 'myapp-*') || exit 2; [ -z \"$out\" ] || { echo \"$(printf '%s\\n' \"$out\" | grep -c .) failed\"; exit 1; }"]},
  {"subject": "terminal route", "notify_main_if_unowned": true,
   "command": ["ac", "workspace", "terminal-check", "--settings", "/opt/agent-company/workspace.env", "--overlord-config", "/opt/agent-company/overlord/hosts.env"]}
]}
```

For a command whose arguments start `workspace terminal-check`, watch supplies
its own current ENDPOINT after `terminal-check`, replacing a saved positional
endpoint argument when present. When that saved endpoint differs from watch's
current one, a healthy route is reported as attention ("The check names a
different board endpoint than this watch."), so neither a stale local settings
endpoint nor a saved old board address can certify an old board. A saved
endpoint placed after a flag is left in the command and rejected by
`terminal-check`'s argument check instead of certifying a route. This needs no
new checks-file field, so an older watcher still parses the same file. `terminal-check` sends only GET/OPTIONS, checks the board frame, the
board Overlord's own roster, every canonical host's CORS, read-only session
answer and confirmation from that host's Overlord that its login allowlist
admits `COMMANDER_LOGIN`, and exits 0/1/2. Watch publishes its fixed one-line host/stage summary
on exit 2 only when the command is `ac workspace terminal-check` and the line
matches the closed host/stage/reason diagnostic grammar; empty, unsafe or any
other abnormal stdout stays private and becomes the fixed unknown message.
Stderr is never published. The operational check never creates a window or sends a key.

```sh
BOARD_ENDPOINT=https://MAIN.TAILNET/agent-company
ac workspace watch "$BOARD_ENDPOINT" "$WATCH_CREDENTIAL_FILE" "$CHECKS_FILE"
```

Watch forwards the invocation's endpoint to `terminal-check` automatically.
On `MAIN`, use the canonical `BOARD_ENDPOINT`, not the loopback control
`ENDPOINT`: the check rejects a loopback invocation against canonical settings.
The `agent-company-watch@.service` environment must use that same canonical
address in `AC_WORKSPACE_ENDPOINT` for its checks.

The company-work whiteboard shows attention and unknown checks and opens to every row.
`show` and `inbox` list them under `conditions`.
Keep summaries stable while nothing changes, because every changed summary is a new report and stored request.
`since` already tells duration.
A condition turning to attention, or staying unknown longer than `unknown_seconds`, begins an [occurrence](<../crates/ac-cli/src/workspace/Workspace Contract.md#occurrences>).
It lasts until fine for `settle_seconds`.

The reporter posts the summary once per occurrence under its identity to the optional `owner`.
The owner is a registered session other than main with a conversation targeting it.
Without an owner it waits on the board, unless `"notify_main_if_unowned": true` sends one comment to main while attention or unknown.
Open that owner's conversation as commander with `discuss`, target `{"kind":"session","id":"SESSION"}` and that session as receiver.
`show` names main's conversation `main_conversation`, the operational conversation the commander did not open.

The page shows beside each open occurrence who was told and since when.
A silent reporter past `unknown_seconds` after validity is one outage the controller tells main once as `controller`, ending after `settle_seconds` back.
`show` counts last-seven-day occurrences under `occurrences`, with unowned as `told_main` plus `untold` and outages separate.
The report itself goes to no session.

Before installing a release with occurrences on a workspace showing conditions, name an `owner` for each check with one and open that owner's conversation.
Set a [hold](#hold-automated-input) on `main_conversation` so remaining posts reach main as one batch.
The legacy loop still wakes main as well until stopped.
If a reporter stops, rows turn unknown after `valid_seconds` and say last report time.
To supervise it, install [`agent-company-watch@.service`](../deploy/agent-company-watch@.service), write `AC_WORKSPACE_ENDPOINT`, `AC_SESSION_CREDENTIAL` and `AC_CHECKS` to `~/.config/agent-company/watch/NAME.env`, and start `agent-company-watch@NAME`.

To remove a reporter's rows, stop it and apply `{"key": "clear-host-watch", "command": {"operation": "observe", "valid_seconds": 60, "readings": []}}` with its credential.
Untouched rows stay unknown.

## Hold automated input

A process registered with reporter engine `watch` or `systemd` posts automated input with `comment`.
Any other engine is an agent whose input never waits.
For automated input that may wait, give its conversation a hold with the `hold` operation, such as `{"operation": "hold", "thread": "CONVERSATION", "seconds": 600, "reason": "Informational events may wait"}`.

Automated input then waits until its oldest message is that old and leaves as one batch of at most fifty.
Anything the commander, current main, an answer to main's question, or a report/wait notice to main is delivered at once.
Worker comments are never typed and wait as conversation records.

Create that conversation with `discuss` on the receiving session and state its purpose in the first comment.
Typed text carries only new messages and the count of earlier ones, which the receiver reads with `ac workspace show`.
`hold_seconds` in `show` confirms the hold, pending input reports `due_at` while waiting, and the conversation panel shows the same time.
A hold is at most 86400 seconds, and `seconds` 0 removes it.

## Run behind Tailscale

Run a release binary and matching assets outside the development checkout.
The [user-service template](../deploy/agent-company-workspace.service) reads `AC_STORE`, `AC_ASSETS`, `AC_BIND`, `AC_ORIGIN` and `AC_COMMANDER_LOGIN` from `~/.config/agent-company/workspace.env`.
`ac workspace init` writes it from per-machine values and checks it with `ac workspace init --check`.
For a terminal-enabled machine, the same invocation writes the canonical
terminal contract and, with `--overlord-config`, the Overlord `hosts.env`:

```sh
BOARD_ENDPOINT=https://MAIN.TAILNET/agent-company
ac workspace init --machine HOST --tailnet TAILNET --login LOGIN --main MAIN \
  --terminal-hosts "HOST MAIN" --overlord-config ~/.config/overlord/hosts.env
OVERLORD_ALLOWED_LOGINS=LOGIN vendor/overlord/scripts/install.sh --no-statusline
ac workspace terminal-check "$BOARD_ENDPOINT"
ac workspace terminal-smoke "$BOARD_ENDPOINT"
```

`BOARD_ENDPOINT` is the canonical commander-facing board address, including
when this runs on `MAIN`; the loopback control `ENDPOINT` is not a substitute.
Use `--no-terminals` instead for a loopback-only install; when that machine
still runs Overlord, add `--overlord-config ~/.config/overlord/hosts.env` so the
local daemon receives its board and host without enabling terminal checks.
Converting a remote roster to loopback-only also requires
`--replace-terminal-hosts`; re-enable terminals later with
`--terminal-hosts ... --overlord-config ... --replace-terminal-hosts`, which
clears `AC_NO_TERMINALS` and replaces the loopback-only roster. Run the Overlord installer/restart after `init`
and before the two checks. Only the smoke creates a temporary window, on this
machine, and it exits that shell after observing real output and a key-written
file. Upgrade repeats both checks before removing old releases or backups and
leaves `runtime/upgrade-pending` on failure.
Point the release symlink at a directory holding `ac` and `workspace/`.
Set `AC_ASSETS` to that workspace directory and use loopback `AC_BIND`.
Set `AC_ORIGIN` to the exact HTTPS origin without slash or path.
Install the template as a user service, reload systemd and enable `agent-company-workspace.service`.

The store is the company's one for every repository.
A repository is a record registered by commander or main with `repository`.
After registering one, main reviews its checks with the `sync-quality` skill.
Its slug uses lowercase letters, digits and single hyphens beginning with a letter (not `other`, `design` or `api`), and it has an optional Git `remote`.
`ac` exists from the start as home repository, where old records belong without rewriting.
`open`, `interpret` and `work` accept optional registered `repository`.
A task belongs to the named repository, else its goal's, else `ac`.

Each machine maps checkouts in `~/.config/agent-company/repositories.json` or `AC_REPOSITORIES`, as slug to absolute path JSON.
The service reads it for areas and **Links**.
`ac worker start` reads the local copy to claim a slot in the task checkout whatever directory it runs in.
An unmapped slug has no areas, documents or worker there.
Set `AC_COMMANDER_LOGIN` exactly as `tailscale status --json` reports the commander's Tailscale login and in same letter case to open from that account without a key.
Restart afterwards.
A browser on that machine is not signed in by login, because Tailscale attaches the machine owner's login to every local account's connection.
Enter the commander key in the form at the same address.

The [identity reader](src/page/identity.ts#identityReader) keeps one ask at a time until the board read ends.
A rejected credential is asked again next wake, and an answer overtaken by Disconnect is dropped.

To install a later revision, run `./install.sh` from a clean checkout.
It builds release and runs `ac workspace upgrade` from the new executable.
For a terminal-enabled install, give the current endpoint explicitly so a stale
local board cannot certify the deployment:

```sh
AC_UPGRADE_ENDPOINT="https://MAIN.TAILNET/agent-company" \
AC_OVERLORD_CONFIG="$HOME/.config/overlord/hosts.env" ./install.sh
```

A direct `ac workspace upgrade STORE SETTINGS ASSETS REVISION "$BOARD_ENDPOINT"` takes the current public board endpoint as its fifth argument.
`AC_UPGRADE_ENDPOINT` supplies it when the argument is absent.
A launcher without endpoint forwarding needs the same variable in the install job's environment.
If that job is already held, follow [Install the held merge](../docs/Landing.md#install-the-held-merge) after it stops.

Before enabling the gate on an existing installation, use the candidate CLI to [configure the approved terminal hosts](../docs/Install.md) and preserve the existing service options.
Update the running Overlord on each listed host to support `read_only=1` before running the checks.
A daemon that ignores this query cannot confirm a read-only observation.

The installer validates the endpoint and terminal settings before stopping active `agent-company-*` user units.
For a terminal-enabled upgrade, the settings file must supply the controller's `AC_ORIGIN` even when the installer gets the public board endpoint separately.
The controller and the installer apply the same origin rules to the unmodified page settings.
It copies the store without write-once evidence and sources to `backups/TIME-before-REVISION`.
It switches releases, starts the units and fails if one does not return within thirty seconds.
It reads the settings again and requires the same terminal configuration.
The route check and the temporary terminal test must both pass before cleanup.
An unreadable pane list or unconfirmed removal of the temporary pane leaves the upgrade pending.

It atomically replaces `ac` on PATH, keeping previous contents and location in the backup.
The invoking account needs write access there.
With no `ac` on PATH, install it before using the reply hook.
It keeps the new release and its predecessor and three newest backups, so repeated upgrades stay bounded.
It removes nothing after failure.
To roll back a published upgrade, stop the units and keep the live store with everything written since.
Point `runtime/current` at the release named in the backup's `previous-release`.

In current settings set only `ASSETS` and `AC_ASSETS` to that release's `workspace` directory, because repeated upgrade backups may already name the new one.
Keep every other line.
If `path-ac-location` is present, atomically copy that release's `ac` to the recorded path preserving executable mode, because `path-ac` may already name the new binary.
Restart previously active units and check the served revision.

Only if the previous release refuses the live store, stop units again.
Keep a complete copy of the live store.
Move its `journal.sqlite3`, `-wal` and `-shm` aside without deleting, and do the same for any other database you restore.
Then restore backup store entries.
Reconcile every later write including messages and decisions before admitting new work.

Use [Tailscale Serve](https://tailscale.com/docs/reference/tailscale-cli/serve) to proxy only the repository path to loopback, retaining `/agent-company` upstream:

```sh
tailscale serve --bg --set-path /agent-company http://127.0.0.1:4817/agent-company
```

Verify the URL, asset requests and API calls from a tailnet client.
Inspect `tailscale serve status --json` to confirm the exact handler.
Use Serve's tailnet scope without Funnel for the workspace or its port.
Do not reset unrelated Serve handlers.
Keep the browser capability without `AC_COMMANDER_LOGIN`.

## Remote conversation entry

The [HTTP entry](<../crates/ac-cli/src/workspace/Workspace Contract.md#connected-conversation-over-http>) lets a hosted client read the board and one conversation, and write statements in `write` mode.
To send original messages to main for reply, configure the [dedicated statement relay](<../crates/ac-cli/src/workspace/Workspace Contract.md#dedicated-statement-relay>) and check unverified Recent messages.
Send an edit with same event ID, new revision ID and source-provided `previous_revision`, or report it unconfirmed if absent.
Opening it beyond this machine is the commander's decision, as are path, mode and session.

The token is the boundary only for a client that has no other way in.
A device joining the tailnet as the commander's user is the commander to the [identity route](<../crates/ac-cli/src/workspace/Workspace Contract.md>) and reaches every tailnet-only service the policy allows.
Before connecting such a client, tag its device (carrying no user login) and give the tailnet policy access only to this entry's port.
Then confirm from the device that workspace and terminal service no longer answer.
Repeat whenever the device is replaced, because a rejoining device starts without the tag.

1. Register a session used only for this entry as commander with `register`, explained by `ac workspace describe register`, under a name saying it is remote. Create its credential with `ac workspace key STORE SESSION` and choose its conversation.
2. Start the entry on its own loopback port; first start creates the token file.

   ```sh
   ac workspace mcp-http 127.0.0.1:4819 TOKEN_FILE http://127.0.0.1:4817/agent-company SESSION_CREDENTIAL THREAD read
   ```

3. Publish only `/mcp` of that port on a port serving nothing else.
   A client whose device joined the tailnet needs only Serve:

   ```sh
   tailscale serve --bg --https=10000 --set-path /mcp http://127.0.0.1:4819/mcp
   ```

   A provider-server-only client needs [Funnel](https://tailscale.com/docs/features/tailscale-funnel), which the policy must allow and which puts the hostname in certificate transparency logs:

   ```sh
   tailscale funnel --bg --https=10000 --set-path /mcp http://127.0.0.1:4819/mcp
   ```

4. Confirm with `tailscale serve status` and `tailscale funnel status` that only this handler has your scope and the workspace port keeps tailnet scope.
5. Give the client the URL with full tailnet name, port and `/mcp`, and header `Authorization: Bearer` plus token.
6. From the client repeat one call without header, with one token character changed and with token; only the last may return anything but `401`.

   ```sh
   curl -s -o /dev/null -w '%{http_code}\n' -H 'Authorization: Bearer TOKEN' -H 'Content-Type: application/json' -d '{"jsonrpc":"2.0","id":1,"method":"tools/list"}' https://MACHINE.TAILNET:10000/mcp
   ```

   On Serve, a request from outside the tailnet must fail to connect.
7. When client calls fail with the token, read the entry's standard error: `403` means an `Origin` header, and `400` names another protocol version. Either line shows the value. With no line, the token differed; repeat the previous step.
   Neither has been observed with a real hosted client, nor one disconnecting after `initialize`.

The client's provider stores the token.
A holder reads the whole connected conversation and board, naming goals, tasks, sessions, panes, conversations, questions, standing conditions and reports.

In `write` mode it also posts there as the session, waking the receiver without limit, and can take a relay identity before the real statement arrives.
The client sees an answer only when it reads the conversation again, because the server cannot call it.
The entry's standard error shows each admitted message and how many requests were refused without the token in between.
A caller who holds connections open can deny the entry, which reads and writes nothing for them.

### Farm-name service and board-approved access

For a client that must not depend on one machine's name, publish the entry as a Tailscale Service and let the board change the access rule.
[Remote MCP](<../docs/Remote MCP.md#publish-a-fixed-address>) owns those steps, including moving the address to another host.

### Close the entry or change its token

To close, remove the token file on every serving host and stop every entry process.
Drain and clear each Service handler with `sudo tailscale serve drain svc:ac` then `sudo tailscale serve clear svc:ac`.
Remove a machine-name handler separately with `tailscale serve --https=10000 --set-path /mcp off` or `tailscale funnel --https=10000 --set-path /mcp off`.
Removing one host's file closes only that host while another provider remains open.
A call already handed on is not recalled and may write for up to a minute.

To change the token, give every serving host the same new token file and update client header together.
Alternatively, stop all entries, remove files, let one entry create the new token and copy it to others.
Starting each host with its own missing file creates different tokens and clients get `401` by route.

## Recovery

A disconnected page shows its last observed state.
Failed reads retry in silence until nine visible seconds pass without a usable answer; then one notice offers Reconnect and the next answer clears it.
Background time does not count, and waking starts afresh.
A refused key or uncertain saved input shows at once.
A Send that cannot reach the workspace returns its text to the input with the reason, or stays saved with Retry when only its receipt is missing.
Opening the page refreshes on reconnect or return from suspension.

Every board read asks for narrow screen data and merges changed rows.
The controller sends [only differences](src/page/workspace.ts#applyChange) from the last received answer.
A board change on a 1 MB/s link does not wait behind a board-sized response or raise the reconnect notice.
A read is lost only after [ten seconds without a byte](src/page/silence.ts), however long the answer takes.
Background pages count none and restart on return, and an answer still building is waited without notice.

The open conversation receives full new messages and corrections in bounded contiguous cursor order, saying the rest is loading while more remain.
A closed preview is labelled, never editable as full, and Save stays unavailable while loading or digest changed.
An unconfirmed write stays in the browser's saved submissions until receipt is known.
Retry sends the same payload and key, and its sent draft leaves the written list when recorded.

For a binary upgrade, stop service, back up the persistent directory and retain the current release.
Start the new binary with matching assets and verify original records before admitting new work.
Schema 4 preserves original records while exposing general conversations and delegated authority.
Schema 5 adds delivery records.
Schema 6 permits multiple conversations per parent and adds commissions, interpretations, questions and images.
Schema 7 permits provider-neutral session identifiers while retaining the Codex-only delivery boundary.
Schema 8 adds retained source attestations, and schema 9 adds conversation holds, both only adding a table.
Schema 6 retains all old conversation identities and routes without inferring main routing from a matching session identity.
Legacy coverage remains unknown, and legacy pending publications become superseded while a new evidenced proposal establishes current knowledge.
Rollback to a release refusing the current schema requires restoring a consistent previous store and reconciling later work.

To rotate commander access, stop service, move `commander.key` to a private backup and restart.
The controller creates a fresh key.
Session credentials live in `credentials/SESSION.key`.
Preserve or rotate the intended session file explicitly and bootstrap its replacement with `ac workspace key STORE SESSION`.
Use `journalctl --user -u agent-company-workspace.service` for service diagnostics.

## Open a stored path

The page serves no file; Overlord does.
Set `AC_OVERLORD_PAGE` in `~/.config/agent-company/workspace.env` to the browser origin of overlord's page on this host, such as `https://HOST.TAILNET.ts.net:7377`, beside `AC_OVERLORD`, and restart the controller.
Set `AC_BOARD_OVERLORD_PAGE` to the Overlord page the board embeds; on every host it is the canonical board Overlord page, normally on `MAIN`, and the board's `frame-src` uses it rather than the local `AC_OVERLORD_PAGE`.
An absolute path reference, optionally with `:LINE`, in a report, assessment or interpretation opens `AC_OVERLORD_PAGE/f/HOST?file=PATH&line=LINE` in the same tab with `&from=ADDRESS`, where `HOST` is Overlord's name.
Other references and all paths without the setting or answer stay text.

Overlord refuses source/data types such as `.json` and `.log` on a dot-path unless a directory in `OVERLORD_FILE_ROOTS` holds them.
It previews text/source up to 2 MiB, images/PDF up to 16 MiB and HTML up to 32 MiB, refusing larger files even under a listed root.
List the store's `evidence` folder there when installing Overlord, for example `OVERLORD_FILE_ROOTS=$HOME/.local/share/agent-company/evidence scripts/install.sh`, which writes it into the Overlord unit.

The link opens only on a device that can reach Overlord's page, which waits for the host tag on this tailnet.
Remove `AC_FILES_CONFIG` from `workspace.env` and delete its JSON file; nothing reads either.

Diff is in Overlord: the file explorer is commander-only and offers search, text and raster previews from the registered checkout.
Its **변경사항 보기** link opens Overlord's file screen (`/f/HOST`) in the same tab when configured, where changes show in the pane drawer.
Nothing here renders changes or diff, and SVG, PDF and images over 1 MiB have no preview.

## Open a receiver's terminal

With `AC_OVERLORD` and `AC_OVERLORD_PAGE` set, **Terminals** in the rail lists every pane, also one waiting for a person, and opens it inside this page.
A copy command appears below its conversation header; a stored path opens in the same tab with `from`.
Overlord started with `OVERLORD_BOARD` set to this page's address shows an item returning to `from`, and on phones back returns in one press.

State carries `AC_BOARD_OVERLORD_PAGE` (falling back to `AC_OVERLORD_PAGE` when it is empty) as `overlord`, and every identity that can read state sees it.
Both `AC_OVERLORD_PAGE` and a non-empty `AC_BOARD_OVERLORD_PAGE` must be exact origins like the browser origin, or the server does not start.

While open and visible, the browser asks authenticated `/api/sidebar` once, then again five seconds after each answer, whatever host count.
Only the commander credential may read it.
The controller reads each host's sessions with its own two-second limit and sends no ac credential to any.
A slow or absent host delays by at most that limit and hides no other host.

A host answering no panes shows **no panes**; no answer shows **unavailable**.
One that answered before keeps last panes dimmed under **unavailable** after three missed readings, as Overlord does.
Selecting a pane opens it inside the page; a sideways swipe there goes to the next pane, and **Close** or back returns to the list.
The heading follows the swipe even to a pane that does not answer or is gone.
On a phone a second back closes the list and shows the page it covered: the drawer has no address, so it holds its own history step under the pane's.

The notice names when Overlord does not answer, is older than this page, or was started with a different `OVERLORD_BOARD` origin than the one the commander opens.
Check after installing: `curl -sI "$AC_OVERLORD_PAGE/embed/t/HOST/1"` must show `Content-Security-Policy: frame-ancestors` with that exact origin.
Install Overlord before ac.
An older ac never opens the frame, and an older Overlord answers the frame with a refusal, which the notice names.

### Connect a terminal you opened

A conversation that main holds offers the commander **Connect a terminal you opened**; a task and main's own terminal conversation do not.
It lists the agent sessions on the workspace's own machine, each with its folder and latest request, and says before connecting that everything typed there is copied into the conversation.
A session that cannot connect shows why: its CLI does not name the session for certain (a client of the shared Codex server is one), two windows run it, ac cannot type into it or read its answers, it is main's, it works under a grant, or it already receives a conversation.
**Disconnect** returns the conversation to main.
The [delivery contract](<../crates/ac-delivery/src/delivery/Delivery Contract.md#a-connected-terminal>) owns what is typed and copied.

### The terminal inside the page

This page holds no Overlord credential, sends it nothing and reads nothing from the frame but what it reports.
Policy allows frames from `AC_BOARD_OVERLORD_PAGE` alone (or `AC_OVERLORD_PAGE` when the board page is unset).
Overlord allows only `OVERLORD_BOARD`'s origin to frame that screen while its dashboard, terminal and file pages refuse every frame.
Putting terminal code and board in one origin removes browser-origin isolation.
A compromised board script could use the page's terminal authority, repoint or add frames.
Each steered tap on Overlord's keyboard is one key, so taps alone reach a shell with no agent between.

Markup alone, without script, would be enough to add an Overlord frame or cover one, since `frame-src` and inline styles allow it.
The script policy does not cover that.
The content security policy leaves `style-src 'unsafe-inline'` open.
It sets no `form-action`, so a form `POST` can leave the page for any address; Overlord answers such a `POST` 403.
It gives the terminal frame `clipboard-read; clipboard-write`.

Voice input is not offered to the frame, since a browser grants the microphone to this page's origin.
Use it in Overlord's own page.
ac records no sound and asks for no permission.

## Implementation

[SvelteKit's static adapter](https://svelte.dev/docs/kit/adapter-static) builds the client and prerendered connection page.
Rust serves assets and API, so no Node server runs.
Vite owns the `/agent-company` base path and generated script CSP hashes.
The UI polls one consistent projection every three seconds while visible.
A whiteboard address is `/agent-company/BOARD` and conversation `/agent-company/BOARD/CONVERSATION` with `mission:ID`, `area:ID` or `other`; level 0 is `/agent-company/`.

[Decision alerts](src/page/DecisionPush.svelte) show commander retries and unconfirmed deliveries.
Before the first decision the page shows when no device is enabled or count is unknown, and supported browsers offer enrollment without permission prompts until the commander taps.
On an unregistered device, **Enable decision alerts on this device** starts Agent Company enrollment directly.
Allow the browser’s permission request if prompted.
On iPhone or iPad, add the page to the Home Screen and open it there first.
Coming back to the page checks this device again; if that later check fails, the last answer stays without a notice.
Agent Company sends no comment/report/wait alerts; Overlord manages its own notifications.

## Publish a conclusion

Conversations, report cards and replies link explicit `docs/…` paths, GitHub documents, reader addresses (full or short `?wiki=…` or `?read=file…`) and published wiki titles.
A path opens in the checkout the work runs in, and without a work repository only paths listed for exactly one checkout become links.
A reader address opens at its section and keeps its GitHub version only when the same document.
Back returns to the same conversation link even after correction.
Document titles and record IDs stay plain.

Agents publish through authenticated `propose`, `review`, `disposition` and `publish`.
The human need not fill metadata.
Publication needs an active scoped grant and exact current message prefix.
Accepting a report does not publish automatically.
Required independent reviews and parent finding dispositions must be recorded before adoption.
A pending publication stays visible.
An authorized successor can `reconcile` without the original publisher credential, using original authority and binding and preserving file bytes.
A replaced binding terminates the old attempt without adopting it.

If input, reviewed evidence, context, authority or previous adoption changed, the old proposal cannot publish and a new proposal begins from current basis.
Agents use `revise` or `assign` when criteria or ownership change.
