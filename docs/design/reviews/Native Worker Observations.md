One Overlord daemon observes the five [worker CLIs](<../../../crates/ac-cli/src/workspace/worker/Worker Contract.md#automatic-rotation>) without installing an observer per CLI.
The seat loop still requires a matching, current balance.
The [Rust installer](../../../tools/xtask/overlord.rs) supplies the complete daemon, including independent Go profiles.
Upstream changes and releases have no role in the installation.

## Installed source and upgrade

On 2026-12-12 the executable behind the user unit `dev.overlord.daemon.service`, its installed file and the retained release all had SHA-256 `6611e7c24071c6d5bd2993258f10066816bbb8d54e21e715aecf499e5ac85852`.
The retained checkout was clean on `install-vkb` at `93c6f7664e7409620413755fdba4f762fbb90362`.
A binary match identifies the artifact, while the retained source is inferred from its build directory.
Checking the other checkout's current branch or searching the executable for a board string alone missed this distinction.

The original subtree at `d8f061b7` lacked changes in 90 paths from that deployment.
Comparing `git diff -U0` with just file headers and added and removed lines (`grep -E '^(diff |[+-])'`) gave the same SHA-256 `401ccf9c0a7c7f4731e878c40309d6d22488f3f0f3823aa4ff9dc3911a08c847` for the deployed delta and the import from `0fa2b741:vendor/overlord` to `1bca6f6a:vendor/overlord`.
The same comparison on the native adapter changes from `e15b38e7` to `e9ea46ce` matched the integration from `1bca6f6a` to `c9ec7b81`.
The product sources remain in the subtree.
The two terminal recordings are identical text with a `.txt` suffix.
The standalone board, contrast and browser test programs from the retained build were excluded under the [language decision](../../Decisions.md#implementation-language), along with their test-only Playwright dependency.
The shared App import keeps both board routing and ac push enrollment.
The resulting tree retains the deployment's recent links, file navigation and preview, board return and fonts, light and dark modes, design atlas, terminal contrast and keyboard feedback.
It also retains the ac pane tree, keyboard preview, guarded input and external push routes.
The board loads the shared palette below its own tokens and keeps its local appearance control.
No missing deployed feature was identified.
Repeat the comparison for any different baseline before replacing it.

### Service PATH and usage

Check usage on each machine even if `ac worker list` recognizes the CLI and the observer is enabled.
Those checks can pass while the daemon cannot run the CLI.
For example, [Codex](../../../vendor/overlord/src/quota_collect/codex.rs) can identify an account and return `codex CLI not found by the service` before sending any request.
Check the affected host in [Machines](<../../../crates/ac-cli/src/workspace/worker/Worker Contract.md#machine-evidence>) because a shared subscription can show a successful reading from another host.

1. Identify the local profile and check the running daemon's PATH separately from the starter's.
   Inspect only PATH, keeping other environment values private.
   The [collector](../../../vendor/overlord/src/quota_collect/mod.rs) searches `$HOME/.local/bin`, `/opt/homebrew/bin` and `/usr/local/bin` before the inherited PATH.
   It also checks `$HOME/.npm-global/bin` and `$HOME/.n/bin` after the inherited directories, including on a binary-only upgrade.
   Check which executable wins and whether its interpreter resolves there too, particularly for a Node installation managed by a version manager.
2. If a directory is missing, have the service owner save the current configuration and add the trusted absolute directory to the existing service PATH.
   On Linux use a separate user unit drop-in with `[Service]` and `Environment="PATH=…"` containing the full value.
   On macOS set `EnvironmentVariables.PATH` in the existing LaunchAgent property list, preserving the other keys.
   Use literal paths, since shell startup files do not configure these services.
   Reload the unit and restart the service or reload the LaunchAgent, then recheck the running PATH and peer list.
   Restore the saved configuration and repeat the reload and health checks if the change breaks service.
3. Confirm the intended daemon is serving on that machine, then read its `/api/quotas`.
   The [request](../../../vendor/overlord/src/daemon/routes.rs) signals demand and returns the current cache immediately.
   Take the first response from that process as the baseline, repeating this step after any restart.
   A failed request, malformed response or duplicate match leaves recovery unconfirmed.
   Poll through the [collector's](../../../vendor/overlord/src/quota.rs) ten-minute interval plus collection time.
   Require exactly one matching row in the local `accounts` array with a null error and at least one valid, current window.
   Check every window and the account's age against the [rotation criteria](<../../../crates/ac-cli/src/workspace/worker/Worker Contract.md#automatic-rotation>).
   Check the account's `updated_at` against the appropriate baseline below.
   Ignore shared accounts and the outer timestamp.
   If no qualifying update appears, leave recovery unconfirmed.

   | First response from this process | Required evidence in a later response |
   |---|---|
   | One matching local account | A strictly newer account timestamp, since the old daemon may have saved a successful reading during the edit. |
   | Valid local list with no match, including an empty list | A newly appearing match sampled at or after this process started. |

   A zero balance can confirm collection while preventing automatic rotation.
   If the executable resolves but limits are missing, check the CLI's own sign-in and usage status in the relevant user session before changing any login.

### Lookup failure and detection gap

Before the fix, with service managers stubbed, the [installer](../../../vendor/overlord/scripts/install.sh) included a custom CLI directory in the Linux unit only when the installing shell had it on PATH.
The generated macOS property list omitted PATH in both runs.
A disposable daemon with an isolated home and a fixture Codex profile returned no windows and `usage unavailable` when the generated Linux PATH omitted the fixture CLI.
Adding only the CLI directory produced a five-hour window with 88% remaining through the local API.
Removing that directory and forcing another collection preserved the 88% window and its old timestamp alongside an error.
Checking for a window alone would have accepted the failed refresh.
A restart with the successful cache still current also returned 88% without an error even though the replacement lacked the CLI.
The post-restart baseline excluded this inherited reading.
With no cache and a delayed fixture CLI, the first response contained an empty list and the next collection published the matching window.
This exercise covers the daemon boundary, leaving live account access and actual pickup to the installation owner.

The previous installer wrote the Linux environment at `scripts/install.sh:80` but omitted PATH from the LaunchAgent at line 180.
The lookup at `quota_collect/codex.rs:76` and the failed RPC at line 93 produced the same message.
The quota selector correctly rejected errors but the survey discarded the explanation, and a missing executable in the starter hid the entire row when there was no history.
The invariant is that a current local lookup failure must reach its own machine and CLI cell even when older quota windows survive.
The [service test](../../../crates/ac-cli/src/workspace/command_test/service_path.rs) runs the installer with service manager doubles in a temporary home and decodes both environments.
The CLI and runtime live in different custom directories.
The test checks the daemon cache and the survey after restoring the minimal service PATH, including mismatched and duplicate accounts.
The [browser test](../../../web/tests/seat-loop.spec.ts) checks a previously hidden row at both widths and lets the failure expire without a new survey.
A disposable daemon also returned 88% from `/api/quotas` on both generated paths and named Codex on both missing paths.
These checks leave live sign-in and service manager reloads to the installation owner.

The same lookup failure applies to agy, Muse and the Claude CLI.
Claude can still succeed through a fresh capture or its alternate live source.
OpenCode Go reads usage over HTTP and does not require its CLI for that request.
An executable that resolves but fails during startup or returns unusable data can still yield `usage unavailable`.
The collector uses its existing refresh cycle and never runs a login shell for discovery.

### Starting the service fixture

In CI run 49257742225 the service test stopped at `service_path.rs:31` with `Text file busy` before either the installer output or the survey could establish a result for that invocation.
The fixture copied the script at line 8 and requested direct execution at line 22.
A concurrent fork can retain a writable descriptor after the copying thread closes it.
With a temporary home and `PATH=/usr/bin:/bin`, retaining that descriptor in a child reproduced errno 26 on the copy.
Closing it restored direct execution.
The CI run did not identify the descriptor holder.

The fixture now links the vendored installer once during setup, like the other executable fixtures.
Direct execution preserves the script path in `$0` and checks the declared interpreter without opening the executable for writing.
While the copy was busy the link reached argument processing.
Explicitly invoking a shell on the copy also reproduced the original 871 bytes of help output, but introduced a shell call rejected by the source check.
The normal test omitted the descriptor hold and could pass without exposing the setup failure.
The native gate still requires the generated service paths to reach the collector and survey on both simulated platforms.
The upgrade build fixture separately commits a repository before executing its installer.
The profile test replaces the CLI to exercise a failed launch.
Neither establishes another occurrence of this setup failure.

### Existing Linux service

Only the installation owner runs these commands.
A restart briefly disconnects the dashboard.
Keep tmux running, keep the seat loop off and retain the legacy observer until a new turn is observed.
Use a separate Bash shell on the host, the clean reviewed checkout, and an idle Muse session you started for this check, for example `muse --provider echo handoff` in its own tmux pane.
Wait for the first echo reply and an idle prompt before starting the switch.
If the pane opened without a prompt, send a baseline message yourself and wait for its echo.
Set `pane` to that pane's ID from `tmux display-message -p '#{pane_id}'`.
Use the unit's actual loopback port, executable, extension root and quota path.
If the unit sets `OVERLORD_SOCK`, the quota file is beside that socket.
The following procedure is specific to the recorded host with one legacy directory, `muse`.
Stop before switching on a different digest, missing session, disabled observer, unexpected legacy directory, changed unit or missing feature.

```bash
set -eu -o pipefail
export XDG_RUNTIME_DIR=/run/user/$(id -u)
unit=dev.overlord.daemon.service
bin="$HOME/.local/bin/overlord"
ext="$HOME/.config/overlord/extensions"
cache="$HOME/.overlord/quotas.json"
api() { curl -fsS --max-time 5 -H 'X-Overlord: ac' "http://127.0.0.1:7378/api/$1"; }
running() { systemctl --user is-active --quiet "$unit" && cmp "$bin" "/proc/$(systemctl --user show "$unit" -p MainPID --value)/exe"; }
systemctl --user cat "$unit"
test -z "$(git status --porcelain)"
test -d "$ext/muse" && test ! -L "$ext/muse" || exit 1
test ! -e "$ext/muse-quota"
test ! -e "$ext/opencode"
save=$(mktemp -d "$HOME/.local/bin/.handoff.XXXXXXXX")
echo "Keep this rollback directory: $save"
cargo xtask install-overlord "$save"
git rev-parse HEAD > "$save/revision"
sha256sum "$save/bin/overlord" > "$save/new.sha256"
test -f "$cache" && test ! -L "$cache" || exit 1
cp -p "$cache" "$save/quotas.json"
jq -e '.accounts | all(.provider != "muse")' "$save/quotas.json"
api peers | jq -eS 'select(.board | length > 0)' > "$save/peers"
api sessions | jq -e --arg pane "${pane:?set pane first}" '
  [.sessions[] | select(.pane == $pane and .agent == "muse" and .state_source == "ext_cli"
    and .state_approx == false and (.session_id | length > 0) and .state == "idle"
    and (.task.started_at | type == "number") and (.task.finished_at | type == "number")
    and .task.finished_at >= .task.started_at)]
  | select(length == 1) | .[0] | {pane,session_id,task}' > "$save/before"
running
echo "6611e7c24071c6d5bd2993258f10066816bbb8d54e21e715aecf499e5ac85852  $bin" | sha256sum -c -
ln "$bin" "$save/previous"
```

Keep the rollback directory and the shell variables for the whole handoff.
The old binary stays linked even after replacement.
Rollback restores its saved quota cache while the daemon is stopped because the older dashboard rejects Muse entries.
Define the checks and recovery first.

```bash
observe() {
  api sessions | jq -e --slurpfile old "$save/before" --arg source "$1" --argjson after "$2" '
    [.sessions[] | select(.pane == $old[0].pane and .session_id == $old[0].session_id
      and .agent == "muse" and .state_source == $source and .state_approx == false
      and .state == "idle" and (.task.started_at | type == "number") and .task.started_at > $after
      and (.task.finished_at | type == "number") and .task.finished_at >= .task.started_at)] | length == 1'
}
health() {
  running && api peers | jq -S . | cmp - "$save/peers"
}
native() {
  health && cmp "$bin" "$save/bin/overlord" &&
  api capabilities | jq -e '
    [.extensions[] | select(.id == "muse" or .id == "opencode" or .id == "muse-quota")]
    | (map(.id) | sort) == ["muse","muse-quota","opencode"] and all(.builtin and .enabled)' &&
  observe muse_session "$1"
}
rollback() {
  if test -d "$save/muse"; then
    test ! -e "$ext/muse" && mv "$save/muse" "$ext/muse" || return 1
  fi
  test -d "$ext/muse" &&
  ln "$save/previous" "$save/restore" && mv -f "$save/restore" "$bin" &&
  cp -p "$save/quotas.json" "$save/restored-cache" &&
  systemctl --user stop "$unit" &&
  mv -f "$save/restored-cache" "$cache" &&
  systemctl --user start "$unit" && sleep 2 && health &&
  cmp "$bin" "$save/previous" && observe ext_cli 0
}
```

Switch just the executable, preserving the unit and all drop-ins.
If a post-switch check fails, restore the observer before restarting the previous executable.

```bash
sha256sum -c "$save/new.sha256"
running
cmp "$bin" "$save/previous"
ln "$save/bin/overlord" "$save/next"
mv -f "$save/next" "$bin"
if ! (systemctl --user restart "$unit" && sleep 2 && native 0); then
  rollback
  exit 1
fi
after=$(date +%s%3N)
if ! jq -e --argjson after "$after" '.task.finished_at <= $after' "$save/before"; then
  rollback
  exit 1
fi
```

Enter one new message in the same disposable echo session and wait for its reply.
Confirm the board link and terminal on the dashboard.
Run `rollback` immediately if either is missing.
A capability alone, a Python observation or an unchanged timestamp cannot pass the next check.
Move the old directory outside discovery only after proof.
Keep the enablement settings for rollback.

```bash
if ! (native "$after" && mv "$ext/muse" "$save/muse" && sleep 1 && native "$after" &&
      api quotas | jq -e '.accounts | map({provider,error,windows})'); then
  rollback
  exit 1
fi
```

Check the expected accounts and allowances before enabling workers.
Then follow the [workspace upgrade](../../../web/Workspace.md#run-behind-tailscale) with `./install.sh` and inspect `ac worker list` in the service environment.
If the workspace upgrade fails, stop before reverting the daemon and determine which ac files were published.
If failure preceded backup and publication, verify that the original units have restarted and leave their files in place.
After publication follow the linked recovery steps using that upgrade's backup, including its settings and PATH executable.
Verify the old workspace before reverting the daemon.
For a daemon rollback run `rollback` in the prepared shell.
If the shell is lost, set `save` to the printed directory and restore the variable and function definitions above without repeating staging or publication.
Keep the echo session alive until both installations have been checked.
If it has ended, verify the restored observer on a new session.
Neither the binary installer nor an ac upgrade removes installed observers.

### Rehearsal

A temporary HOME, a PATH with private tmux and Python wrappers ahead of system tools, and an isolated tmux socket held one real Muse Code 1.4.28 session using the offline echo provider.
The previous release plus the installed manifest and observer returned `ext_cli`.
The staged release reported `muse_session` for the same pane and session.
An unchanged turn failed the freshness check, including when the first Enter left a draft.
The next submitted turn advanced the timestamp.
The Python wrapper count stayed at three through verification, archive, registry reload and restart without the extension.
Restoring the directory and previous binary returned `ext_cli` for the same session and advanced the count to four.
The board link on the staged dashboard pointed to the configured destination in Chromium at widths 390 and 1280.
This rehearsal exercised executable and observer changes, leaving the real unit, workspace and seat switch untouched.

### Handoff and quota counterexamples

A native ID plus a recent timestamp proved insufficient in the rehearsal.
With the temporary log moved away, [the observer](../../../vendor/overlord/src/file_state/muse.rs) returned working, the current time and a null task.
That result passed the original check.
The new check requires a completed idle task that began after the cutoff and waits beyond the 800 ms scan cache after archiving.
The exact session, source and timestamps all matter.

The dashboard initially reported a disconnected Codex account despite a 76% balance when Muse reported an error.
The [shared parser](../../../vendor/overlord/web/src/quotas.ts) rejected the entire snapshot because its provider list lacked Muse.
The daemon-to-seat fixture checked the selection path alone.
Both views now accept the local Muse observation while retaining their existing subscription rows.
The separate shared-account filter still limits peer broadcasts to the existing dashboard providers.
With the repaired release, Chromium exposed the 76% remaining indicator at both widths with the failed Muse reading present.
The [phone fixture](../../../web/tests/frame-currency.spec.ts) checks a failed Muse account beside fresh and stale balances.

## Measurements and limits

An isolated tmux server hosted one process named Muse holding a synthetic registry entry and session lock.
Each release received one sessions request per second for 60 seconds.
The test appended eight alternating accepted and terminal events at seven-second intervals beginning just after the fourth request.
Latency runs from append to the first changed API response.
CPU is the sum of Linux user and system ticks for the daemon and its reaped children at 100 ticks per second.
Separate exec traces counted observer children, excluding shared pane enumeration, the initial bell hook and the test socket wrapper.

| One pane | Observer processes per minute | CPU seconds per minute | Median change latency | Maximum |
|---|---|---|---|---|
| Installed extension | 10 shells, 10 Python, 5 extra tmux | 1.49 | 2.926 s | 5.850 s |
| Native | 0 | 1.14 | 0.876 s | 0.886 s |

Both runs observed all eight transitions.
A separate 61-second run with changes synchronized to the old polling interval gave 4.94 s and 0.88 s medians.
Latency depends on poll phase and the client's own request interval.
Neither experiment measures fleet load or a dashboard with no readers.
The native trace included enabled legacy manifests, reload and a cold quota refresh.
The observer started no helper and the old quota command never ran.
The distinct usage probe remains on the daemon's demand-driven refresh path.
With synthetic balances and a cache aged 300 seconds no probe ran.
At 601 seconds one probe returned both allowances and 32 additional extension accounts left the local result capped at 32 with Muse present.

## Failure and recovery evidence

The process fixture initially passed while the real Muse Code 1.4.28 TUI appeared as a shell.
The launcher replaces itself with a versioned executable.
After classification was fixed, the real session still had no identity because two descriptors referred to the same lock and the adapter counted descriptors.
The invariant is one distinct lock directory matching the session registered to that PID.
The [classifier](../../../vendor/overlord/src/procs.rs) and [session reader](../../../vendor/overlord/src/file_state/muse.rs) now exercise the versioned name and repeated path.
OpenCode's file check likewise permits duplicate handles to the same database.
The other existing observers retain their own file formats and tracking rules.

In a temporary HOME with the real Muse echo provider the combined daemon returned an exact session and turn timestamps.
Guarded input returned 409 for the wrong session and for an unsent draft, then 200 at the empty prompt.
The OpenCode stand-in opened an integer-timestamp v2 database inside a real tmux pane.
An old row gave no identity, a fresh row produced working and then idle, and a second pane in that directory removed the match.
A fixture with SQLite REAL timestamps also gave no identity.
Real OpenCode and agy pickup and runtime behavior on macOS remain unverified.
On Linux an idle standalone OpenCode session can also receive ac messages through its private `serve --stdio` HTTP server without touching the composer; exit and all typed input remain refused. This was added after the earlier observation and is checked by fake HTTP tests plus the process fixture, not by a live delivery to a real TUI.

Run `cargo xtask worker-observers` for the native tests and the daemon-to-seat checks.
They exercise independent Go balances, Muse failure after success, profile replacement and recovery.
The provider commands and worker processes there are fixtures.
The earlier [worker discovery trials](<Worker Discovery.md>) covered real Codex, Claude and Muse pickup on the preceding implementation.

## Guarded input regression

Independent review of the first candidate identified an untested draft.
The Muse adapter treated the words of a known hint as evidence of an empty input when the cursor was at the start.
If a user typed the same words and moved back to the start, guarded input had to wait.
The disconfirming test was a real Muse echo session on a disposable tmux socket with temporary HOME and PATH limited to the system tools.
Typing `Type @ to search and insert workspace file paths` and pressing Ctrl+A produced a bright row and cursor column 2.
The guarded keys request returned 200 and joined an unsent draft.

The safe invariant is that matching words never establish an empty composer.
The [input check](../../../vendor/overlord/src/file_state/input_box.rs) at line 25 now shares the existing prompt, cursor and dim attribute checks with Codex and Claude.
Replaying the same session steps returned 409 for the matching text, 409 for another draft and 200 for an empty prompt.
A bright placeholder can delay delivery.
The [regression test](../../../vendor/overlord/src/file_state/input_box.rs) at line 51 replaces a positive bright-hint assertion with paired bright and dim cases.
The earlier unrelated draft and cursor movement tests missed this collision.
The daemon rechecks the screen on guarded input, so the consumer exercises the same rule as session observation.
OpenCode and agy lack this composer signal. The [managed Pi editor](<../../../crates/ac-cli/src/workspace/worker/Worker Contract.md#pi-and-opengateway>) has its own check.
The review concerns the deployment fork. Upstream has no equivalent guarded input path.

## Worker lifecycle fixture

The isolated worker lifecycle test twice returned `left_work` where it expected a pane change before close.
The intended sequence is a matching shell at first read, no pane at recheck and no close request.
The server and worker pass shared one scripted session feed.
In a diagnostic run, three seconds without starting the pass advanced its read counter from 37 to 43 and consumed the transition.
The [stand-in](../../../crates/ac-cli/src/workspace/command_test/delivery.rs) at line 108 advances on any watcher request.
The delivery poller therefore let the pass see an absent pane on its first read.
Ordinary stable fixtures tolerate repeated reads.
Only the [worker close test](../../../crates/ac-cli/src/workspace/command_test/worker.rs) at line 365 scripts a one-read transition.
The previous null check also accepted an unrelated error.
The repaired fixture gives this pass an exclusive listener and checks for two observations, the specific changed-pane refusal and zero successful input requests.
This changes no product behavior.

## Offline export

The browser check for the journal reported three missing files at both 390 and 1440 pixels.
The [renderer](../../../web/render.ts) embeds the text of tokens.css verbatim into every export.
Moving a relative theme import into that file made the browser resolve it against the exported HTML directory on each view.
The workspace build resolved the same path successfully, so testing only the served dashboard missed this failure.

The journal and company exports must carry their own styles.
Both use the same renderer and now receive the import-free tokens again.
Only the [workspace layout](../../../web/src/routes/+layout.svelte) asks the bundler to include the shared theme.
The independent daemon continues to use its own assets.
The existing offline journal tests reproduced both failures locally and both passed after moving the import.
The generated workspace CSS still contained the compiled Overlord layer.
The browser checks cover this small repair directly, with the refreshed PR review covering the change in context.

## Workspace theme integration

The phone workspace must keep mouse hover styles inactive and give the open Wiki contents menu a shadow.
The theme import in 922aa2e1 brought back an older [layout](../../../web/src/routes/+layout.svelte) with two unguarded hover rules.
The [phone keyboard test](../../../web/tests/phone-keyboard.spec.ts) found an active `button:hover` at 390 pixels.
The shared theme needs only its import and system listener, leaving the workspace pointer guard intact.

The new [contents menu](../../../web/src/WikiContents.svelte) still used the old workspace shadow name.
The [shared theme](../../../vendor/overlord/web/src/theme.css) supplies a color under that name, while [workspace tokens](../../../web/src/tokens.css) supply a full shadow under `--popover-shadow`.
In the isolated 390-pixel browser fixture, substituting that token changed the computed shadow from `none` to a shadow with a 4-pixel vertical offset and 14-pixel blur.
The sidebar and conversation menu already used the full shadow.
The [publication test](../../../web/tests/company-stats.spec.ts) could still jump to a heading without the shadow, so it now checks the rendered menu before jumping.
These checks exercise the browser styling boundary alongside independent review of the integrated page.
