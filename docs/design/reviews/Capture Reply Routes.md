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

## Loss of the capture process

The browser and command test fixtures give the temporary server a pipe from launch.
Only the owner holds the writer. The [writer exclusion check](../../../crates/ac-cli/src/workspace/command_test/delegation.rs) closes it and checks a successful exit and lock release before restart.
The service and the two tests of startup refusal keep the ordinary command.

For the same executable, [look](../../../crates/ac-cli/src/workspace/look.rs) uses that pipe.
Screen comparisons must also run earlier builds with their original arguments.
On Linux the caller starts its own running image through `/proc/self/exe`. An upgrade can replace its old path during the copy.
For an earlier build the launcher arms a parent death signal, checks the parent again because the owner may have exited before the signal was armed, then replaces itself with the selected executable.
A separate monitor left the server alive when the monitor and owner were killed together.
Other systems use a pipe to the launcher, which stops and reaps its own child. That requires the launcher to survive the owner.
[serve_and_capture](../../../crates/ac-cli/src/workspace/look.rs#serve_and_capture) therefore kills its child only on Linux, where the earlier build replaced the launcher and has its process ID, or when it serves the same executable; elsewhere it only waits, which closes the sole writer so the launcher can reap the server.

To repeat the Linux observation, serve a synthetic store independently, capture its copy and hold a request open after verifying HTTP on both ports.
Terminate only the capture process. Check that the copy's listener and controller lock are released and the original still answers.
Both servers previously survived. With the change, TERM and KILL each released the copy for the same executable, another build and a build predating the option.
To check an upgrade, replace the caller's executable by rename before launch of the disposable server.
Reopening the deleted path failed before serving. The running image still launched the selected earlier build and released it on owner loss.
The kernel sends the parent death signal when the launching thread ends, so the caller starts and waits for the server on one thread.
Three cases rest on the shared code and have no observation of their own: the landing comparison, owner loss before the server reports readiness, and systems other than Linux.
For the command tests, end the test process after its servers are ready. Their servers previously kept running with the lock held and now exit.
An abrupt exit can leave a scratch directory behind. No process scan or deletion of other captures is needed.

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
