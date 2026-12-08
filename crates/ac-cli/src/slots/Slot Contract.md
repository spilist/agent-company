Work slots give each machine a fixed number of reusable working copies instead of a new copy for each piece of work.
[Development](../../../../docs/Development.md) owns when to use one; `ac slot --help` owns the commands.

## Rules and proof

[Slots.lean](spec/Slots.lean) defines which slot a claim takes, what a token may still do, how a renewal moves a deadline, and when a release may drop work.
It proves that a running claim is never taken, that an earlier token changes nothing, that the chosen slot is the earliest of the best preference, that nothing is chosen only when nothing can be claimed, and that renewing never shortens a claim.
[Slots.tla](spec/Slots.tla) checks two agents and a clock against rule, lapse and renewal [tables generated from Lean](spec/generated/SlotsRules.tla).
A claim there is two steps, the record and then the emptying, with failure or disappearance between them.
A claim that has not passed its deadline is still the slot's claim, finds only its own content, and never believes a later deadline than the record.
Accepting a request without the current token, or emptying a slot before recording the claim, makes that check fail.

The model assumes that the lock file makes each step exclusive, that the clock does not move backward, and that a holder stops writing once its own deadline has passed.
A holder that keeps writing after its claim lapsed can still disturb the next claim; nothing in a shared filesystem prevents that.

## What is tested

One [differential test](model_tests.rs) compares the emitted Rust rules with Lean.
`make test D=slots` runs the proofs, the model and both kinds of test.
Process tests cover what the model cannot reach: Git worktrees, ignored files surviving reuse, the scratch folder, what a lapsed claim leaves, a change of repository, a damaged worktree or record, a failed preparation, and simultaneous claims from separate processes.
They exercise how the command observes those facts and applies the rules, not the rules.
The [review](<../../../../docs/design/reviews/Work Slots.md>) records the findings and their dispositions.

## Storage and bounds

Slots live under `AC_SLOTS`, by default `~/.cache/agent-company/slots`, as `N/tree`, `N/scratch` and at most one `N/leftover.patch`.
`AC_SLOT_COUNT` bounds the number of slots, three by default and at most sixteen.
A worktree shares the repository's objects, so a slot costs its checked-out files and whatever ignored build output its work produces.
Ignored files are bounded per slot: a released slot larger than `AC_SLOT_MEGABYTES`, 3072 by default, drops them, so three slots keep at most about nine gigabytes between claims; a running claim can exceed the limit until it is released.
Build output is kept per slot, not shared: two checkouts writing the same output path would replace each other's executables.
A lapsed claim's uncommitted changes become the slot's one patch, as large as those changes, and its commits on no branch stay under `refs/ac-slot/N` in their repository; each is replaced the next time that slot lapses with work in it.
The scratch folder is emptied at release and at the next claim.
