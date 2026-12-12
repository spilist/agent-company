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
| Admit the exact executable Rust dispatcher | [Source scanner](../../../crates/ac-cli/src/docs/sources.rs) | The Git hook needs an executable mode and fixed interpreter bytes, checked against the checkout in the source inventory tests |
| Select the public ac repository for automated checks | [GitHub adapter](../../../crates/ac-cli/src/workspace/landing/github_publish.rs) | The provider serves other repositories with their own inventories. The [adapter test](../../../crates/ac-cli/src/workspace/landing/github_publish/public_test.rs) checks the ac destination before transfer. |

A rejected push must leave the destination ref unchanged even if the worktree is clean.
A current publication in the disposable wiki after a commitless report and acceptance is the separate workspace observation.
The checks cannot establish the privacy of free text or images.
An independent review prompted a synthetic home path with a Korean username.
The original ASCII pattern allowed that push to a disposable remote.
The scanner now recognizes Unicode letters and numbers at the start of the username.
A clean branch started before adoption failed on its earlier commit even after merging the inventory.
The [rollout test](../../../crates/ac-cli/src/docs/public/tests.rs) checks that a clean older branch passes, a withdrawn private change still fails and a removed inventory cannot be restored to conceal its deletion.
