Work slots give each machine a fixed number of reusable working copies instead of a new copy for each piece of work.
[Development](../../../../docs/Development.md) owns when to use one; `ac slot --help` owns the commands.

## Rules and proof

[Slots.lean](spec/Slots.lean) defines which slot a claim takes, what a token may still do, when a release may drop work and when a released slot drops its caches.
Each definition has a theorem that states exactly when it holds: a claim takes exactly a free slot, a release frees exactly the slot whose current token it carries, and the chosen slot is exactly the first free one.
A claim calls `choose` with held slots marked, and a slot whose preparation fails is marked too, so the claim tries the next one. It follows from `the_chosen_slot_is_exactly_the_first_free_one` that a mask marking every held slot never yields a held one. `a_failed_slot_leaves_one_candidate_fewer` says that each failure leaves one candidate fewer, so a claim tries each slot at most once.
A failed preparation changes neither holder nor generation, so [Slots.tla](spec/Slots.tla), where a claim is one step, still holds; the marking, the preparation and its failures are handwritten and covered by the [process tests](command_test.rs).
The next claim tries a failed slot again. The lock stays held while a claim prepares each slot it tries, at most `AC_SLOT_COUNT` of them.
Each claim recomputes the failure flags: `ac slot list` shows exactly the slots that failed in the latest claim after its own text, so a repaired slot loses its note at the next claim and a slot that claim did not try shows none. The error of a skipped slot goes to standard error, and when every free slot fails the claim's error names each failure. A failed git call reports only its subcommand, failure kind, exit code and host log name; its output, arguments and directory stay in that log on this machine, as the [workspace contract](<../../../ac-cli/src/workspace/Workspace Contract.md#host-output>) describes.
A repository tracking `.worker` is refused before any slot is tried, so that refusal flags no slot.
[Slots.tla](spec/Slots.tla) checks two agents against the [rule table generated from Lean](spec/generated/SlotsRules.tla).
A claim in use is still the slot's claim and finds only its own content, also after its holder stopped, its claim was released by someone else and the slot was claimed again.
Accepting a release without the current token, or letting a claim take a held slot, makes that check fail; the gate runs both as broken variants.

A claim lasts until it is released, and `--hours` is no longer an option.
A record written with deadlines is read with them ignored.

The model assumes that the lock file makes each command exclusive, and that anyone who releases another holder's claim does so after that holder has stopped.
A holder that keeps writing after its claim was released can still disturb the next claim; nothing in a shared filesystem prevents that.

## Builds outside the slots

