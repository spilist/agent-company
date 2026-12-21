A successful hidden prompt must give the vault reader the entire submitted line.
A Linux terminal in canonical mode kept the newline after discarding the end of a 5,000-byte synthetic paste.
Both bash and zsh returned success and both readiness flags were true, yet the receiver got 4,095 bytes.

## How the check missed it

The [prompt](../../../crates/ac-cli/src/workspace/vault/hidden.rs#Prompt::read) treated a newline as evidence of completeness.
The [writer](../../../crates/ac-cli/src/workspace/vault/set.rs#run) compared the decoded document to the prefix it had received.
Neither the document size check nor a short hidden-input test could expose loss before validation.

## Boundary

The [terminal reader](../../../crates/ac-cli/src/workspace/vault/hidden.rs#Prompt::answer) collects noncanonical input through Enter, retains signals and drains excess bytes while echo is off.
Each prompt accepts one line without editing or control characters.
Wait for the prompt before entering the next value.
Redirected input and whole-document imports bypass the terminal line discipline and still require a complete source.
For the separate question of whether an imported setting can be read on a worker, see [Worker Vault Readiness](<Worker Vault Readiness.md>).

The [paste test](../../../crates/ac-cli/src/workspace/vault/command_test/lock_wait.rs#hidden_paste_reaches_the_receiver_in_full) compares the requested value with the single-line reader and delivered document.
The [overflow test](../../../crates/ac-cli/src/workspace/vault/command_test/lock_wait.rs#overflow_stays_hidden_until_enter_and_preserves_the_document) sends a delayed suffix after the limit and checks that it stays hidden and the old document survives.
Independent review also identified the need to test Enter and interrupt together under a held lock and to compare restored input modes.
These Linux terminal observations do not establish behavior over a remote link or a live account.
