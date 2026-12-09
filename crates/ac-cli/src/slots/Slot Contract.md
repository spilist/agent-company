Work slots give each machine a fixed number of reusable working copies instead of a new copy for each piece of work.
[Development](../../../../docs/Development.md) owns when to use one; `ac slot --help` owns the commands.
The [reduction](<../../../../docs/design/Slots Less.md>) records which earlier rules were removed and why.

## Rules and proof

[Slots.lean](spec/Slots.lean) defines which slot a claim takes, what a token may still do, when a release may drop work and when a released slot drops its caches.
Each definition has a theorem that states exactly when it holds: a claim takes exactly a free slot, a release frees exactly the slot whose current token it carries, and the chosen slot is exactly the first free one.
[Slots.tla](spec/Slots.tla) checks two agents against the [rule table generated from Lean](spec/generated/SlotsRules.tla).
A claim in use is still the slot's claim and finds only its own content, also after its holder stopped, its claim was released by someone else and the slot was claimed again.
Accepting a release without the current token, or letting a claim take a held slot, makes that check fail; the gate runs both as broken variants.

A claim lasts until it is released; `claim` accepts `--hours N` and ignores it, because callers written for the earlier deadline still pass it, and the option is removed once they stop.
A record written with deadlines is read with them ignored.

The model assumes that the lock file makes each command exclusive, and that anyone who releases another holder's claim does so after that holder has stopped.
A holder that keeps writing after its claim was released can still disturb the next claim; nothing in a shared filesystem prevents that.

## What is tested

One [differential test](model_tests.rs) compares the emitted Rust rules with Lean.
Process tests cover what the model cannot reach: Git worktrees, ignored files surviving reuse, the scratch folder, a record from the earlier version, a change of repository, a damaged worktree or record, a failed preparation, and simultaneous claims from separate processes.
The [review](<../../../../docs/design/reviews/Work Slots.md>) records the findings on the first version and their dispositions.

## Storage and bounds

Slots live under `AC_SLOTS`, by default `~/.cache/agent-company/slots`, as `N/tree` and `N/scratch`.
`AC_SLOT_COUNT` bounds the number of slots, three by default and at most sixteen.
A worktree shares the repository's objects, so a slot costs its checked-out files and whatever ignored build output its work produces.
Ignored files are bounded per slot: a released slot larger than `AC_SLOT_MEGABYTES`, 3072 by default, drops them, so three slots keep at most about nine gigabytes between claims; a held slot can exceed the limit until it is released.
Build output is kept per slot, not shared: two checkouts writing the same output path would replace each other's executables.
The scratch folder is emptied at release and at the next claim.
