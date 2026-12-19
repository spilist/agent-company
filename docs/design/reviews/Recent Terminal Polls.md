The [Recent view](../../../web/Workspace.md) must eventually show a main's completed person statement when the hook arrives before the log writer finishes. A second hook may never arrive.

## Observation

With the journal held steady, a conditional board GET returned 304 after appending just a newline. The same result occurred with a complete sibling in the tail, on the first import with deferred bytes and when the file appeared after the hook. A hook or archive write changes the board tag. A provider file write alone does not.

The [tail reader](../../../crates/ac-cli/src/workspace/store/terminal_reach.rs) counted complete person statements. Zero previously suppressed retry registration, and a successful import cleared pending work even with deferred bytes. The retry tests covered failed and throttled imports, leaving both quiet paths untested. The [conditional gate](../../../crates/ac-cli/src/workspace/server/state.rs) could keep returning before another snapshot.

## Invariant and checks

The [refresh worker](../../../crates/ac-cli/src/workspace/store/terminal_refresh.rs) tracks the pre-read file stamp independently of attribution and import success. Even a missing path remains watched. A change during a read leaves a different stamp for the next poll. Only complete rows can reach attribution. Recovery assumes continued polling and an eventually successful stable import. An append-only log is no longer assumed: each full read compares the live file's first `source_bytes` bytes with the archived head snapshot digest, within the same 1 MiB inline budget. A shorter file, or one whose archived prefix differs even at equal length, reports `changed`, counts no newer inputs and queues a replacement import that ignores the success stamp of the earlier bytes. A file too large to hash that this process has not imported reports `unverified` instead of zero. An import that conflicts with the preserved record keeps `changed` while the archived words stay shown. A rewrite that preserves both length and modification time can still wait for the next hook or archive write.

The [board regressions](../../../crates/ac-cli/src/workspace/command_test/terminal_poll_test.rs) retain the tag, change only the log, check the new statement in a 200 response and check the next 304. Full and board reads share this gate. First and stats views omit terminal history. Standalone archive queries have a separate freshness contract.

Before the repair, both backlog fixtures returned all four events on the initial request. One serial queue now runs whole-file imports. Each of the conditional and snapshot passes admits at most 1 MiB of logs for inline tail inspection and spends at most 250 ms of requested waits on imports. A growing file cannot enlarge the sampled prefix. These limits exclude the existing archive projection and database access. A held archive writer exercises the oversized case, and two smaller logs exercise the aggregate budget. Both require eventual delivery.
