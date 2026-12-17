The [slot limit](<../Slots Less.md>) protects disk space between claims.
On Linux, preparing the CLI, tests and daemon with ordinary profiles occupied 6,900 MiB by apparent size.
The root `target/` accounted for 4,791 MiB.
Even a separate preparation with debug information and incremental builds disabled reached 3,404 MiB before test execution.
With the default 3,072 MiB limit, every such release asked Git to clear all ignored output, including the independent Lean, web and daemon builds.

## What survives

After the visible count exceeds the limit, the [rule](../../../crates/ac-cli/src/slots/spec/Slots.lean) allows the full clean to be skipped exactly for a known remainder within budget.
Treating an unknown remainder as small broke the proof.
The [filesystem adapter](../../../crates/ac-cli/src/slots/cache.rs) records an unknown remainder if either scan is incomplete or cleaning the ignored paths under the root `target/` fails.
The original measurement remains a lower bound when a path cannot be read.
Neither the proof nor a successful release guarantees that Git could delete a protected file.

An isolated Linux run left a tracked file inside `target/` and the destination of an outside symlink intact.
It retained a nested build when it fit.
The work guard still refused a dirty release before touching output.

## Incomplete scans

With a 2 MiB limit, an unreadable directory hid either one byte or 4 MiB in otherwise identical slots.
At visible counts of 0 and 2 MiB, both releases warned, reported `caches_dropped=false` and ran no Git clean.
The next claimant could read the independent cache file in both cases.
Restoring access at the 2 MiB boundary let the next release measure 2 and 6 MiB respectively.
Cleaning on the warning alone would discard a fitting build to catch the hidden overage.

At 3 MiB visible, both releases went straight to the full clean and warned when Git could not remove the unreadable directory.
With a complete initial scan, a partial failure under `target/` or an unreadable second scan triggered the full clean even when only small files remained.
Restoring access before that full clean let Git finish without a warning.

Comparing the Git calls with `ac slot --help` and `ac slot rules` exposed an error in both descriptions.
They promised a targeted clean first even when the initial scan was incomplete and already showed an excess.
The [generator](../../../crates/ac-cli/src/slots/spec/Main.lean) copies the rule text verbatim, so checking that generated files match cannot detect this mistake.
Both commands now distinguish the direct full clean from the targeted attempt.

## What the next claim sees

I released a slot after preparing one revision and reclaimed it for a change to a Lean rule and generated Rust.
Then I used the original release command and reclaimed the same slot for the same changed revision.
Both runs used the same eight CPUs and offline dependency stores.
The slot reported 6,955 MiB before selective trimming and 6,874 MiB before the original cleanup.
Directory sizes below use apparent size with each hard link counted, including directory entries.

| Observation | Selective, first | Original, second |
| --- | ---: | ---: |
| Tree left for reuse (MiB) | 2,109 | 142 |
| Release and claim (seconds) | 1.34 | 1.79 |
| Lean build (seconds) | 12.91 | 61.95 |
| Daemon test build and executable (seconds) | 3.00 | 25.53 |
| Release, claim and all preparation (seconds) | 191.43 | 244.62 |

The total includes the three timed rows above.
Preparation ran the tool and web setup, Lean build and freshness, CLI and context builds, Clippy, Rust test compilation, daemon web build and daemon compilation in sequence.
The Rust test compilation itself was slower on the first run (64.46 versus 52.07 seconds).
This pair does not establish a full verification speedup.
On the warm checkout, restoring the preceding revision's generated landing rule failed the freshness check.
Restoring the current rule passed.

The [process test](../../../crates/ac-cli/src/slots/command_test.rs) used to observe a small cache and an oversized one in separate scenarios.
It could pass even when one large output removed every independent build.
Reclaiming the mixed slot lost the small file before the change and recovered it afterwards.
Disabling the fallback in generated Rust failed both the freshness check and the oversized remainder assertion.

Claims still clear scratch and private worker metadata.
Changing repositories still retires the old tree, and a held claim still owns its output exclusively.
The hook launcher's separate build budget concerns a different lifetime.
Retaining a build does not exempt a revision from any verification step.
