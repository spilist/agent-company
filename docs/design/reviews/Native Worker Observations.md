One Overlord daemon observes the five [worker CLIs](<../../../crates/ac-worker/src/worker/Worker Contract.md#automatic-rotation>) without installing an observer per CLI.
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
Check the affected host in [Capacity](<../../../crates/ac-worker/src/worker/Worker Contract.md#machine-evidence>) because a shared subscription can show a successful reading from another host.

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
   Check every window and the account's age against the [rotation criteria](<../../../crates/ac-worker/src/worker/Worker Contract.md#automatic-rotation>).
   Check the account's `updated_at` against the appropriate baseline below.
   Ignore shared accounts and the outer timestamp.
   If no qualifying update appears, leave recovery unconfirmed.

   | First response from this process | Required evidence in a later response |
   |---|---|
   | One matching local account | A strictly newer account timestamp, since the old daemon may have saved a successful reading during the edit. |
   | Valid local list with no match, including an empty list | A newly appearing match sampled at or after this process started. |

   A zero balance can confirm collection while preventing automatic rotation.
   If the executable resolves but limits are missing, check the CLI's own sign-in and usage status in the relevant user session before changing any login.

### Reach of a lookup failure

When the service cannot find the CLI, the reading names it, for example `codex CLI not found by the service`.
This applies to Codex, agy, Muse and the Claude CLI.
Claude can still succeed through a fresh capture or its alternate live source.
OpenCode Go reads usage over HTTP and does not require its CLI for that request.
An executable that resolves but fails during startup or returns unusable data can still yield `usage unavailable`.
The collector uses its existing refresh cycle and never runs a login shell for discovery.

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
For an ac workspace handoff, run `ac workspace terminal-check "$BOARD_ENDPOINT"` and `ac workspace terminal-smoke "$BOARD_ENDPOINT"` (see [Install](../../Install.md)) before claiming success; either failure stops the handoff.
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

### Limits

Real OpenCode and agy pickup and runtime behavior on macOS remain unverified.
On Linux an idle standalone OpenCode session can also receive ac messages through its private `serve --stdio` HTTP server without touching the composer; exit and all typed input remain refused. This is checked by fake HTTP tests plus the process fixture, not by a live delivery to a real TUI.

Run `cargo xtask worker-observers` for the native tests and the daemon-to-seat checks.
They exercise independent Go balances, Muse failure after success, profile replacement and recovery.
The provider commands and worker processes there are fixtures.
