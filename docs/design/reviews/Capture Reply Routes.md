The [capture command](../../../crates/ac-cli/src/workspace/look.rs) runs an installed server against a disposable store.
The live controller must still be the only owner of its reply routes and pending markers after that server exits.

## Observation and cause

A manual capture could leave multiple reply routes for the same conversation.
The extra routes referred to loopback endpoints whose credential paths were below removed capture directories.
The disposable server could also replace the original pending marker.

Before the repair, look.rs:231–248 passed the caller’s runtime directory to the disposable server whenever the directory was set and the capture was manual.
[Server startup](../../../crates/ac-cli/src/workspace/server.rs) refreshes markers before [announcing readiness](<Workspace Listener.md>).
[Marker publication](../../../crates/ac-cli/src/workspace/delivery/hook.rs) keys each reply route by endpoint but the pending marker by provider session alone.
Each new port thus added a route and replaced a pending marker.
Removing the copied store left those files behind.
The [route reader](../../../crates/ac-cli/src/workspace/reply_config.rs) correctly rejects multiple routes, since two live controllers can legitimately own different stores.

## Disconfirming trial

In a claimed slot, run `cargo xtask rust-test --test workspace-command installed_capture_keeps`.
The [isolated launcher](../../../tools/isolated.rs) supplies a private HOME and PATH.
The [process test](../../../crates/ac-cli/src/workspace/command_test/look.rs) binds a main, records the entire runtime tree and stops the original controller so it cannot race to replace its marker.
It invokes the normal installed capture command with that runtime directory set and a no-op browser driver.
On the earlier implementation the process succeeded but added a second route and changed the marker digest.
After the change the tree was identical.
The fixture checks the actual publishing server and caller files, leaving browser rendering to the installed capture check.

## Detection and recovery

| Surface | Missing observation | Prevention |
|---|---|---|
| Ordinary captures | Store-only checks missed changes outside the store | Compare the caller’s runtime tree after the disposable server exits |
| Queue comparisons | Their isolated launch already protected the caller | Share the same empty server environment and private HOME and runtime directory |
| Hook and reply command | Both already reject ambiguity | Keep that refusal for genuinely competing controllers |
| Other controller settings | A copied store could inherit the caller’s automation settings | Pass only the selected repository map to the isolated server |

For an older installed launcher, run photographs with a private temporary `XDG_RUNTIME_DIR` and no service settings exported.
For existing ambiguity, match the controller’s current endpoint and credential path to its active registration.
Only retire a route after confirming that its filename hashes the recorded loopback endpoint and the matching disposable capture directory no longer exists.
Preserve live, unrelated and unverified routes.
Verify the pending marker matches the active main, inspect the hook and test the next genuine reply.
Removing stale files on every read would leave the overwrite window open while a capture runs.
