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

## Receipt failure after a verified save

The [receipt test](../../../crates/ac-cli/src/workspace/vault/command_test/receipt.rs#set_reports_success_when_the_receipt_sink_is_full) redirects standard output to a full device after seeding an existing value.
The worker reader saw the new value even when the command exited 2.
Earlier cancellation and write tests stopped before replacement and could not detect this ordering.
A closed pipe also produced exit 2, and a full error stream as well as a full output stream produced exit 101.

The writer computes readiness from the exact document that replacement checks against its readback.
After that check succeeds, losing the receipt leaves exit status zero and triggers a best-effort warning without values.
Use `ac vault list` with the same scope to inspect current readiness before considering a retry.
Both the closed pipe and two full streams preserved exit zero and the verified value in Linux trials.
This check covers named input only.
Whole-document import and rotation share a separate output path that still propagates output errors.
Storage failures within replacement after renaming the envelope also require separate durability analysis.
