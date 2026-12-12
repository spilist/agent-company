A worker could publish a workspace draft through the ordinary repository workflow even when the branch tip was clean.

## Observation

At `83037150`, I copied the configured hooks to a disposable repository with a temporary home and a path limited to system binaries.
I committed a synthetic draft under the wiki directory in docs, removed it in a second commit and pushed to a local bare repository.
Git accepted the update and `git ls-tree` on the remote parent still listed the draft.
This reproduced the publication failure without contacting a public destination.

## Detection and repair

| Surface at the starting revision | Gap | Prevention |
|---|---|---|
| Member skill, Finish step 1, line 70 | One publication path for every task | [Choose delivery](../../Landing.md) before staging |
| Pre-commit hook, line 3 | Only the root instructions were protected | Inspect Git's outgoing commits before transfer |
| Source inventory, sources.rs line 311 | Language admission on the worktree could miss earlier drafts | Check intermediate snapshots and each parent's allowances |
| Built-in provider, github_publish.rs lines 258–275 | Automated pushes disable hooks | Call the same admission function on the report commit |
| Wiki contract, lines 9–21 | The store already accepts drafts | Preserve this separate delivery route |

## Rule placement

| Decision | Owner | Evidence |
|---|---|---|
| Exact inventory counts bounded by previous counts | [Lean](../../../crates/ac-cli/src/docs/spec/Contract.lean) | Existing non-growth theorem for each key and parent |
| Read Git objects, match text and resolve installation labels | [Rust](../../../crates/ac-cli/src/docs/public/mod.rs) | [Disposable Git tests](../../../crates/ac-cli/src/docs/public/tests.rs) cover external bytes and history outside the model |

A rejected push must leave the destination ref unchanged even if the worktree is clean.
A current publication in the disposable wiki after a commitless report and acceptance is the separate workspace observation.
The checks cannot establish the privacy of free text or images.
Independent review covers both destinations.
