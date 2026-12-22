A worker session is one agent CLI started for one journal task in a [work slot](<../../slots/Slot Contract.md>), through the overlord daemon, and followed to its report.

The [design](<../../../../../docs/design/Worker Sessions.md>) owns the choice and its later steps, [Worker.lean](../../journal/spec/Worker.lean) holds where a session stands and what a pass does for it, and `ac worker --help` owns the commands.

## What an operator needs

`start` claims its slot in the checkout of the repository its task belongs to, the task's own `repository`, else its goal's, else `ac`, as the starting machine's `~/.config/agent-company/repositories.json` maps it, so the directory it runs in does not matter; a machine that does not map the repository refuses before it claims anything and names the file.
With AGENT omitted, the seat loop, resume and hand starts use [automatic rotation](#automatic-rotation).
Naming AGENT explicitly bypasses rotation and its quota checks.
A slot is a worktree of that checkout detached at `HEAD`, so the checkout's own files and branches are not changed and only Git's record of its worktrees grows.
`start` reserves `.worker/.ac` for its prompt, session record and lifecycle markers.
A running worker from an earlier release keeps its original directory until release.
The worker writes requests and evidence in the ignored `.worker` folder inside the checkout. A file such as `.worker/status` cannot mark a new worker as exited.
The worker's credential is `credentials/NAME.key` in the workspace store, because the controller authenticates a session by reading that file; the prompt names that path and no other path in the store, and a worker running as the same user can still read the store.
The prompt gives the worker its name, task, credential path, endpoint and `ac`, sends it to the checkout's own `AGENTS.md` and keeps it in that checkout, and names the requests that lead from `take` to `report` or `wait`; [`window.rs`](window.rs) writes it for local and peer starts alike.
For a starter in `runtime/releases/<revision>`, the prompt names `runtime/current/ac` when that link resolves to the starter itself.
This lets a worker follow upgrades after the installer removes the old release.
Other starters keep their executable path, as does the immediate pane entry command.
In ac it also names the `member` skill in `.agents/skills/member`, which owns what an ac worker does from orientation to its report; another repository needs no copy of it.
`pass` prints `standing`, a sentence in `says` and the act it took, and fails for a standing a person should look at.
For up to eight seconds after launch, `start` checks the recorded live agent pane for a recognized Codex or Claude folder trust dialog; `pass` checks again while the session is unregistered. On detection, it uses the starter’s manage authority to record one commander question on the task, shown in Decisions. A failed publication appears in `trust_notice` and can be retried with `pass`. A slow launch or an unrecognized dialog remains `unseen`; absence of a session alone does not establish why it stopped.
`enter` starts the CLI with only `PATH`, `HOME`, `USER`, `LOGNAME`, `SHELL`, `TERM`, `COLORTERM`, `TERM_PROGRAM`, `LANG`, `LC_*`, `TMUX`, `TMUX_PANE` and the names its adapter lists, `CODEX_HOME` or `CLAUDE_CONFIG_DIR`. For `agy` it also sets `AGY_CLI_FORCE_FILE_TOKEN_STORAGE=1` so the file login is readable without SSH variables and without a hand-edited shell profile.
A pane is the recorded one while overlord lists its id with the recorded shell's pid and start time or, until the exit status is written, with the pid in the `agent` mark; overlord lists the agent's own pid and start time while one runs.
The exit mark is written only when overlord accepted the typed exit, the agent had already exited, or `pass` closed a pane whose composer overlord cannot read after the report, and a pane is closed only after a second reading still shows it as recorded.

## Exit warnings

For a local `pass`, the [refusal rule](../../journal/spec/Worker.lean) counts consecutive refusals with the same reason in the slot's `exit-refusals` file. The slot lock covers validation of the held token and each counter change, including removal. Local and peer exit marks, restart reservations and child status writes require the same claim. If the starter cannot publish its child's PID it stops and reaps that child. Network calls, process launch and waits run outside the lock.
A different reason or an unreadable counter starts at one. Below three refusals the pass asks to clear an old warning for this claim.
From the third refusal onward the pass returns `look` and asks for an actionable board warning.
A successful exit or a return to work clears the counter and asks to remove the warning. Later working passes check for a surviving warning even when the counter has gone.
Before releasing a slot, the pass reads the pane list again and keeps the slot and credential while another live agent occupies it.

The [publisher](reclaim.rs) skips an unchanged [fresh reading](fresh.rs) for the same starter and renews it at half its validity. It sends one subject and the report identity from the pass snapshot. A competing report or removal of that subject makes the edit stale. A later pass can try from its own snapshot. Upgrade the controller before the workers and drain old passes, which can still replace the entire set.
The theorem `exit_refusal_exact` covers the count after a change of reason and the warning threshold for decoded values, with the count capped at the largest stored integer.
The [process checks](<../../../../../docs/design/reviews/Worker Exit Warnings.md>) cover sequential passes with working storage and transport.
Counter writes and warning updates remain best effort across failures.

## Coordinating active work

Use the receiver's [workspace delivery](<../delivery/Delivery Contract.md>) first.
OpenCode cannot report a clear composer, so guarded tmux typing is refused for it: exit text, nudges and shortcuts (`queue`/`steer`) remain unavailable. A `pass` that finds its report or wait recorded types no exit for such a pane; it closes the pane through Overlord's close keys and writes the exit mark, so the window and slot are released on the next pass. Text left unsent in that composer is lost, and an exact restart still waits for a person. An idle registered OpenCode session on Linux started in standalone mode receives ac message deliveries through Overlord's pane `delivery: "prompt"` channel: Overlord checks the exact session, idle state and reported questions, then posts an idempotent queued prompt to the private `serve --stdio` server without touching the composer. A pane without that runtime channel keeps the guarded-input refusal. `ac worker list` shows `delivery` before start; false means no path on this host, null means the daemon did not report it.
During active work the worker follows its prompt (in ac, the member skill) and reads corrections at explicit checkpoints using `ac workspace task`, then acknowledges each text with its session credential.
This is delayed delivery. A worker pass cannot wake an idle model this way. For an idle worker, have the same worker resume the reading procedure. After a report, route later work through the task owner. A successor can only acknowledge for itself.

For an authorized live handoff, inspect the target terminal and its bindings.
Run `ac worker list` to see the adapter defaults in `working_shortcuts`.
A null action has no qualified shortcut. Leave the request in the workspace and wait for the receiver.

With the intended draft already visible, set `AC_OVERLORD` to that host's daemon and run
`ac worker shortcut HOST CWD PROVIDER_SESSION queue|steer` from a separate interactive terminal.
Use the exact host name, absolute working directory and provider session reported by that daemon.
Choose queue for an independent follow-up or steer to redirect current work.
Inspect the pane again at the prompt. Cancel if there is a dialog, a different binding, another writer or any unrelated input that could be submitted.
[Claude Code](https://code.claude.com/docs/en/interactive-mode#queue-messages-while-claude-works) can consume queued input before the turn ends and send-now can include other queued messages.

The client and daemon share one [binding table](<../../../../../vendor/overlord/src/daemon/input/bindings.rs>).
Only the intent and expected binding identify the action. The daemon rejects extra text, unknown actions and mismatched defaults.
The operator owns inspection. After confirmation, Overlord scans again under its input lock.
It checks the exact working session, process, directory and latest request, refuses pending questions, tmux modes and pending prefixes, and writes the entire binding together.
This requires the [separately installed daemon](<../../../../../docs/Development.md>) with `/api/shortcut`. An older host refuses the new route. Never fall back to unguarded keys.
A dialog, draft or turn can still change between inspection and receipt.
The shortcut sends no draft, appends no submission and makes no automatic retry.
`shortcut_sent` confirms only the terminal operation. Check the request ID in the receiver's response before proceeding, including after an uncertain send.

## Automatic rotation

Install and sign in to the CLIs the machine should use, put them on the workspace service's PATH and make sure Overlord can observe their sessions.
On a new machine ac needs no per-CLI configuration.
Use the company settings seat switch to turn on pickup and its **Skip CLIs** field to exclude names.
The skip list applies to every unnamed selection.
Codex and Claude may still require [slot trust](../../../../../docs/Install.md).
Run `AC_OVERLORD=http://127.0.0.1:7378 ac worker list` in the service environment before enabling pickup.
Each row shows whether ac found the executable and a readable login profile (`recognized`), whether the local daemon advertises an enabled native adapter (`observer`, null if unavailable), its `delivery` path (`true`, `false` or null when the daemon does not report one; OpenCode is true only when its automatic database login uses the standalone prompt channel), and any automatic model override or error.
A recognized row also prints `account`, the ID an allowlist entry on this host names, and `route` when a [CLI profile](#cli-profile) is set.
Automatic rotation prefers CLIs whose concrete automatic binding and advertised `delivery` capability can receive messages when such a candidate is actually eligible, and falls back to the remaining candidates when none is; a named or selected start whose delivery is false (including an OpenCode start mode that will not be standalone) prints that fact before claiming its slot (visible on stderr), while explicit named starts remain allowed.
The command reads no quota, claims no slot and leaves the cursor untouched.
It describes the caller's PATH and profile directories.
Recognition alone does not prove a usable balance, an unexpired login or an observable active session.

Use `AGENT:MODEL` for one named start, for example `claude:sonnet`.
Set `AC_WORKER_MODEL_CLAUDE=sonnet` in the workspace service environment for unattended Claude workers.
The same convention applies to other uppercase CLI names.
An explicit model overrides the environment.
Each start records the chosen value before creating a window.
Entry passes one `--model` argument except for automatic OpenCode database logins, which use the interactive configuration below.
A new start resolves the setting again.
Without an override, launches follow the CLI default, except automatic OpenCode, which needs its [model pair](#automatic-opencode-model-pair).
An invalid setting excludes the affected automatic candidate before the cursor advances.
Availability of a specific model within a subscription remains the CLI's decision.

| Worker | Login and usage required for rotation |
|---|---|
| codex | Codex account ID under CODEX_HOME or the default profile, matching Overlord's codex account; with a [CLI profile](#cli-profile) billed by another provider, that profile's own account |
| claude | Claude account UUID under CLAUDE_CONFIG_DIR or the default profile, matching Overlord's claude account |
| muse | Default local profile and both allowance windows from `muse usage --json` |
| opencode | OpenCode Go login matching the go account in Overlord and the [model pair](#automatic-opencode-model-pair); only a positive Go reading opens the paid [Go model](https://opencode.ai/docs/console/go/) |
| agy | Signed-in email from `agy login --status` (Antigravity CLI 1.6.0) matching Overlord's google account; status and `agy usage --json` run with HOME, the bound PATH and `AGY_CLI_FORCE_FILE_TOKEN_STORAGE=1`, and one explicitly named Gemini Models group's unique weekly/5-hour windows with non-zero resets are read, marked `gemini: true` only after the post-usage status check agrees. Set `AC_WORKER_MODEL_AGY=gemini-helium-high` in `workspace.env` on the controller and in the peer tick unit or LaunchAgent environment on each peer; run `ac worker list` with the same exported environment. |

The [vendored collector](../../../../../vendor/overlord/src/quota_collect/go.rs) reports Pi and OpenCode separately when they use different Go logins.
Updating ac alone leaves the running daemon unchanged.
The collector queries each distinct nonblank key once per refresh, with concurrent requests for distinct profiles.
Each response belongs to its own account, including failures.
An older daemon that reports only a different Pi login leaves the OpenCode Go fallback closed.
agy's account and usage are read from `agy login --status` and `agy usage --json` with the force-file environment; the token file is not opened and only the hashed email is recorded. A missing or expired login (status exit 1) appears as the survey profile `login_required`. When a host's fresh survey has `login_required`, the controller opens one commander question in its own `Target::Main` thread for that host and attempt with the host, the command `AGY_CLI_FORCE_FILE_TOKEN_STORAGE=1 agy login --no-browser`, and the Overlord web-terminal path and steps; a fresh survey showing the signed-in account withdraws the question, while stale, absent, missing-CLI or unreadable readings change nothing, and a later need opens a new attempt. The controller remembers the latest conclusive check time for each host across restarts, even before any question or after recovery. Only a strictly newer check can open or withdraw a decision. Upgrade the controller before its peers because an older controller refuses the new survey state.
The existing Overlord cache limit is 32 accounts including extensions.
On overflow the daemon removes ambiguous IDs before taking the first 32 accounts, with built-ins first.

A host whose fresh facts show normalized load above twice its CPU count defers new automatic starts on both the local seat and peer reservation, reporting `overloaded`; stale, future-skewed or absent load stays unknown and never blocks a start. A task whose title or requirements name Linux-only verification (`linux`, `리눅스`, `bubblewrap`, `strace`, `tla+`, native observers, `full local verification`, or `cargo xtask rust-test`) is offered only to a host whose fresh facts report Linux. A task with a latest report commit is offered only where that commit is present or fetchable from the shared `worker/*` refs; other hosts skip it. Tests or hosts without `/proc/loadavg` may point `AC_WORKER_LOADAVG_FILE` at a loadavg-format file. Ready work whose title or requirements contain a visible-screen token (`web`, `svelte`, `ui`, `page`, `board`, `screen`, `playwright`, `css`, `html`, `화면`, `웹`, `보드`, `페이지`, `스크린`) sorts before other ready work; equal priority keeps task id order.
A local SQLite cursor serializes selections by CLI name in registry order, starting after the last choice and wrapping once.
An existing `~/.config/agent-company/worker-agents.json` or explicit `AC_WORKER_AGENTS` path instead sets the order and limits the choice to matching enabled entries, for example `[{"agent":"codex","account":"codex:ACCOUNT_ID","enabled":true}]`.
Use the exact local account ID from Overlord or from `ac worker list` on that host, or leave discovery enabled.
The optional file saves previous enablement by path, CLI and account for skip restoration.
Removing the file during discovery discards that saved state.
An old saved value with no account does not authorize enabling a worker after upgrade.
If an old skip left a wanted entry disabled, re-enable it in the file or return to discovery.
A missing explicit file or invalid configuration stops automatic starts.
Remove the optional file and override to return to discovery.

Each choice checks local executables and login files and reads the local Overlord capabilities and quota cache before taking the cursor lock.
The worker uses the starter's executable, PATH, HOME and relevant provider directory.
When the starter's PATH lacks a CLI whose login it can read, for example after a Node version switch moved it, ac asks the person's login shell for its PATH and looks there; PATH is the only thing it asks a shell.
It runs `$SHELL -ilc` with HOME, SHELL, USER and LOGNAME only, a null input and a ten-second limit, for sh, bash, zsh, dash and ksh, and remembers that PATH for five minutes in the process, so a corrected shell file can take that long to show in a running service.
An interactive shell takes the terminal's foreground and returns it only on a clean exit, so a process with a controlling terminal, such as a worker's pane or a person's own start, asks with `-lc` instead and reads only what a login shell reads.
A peer tick is a new process and asks again on each tick while its service PATH lacks the CLI.
After the answer or the limit ac ends the shell alone; a job its files left in the background is not followed.
A CLI found this way starts with the login shell's whole PATH, so its own runtime is the one the person uses.
Without SHELL, with another shell or when the shell does not have it either, the CLI stays missing; SHELL is the service's own variable, which a unit or LaunchAgent may have to set.
It rechecks the login before spawning and records a refusal in `status` if it changed.
Only a unique, matching observation with positive remaining usage in every window qualifies, except for the OpenCode free route below.
Missing, failed, malformed or expired observations, timestamps over twenty minutes old or more than two minutes ahead, and a missing quota feed exclude routes that require positive credit.
An expired reset time needs a new observation.
When none qualifies, no slot is claimed and the seat loop retries with its existing backoff.

On the enabled loop the seat timer also touches Overlord every five minutes while idle.
Its demand-driven collector normally refreshes every ten minutes and checks earlier near a reset.
Overlord runs `muse usage --json` once per provider refresh under the daemon's HOME and PATH, with a five-second timeout and 64 KiB output limit.
Because the response lacks an account identifier, the collector requires a stable local profile fingerprint across the read and both allowance windows.
An error disqualifies retained windows.
Automatic Muse selection also requires an enabled built-in `muse-quota` collector and exactly one `window` and one `weekly` balance with future reset times.
ac matches that fingerprint to the starter's local profile and never launches a separate usage probe.
A cold or failed feed may delay pickup until a later refresh.

The [worker registry](../../../../ac-agents/src/worker.rs) owns the name, profile and JSON pointer, quota provider, arguments and exit input.
Add a row for another CLI whose login file and quota follow these conventions.
A new usage protocol or session observer requires its own adapter.
Worker launch support alone does not implement transcript import or folder trust editing.

### Automatic OpenCode model pair

Automatic OpenCode runs only the installation's free-first pair of one model and has no default.
Set both where that machine's automatic starts run: in `workspace.env` on the controller, and in the environment of the peer's tick unit or LaunchAgent on each peer:

```sh
AC_WORKER_FREE_MODEL_OPENCODE=opencode/deepseek-v4.1-flash-free
AC_WORKER_MODEL_OPENCODE=opencode-go/deepseek-v4.1-flash
```

On macOS put them in the LaunchAgent plist's `EnvironmentVariables`.
Then run `ac worker list` from a shell that exports the same two values and check that the OpenCode row shows both models and no `model_error`.
The free model must be `opencode/NAME-free` for the Go model `opencode-go/NAME`, without a `#variant`, because the configuration's default model drops variants.
Without both, rotation excludes OpenCode.
A named start such as `opencode:MODEL`, or `opencode` alone, which reads `AC_WORKER_MODEL_OPENCODE`, binds no account and bypasses the pair, the check and the Go reading.
The shared OpenCode database does not associate historical free-limit events with the current login. Selection treats that history as unknown and keeps the free route first, including after an account change. An older saved `free_exhausted` flag is cleared at entry before constructing either configuration or legacy arguments. An actual session free-limit response is handled by the existing recovery path below.

Every automatic start runs with `OPENCODE_CONFIG_CONTENT` that pins `model` and `small_model` to the free model and sets `enabled_providers`, with the Go provider enabled only when its checks pass.
The [quota reader](rotation.rs) checks that the Go reading is fresh and every window has credit.
Given those observations, `entry_fallback_iff` in [Rotation.lean](../../journal/spec/Rotation.lean) requires credit at both selection and entry to enable the Go provider.
The saved `go_fallback` flag means the paid model passed selection and listing.
Before entry on either host, ac reads the quota cache again from the selecting daemon recorded in `quota_base`, then verifies the bound login.
If the login has changed, even [during the request](<../../../../../docs/design/reviews/OpenCode Entry.md#login-replacement-during-the-request>), ac refuses the start.
A failed request, missing address, different quota account or reading that has expired by configuration time leaves the free model alone.
On a peer the [network check](machines/network.rs) follows configuration, so the login or credit can still change before the child starts.
A later positive reading cannot enable a model that skipped the listing check.
An exhausted, stale or missing Go reading leaves only the `opencode` provider, so no Go model, Kimi included, can run without a verified Go balance.
OpenCode 2.5.1 ignores `provider.<id>.whitelist`: with only `opencode` enabled, main observed 11 models listed, and 42 with both providers. The other models of an enabled provider stay reachable, so the pinned models, the listing check below and the plugin's exact switch are the defence.
A configured pair makes OpenCode eligible whatever the Go reading (`quotaAdmits`), regardless of historical shared-home 429 records. The login and account match, the skip list, the cursor and slot reservation still apply.

When the cursor chooses OpenCode, ac lists models before it claims a slot, outside the cursor lock, under the bound login in an empty temporary directory.
`opencode models` with the start's own configuration, `--standalone` for a database login as the start itself, must list the free model, and the Go model when the fallback is enabled, each as an exact line, within 60 seconds.
A missing model or a failed or late listing excludes OpenCode from this choice, and the same tick chooses again from the cursor, which now stands at OpenCode, so the next CLI in ring order starts and OpenCode waits for its next turn; the refusal names the missing model or the failure.
The check calls no model and keeps no state, so it costs no allowance; main measured the listing alone at over 20 seconds on a Mac, which every OpenCode choice pays.
The legacy seat runner called the free model inside the slot and moved to paid on any failure; ac adopts neither.
Allowance exhaustion is handled only from observed typed free-limit 429 evidence: during a session from Overlord's terminal observation under [OpenCode worker limits](#opencode-worker-limits); no other failure switches models or chooses paid.
On a v2 login, the model a session actually ran is recorded in OpenCode's database, which is where main observed the free model with zero cost.

A peer chooses its own CLI after the controller reserves a task for it, so the controller guards that choice through the reservation reply.
Every reply, new or replayed, adds to the peer's skip list each CLI whose reading lacks its route (`routeReady`): OpenCode unless the peer's current survey reports the free route.
A peer from an older release sends no route and would run its built-in Go default, so OpenCode is always skipped there even when another CLI's reading earned the reservation, and the machine view shows `No free-first model pair`.
A current OpenCode survey does not infer exhaustion from shared-home history. An older survey may conservatively exclude a route until refreshed.
A free route counts only for OpenCode, so a reading that claims one for another CLI still needs that CLI's quota.
Registration cannot be the guard, because a peer registers only after its CLI has started.
Upgrade the controller before its peers, because an older controller refuses a peer reading that carries a free route.
At selection, the free route stays first because historical events cannot be tied to the current login; ac does not probe a model.

### Pi and opengateway

Opengateway workers use the `pi` CLI, not a Codex profile. `ac worker list` and the fleet machine survey share the same Pi discovery and recognize it only when the bound executable reports 1.10.0, every managed Pi asset has the reviewed digest, and the effective `models.json` names exactly `opengateway`, `openai-completions`, `https://apis.opengateway.ai/v1`, `$OPENGATEWAY_API_KEY` and `deepseek/deepseek-v4.1-flash-eco`; a model-level API or endpoint override and a stored opengateway credential in Pi `auth.json` are refused because they would change or take precedence over the reviewed request and vault. The account identity names the provider and existing vault scope `ac worker-codex`, so rotating that value changes no configured identity and never exposes the value to inventory.
The worker survey also reads the team's OpenGateway balance and key status for a recognized Pi binding through the documented `GET https://apis.opengateway.ai/v1/credits` with the vault key in `Authorization: Bearer`, without exposing the key, account name, raw response or provider text. Only the controller's local survey and `ac worker survey` collect it; peer reservation and pickup offers use the survey without credits, and peers supply it through the existing five-minute `ac worker survey` import into `worker-peers.json`. Upgrade the controller before its peers because an older controller refuses a survey carrying `credits`; an older peer survey omits it and shows no reading rather than a failure. The response is parsed at the HTTP boundary into 6-decimal USD micro-integers and UTC epoch milliseconds for the general balance, credit line (nullable), available balance (`balance + credit_limit`, validated against the response), applicable `deepseek/deepseek-v4.1-flash-eco` model credits (`deepseek/*` or exact match, each kept separately, never summed across entries or machines), key status and reason, and each configured daily/weekly/monthly spending window's limit, spent, remaining and reset time plus the separate spend `as_of` time. Unknown fields, error bodies and non-matching model credits are discarded. A 401, 403, 503, transport failure or malformed response records `unauthorized`, `suspended`, `unavailable` or `invalid` with the local observation time and no snapshot, without failing the rest of the survey; the next successful survey replaces the error with a fresh snapshot. Credit observations use the same twenty-minute age and two-minute future freshness rule (`reset = None`), while expired model credits are ignored for usability at render time. Tokens shows each host's Pi balance/status in its summary and cell and all balance, credit, spending and observation details on selection, never as a percentage window or an account total. A fresh suspended or empty credit shows **Suspended** or **No credit** on the cell; this is display-only and the existing Pi allowlist admission and rotation contract stays unchanged.
An existing Codex profile whose endpoint resolves to opengateway is reported as retired before its key is read; another provider's Codex profile still takes the ordinary external-route path.
Run `ac worker install-pi` on a machine with Pi 1.10.0. It installs the reviewed model manifest, four managed agents, the subagent extension, the request-capacity policy and a distinct `ac-overlord-request-preview.ts` copy of Overlord's bridge. Installers serialize on a private lock. A missing asset is published without replacing a file that appeared meanwhile; a replacement first moves the destination aside, checks the displaced bytes against the inspected digest, and only then publishes the reviewed bytes, so a concurrent edit is preserved or restored instead of overwritten. Each displaced inode is retained in a reported `.ac-pi-displaced-*` directory so an editor that writes through an already-open descriptor after inspection does not lose its edit. It checks every ownership conflict before writing anything; its private manifest permits replacement only when the file still has the digest it installed or a reviewed legacy digest, and refuses local edits. It neither reads nor writes `auth.json` or `sessions/`.
To replace an old opengateway Codex deployment, first remove the retired opengateway profile files while preserving unrelated profiles. Set `AC_WORKER_PROFILE_CODEX` to an ordinary named profile or to `-` when the default Codex sign-in is wanted; profile files on the machine make ac refuse an unstated choice. In `worker-agents.json`, enable the Pi row whose account `ac worker list` reports and remove the retired Codex opengateway row. Keep an enabled ordinary Codex row only with its matching verified profile. Run `ac worker list` again: Pi must be recognized on the reviewed route and the ordinary Codex row must be recognized before either is selected.
The started child receives its provider key only after the same effective configuration, managed files and bound executable are re-read and verified. The key travels over a private one-shot Unix socket named only by the environment, never in the environment, arguments or a file. A Node preload consumes it and closes the socket before Pi code, extensions or tools load, keeping the value only in process memory; interruption before consumption leaves no plaintext file behind. Managed child dispatch sends the same value through an inherited anonymous pipe descriptor. The policy extension then registers the provider from that memory; if the policy cannot load, no provider credential is available to tools or requests. Project Pi resources and extension discovery are disabled; the three Pi extensions are named explicitly from the bound Pi directory, the child is forced to use sessions beneath that directory even when user settings name another session location, and the preload is supplied through `NODE_OPTIONS`. Named, automatic and resumed starts therefore all use Eco. Worker dispatch restricts child agents to the four managed files, strips agent model overrides and pins their requests to Eco. A completed child result requires a terminal assistant response with non-empty text; persistent streaming decodes complete UTF-8 chunks, chain substitution treats prior output literally, and chain forwarding uses that terminal response. The terminal response shown to the parent has a 16 KiB payload cap plus a short truncation notice; parallel child output and the model-visible result share the same cap, a combined parallel result has the same overall cap after its status summary, and omitted bytes remain in the tool details for explicit inspection. This bounds the large-output path that otherwise accumulates in a long parent session.
The managed launch enables Pi's hardware cursor through `PI_HARDWARE_CURSOR=1` and refuses a settings file that explicitly sets `showHardwareCursor` to false. Pi's empty composer is a visible cursor at column zero on an otherwise blank row between equal rules, followed by Pi's directory and a complete footer whose final field is exactly Eco with no provider or routed-model contradiction; a draft, truncated model, narrow footer, unequal frame, hidden cursor, terminal mode or any other dialog makes guarded typing refuse. Overlord advertises that observed channel, so ac messages and Ctrl-D exit use the same checks as other typed workers. Pi's `--no-session` subagents report usage in their parent tool result together with a stable response identity, provider and model, request timestamp and counters for each assistant response. Tokens validates those response sums against the aggregate, stores each response at its own request time so parallel and boundary-crossing children are not charged to the parent result time, and withholds aggregates that lack that evidence. It reads records with a stable call/result identity, preserves valid siblings, derives outstanding calls from persisted assistant tool calls and requires their recorded mode, ordered agents and consecutive one-based chain step identities, and marks missing, malformed, empty, partial or interrupted results as incomplete instead of estimating them. Persisted Pi auxiliary usage with provider, model and counters is charged under its stable record id; compaction and branch-summary usage without attribution, and unknown usage-bearing records, become gaps. Opengateway reports tokens but no provider cost, so Tokens retains the same token basis without inventing a price. `AC_WORKER_CONCURRENCY_PI` is validated from 1 through 1024 when selection records the worker and that recorded effective limit, rather than the later pane environment, controls every named, automatic and resumed start (default one). One user-owned host database holds the policy state, so separate Pi configuration directories share capacity. A SQLite immediate transaction reads the maximum outstanding cooldown, rejects participating workers with different configured limits, and admits or waits under one lock; live claims remain until release and abandoned or PID-reused claims are removed inside that same transaction. A typed 429 with a usable Retry-After records its deadline; a headerless or invalid-header 429 records a bounded shared fallback cooldown so waiting workers do not immediately repeat it. Provider-level retries are refused so every Pi retry returns through admission, cache warming is stopped before dispatch, and automatic and manual compaction and summary-producing tree navigation are cancelled because Pi's summary requests bypass provider admission and persisted message usage. Capacity claims record the Linux process birth token with the PID and recover a claim only while both still identify the claimant, so PID reuse cannot retain abandoned capacity. The installed policy is inactive outside an ac worker, which selects it with an environment marker inherited only by that worker's managed children. A refused model, admission, cooldown write or claim release exits the request process instead of returning after Pi catches an extension exception.

### CLI profile

Set `AC_WORKER_PROFILE_CODEX=NAME` when Codex is used on that machine through `codex --profile NAME`.
Put it where the model pair goes: in `workspace.env` on the controller, and in the environment of the peer's tick unit or LaunchAgent on each peer.
A named start reads the environment of the shell that runs `ac worker start`.
Every Codex start from such an environment, automatic or named, including a resumed one, passes `--profile NAME`; a named start binds and rechecks the login too, and reads no quota.
Named Codex starts with no profile setting bind and recheck the verified default sign-in through the same path; every automatic, peer or named Codex start records that binding in the slot, and `enter` rechecks and applies the same effective settings.
The [registry row](../../../../ac-agents/src/worker.rs) declares the profile argument, and setting the variable for a CLI without one excludes that CLI.

A machine that has any Codex profile and names none starts no Codex, automatic or named, and shows **Profile?** with that reason.
Any `NAME.config.toml` beside `config.toml`, a `[profiles]` table or a root `profile` key counts, and so does a `config.toml` that cannot be read.
ac cannot tell whether the person runs Codex there only through a profile, so it never guesses the default sign-in; `AC_WORKER_PROFILE_CODEX=-` chooses the default sign-in explicitly only when the profile-less path is verifiable.
ac computes Codex's effective settings once per start from `config.toml`, the selected legacy `[profiles.NAME]` table and `$CODEX_HOME/NAME.config.toml`, with the profile file overriding the legacy profile and both overriding `config.toml`; provider tables merge per key from the profile file over `config.toml`.
The profile-less path, `-` and a named profile all pass that one computation, and one function decides its own-login or external-provider route from it.
The profile-less path reads `config.toml` only and refuses a root `profile`; an explicit `AC_WORKER_PROFILE_CODEX=NAME` selects its profile even when a root `profile` key names another default.
A profile-less setting with no profiles and a root `profile` or unreadable config returns **Unchosen** first; explicit `-` returns **Profile?** with the own-route reason for root `profile` or overrides.
Any refusal occurs before auth.json is read or a checkout, slot or window is touched.
The schema keys from `codex-rs/core/config.schema.json` that affect a model endpoint, provider, login or credential store are:

| Schema key | Effect | Own login | External `env_key` profile |
|---|---|---|---|
| `model_provider` | selects the provider ID | absent or `openai` | a non-`openai` valid label; `openai` is refused |
| `model_providers` | provider definitions and their fields | unused non-`openai` tables allowed; `[model_providers.openai]`, non-table values and unknown fields refused | the selected provider table only, using the closed field list below; `[model_providers.openai]`, non-table values and unknown fields refused |
| `openai_base_url` | overrides the built-in `openai` endpoint | refused | refused |
| `chatgpt_base_url` | overrides the ChatGPT endpoint | refused | refused |
| `cli_auth_credentials_store` | CLI credential store | absent or `file` | absent or `file` |
| `forced_login_method` | restricts the login method | refused | refused |
| `forced_chatgpt_workspace_id` | restricts the ChatGPT workspace | refused | refused |
| `oss_provider` | selects the local OSS provider | refused | refused |
| `experimental_realtime_ws_base_url` | overrides the realtime websocket endpoint | refused | refused |
| `experimental_realtime_webrtc_call_base_url` | overrides the realtime call endpoint | refused | refused |
| `model_catalog_json` | points at a model catalog file | refused | refused |

`profile` and `profiles` select or define config layers rather than set endpoint/provider/auth/store; the legacy table accepts only the 28 `ConfigProfile` schema keys, and a `profile` or `profiles` key inside a selected profile file is refused.
The `mcp_*` authentication and OAuth keys in the schema configure MCP servers only and are not part of the Codex model-login route; every root, profile-layer or legacy key outside the schema sets is still refused.
The schema keys in the table are also refused when inherited from `config.toml` into a named profile or overridden in its profile file, including legacy `[profiles.NAME]` keys.
An inaccessible, malformed, oversized or wrongly typed `config.toml`, a non-table `profiles`, a non-table `model_providers`, or a non-string selector is refused before any account or vault read.
This also holds when a newer ac finds a Codex that an older one could not: nothing starts under an allowlisted default login until the machine says which sign-in to run.

ac reads the profile as Codex layers it, without running Codex: `$CODEX_HOME/NAME.config.toml`, then the legacy `[profiles.NAME]` table, over `config.toml`, each provider field through the file and `config.toml`.
A profile that is absent or unreadable binds no account and nothing starts on the default sign-in instead.
A worker observed Codex 0.177.4 read only the file and refuse `--profile NAME` while `config.toml` still holds `[profiles.NAME]`; the Codex of the machine this was built for is newer and unobserved.
ac resolves either form because the setting names the profile the person already runs, and leaves a refusal to Codex, whose exit the worker's `status` shows.

A profile named `openai` keeps the ChatGPT account and its usage reading only when every row of the table takes the own-login allowed value; any other effective schema setting refuses it with **Profile?** and the authentication reason instead of binding auth.json.
Any other profile is its own account only when it authenticates with `env_key` and nothing else: the table takes the external-profile values, every provider table across the profile file and `config.toml` holds only non-authentication fields, and its `env_key` variable is readable.
Of the 25 `ModelProviderInfo` schema fields, the accepted non-authentication fields are `name`, `base_url`, `env_key`, `env_key_instructions`, `wire_api`, `request_max_retries`, `stream_max_retries`, `stream_idle_timeout_ms`, `websocket_connect_timeout_ms`, `supports_websockets`, `supports_standalone_web_search`, `capabilities` and `model_catalog_url`; the refused fields are `auth`, `aws`, `credential_file`, `env_http_headers`, `experimental_bearer_token`, `gateway_oauth`, `http_headers`, `location`, `project_id`, `query_params`, `requires_openai_auth` and `usage_url`, and every unknown field is refused before the vault is read.
Such a profile's account is a digest of its provider ID, its `base_url` and the value of its `env_key` variable, with framing `profile\0provider\0base_url\0value`, and Overlord has no usage reading for it.
A profile missing that bound credential binds no account, shows **Profile?** with the authentication reason, and is never selected or started.
Such a profile starts, automatically or by name, only when an enabled Codex entry of this machine's `worker-agents.json` names that account, which `ac worker list` prints in the same environment.
Under discovery, with a disabled entry, which is how Skip leaves one, or with a file that cannot be read, it never starts.
`usageAdmits` in [Admission.lean](../../journal/spec/Rotation/Admission.lean) is that rule for the selector and the board, and `namedAdmits`, defined through it, for a named start; both leave `quotaAdmits` and the Go fallback as they were.
The selector, the survey and a named start take the listing from one function, and a named start reads the file only for such a profile, before it looks up a checkout, claims a slot or asks for a window.
Listing the account is the operator's statement that this profile may run without a reading; ac cannot tell when its provider's allowance runs out.
The board's profile line says why in every state that shows the profile: for another provider billed through a profile, the provider bills it, so ac cannot read its usage; for Pi, OpenGateway credits are read and shown separately while the profile's account allowlist still governs starts.
A changed key or address is another account, so the entry stops matching and the board shows **Not allowed**.
The listing is read when a start is chosen; the pane's entry reads the account, the profile and the key again, and a later change to the file applies to the next start.

To move a machine to a Codex profile, set the variable, import the provider key into that machine's vault, run `ac worker list` in that environment, replace the Codex entry of its `worker-agents.json` with the printed `account`, and only then rely on automatic starts. Do not do this for opengateway: that provider uses the Pi worker above, and a stale `AC_WORKER_PROFILE_CODEX=opengateway` setting or Codex account row is operator-owned migration debt to remove.

The provider key lives in that machine's [ac vault](../vault/mod.rs), in the scope `ac worker-codex`: SLUG is the home repository and DESTINATION is `worker-` and the CLI's name.
Import a `.env` that sets the profile's `env_key` variable, for example `grep '^export NAME=' FILE | ac vault import ac worker-codex`; an import replaces the whole scope, so one file holds every variable that CLI's profiles name.
ac accepts `export` and reads a single line, bare without spaces, quotes, backslashes or `$`, or in single or double quotes without a backslash.
For bare values a space before `#` starts a trailing comment, while `a#b` keeps its hash.
For these worker scopes the flags from import, list and rotate mean that [the worker reader](../vault/mod.rs#worker_provider_key) can parse that variable on this machine.
Check the selected profile and account with `ac worker list` and check admission separately on each machine.

A local import changes only that machine.
To provision another authorized machine once, use `ac vault deliver ac worker-codex -- RECEIVER` only with a trusted receiver authorized for **every** variable in that scope.
The receiver must authenticate the destination, check the exact scope and complete transfer before passing the intact document on stdin to `ac vault import ac worker-codex`, and report success only after import succeeds.
Keep values out of arguments, logs and responses.
If trust covers only a subset, stop.
After a lost reply, while both ends are still authorized, repeat delivery only to a receiver running `ac vault verify ac worker-codex` against the same source version.
A failed delivery leaves agreement unknown, including on mismatch or deletion.
Check the destination locally and require fresh authorization before replacing anything.
To revoke a local copy use `ac vault delete ac worker-codex` on that machine.
Independent copies need separate revocation and already running processes may still hold the old value.
A missing vault, scope or variable, an empty value, another form of value, or vault files that are not private to the account all show **Key?** for that CLI alone, and nothing starts.
Destinations of `ac` that begin with `worker-` are not release targets, and `ac vault project` refuses them.
A shell file and a process's environment are not read for the key, so the person's own shell export and the vault are two copies: after a key change, import it again and replace the allowlist entry with the new `account`.
The record keeps the variable's name, never its value, and ac keeps the value in no cache.
Every reader, the survey, a selection and the entry in the pane, reads the vault under the HOME the binding recorded, with a shared lock it releases before returning.
At entry ac reads the value once, checks the account digest with it and passes that same value to Codex in that one variable.
A value that differs from the one selection read, or none, refuses the start with the reason in `status`.
A sign-in bound without a profile is also refused at entry when a profile has appeared on the machine since, unless `-` chose it, and a default sign-in's root config is rechecked the same way.

## Judge session

A delivered report waits for the session its task names as consumer, and a [cron wake](<../../../../../docs/design/Cron Wake.md>) of that session judges it.
The session is separate from the machine's `cron-HOST`: members run under that name, and no wake hands a session its own report.
A report whose judge is main stays with the live main; while the seat is vacant nobody judges it.

Set up one judge per machine. Main or the commander runs this once, on the machine that holds the store; `STORE` is the workspace store, `ADMIN` its `commander.key` and `HOST` the short host name of the judge's machine (`hostname -s`, systemd's `%l`).
`SOURCE` is the ID of the commander comment whose words allow this judge.

```sh
E=http://127.0.0.1:4817/agent-company
jq -n --arg s judge-HOST '{key:($s+"-register"),command:{operation:"register",session:$s,engine:"claude",provider_session:$s,label:$s}}' > register.json
ac workspace apply "$E" "$ADMIN" register.json
ac workspace show "$E" "$ADMIN" | jq --arg s judge-HOST --arg c "$SOURCE" '{key:($s+"-grant"),command:{operation:"grant",session:$s,scope:{kind:"company"},capabilities:["assess"],source:(.comments[]|select(.id==$c)|.source),reason:"Judge delivered reports from a cron wake"}}' > grant.json
ac workspace apply "$E" "$ADMIN" grant.json
(umask 077; mkdir -p ~/.local/share/agent-company/credentials; ac workspace key "$STORE" judge-HOST > ~/.local/share/agent-company/credentials/judge-HOST.key)
```

For another machine, send the last command's output there as [Install](<../../../../../docs/Install.md>) sends a session credential.
`company` scope lets the judge assess any task that names it; where the commander's words cover less, use `{kind:"target",key:"task:TASK"}` once per task, under its own request `key`.
No other scope covers a task, and `assess` is the only capability to give.

Then name `judge-HOST` as `consumer` when opening or revising each task it should judge.
A task a cron wake opens by itself names main or the commander, so this judge never sees it.

On the judge's machine, make its timer from the member's units, which keeps the same slot count, path and repository, and gives the judge its own state folder and key:

```sh
cd ~/codes/agent-company
mkdir -p ~/.config/systemd/user
sed -e 's|/state/agent-company/member |/state/agent-company/judge |' -e 's|/cron-%l\.key|/judge-%l.key|' -e 's|member wake|judge wake|' deploy/agent-company-member@.service > ~/.config/systemd/user/agent-company-judge@.service
sed 's/member/judge/g' deploy/agent-company-member@.timer > ~/.config/systemd/user/agent-company-judge@.timer
systemctl --user daemon-reload
instance=1
systemctl --user enable --now "agent-company-judge@$instance.timer"
```

A judge turn takes a work slot, so it waits while every slot is held.

Every worker of one operating-system user can read that key file, so this separates who is offered a report, not what a process could do.

The wake reads `assess` from `select` and hands one report to a turn that takes no task.
A stopped task of the session comes first, then a report, then ready work.
A turn that ran to its own end is not offered the same report again until the report or its correction changes; one that failed, stalled or hit the wall bound is tried three times at once and then an hour after each attempt ends.
Reports not yet tried go first, then the least recently tried, so one that keeps failing starves no other.
Every report a turn was handed and left unjudged is a condition of `judge-HOST`, `unjudged TASK` at level `attention`, which the next wake after a verdict removes.
The wake replaces that session's whole set of readings, so a judge session reports nothing else.
Conditions show on the board and message nobody.
A stopped timer lets them turn unknown after an hour.

## Whose authority

`start` and `pass` take KEY, the credential file of the session that starts the worker, as an argument, the form `ac workspace apply` already has; nothing is stored or inherited, and both read the workspace with it.
`pass` registers the worker, grants it `work` on the one task and later revokes that grant with `STORE/administration.key`. Before closing the pane or releasing the slot, it returns conversations still assigned to the worker to the current main, using the starter’s manage authority and a generation check; the return changes no task revision or report. A failed return is followed by a fresh read of the route: only a route that no longer names the worker lets the slot release; a route still the worker's, or one that cannot be read, leaves the slot held for another pass.
Those requests are stored under the actor `administration` and carry `acting`, the session named by KEY's own prefix, which the grant and each receipt record.
Each of those requests also carries KEY's credential, and the server refuses a request by the administration key that names no session, names one whose own credential does not accompany it, or names a reserved name; so `acting` is proved as far as holding that session's credential file proves it.
The [administration identity](<../../../../../docs/design/Workspace Authority.md>) passes no assignment, so `pass` assigns the task's conversation with KEY itself, under the starter's name and by its own `manage` on the task.
The order is register, grant, assign, then the credential file, so a worker that finds its credential can take its task at once.
A starter without `manage` leaves the worker registered and granted with no credential: each `pass` fails with the refusal, and the worker stops after its two-minute wait.
The same starter must repeat that `pass`, because the stored register and grant requests name it.

If main overtakes a restart before assignment, a busy agent keeps its pane. An idle one receives only a guarded exit request for its exact session. A draft or an unreadable input blocks the request.
The pass reserves the exit request in the slot before sending. Only an explicit refusal clears the reservation. A lost reply or interrupted send requires a pane check.
Only after enter records the child’s exit can a pass close the remaining shell or, once the pane is gone, revoke the grant and release the clean slot.
A delivered repair can be overtaken by rejection or acceptance. Cancellation and a later revision also displace an unassigned repair or paused restart.
For a waiting or reported task whose old holder's engine is reported undeliverable (or whose concrete pane positively advertises `delivery:"none"`; `unknown` and missing evidence stay blocking), resume ignores only that old owner in its held calculation and launch lock, so a replacement can start in a free slot. The replacement's own occupancy still blocks further restarts; the old slot, grant and window stay until a person quits the old CLI because closing it could lose an unsent draft. Manual typing into the old window is outside the automatic guarantee.
The [reproduction](<../../../../../docs/design/reviews/Displaced Restart.md>) covers the order of events.
A wait that names prerequisite tasks in `after` is never restarted by a message. Resume skips it, and the automatic restart `assign` refuses it. Once the named tasks are accepted, a member takes it with a new generation ([journal rule](<../../journal/Journal Contract.md>)).
The same holds for a later prose or uncertain wait of that sortie. Resume, the restart `assign` and cron's owner continuation (`prerequisites::message_continues`) allow a message restart only when the latest wait is prose and every earlier hold is accepted with the requirements, consumer and mission revision it recorded. The trigger check `valid_trigger` stays provenance only, so cleanup can still prove a displaced restart after the task leaves the waiting phase.
Bound: when a hold's prerequisite is revised between restart launch and assignment, the assignment is refused while the task stays waiting. An owner's re-wait in that window has the same effect. Displaced cleanup covers only idle phases, so that keyless attempt keeps its slot until main acts on the supervisor's refusal.
The reservation must still match the name, report and trigger. The task must be ready, accepted or cancelled in the same work generation with no newer report or claim. Acceptance keeps the original report. The registration and sole work grant must belong to this launch.
A successful assignment receipt, a conversation or sortie belonging to the worker, local changes, a slot commit unreachable from any Git ref, a credential or uncertain pane identity prevents this recovery.
Each pass checks again before acting, including after a lost revoke reply, without writing an exit file, returning a conversation or revising the task.
A restart credential also requires the current assignment generation and task basis to match the committed restart.

## What a start refuses

- A KEY that is the commander's or the administration's, before a slot is claimed; whether KEY's session has `manage` on the task is not checked until `pass` assigns.
- A NAME that is already registered, before a slot is claimed; a name is used once.
- A task that another session has taken and is working, in `start` and again in the `pass` that registers; nothing is assigned away from that session.
  When the seat loop's own confirmed ledger row names this worker and task, and fresh state shows the worker absent from the sessions and grants, unassigned and without a sortie, with the task's conversation and current sortie naming the same other session, and the slot is clean, `pass` instead writes the exit mark and closes the pane, and the next `pass` of the same repeated loop releases the slot; the other session's conversation, task and tree are untouched, and no error text is read.
  A manual start, a dirty slot or any registered worker gets the refusal below.
  After the refusal in `pass` nothing is registered and the slot stays held: the worker stops after its two-minute wait, each later `pass` then answers that the agent exited before it was registered, and the person who started it closes the window and runs `ac slot release` with the slot's token, after which NAME can be started again.
- An AGENT it does not know, before a slot is claimed.
- A window overlord refuses with 409, or an overlord that is not listening: nothing was created, and the slot is released.

Any other failure of the create, a timeout, another status or an answer without a pane, may have made the window.
`start` then sends the same create once more with the recorded `request_id`, which overlord answers with the first pane.
If that fails too, `start` says the creation is uncertain and keeps the slot and its record, and `pass` answers that the pane is gone with status 2.
A person then looks in overlord for a window whose directory is the slot `ac slot list` shows for NAME, closes it if it exists, and runs `ac slot release` with that slot's token; NAME was never registered, so it can be started again.

## Limits

- Two starts with one NAME at the same moment both pass the name check, which is a read by the client, and both claim a slot and ask for a window; `pass` and `enter` find only the first slot, so the second slot and its window are released by hand as above.
- `administration.key` and `commander.key` lie in the same store folder, mode 600, owned by the user every agent runs as, so an agent that is not sandboxed can read both; the keys separate names in the record, not holders. The slot tree is the same user's too, so the worker can write it; `ac slot release` sends nothing over the network and trusts nothing in the tree or in the slot record, while `pass` clears ended workers' board rows with its own address and key passed as its own arguments. The [sweep](sweep.rs) considers this starter's `Worker NAME ownerless change`, `Worker NAME exit blocked` and `Worker NAME live agent in slot` rows, plus a worker-reported `Worker NAME free limit` row whose reporter is that name, when its trailing ` claim:{inventory}:{slot}.{generation}` stamp matches this inventory and [claimEnded](../../journal/spec/Worker.lean) accepts an older generation or a free slot at the stamped generation. It retracts the worker limit row with the stored credential for that worker name while the credential file remains, writes and requires a retained marker beside it before the request, removes both after a successful retract, and leaves the marker after a lost or uncertain reply so the next sweep removes the credential once the row is gone; if the marker cannot be written no retract is sent; missing stamps, slots, reporter match or credential confer no permission. The inventory keeps its generations through count changes, a claim increments and a release preserves them. This assumes one intact inventory without rollback or counter overflow.
  A standalone pass checks even when its worker is absent. Resume uses the initial board snapshot before its first pass so an old warning can make room within the fifty subjects. A final check covers later releases, including a hand-released last worker. Each sweep shares one eight-second network budget, rounding the remaining timeout down to whole seconds, and one [guarded retract](../readings.rs) across eligible subjects. The first warning on a live pre-upgrade claim obtains the inventory identity under the slot lock. A still-held worker can clear only its own stamped warnings. Earlier unstamped rows need explicit retraction. A newer report invalidates either clear, even when a delayed request arrives after slot reuse; passes from older builds still send unconditional retracts until they are drained. A late whole-set observe can still restore old rows until the next sweep, and can replace or drop a newer row of the same reporter until that worker's next pass shows it again.
  The claim check protects only local files written by the upgraded process; it cannot order two replies within one claim or make a pane operation atomic with the local read before it.
  Resume skips its final board read only when it attempted no pass and every initial subject is readable and lacks the `Worker ` prefix. Later arrivals can wait until the next tick.
  A missing or unreadable `state.json` is not treated as an empty inventory; the sweep does nothing and `never_took` reports nothing rather than every confirmed start.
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
The launchers use `claude --dangerously-skip-permissions`, `codex --dangerously-bypass-approvals-and-sandbox`, `muse --yolo --workspace TREE`, `opencode --auto --standalone --prompt` or [`agy --dangerously-skip-permissions -i`](https://antigravity.google/docs/learn/permissions-and-unattended-runs/).
These workers have the access of the local user.
To exit, ac sends `/exit` for Muse, Codex and Claude, `exit` for OpenCode and [Ctrl+D](https://antigravity.google/docs/cheatsheet/) for agy, with a matching idle session required.
Overlord refuses that text for OpenCode, whose input it cannot vouch for, so a local `pass` closes its pane instead and a person quits a peer or restarting OpenCode worker.
The automated launcher tests use stand-ins for agy and OpenCode.
What remains is the allowlisted environment above, the grant of `work` on the one task, and the member skill's rule to stop and raise an act that cannot be undone, which is an instruction to the worker and not an enforced bound.

## Decided (seat loop)

The seat loop excludes automatic installation incidents with a `ws-state-build-` task ID followed by 32 hexadecimal digits.
Main can investigate or delegate them explicitly, so a worker installation cannot trigger another automatic start for its own performance evidence.
The goal shows the routed holder for these manual pickups.
Opening an incident records the pickup reminder immediately using the same task, revision and generation as the periodic check.
Only the main route receives this early reminder while the pickup is still current and unpaused.

A timer is the controller's `every` clock, not an OS timer: the workspace server ticks `resume`, `landing` and `seat` in the same process, so no second service or environment can drift. `seat::tick` starts at most one interactive worker when this machine has a free slot and takeable work (`seatCandidate`), and nothing when the loop is off.
When three or more current ac reports are ready for final validation or own a merge or installation fence, local and remote pickup and new hand starts defer ac work.
Other repositories stay eligible. Checks in progress, open decisions before reservation, manual reports and installed results awaiting assessment consume no capacity. Resumes keep their existing rules. In-flight workers keep passing through `resume` while the loop is off; seat off never closes a session main started. The loop needs both `AC_SEAT_KEY` and the resume key: a started worker whose resume key is absent would hold its slot forever, so the seat tick checks the resume key before starting and fails with the fix named. After a main rotation each tick follows the store's own copy of the current main key instead of erroring every tick. Hand starts and resume restarts do not write the seat ledger; only seat starts do, so a hand start never opens the ledger and a resume sortie is counted through sorties. The commander switch is the `seat_loop` command (`enabled`, full `skip` list, `reason`), shown on the company index with the last tick reason, and `worker-agents.json` mirroring only writes entries whose skip state changed, restoring only entries the loop itself disabled, by temp file plus rename. Wasted sessions are `wasted` in the company stats: a sortie with no report plus a ledger start that never took. A failure that never held a slot is refunded with backoff; a failure that held a slot keeps its reservation, so two failed starts sunset one basis instead of retrying forever.

Home and look show [seat delays](seat_backoff.rs#delay) per ready task because the last tick can stop at a different task or truncate its summary.
For the current attempt basis, an active seat retry takes precedence over a cooldown, then the restart limit applies.
The [board validator](holdings.rs#ledger_tag) tracks each ledger table independently since they appear on first use and deadlines expire without a write.

## Open

The offered list, capacity, the check and its occurrence, the transcript import and the retry that looks for the slot's shell pane belong to the design's later steps.

## Native observation

Install the [daemon built by this checkout](<../../../../../docs/design/reviews/Native Worker Observations.md>) before upgrading ac.
The built-in Muse, Muse quota and OpenCode adapters supersede older extension files at startup and reload.
The existing enabled flags still apply.
No per-CLI observer installation or Python runtime is needed.
Use the same HOME and CLI paths for both services.

Muse Code 1.4.28 holds a registry entry identifying its PID and a lock identifying the same session.
The daemon reads up to 1 MiB of the log tail and uses the pane title from the normal scan.
A pending question, an open turn, a spinner or a missing title prevents an idle decision.
The deployment fork requires the cursor immediately after the prompt with only whitespace or a dim placeholder after it.
Bright text blocks guarded delivery even if it matches a known hint.

OpenCode needs a recognized process holding its SQLite database and exactly one pane in that directory.
For a standalone TUI with no database handle, a single direct child with the same executable running `serve --stdio` may hold that handle.
A named start without a model and an automatic database-bound start both use standalone mode.
OpenCode 2.5.1 rejects `--model` on the primary interactive command.
For a database-bound start, entry pins the free model and restricts providers to the free route and any verified Go fallback through process-local `OPENCODE_CONFIG_CONTENT`.
Named starts with an explicit model and legacy automatic starts still require a CLI accepting `--model`.
The observer matches a unique unarchived top-level `session_v2` row created since process start at second precision.
It reads integer busy and idle times and leaves missing or ambiguous identity unconfirmed.
A v1 database, resumed older sessions, nonstandard process names and multiple new rows can prevent registration.
OpenCode does not supply a draft check for guarded typing, so Overlord refuses every guarded typed input to it: exit text and nudges answer `agent does not report whether its input is clear`, and nothing is typed. ac message delivery for an idle OpenCode session uses the separate prompt path below and never the composer.
On Linux, Overlord reads a standalone TUI's unique `serve --stdio` child's loopback listener and `OPENCODE_PASSWORD` from `/proc`. A message request marked `delivery:true` for an idle OpenCode session derives an idempotent `msg_...` id from the ac delivery id and POSTs `/api/session/{id}/prompt` with `delivery:"queue"` and `resume:true`. A request carrying `model:{providerID,id}` is accepted only with that same guarded prompt delivery; Overlord first POSTs `/api/session/{id}/model`, requires its 2xx (including a bodyless 204 on a kept-alive connection), and only then sends the prompt within the same six-second budget. The budget is checked before connecting and bounds the connect timeout; an ordinary pre-send prompt connect timeout is a definite refusal, while a model-switch connect timeout and any connection failure after a successful model switch are uncertain so the same request id can retry. A definite model refusal sends no prompt. 2xx is accepted once; for an ordinary prompt 400/401/403/404/405/409/413 are definite refusals returned to ac as 409 (ac takes back the attempt), while 408/429, other statuses, and write/read failures are uncertain and never retried. A Linux daemon advertises `delivery_model:true` in `/api/capabilities`; recovery requires it before sending a model-switch request, so upgrade and restart Overlord before using automatic Go continuation. If the scan or POST races a turn that just became busy, `queue` waits for that turn to end instead of steering it. The pane advertises `delivery:"prompt"` only when runtime discovery finds the private server; a readable Linux OpenCode process that is not `--standalone` advertises `none`, failed or incomplete discovery advertises `unknown`, typed CLIs advertise `typed` and unsupported CLIs `none`. The observer reads the latest delivered `session_message` user text as `latest_request`; inbox items waiting behind a turn are not messages and do not mark seen. Discovery is Linux-only; elsewhere `delivery` is unavailable and the guarded refusal stands.
A screen reader cannot replace that check. OpenCode 2.5.1 keeps an unsent draft only in memory, and text typed after it joins it: `exit` after `DRAFT` sends `DRAFTexit` and does not exit.
On a Mac, main saw a draft scrolled above blank visible rows reappear with Up, so blank rows on screen do not prove an empty prompt.
Overlord's input lock also excludes only its own requests, not a person typing into the pane between its check and the Enter that follows a paste by 150 ms, and main saw a simulated keypress joined as `exitHUMAN567`.
A reader of the visible box was therefore withdrawn (main's review of PR #567).
What is guaranteed: no exit, delivery or nudge is typed into OpenCode; its pane is closed after its own exit, a refused registration, or, for a local worker, once its report is recorded and Overlord refuses the guarded exit because it cannot read the composer (as for agy and Pi).
That close discards any unsent composer text and is not done for an exact restart or for a peer worker, whose OpenCode pane keeps its slot until a person copies out any unsent text and quits the agent in its pane. `enter` then writes the exit status and the pane ends, and the next `pass` or peer tick releases the slot (`stand` in [Worker.lean](../../journal/spec/Worker.lean)), unless the slot holds uncommitted work.
After a take or report with no exit mark, a missing pane without that status releases nothing regardless of who holds the conversation, because a tmux error gives Overlord an empty listing while the agent still runs. So closing the window, which kills `enter` first, leaves the slot held as `vanished`.
Confirm a real provider turn, the session ID and exit behavior on the target host before enabling unattended use.

### Idle after taking work

The start prompt tells every worker that after take there is no turn or time limit and that a wait is only for a concrete dependency the worker cannot resolve, naming who can unblock it (including main) and the observable evidence that permits resuming.
Codex workers on 2026-12-20 sent wait within minutes for size alone or ended a turn with neither report nor wait, and one resumed once main wrote that no limit applied.
This alert is the safety net for a session that still stops; it does not replace the prompt.

A [supervisor pass](outcome.rs) can see an idle worker with a running take and no report before the next goal check.
It leaves the worker, grant, window, slot and checkout alone.
Main receives a dated observation in the task conversation and checks the current state before intervening.

[Observation.lean](../../journal/spec/Worker/Observation.lean) requires a stalled standing, the original task conversation, matching provider and a completed turn at or after take.
An older report cannot end the local worker's current take on a revised task.
Only the original task route and its live registration grant can authorize the observation.
An unrelated grant cannot replace a revoked one.
After a peer retakes a revised task, a historical cancellation still guards cleanup while the new take owns the observation.
The completion must be at least twenty minutes old on synchronized clocks.
An exact idle pane with no pending questions supplies that evidence.
The [slot's own evidence](#member-progress) must also have stayed the same for twenty minutes, so a worker idle at its prompt while a build or browser test of its own runs gets no alert; an incomplete or failed sample neither raises nor closes the alert, a baseline counts as quiet only when none of the worker's own processes is alive and nothing it dates is younger than twenty minutes, and a machine without process information (no `/proc`) alerts as before.
Slot evidence observed advancing after the alert closes that completion's episode without a new notice, so the goal check no longer counts it as open.
An unknown host, an approximate observation or a missing completion cannot start an episode.
The supervisor needs a live pass, a supported provider and the registered session.
The time bound governs eligibility, and delivery still needs an available main.

A receipt records each advance for the current take and native completion time.
The controller accepts an idle alert only after a receipt records that same completion as observed.
The first sample can record the completion even while a question is pending.
An older completion cannot displace a newer one.
The same completion can trigger one alert once eligible and cannot reopen after closing.
Observing the same stage again writes nothing.

The pass reads the pane before checking the current take so a previous report cannot authorize exit during a slow pane read.
Before an ordinary exit, pane close or slot release, the local pass checks the task in the journal in case a take committed while the state response or pane lookup was in flight.
For close and release it checks after verifying the pane or looking for a live agent and before returning any conversation.
If the phase, revision, generation or take ID changed, or the check fails, the pass keeps the slot and leaves the route, grant and exit marker alone.
It sends no keys on that decision.
This check cannot prevent a take after the final journal read.
Before sending an alert or confirming resumption, the pass records any newer completion and then checks the exact session once more.
This retires the previous alert even if the second read fails.
A matching idle confirmation can trigger the alert in the same pass.
If the confirmation shows a still newer idle completion, the pass records it and leaves its confirmation to a later pass.
Working without a timestamp can close only a known completion.
If its first receipt arrives after the working pass, that receipt alone cannot send an alert, but a later matching idle confirmation can.
Overlord can reuse a recent scan, so the two API reads need not come from independent scans.
A matching OpenCode quota observation takes priority, even on a repeat of a previously notified limit.
Two completions with the same provider timestamp share an episode.
The [delivery selection](<../delivery/Delivery Contract.md>) rechecks current ownership before a delayed send.

### OpenCode worker limits

The [native observer](../../../../../vendor/overlord/src/file_state/opencode/terminal.rs) projects `task.terminal` for completed OpenCode turns.
It reads the session and up to sixteen idle events by descending sequence in one SQLite snapshot.
The latest event must match the session's outcome and idle time.
A failed summary permits looking past consecutive no-route failures.
A success, interruption, malformed event or different error ends the search.
Only typed Go and free limit errors with integer status 429 qualify.
Generic rate limits remain separate.
Older daemons omit the field, missing schema is unsupported and inconsistent evidence is unknown.

Local and peer supervisors use the [same check](outcome.rs) for a stalled worker.
The registered provider session and active assigned sortie must match, and the failure must fall between take and turn completion.
Keep peer and controller clocks synchronized.
A second indexed lookup finds the latest preceding success or interruption in the session.
Its successor sequence (zero without a resolution), the limit category and the sortie identify the episode across restarts.
Repeats and a subsequent routing failure in the episode share one request key.
A new resolution allows a later failure to generate another notice.

The controller sends a dated observation through the existing [wait notice](<../delivery/Delivery Contract.md>) path to the current main.
The task continues running and the pass takes its ordinary action.
The message includes the provider retry delay at failure when available.
It cannot establish which usage window ran out.
Check current progress and quota reset before resuming, especially if main was unavailable at the time.
A later recovery leaves the historical message intact.
No provider error text, response or account is included.
See the [qualification record](<../../../../../docs/design/reviews/Worker Limits.md>) before enabling the observer.

On a free-limit observation, the same check also attempts automatic continuation on the paired Go model before retaining that notice.
It checks that this process's local Overlord base (`AC_OVERLORD`) advertises `delivery_model:true`, then reads only that daemon's `/api/quotas` (not the worker-written `quota_base`), the workspace state with the worker's own key, and the bound login.
It requires the recorded automatic pair, `go_fallback` and the `entry_go_fallback` written by `enter`, and the [Lean rule](../../journal/spec/Rotation/Usage.lean) `freeLimitFallback`: the free limit is observed, Go was enabled at entry, the Go reading is fresh and positive before the switch, and its account still matches the login.
An older daemon without either the model-switch or automatic model-restoration capability is blocked with a board reason and no request. Overlord preserves the switch outcome separately from the continuation and restoration outcomes. If the switch succeeds and the continuation is definitely refused, Overlord restores the recorded free model; the episode is failed with both outcomes visible. If restoration is refused or uncertain, the board says that the paid model may remain active and recovery stops for a decision before resuming instead of retrying the recovery request.
It also requires the task to be running with the same current sortie owner, worker route and live grant; any change leaves the reason on the board without calling Overlord.
Before `take`, a rested idle `free_limit` on a ready task whose primary route is this registered worker with a live grant uses the same capability, login, Go-reading and Lean checks; its episode key is a `worker-limit-<digest>` seeded by the task, provider session, kind and `after_seq`, its authority requires phase `ready` with no current sortie, route and live grant, and the pass acts `look` instead of typing exit so a successful switch queues the fixed continuation and a blocked attempt keeps the board reason.
Historical database events do not establish the current login's exhaustion, so selection starts free and the runtime recovery path handles an observed 429.
The worker-owned `.worker/.ac/free-limit.lock` serializes one transition at a time and `.worker/.ac/free-limit.json` records the episode `worker-limit-<digest>`, state, reason, board condition and whether the board row has been reconciled.
The episode state is saved as `uncertain` with its condition intent before the model-switch request is sent; if that save fails no request is sent, and a crash after sending therefore still leaves the episode retrying. A successful switch and queued fixed continuation `Continue from where you left off.` becomes `done`; a definite Overlord or model refusal becomes `failed` with no retry in that episode; a lost, timed-out, throttled or 5xx answer becomes `uncertain` and retries the identical request id and body; a changed reading or authority re-evaluates from `blocked`, remembering that an earlier attempt in the episode was uncertain so a busy, waiting-for-answer, tmux-mode, unknown or approximate-state refusal after the block still remains `uncertain`.
[Busy refusal](limit_recovery.rs#busy_refusal) matches only a complete Overlord preflight message because a continuation or restoration refusal can quote the same words after the model has changed.
A new episode resets the episode state, and a missing or corrupt state file is treated as no prior recovery while forcing one reconciliation against the worker's own board row.
Condition intent is saved before the worker `observe`, and a failed intent save refuses to publish the reading; cleanup, recovery and episode rollover reconcile the `Worker <name> free limit` row through the worker key even when the saved condition flag is absent or false, so a lost or corrupt state file or a failed save cannot leave a stale reason.
When the switch is blocked, refused or uncertain, the worker reports its own attention reading `Worker <name> free limit` with the claim stamp and reason, so `show`, `look` and the board list the obstacle; the reading is retracted on recovery, episode end, release, or the ended-claim sweep after a hand release while the worker credential remains. Release holds the publication lock through slot removal. A local pass checks the exact reporter and subject in the controller journal. Only a matching reading needs the worker key for a retract guarded by that transaction's report sequence. The starter can release a dead worker with a rejected key when no reading exists. Contention, an unknown reading or a failed retract keeps the slot for retry and reports `look`.
While the standing is stalled, or for a pre-take `finished` observation, `says` reports the recovery reason and the pre-take case replaces the exit sentence with a no-exit look sentence.
The fixed continuation and OpenCode's model switch leave any TUI dialog in place, so a person may still need to dismiss a visible free-limit dialog even after the server-side session continues on Go.
Named OpenCode starts, missing `entry_go_fallback` records, generic `rate_limit` and `go_limit` observations, and workers without a fresh verified positive Go reading never switch.
The [qualification record](<../../../../../docs/design/qualification/OpenCode Limit Fallback.md>) records the process fixture and the actual OpenCode 2.6.3 synthetic-provider observation.

## Machine evidence

Select **Machines** on the left rail below Tokens, or read `.seat.machines` in `ac workspace show`.
The controller samples its own CLI environment and the Overlord peer roster at startup and every five minutes when `AC_OVERLORD` is set.
It replaces `STORE/worker-local.json` atomically on success.
A failed roster read leaves the previous check time intact.
Missing or stale readings leave recognition unknown.
The table includes a CLI when at least one machine has an installed profile observation, a current service lookup failure or a recorded delivery.
**CLI error** (the API's **CLI not found by the service**) means the local quota collector could identify the profile but could not locate that executable.
The survey matches the named error to a unique local provider and account, even when the starter also lacks the executable.
It records only the collection time in `missing_cli_at`, without copying error text, account identifiers or paths.
Both the collection and the survey must be current for the warning to appear.
A retained balance keeps its original timestamp and cannot authorize pickup after a failed probe.
When upgrading, update the controller before importing surveys with this optional field, then [verify the new daemon reading](<../../../../../docs/design/reviews/Native Worker Observations.md#service-path-and-usage>).
Blank cells have neither a current profile observation nor a delivery.
A machine heading opens its check time and missing executables, including CLIs absent everywhere.
**Missing** means the worker could not find the CLI on its PATH or in the login shell.
**Profile?** means the [CLI profile](#cli-profile) set on that machine cannot be read, uses an authentication method other than `env_key` or another provider, endpoint or credential setting, or its own login route is overridden by `config.toml`, or that the machine has profiles and names none, and **Key?** that its provider key is not readable in that machine's vault.
**Not allowed** means another provider bills the profile, so ac cannot read its usage, and no enabled entry of that machine's allowlist names its account; Pi shows **Not allowed** when its account is not listed for the same allowlist reason.
The API's `availability` names each of these states instead of one `Unavailable`.
A status with a profile also shows its name and provider ID, and the reason when its usage cannot be read.
**At limit** means a current quota check found no allowance left.
Pi shows its OpenGateway balance and key state in the Pi row summary and each machine cell, with **Suspended**, **No credit**, **Limit exhausted**, **Credits failed** or **Stale** when applicable, and selecting the cell shows the current USD balance, credit line, available balance, applicable model credits and expiry, key status and spending limits with their separate spend and observation times; failures clear on a fresh successful survey and per-machine readings are never added together.
A date below the status identifies the last real report, marked ↻ when it came from an automatic start.
Select a status to read the reason, full timestamp, automatic pickup, tests and task links.
The question mark beside Auto explains readiness, dates, the automatic mark and why peers stay unconfirmed.

Machines without a current check or any deliveries appear below the table.
Select one to see why readiness is unknown.
The machine names and Auto help stay available even before the first check.
An empty roster shows the Overlord connection hint instead.
**No reading** on a peer means the workspace has no matching [peer survey](#peer-readings).
The roster alone cannot establish which CLIs are installed or whether the machine is online.
**Stale** means the reading expired or the machine clocks disagree.
When a delivery keeps a column visible, its heading still shows the problem.
The [selection follows its visible cell](<../../../../../docs/design/reviews/Machine Evidence.md#selection-follows-the-visible-cell>) as readings change.
The seat switch stays in Settings.
The page refreshes when the source data change or when a check or quota window expires, even without journal traffic.

Recognition requires an executable and a verifiable profile in the survey environment.
The daemon and worker share a [read-only profile reader](../../../../../vendor/overlord/src/quota_collect/go_store.rs) for the default `~/.local/share/opencode/opencode.db`.
When the credential table exists, exactly one active `opencode-go` entry of type `key` can bind a Go account.
An inactive, ambiguous or malformed entry cannot borrow a balance from the old file.
OAuth and external entries can show a stored login without granting automatic pickup.
Only an absent database or absent credential table permits the legacy `auth.json` profile.
The daemon uses the active key with the [Go usage endpoint](https://opencode.ai/docs/console/go/#usage).
The worker compares the account digest and profile format again before spawning.
Both the collector and the selector require the full set of rolling, weekly and monthly Go meters.
A missing meter, failed refresh or invalid window prevents selection even if previously cached windows remain visible.

Ready (`Fit` in the API) requires recognition, an enabled matching configuration, an observer, a current positive quota and no skip.
The check and the quota sample each expire after twenty minutes, with at most two minutes of future clock skew.
A reset ends the quota sample earlier.
The board never invokes a coding CLI to obtain a quota.
The survey and selector require both the built-in Muse observer and quota collector and use the same two daemon allowance windows.
Ready describes rotation prerequisites at check time.
A free slot, an enabled controller and actual work still have to be observed separately.

### Member progress

Every held slot claim on a machine is reported with its work evidence: the cron turn log's size, the CPU of the member's own processes, the slot HEAD and, for a pane worker, its agent turn (the latest turn start or completion, so a turn stuck in working is not progress).
Own processes are the descendants of the claim's launcher (the cron supervisor or the pane shell) below the agent itself, plus any process whose working directory is inside the slot tree; the agent's own CPU is never counted, only that of ended commands it waited for, because an idle CLI still gains ticks, and is measured by its log and turns instead.
Processes count as work when together they gained at least 100 ticks over the last five minutes of samples and more than none since the previous sample, so a burst followed by silence is dated once and the same sustained CPU trace gives the same verdict whether a machine samples every minute or every five; measured on the controller, idle helpers gain 0–2 a minute in total and a build or browser test tens a second.
[progress.rs](progress.rs) keeps one record per claim, sampled at most once a minute whoever asks, and the Lean `sampled` rule ignores a sample not newer than the record.
A first sample only sets the baseline, dated by the latest of the claim's start, the log and the last turn (never the HEAD commit time, which a fresh slot inherits from its base), so the class stays unknown until a second sample compares.
A sample missing any expected evidence (an unreadable process entry, the HEAD or the turn log) is unknown.
The CPU of an ended child is read from whoever waited for it, so a silent shell running one short test after another keeps working even when no test is alive at a sample.
[processes.rs](progress/processes.rs) first takes off what it had already counted while that child was alive, so its end alone is no progress, and looks for that once more at the next complete sample because the parent may have been read before the child ended.
An ended child nobody has waited for yet still counts as itself but keeps nothing alive.
A process first seen among the member's own counts its CPU so far only when it started after the newest process of the previous complete listing, so one that already existed and only then entered the slot tree brings none of its past.
A turn is progress only when it is newer than every turn the record has seen, or, with none seen, than the last sample; a delayed reading of an earlier turn neither advances the record nor replaces the newest turn it holds.
A new claim never reads another claim's record, and an observer that knows the sortie (the pass, the peer tick, a cron turn's binding) starts a fresh record when the sortie changes.
A held claim whose evidence cannot be read is still listed, as progress unknown.
These readings measure CPU, not purpose, so a stall candidate is a reason to look and never proof, and these patterns still mislead them:

- Shown as a stall: work under 100 ticks in five minutes, such as a download, a remote check or a long model answer that writes no log.
- Shown as a stall: work whose CPU never reaches a process of the member, such as a container, another user's process or a build daemon started elsewhere.
- Shown as a stall: processes that end between samples when nobody of the member waits for them, such as detached jobs or children of a parent that ignores their exit; Linux keeps their time nowhere the sampler reads.
- Dated late: when such a child was seen alive, its counted ticks can hide as many ticks of its parent's other children, for at most two samples.
- Shown as working: a loop that polls or spins for 100 ticks or more in five minutes without getting anywhere.
- Dated late: a helper's tick within five minutes after a burst moves the date by up to five minutes.
- Dated late: a child that worked outside the slot tree and outside the launcher's descendants counts only when a process of the member waits for it, all at once.

A failed Overlord pane listing is not an empty one: that sample leaves every pane member unknown, keeps its last reading and writes no record, and the next successful listing is compared with that reading.

The survey (the controller's own loop and `ac worker survey` on a peer) lists the claims as `members` with slot, CLI, the pane worker's session, task, the cron turn's sortie, which evidence last advanced, and the sample and advance times; no path, command, log text or process name leaves the machine.
A start request's survey never carries members, so an older controller keeps accepting it; a newer peer's survey file needs an upgraded controller.
The board judges each member with [Observation.lean](../../journal/spec/Worker/Observation.lean) `progress` at its own sample time, never extrapolated: evidence that advanced within twenty minutes is working, unchanged for twenty minutes a stall candidate, and progress after a candidate recovered; a sample older than twenty minutes or an expired machine survey is progress unknown.
The sortie is shown only while the journal holds it as this member's current take.
A cron turn records its sortie when it takes, reports or waits through `ac workspace apply`, which finds the turn's binding file in `AC_CRON_MEMBER`, and the wake writes it when it resumes a stopped sortie.
Machines shows the members of the selected machine and marks the machine header with its stall candidates.
These rows cancel no session, take no task back and send no notice; the idle alert stays the one warning, and only a cron wake's own stall bound stops its own turn ([Cron Wake](<../../../../../docs/design/Cron Wake.md>)).
A machine whose survey is not refreshed shows no members, which is a coverage gap, not evidence that nothing runs there.

### Every machine in one reading

`ac workspace reach ENDPOINT KEY [HOST]` answers for the commander's key or the current main's, and refuses a worker's.
It asks the workspace, which reads its Overlord roster and then every machine in it at once through the peer addresses that delivery already uses, with no SSH and no other route.
Use it before reporting that a machine cannot be reached, and quote its line for that machine.

- A machine that does not answer has `reached` false with the error it gave; its panes are unknown, never empty.
  An unread roster, or a HOST the roster does not name, fails with exit status 2 and lists the roster names.
  `unlisted` names machines that have a seat reading but are no longer in the roster.
- Each pane carries its Overlord pane, agent and state, the registered sessions it runs and `input`.
  `input` says this is the pane ac's messages for that session go to: the one certain pane of a registered session on the one machine holding it, by the [delivery rule](<../delivery/Delivery Contract.md>) itself.
  `receiver` is that rule's word for the pane now, such as `ready`, `busy`, `ambiguous` or `approximate`; delivery types only into `ready`, and the reading does not count a delivery in flight.
  A registered session that has no pane ac may type into carries `problem`: for `approximate`, that ac refuses to type into it and connecting it without reopening is not available yet, otherwise the rule's word.
  Working directories, requests and screen text are left out; the provider session of an unregistered agent pane is given, since registering it needs that.
- An agent pane that no session is registered for carries `missing`, read from the same observation: that no workspace session has its provider session, or that Overlord has no session ID for it yet; that an approximate identity would refuse input even after registration; that machine's seat reading for the CLI, or that none is current.
  A credential on that machine and its route to the workspace cannot be seen from here, and the line says so.
  The commander sees the same list under a machine's heading in Machines.
- `settings.peer_request` is how that machine's worker loop last asked the controller, with its time and `age_seconds`: `ok`, or the `problem` the controller answered, such as a key that is not the current main's.
  It is absent for a machine that never asked, and is kept only while this machine's own survey lists that machine.
  A machine whose slots are all busy, or whose network is held, does not ask, so an age of more than two minutes shows only that the loop is quiet: busy, held and stopped cannot be told apart from it; a refusal newer than the request and younger than two minutes shows it alive.
  `settings.peer_refusal` is the last read the controller refused one of that machine's workers, such as a peer too old to clean up a cancelled worker; it keeps its own time because the same tick goes on to ask for work successfully.
  Nothing clears a refusal, so one older than two minutes is past, and Machines stops showing it then.
  An open machine heading reads again 30 seconds after each reading ends, one at a time and never while the page is hidden, because a machine that stopped sends nothing that would cause a reading.
  It names a quiet loop only when no refusal younger than two minutes is newer than its last request, and gives a reading ten seconds.
  After a failure it keeps the sessions last read in place under the failure and its time, and shows neither the request nor the refusal, since only a reading tells their age.
  One reading asks Overlord for the roster and then for every machine in it, whichever machine is open.
  Neither says which build the peer runs; an update named in a problem is the only signal.
- `settings` is that machine's CLI settings with their check time: `configured` is what the machine's own survey read from its worker configuration, absent once the survey is stale or missing instead of a remembered value, and `skipped` is the central switch for that machine.

ac types only into a pane it opened in that same call ([window.rs](window.rs)), a pane whose provider session equals a registered session's ([delivery](<../delivery/Delivery Contract.md>)), the exit keys of a worker it started ([pass.rs](pass.rs), [peer.rs](machines/peer.rs)) and the confirmed [shortcut](shortcut.rs) of a working local agent.
The reading types nothing, and main does not call Overlord's `keys` or `terminal-create` by hand.
Nothing in Overlord enforces that last sentence: it rests on this instruction and on the switch below removing the reason to enter a peer.

A skip entry is `CLI` for every machine or `CLI@HOST` for the machine with that Overlord roster name, in the commander's seat switch in Settings; main reads it and asks the commander to change it.
[Rotation.lean](../../journal/spec/Rotation.lean) `skipCovers` decides which machine an entry reaches, and every reader asks [seat_settings.rs](seat_settings.rs) for the CLIs skipped on one named machine, so no reader compares the stored text.
A peer receives its own skips as plain CLI names, which a peer of any version applies.
An older controller reads `CLI@HOST` as no CLI at all, so remove scoped entries or make them unscoped before downgrading the controller.
An entry naming a machine that this machine's reading and its roster do not know skips nothing; `.seat.unknown_skip`, `look` and Settings show it once this machine has a reading of its own.
When an entry names a machine and the controller cannot read its own roster name, the seat tick stops with `skip_host` before it mirrors the configuration or chooses a CLI.

### Host facts

Each survey also carries `machine`: what the host read about itself at `observed_at`, which the board judges with the same twenty-minute rule as the check.
`mobility` is `portable` when the host has its own battery and otherwise follows its SMBIOS chassis code ([facts.rs](machines/facts.rs) parses a byte and [Rotation.lean](../../journal/spec/Rotation.lean) classifies it); a virtual machine's "Other" chassis, a missing table or a Mac without a battery stays `unknown`, never `fixed`.
`power` (`ac` or `battery`) and `charging` come from Linux `power_supply` or one `pmset -g batt` on macOS. Peripheral batteries are ignored. Any charging internal battery makes charging true. A known state with none charging gives false. Without a known state it stays unknown.
Neither power nor a declared role is an input to mobility, so a MacBook charging on AC that is declared a server still reads `portable` ([Rotation.lean](../../journal/spec/Rotation.lean) `observedMobility`).
Only these enumerated values leave the host: no model, serial, battery, interface or network name and no command output.
`server` is what the operator declared once in `machine.json` beside the worker configuration (`~/.config/agent-company/machine.json`, or beside `AC_WORKER_AGENTS`) as `{"host": ROSTER_NAME, "server": true}`.
The declaration applies only when `host` matches the host's own roster name, so a copied home directory passes nothing on; otherwise `intent` reads `ignored`.
ac never writes that file, and a restart or a later reading keeps it.
The declared role is display only in this version.
The role a host finds out itself is its execution context: the local column runs this workspace and the others are its peers.
Neither context means server use, a fixed machine or an allowed network path.
Between surveys the controller reads only its own facts again after `observeAfter` seconds: sixty when portable, otherwise with the five-minute survey, which keeps its own `checked_at` and CLI readings.
Each reading carries the time it was taken; a restart or an import never renews it.
Nothing here admits or holds work; the network verdict joins `observeAfter` when the peer start path takes these facts.
Machines shows the facts under a machine heading with the observation time, marked stale when it expired, and separates **Runs this workspace (observed)** from **Server (declared)**; a peer whose version reports none reads **Host facts not reported**.
Older peers omit `machine`; an older controller refuses a survey that carries it, in an import and in an automatic peer reservation alike, so upgrade the controller before its peers.

### Peer readings

The operator runs `ac worker survey` on each peer under the worker's own environment and local `AC_OVERLORD`.
It returns a host name, source time in epoch milliseconds, CLI facts without paths, profile contents or account identifiers, and the [host facts](#host-facts).
A configured [CLI profile](#cli-profile) adds `route`: its name and provider ID, both limited to 64 letters, digits, `_`, `.` and `-`, whether the CLI's own usage reading applies and whether that host's allowlist names the account.
A recognized Pi profile also adds `credits`: the parsed OpenGateway reading with its local observation time, error kind and snapshot, without the key, account ID, raw response or model patterns.
No address, key, variable name or account ID is included.
The controller honours `route` only for a CLI whose registry row declares a profile argument, so the same claim for another CLI still needs that CLI's quota.
Older controllers can reject `route`, `credits` or an unknown profile state such as `unresolved`, `auth`, `own`, `keyless`, `unchosen` or `login_required`.
Upgrade the controller before its peers, then refresh and import each peer's survey. The controller reads older surveys without credits and skips unsupported surveys individually.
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
  if $survey.host != $name then error("Unexpected peer")
  elif ((.[0] // {})[$name].checked_at // 0) >= $survey.checked_at then .[0]
  else (.[0] // {}) + {($name): $survey} end' "$previous" > "$next"
mv "$next" "$file"
```

A delayed older reading never replaces a newer one, so a released claim cannot reappear.
The controller never uses a stored survey to authorize a start; a [peer start](#peer-starts) carries its own survey, checked within thirty seconds.
A peer's survey shows readiness only, never that its timer runs.
A delivery from a registered [peer start](#peer-starts) counts as automatic with its report time, like a confirmed local seat start.
[Peer pickup](#peer-pickup) assigns work to an existing session through a separate opt-in command and never counts as an automatic start.
See [remote registration](../../../../../docs/Install.md#start-the-session-and-register-it) for manual work.
A separate loop on another store would have independent reservations and could exceed a shared seat limit.

### Peer pickup

A trusted peer can offer an existing idle session for ready work.
Keep one controller and journal.
The controller assigns work with its current main key.
The peer needs only its own registered session key with a scoped work grant for each eligible task.
No new credential is issued by pickup.
Use an existing private authenticated route between hosts and keep the controller key on the controller.

1. Enable the commander seat switch and ensure the controller's Overlord roster includes the peer.
   Register a fresh session on each eligible peer, grant work and arrange for it to read its inbox as in [remote registration](../../../../../docs/Install.md#start-the-session-and-register-it).
   Check that the peer can reach the same workspace and maps the repository.
2. `STORE/worker-pull.json` is optional: without it, any idle registered peer session with a scoped work grant and a mapped repository can take ready work (capabilities default to none and the current task basis is read from the view). To restrict local pickup to chosen sessions, tasks or capabilities, write the controller's private `STORE/worker-pull.json` by atomic replacement.
   For an existing task pause pickup and verify no worker is already starting it before adding it.
   Copy the exact `basis.task.expected` from its task conversation.
   Choose capabilities for the work, leaving the host choice to matching offers.
   The controller keeps listed tasks out of local starts and automatic restarts until removed, including after edits invalidate their basis.
   A malformed policy or one over one MiB blocks starts.

```json
{
  "sessions": {"browser-one": "laptop", "browser-two": "desktop"},
  "tasks": {
    "ws-browser-task": {
      "expected": {"mission_revision": 1, "revision": 1, "generation": 0},
      "capabilities": ["gui", "browser:safari", "tool:aside"]
    }
  }
}
```

3. Run the following from a trusted peer with the worker's environment.
   The SSH destination must already be configured for the controller with the indicated variables available there.
   Bind the controller command to that peer's own session.
   Supply only capability labels independently verified on this host.
   The labels describe current GUI, browser and tool availability by operator observation.
   They grant no permission to use an account.
   Offers contain private provider session IDs and repository slugs.

```sh
ac worker offer "$PROVIDER_SESSION" gui browser:safari tool:aside |
  ssh -o BatchMode=yes "$CONTROLLER" 'ac worker pull "$STORE" "$ENDPOINT" "$MAIN_KEY" browser-one'
```

4. Read the worker's own inbox even when the reply was lost.
   Check the task, recheck the working environment and claim a local slot.
   Use the assigned task's new basis for the ordinary `take` and begin work only on a confirmed take.
   Send the ordinary `report` or `wait` with that sortie and repeat the identical request key and body on an uncertain receipt.
   The holder of the [judging seat](<../Workspace Contract.md#the-judging-seat>) assesses a delivery separately.
   Release the slot and have main return the conversation after confirming the worker stopped.
   Revoke the grant and remove the finished policy entries.

The first qualified offer wins in controller seat lock order.
The [selector](../../journal/spec/Rotation.lean) requires an offer checked less than thirty seconds from the controller clock in either direction.
The offer measures the idle pane, mapped directories and free slots and uses the normal CLI survey.
Controller checks include the roster, registered identity, CLI skip list, quota expiry, landing backlog, existing work authority and ready task rules.
There is one assignment per session and at most one routed task per configured host.
The [reservation model](../../journal/spec/PeerPull.tla) covers two stale readers and a disconnect.
Assignment revises the journal basis and changes the route.
A disconnect or stale offer never frees the reservation.
Inspect the route, sortie and reports before manual recovery.
Only after confirming the previous worker stopped should main reassign and refresh the policy basis.
A new session is required for another pickup.

The offer is trusted input from the peer, with no independent attestation.
Eligibility and free capacity are observations before assignment and can change before take.
The command creates no remote pane, claims no remote slot and installs no polling service; [peer starts](#peer-starts) do that on the peer.
It records host attribution after assignment, so a controller crash in between can require a manual annotation.
The [process tests](../command_test/peer_pull.rs) exercise synthetic hosts, real workspace commands and lost replies.
Physical peer operation and browser access remain unverified.

### Peer starts

An enrolled peer starts its own worker for ready work, with no session opened by hand.
The controller keeps the journal, the main key and the seat switch; the peer keeps its slots, Overlord, CLIs and logins.
The peer never holds a main or administration key or another machine's login: it receives one key per started worker, granted work on one task.

Enroll a peer once:

1. List it in the controller's Overlord roster and map the repository on the peer as for a local start.
2. On the controller, restrict an SSH key that the peer holds to one command with the peer's roster name as HOST, for example `command="ac worker pull STORE ENDPOINT MAIN_KEY --host HOST",restrict` in `authorized_keys`, under the workspace service's environment.
   HOST is the trust boundary: the controller refuses a survey that names another host, and only HOST can register or finish what HOST reserved.
3. On the peer, run one tick every thirty seconds, for example from a user systemd timer or LaunchAgent, under the worker's own PATH, HOME and `AC_OVERLORD`.
   STORE is a private directory on the peer for started workers' keys and its rotation cursor, ENDPOINT is the workspace as the peer reaches it, and TARGET is a live local tmux pane.

```sh
ac worker peer "$STORE" "$ENDPOINT" "$TARGET" -- ssh -o BatchMode=yes "$CONTROLLER"
```

On Linux a user timer can run it, for example a `Type=oneshot` service with that command and a timer with `OnUnitActiveSec=30s`; on macOS a LaunchAgent with `StartInterval` 30.
A tick holds a lock in STORE, so overlapping runs wait instead of opening a second window.
A lost TARGET pane, for example after tmux restarts, makes every start fail until TARGET names a live pane again.

An installation may instead run the tick from the controller, which opens the SSH connection to the peer, starts `ac worker peer` there and relays each request to `ac worker pull --host HOST` locally.
Its unit, relay script, SSH configuration and any pinned peer executable are operator files outside this repository, so the next main cannot find them here: the relay takes the main key from the workspace settings (`AC_LANDING_KEY`) instead of naming a credential file, and the relieve skill (`.agents/skills/relieve/SKILL.md`) has the incoming main list these files at handover.
A relay that passes a former main's key shows as that machine's `peer_request` problem in the [reading](#every-machine-in-one-reading), and a peer executable too old for this controller as its `peer_refusal`.

After enrollment the commander's seat switch, skip list and the landing backlog are the only controls.
The switch for one peer is a skip entry `CLI@HOST`, which reaches that peer as the plain CLI name in its next reservation reply, so no file on the peer is edited; see [every machine in one reading](#every-machine-in-one-reading).
The peer has no workspace server, so its timer does not compete with the controller's `every` clock and reads the central settings on each request.

A tick follows every worker the peer started, then reserves:

- The peer follows each slot holding a worker it started with the same [standing](../../journal/spec/Worker.lean) as `pass`: it types the exit text and closes the pane itself, and sends the registration and the final release to the controller.
  Once the worker's key is kept, each follow reads `GET /api/worker-facts?task=TASK` with that key instead of the whole `state`.
  Before ordinary exit, pane close or release the peer reads the same facts again, after any final pane or live agent check.
  For OpenCode release the second read adds `release=true`. The controller returns `limit_sequence` for the worker's own free-limit reading, or null if absent. The peer compares the remaining facts as usual and retracts only a present reading before finish. A keyed OpenCode peer keeps the slot if an older controller omits the field.
  A changed reply, a lost key between reads or a failed read keeps the slot without sending keys, marking exit or requesting release.
  A worker still awaiting its first key keeps the existing registration and cleanup rules.
  A take after the controller's last read can still race the reply or the cleanup itself.
  The answer covers only the key's own session: whether its `NAME-grant` exists, revoked or not, whether it took or reported TASK, whether TASK's conversation is assigned to it, and its provider session.
  An absent task gives false facts, and a finished worker's deleted key is refused as for `state`, so that worker's follow fails until the peer's copy is gone.
  A controller without this route answers `404` and every follow fails, so upgrade the controller before its peers.
  Each worker is followed on its own: a failure that belongs to one worker, such as its key, its facts, its exit text or its finish, becomes that worker's `look` entry and keeps neither the other workers nor the reservation below from progressing.
  A reported worker whose CLI's state cannot be read waits in `finishing` without anything typed, keeps its slot and its entry on every tick, and exits once its state can be read again.
  An exit that Overlord refuses types nothing. On every tick it becomes that worker's `look` entry, which names the pane and who acts, and the peer's service log keeps these tick outputs.
  For a draft Overlord sees, the next tick tries again. For input it cannot vouch for, which is every OpenCode prompt, the entry asks the pane owner to copy out any unsent text and quit the agent, not its window. Its pane then ends with an exit status and the next tick releases a clean slot, also after main took the conversation back.
  A failure every worker shares, Overlord's session list, stops the tick before anything is reserved.
  The tick prints `{"act","reserve","workers"}` and fails after the reserve step when any worker or the reservation needs a person, so a held worker stays visible on every tick.
  For the current owned sortie the peer receives its engine, sortie, original route match and latest observation time and status.
  OpenCode also receives up to two recent limit notice IDs.
  The response size stays bounded independently of task and comment counts; the [process tests](../command_test/peer_start.rs) check that another task’s comments leave the response unchanged.
- With a free slot, the peer checks `peerNetwork` before discovery, again before nominating a task, before launching any fresh or replayed reply, before claiming a slot, creating a window, sending the entry command and spawning the CLI and around registration before delivering the key. Any entry at `$STORE/network-hold` or failure to check it blocks starts on that peer. On macOS each check also waits up to three seconds for a new Network.framework default path. A missing, unsatisfied, expensive or constrained path blocks work. The peer reads a single Network.framework snapshot via macstate-sys.
  Linux [matches default routes](machines/network.rs#network_manager) from the IPv4 and IPv6 main tables to a fresh NetworkManager GetManagedObjects snapshot without starting a missing daemon.
  A system battery or portable chassis requires every default to use the activated primary connection with global connectivity and explicit unmetered status, even on AC or under a declared server role.
  Missing tools, ambiguous coverage and guessed unmetered status hold these peers.
  Fixed and unidentified machines can start without a reading, including when another service owns the only default.
  A managed default reporting metering, including guessed metering, or disconnection blocks all peers even alongside an unmanaged route.
  With no default route, a known disconnected or limited state still blocks.
  The check stores no path or connection names and cannot account for custom policy routing or changes after the observation.
  A blocked step returns `network_hold` with `reason` and `resume`. Remove the marker when safe. Before window creation the peer releases the clean slot and can replay the reservation. A shell held before entry or spawn records an exit for normal checked retirement. The next eligible tick can start again. Exit and release continue. The default path cannot identify every hotspot or limit traffic from running CLIs.
  When allowed the peer sends `discover` with its survey and free slot count.
  A free host sees the common seat order with task, goal and repository IDs, task basis, route and seat versions and the last attempt number.
  Current slots and open peer reservations identify the owner and distinguish reserved, started before take, taken, reported while retiring and held without a confirmed start.
  Thread holds and waiting reports carry identifiers and a hold category only. Task bodies, old reports, logs and the controller's workspace snapshot stay on the controller.
  The peer uses `peerPick` to skip missing checkouts and tasks still held locally, then nominates one row with `reserve` and its mapped repository.
  Discovery takes one exchange. A nomination adds one exchange even if a stale survey or a competing start leaves the peer idle. With no local match a held task takes precedence over a missing checkout in either order. Both replies retain shared holdings. For idle replies the controller uses `peerIdle` on the whole snapshot. Disabled seats, landing backlog and full slots precede backoff, holds, exhausted attempts, manual pickup and an empty queue, in that order.
  The controller checks registered workers before replaying or creating a reservation. [Rotation.lean](../../journal/spec/Rotation.lean) defines `peerReserve` and `peerOccupies`. Any running claim held by the session keeps the host busy, including a claim on another task made before the report.
  A peer session’s first report ends its right to take work, even if a later grant names another task. The workspace checks `peerCanTake` inside the claim transaction using the ledger's immutable session and task and the journal's report history. An identical request still replays its receipt. A manual worker can take a revision.
  On discovery or nomination, the controller can revoke a cancelled peer's exact scoped grant through the existing administrator command. Its optional `cancelled_peer` guard checks registration, task cancellation and routing again inside the transaction. Main returns the conversation by generation with `peer_recall` set to recheck cancellation and revocation in the return transaction. An interrupted recall keeps the host busy until the controller confirms revocation, no effective work authority in any scope, a recorded return and no remaining assignment. The seat lock and a journal write transaction protect the reservation decision through insertion. A later grant cannot undo the original revocation for a new take.
  [Worker.lean](../../journal/spec/Worker.lean) defines `peerStand`. A cancellation recorded since reservation protects the window across later revisions. Only a currently cancelled task can trigger grant revocation. A cancelled or revoked worker keeps its window without input. A clean slot can be released after a recorded exit and a gone pane. Earlier peers lacking `retirement=true` get a visible hold for this worker until upgraded and can still discover work in a different free slot.
  A replayed reservation naming a worker the peer already holds a slot for opens no second window; [PeerHost](../../journal/spec/PeerHost.tla) shows that without this check one reservation runs two windows, and that ignoring an unreported worker runs two working workers on one host.
  So a host runs at most one working worker, plus retiring ones within the slots the peer reports free.
  Deploy the controller before updating peer timers. A legacy undirected reserve and discovery on an old controller both fail closed. Registration and finish keep their existing requests.
  The controller rebuilds the nominated row under the same locks, rejecting changes, exhausted attempts or intervening starts without substituting another task.
  Under the controller's seat and launch locks, `reserve` applies the seat switch, the landing backlog and the seat candidate rule, requires a current survey with at least one fit CLI under the central skip list and a mapped repository (`peerStart` in [Rotation.lean](../../journal/spec/Rotation.lean)), takes a numbered name as a restart does and records the reservation in the `peer_starts` table of `worker-resume.sqlite`.
- The peer chooses the CLI with its own rotation cursor and login check and the controller's skip list, so OpenCode and every other recognized CLI take their turn, then claims a slot and opens the window as a local start does.
- When Overlord reports the session, `register` applies `peerRegister`: it registers the session, grants work on the task, assigns its conversation, mints the key and returns it, and the peer writes it where the prompt says.
  Each step the workspace already shows is skipped, and a complete registration is replayed before any gate, even after the switch turned off; a partial one passes every gate again, including the conversation's generation recorded at reservation, so a conversation main moved meanwhile, even back to itself, is never taken back.
  On a cancelled reservation or revoked grant, the controller returns an error to the owning host so the live window stays open, including before registration and when the provider changes after a lost reply. A refusal, because the switch is off, the CLI is skipped, or the task was edited or routed elsewhere, makes the peer close the waiting window, which holds no key; a later tick releases the slot once the pane is seen gone.
- A folder trust dialog before registration becomes one commander question through `trust`.
- `finish` requires `peerFinish`, the same host and a gone pane. In the order of a local release it returns the conversation, revokes the grant, returns taken unreported work to ready, deletes the key and closes the reservation; the peer then deletes its copy and releases the slot.

Every starter on the controller, the seat loop, the resume supervisor, a hand start and `pull`, treats an open reservation as a held slot.
A host holds at most one reservation that is not registered, and asking again returns it.
A missing answer changes nothing on the peer, which discovers again on the next tick.
The controller never releases a reservation because of time or silence; the [model](../../journal/spec/PeerStart.tla) shows that dropping one on silence, letting another host finish it, not fencing it, or letting two ticks of one peer open windows for the same reply can run two CLIs for one task.
The seat reason names a task held by a peer, with the worker, host and time, or by a local slot, with the worker, slot and start time; the board shows the same grounds on that task and keeps it out of the idle offer.
Only after confirming that the peer's CLI stopped may main release the reservation by sending that host's finish on the controller:

```sh
echo '{"op":"finish","name":"NAME","gone":true}' | ac worker pull STORE ENDPOINT MAIN_KEY --host HOST
```

The survey and pane facts are the peer's trusted input, without independent attestation.
The [offer tests](../command_test/peer_offers.rs) check local choice, rejection of stale nominations and stable discovery as conversations grow.
The [process tests](../command_test/peer_start.rs) run the controller command as a child process in place of SSH, with a stand-in Overlord and CLIs: two hosts racing for one task, two overlapping ticks on one peer, lost answers, a conversation moved by main, refusal, trust, and Codex then OpenCode on one peer, each through report and release, and a reported OpenCode worker held on an unreadable input while the peer starts, registers and follows the next worker and later releases the held one, and a reported OpenCode worker whose exit Overlord refuses, held with nothing typed until a person quits it and released on the next clean tick whether or not main took its conversation back.
Operation on physical peers remains for main to qualify.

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
The report field `seat_start` is true for a confirmed local seat-loop start or, on a peer, a registered or finished peer start for the same session and task.
It is false when the readable ledger has no matching record.
It is absent when the [history](machines/history.rs#collect) ledger could not be read or a peer's registration is unfinished, and Machines then shows **Start unknown**.
Automatic resumes, manual launches and peer pickup can lack that record.
Every peer start writes the controller's peer ledger, so its absence means none was recorded.
A missing local seat ledger, an unreadable ledger or a peer reservation whose registration was not recorded as complete leaves the delivery's origin unknown (`null`).
[Rotation.lean](../../journal/spec/Rotation.lean) keeps each host's evidence to its own ledger.

Only a recorded automatic start for the same session and task can establish automatic use.
Off takes precedence when the loop is disabled or a CLI is excluded.
When all claimable slots are held, the tick authenticates main against the same store and records the full capacity without fetching the board. [Worker.lean](../../journal/spec/Worker.lean) proves this decision independent of pending reports and available work.
With a free slot, the tick reads tasks, conversation targets and holds from one journal snapshot with the types the board uses; when no task is a candidate even assuming no open predecessor, a routable conversation and no automatic incident, it authenticates main the same way and records `no_work` (nothing ready) or `ready_held` (with taken, held and conversationless counts) without fetching the board.
[Worker.lean](../../journal/spec/Worker.lean) proves that such a task is no candidate under any predecessor or route, and that a loop without work starts nothing; goals, landing and machine policy only remove candidates.
An unreadable or unexpected snapshot fetches the board as before.
Errors that only the board would raise surface on the next tick that fetches it, or in the server log from the resume loop, which still reads the board every tick.
When the fetched board selects nothing, the tick records `no_work` without ready tasks and `ready_blocked` when ready tasks are kept by a question, route, goal or policy.
An enabled loop needs a successful authenticated tick in this serving process for the current settings version within the last thirty seconds.
After a restart, failed preflight or stalled tick, pickup stays unobserved until the next successful check.
In use means currently fit with a real automatic delivery in the retained history.
Only the local tick observes a running start loop, so a peer shows Auto off or Auto unconfirmed however fresh its survey; its automatic deliveries still show with their times.
Test only means only test deliveries have been observed automatically.
Other enabled combinations are unobserved.
Removing peer readings and annotations drops that evidence on the next page refresh.
Local registration history stays with the store.
The state tag counts immutable registrations and confirmed starts.
Only requested starts can be removed.
Changing a retained row or pruning either ledger would require a new invalidation rule.
Manual annotations remain editable and the tag covers their contents.
The [verification record](<../../../../../docs/design/reviews/Machine Evidence.md>) describes the checks and remaining operational limits.
