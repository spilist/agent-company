The [source inventory](../../Development.md#implementation-language) must reject a new literal shell command even when a Rust build helper launches the process.

## Observation and cause

At `90e13db0`, a probe of `rust_calls` counted a direct shell constructor once and a Git command zero times.
It counted zero for each shell call through `command`, `suite` and `run`.
These were synthetic inputs from review.
No live shell execution was required.

The [runner](../../../tools/xtask/main.rs) passes the program name to a common constructor.
The call site names the shell while the constructor receives a variable.
At that revision, `crates/ac-cli/src/docs/sources.rs:72–87` skipped inputs without a literal constructor or command flag, then checked only a literal constructor and an adjacent argument pair.
Even adding the flag in a separate argument call left the count at zero.
The inventory rule compares the counts it receives and cannot reject an invocation the scanner missed.

## Detection and repair

| Surface | Missed case | Smallest check |
| --- | --- | --- |
| [Rust scanner](../../../crates/ac-cli/src/docs/sources.rs), lines 72–89 | Helpers separate program selection from construction | Count literal shell names at the three helper boundaries before the fast return |
| [Process fixture](../../../crates/ac-cli/src/docs/command_test.rs), lines 294–322 | Only a direct constructor exercised the gate | Require three findings on the temporary runner file and success after replacing them with Git |

The process fixture exercises the final command and checks the reported path, count and exit status.
The [CI rule table](<../CI Speed.md#rule-placement>) assigns workflow and installer recognition to the same boundary.
Direct Rust constructors retain their checks, and the workflow parser checks direct Cargo invocations and shell overrides separately.
A computed program name still needs human review.
The review finding concerned recognition of literal shell names, so the focused process test and integrated gate cover the repair.
