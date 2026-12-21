An accepted task linked after a request edit left the conversation open.
The same failure affected direct answers and answers released by withdrawing an older promise.

## Evidence

At 71b208dc the [work command](../../../crates/ac-cli/src/workspace/conversation.rs#execute) checked the conversation basis.
The [link writer](../../../crates/ac-cli/src/workspace/promises.rs#link_outcome) kept the comment ID but dropped the version.
The [reader](../../../crates/ac-cli/src/workspace/promises.rs#outcomes) found versions only on peer commands and promises.
The [completion check](../../../crates/ac-cli/src/workspace/board/complete.rs#applies) correctly excluded missing versions after an edit.
Two tests supplied a digest by rewriting request JSON, bypassing the missing write.
Replacing those writes with commands and exercising acceptance reproduced all three failures.

## Invariant

The link transaction captures the source digest once.
Work, explicit outcomes and ordinary linked replies retain it in the receipt.
Promises retain it in their existing record and peer commands retain their explicit version.
A replay returns the saved receipt and a later amendment leaves earlier evidence unchanged.
Historical links without version evidence stay unknown after an edit.
A link records the version at submission and cannot establish which words the author actually read.

The [process tests](../../../crates/ac-cli/src/workspace/command_test/conversation_fold.rs) cover closure after acceptance, reopening after another edit, replay, explicit linking and withdrawal.
An untargeted comment alone cannot close the request.
The [board](../../../crates/ac-cli/src/workspace/board/mod.rs#threads) groups comments in their original order by thread before checking completion and folding.
This keeps other conversations out of each lookup.
