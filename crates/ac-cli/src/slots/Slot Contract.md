Work slots give each machine a fixed number of reusable working copies instead of a new copy for each piece of work.
[Development](../../../../docs/Development.md) owns when to use one; `ac slot --help` owns the commands.

## Rules and proof

[Slots.lean](../journal/spec/Slots.lean) defines which slot a claim takes, what a token may still do, and when a release may drop work.
It proves that a running claim is never taken, that an earlier token changes nothing, that the chosen slot can be claimed, and that nothing is chosen only when nothing can be claimed.
[Slots.tla](../journal/spec/Slots.tla) checks two agents and a clock against the same generated rules: a claim that has not passed its deadline is still the slot's claim and finds only its own content.
Giving a release or a claim to a request without the current token makes that check fail.
The Rust rule functions and the TLA+ rule table are generated from the Lean definition.

The model assumes that each action is one step, which the lock file provides, and that a holder stops writing once its own deadline has passed.
A holder that keeps writing after its claim lapsed can still disturb the next claim; nothing in a shared filesystem prevents that.

## What is tested

One differential test compares the emitted Rust rules with Lean.
Process tests cover only what the model cannot reach: Git worktrees, ignored files surviving reuse, the scratch folder, the leftover patch, a change of repository, and simultaneous claims from separate processes.
No Rust test restates the claim rules.

## Storage and bounds

Slots live under `AC_SLOTS`, by default `~/.cache/agent-company/slots`, as `N/tree`, `N/scratch` and at most one `N/leftover.patch`.
`AC_SLOT_COUNT` bounds the number of slots, three by default and at most sixteen.
A worktree shares the repository's objects, so a slot costs its checked-out files and whatever ignored build output its work produces.
Build output is kept per slot, not shared: two checkouts writing the same output path would replace each other's executables.
Commits made in a slot without a branch survive only in that worktree's reflog once the slot is reused; release refuses to drop them without `--discard`.
