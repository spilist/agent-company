A worker setting advertised as readable must yield a value to the worker on that machine at the same document version.

## Diagnosis

On the original CLI, importing a synthetic document in one home left the second home without a scope.
After explicit delivery the two inventories agreed, even for a multiline variable the worker could never read.
The [inventory](../../../crates/ac-cli/src/workspace/vault/mod.rs#names) reported nonempty values for all consumers.
The [worker](../../../crates/ac-cli/src/workspace/vault/mod.rs#worker_provider_key) used only single-line settings, and its parser treated a trailing bare comment as part of the value while the general decoder removed it.
The profile test even expected the commented key to be unavailable.

## Rule placement

| Decision | Owner | Evidence |
|---|---|---|
| Interpret a bare comment | Handwritten [document parser](../../../crates/ac-cli/src/workspace/vault/mod.rs#bare_value) shared with decoding | The parser test preserves a literal hash before the comment. |
| Report worker readability | Handwritten inventory uses the worker parser result | The [receiver test](../../../crates/ac-cli/src/workspace/vault/command_test.rs#worker_delivery_checks_the_receiver_without_replaying_a_replacement) distinguishes a multiline value from a readable setting after delivery. |

[Admission](../../../crates/ac-cli/src/journal/spec/Rotation/Admission.lean) governs selection after discovery and cannot establish what bytes a process read.
The [profile test](../../../crates/ac-cli/src/workspace/command_test/codex_profile.rs#an_unreadable_profile_starts_only_when_this_machine_lists_its_account) checks that a comment after the key leaves the account unchanged, and refusal before listing.
The [worker contract](<../../../crates/ac-cli/src/workspace/worker/Worker Contract.md#cli-profile>) covers independent copies and verification after a lost acknowledgement.
These tests exercise separate homes and a local receiver without qualifying any live transport.