A copy made outside the slots keeps its own build output, so the number of slots bounds nothing there.
The [build script](../../../ac-cli/build.rs) of `ac-cli` records each build folder it is built in, under `~/.cache/agent-company/builds`: one file for each folder, naming the folder and its checkout.
Before a claim of a checkout that has this build script takes the slot lock, [reclaim](builds.rs#reclaim) reads only those records, so an interrupted cleanup leaves no slot held. A claim of any other repository removes nothing. It removes Cargo's caches (`build`, `deps`, `incremental` and `.fingerprint`) from each folder that is inside its recorded checkout, holds this package's build and was not rebuilt for 24 hours.
A folder outside its checkout, such as a separate `CARGO_TARGET_DIR`, stays: other checkouts may share it, and its record names only the last one that ran the build script.
Sources, uncommitted files and the executables at the top of the folder are outside those caches.
It keeps the claimed repository's main checkout and the slot trees, which release bounds; a folder whose Cargo lock is held; and a checkout that holds a running process's executable or working directory.
Processes are read again for each folder, after its locks are held, from `/proc`, or on macOS from the system's `lsof`. Where they cannot be read, it removes nothing.
On macOS a read that may be partial also removes nothing: `lsof` failing or warning, a name that is not a path, or a list without this process's own executable and working directory. So does a checkout path with a backslash or control character, which `lsof` rewrites.
Other users' processes are not seen on either system without root.
Time since the last rebuild stands for time unused: running an already built program leaves no mark, and the cost of a wrong removal is one rebuild.
Builds of other packages alone, such as `target/xtask`, and builds made before their checkout had the build script are not recorded.

## What is tested

The count, size, step, release and choice rules are translated from their Lean definitions and compared with them over every sample by the domain's single rule comparison.
The [generator](spec/Main.lean) copies the rule text verbatim, so checking that generated files match cannot detect a wrong description.
Process tests cover what the model cannot reach: Git worktrees, ignored files surviving reuse, the scratch folder, a record from the earlier version, a change of repository through a linked slot root that retires a sealed context hook without following links out of the slot, a damaged worktree or record, a failed preparation, simultaneous claims from separate processes, and ended-row stamping: two roots on one board keeping each other's live rows with different names and with the same name, and `state.json` staying small after many claims.

## Storage and bounds

Slots live under `AC_SLOTS`, by default `~/.cache/agent-company/slots`, as `N/tree` and `N/scratch`.
`tree` and `scratch` are the holder's: the holder can write there, so nothing in them is trusted. `ac slot release` never sends anything over the network, and the slot record names no workspace and no key, so an edited file can never retarget a clearing; ended workers' board rows are retracted by the next `ac worker pass` on this machine, which reads its own board and uses its own address and key. An untracked `.worker` folder is not counted as uncommitted work. Release attempts to drop the tree's `.worker` folder under the same lock that frees the slot, and the next claim must finish cleanup before reuse, and a tracked `.worker` is never dropped: `prepare` refuses a claim whose target commit tracks `.worker`, and a `release` leaves a tracked `.worker` alone, so a clean checkout is not made dirty. Reading the slots distinguishes a verified empty inventory from an unavailable one: a missing or unreadable `state.json` is an error, never an empty list, so a different or temporarily unavailable slot root never retracts live workers' rows. Each slot root holds one inventory identity in `state.json`, fixed at the first claim or release and never changed after; a worker's board rows carry the identity with the emitting claim's slot and generation, and a sweep retracts a row only when that stamped claim has ended in the same inventory. `state.json` therefore keeps nothing per worker name: the slots themselves are bounded, and a legacy file gains its identity at the next claim or release. Rows emitted before this rule, or without a stamp, are never retracted by a sweep and stay until their reporter's manual empty observe; that is the safe direction.
`AC_SLOT_COUNT` bounds the slots this process can claim, three by default and at most sixteen.
After a reduction, `ac slot list` still shows older slots so their owners can release them.
A claim, peer offers and the idle offer use only the configured prefix, counting uncreated positions as free.
For that initial mask, `no_choice_iff_no_vacancy` ties a zero count to the absence of a choice.
Preparation can still fail or a competing claim can take the slot after the observation.
The journal supplies idle-offer candidates conditional on a free slot.
`ac workspace look` qualifies each candidate with the local slot count under this CLI's configuration, which can differ from the controller's.
A full inventory withholds local pickup and an unreadable one leaves local availability unknown.
A worktree shares the repository's objects, so a slot costs its checked-out files and whatever ignored build output its work produces.
Release counts regular files in whole MiB after emptying scratch, without following symlinks.
The result gives the initial count in `megabytes` and whether trimming began in `caches_dropped`.
Trimming starts only when that count exceeds `AC_SLOT_MEGABYTES` (8192 by default).
The default holds what one full check leaves, so the next claim starts from built output.
An incomplete first scan warns and gives a lower bound.
At or below the limit, release leaves caches alone even if the slot may be oversized.
The same count can hide one byte or 4 MiB.
Cleaning on the warning alone would discard a fitting build to catch the hidden overage.

Once the count exceeds the limit, an incomplete first scan leads directly to a full clean of ignored files.
If a complete scan establishes the excess, Git starts by cleaning ignored output under the root `target/`.
Only a successful clean and a complete second scan within budget let release skip the full clean.
The full clean first empties sealed context hooks in the tree, which Git cannot delete.
If the full clean fails, the slot is still released, release warns and the slot may remain over budget.
Build output is kept per slot, not shared: two checkouts writing the same output path would replace each other's executables.
The scratch folder is emptied at release and at the next claim.
Submodule contents are neither saved nor reset.
