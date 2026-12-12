The [language decision](../../Decisions.md#implementation-language) needs a gate that refuses an unrelated program even if its filename resembles a framework entry point.
The same applies to commands in configuration.

## Two missed inputs

At `0a120e46`, `ac docs sources` exited 0 and printed “Non-Rust paths: 171 at base, 160 now” with both a standalone `web/src/tools/+page.ts` printing the argument vector and an indented shell `ExecStart` in a new service file.
The executable was the checkout build, with temporary HOME and PATH limited to system directories.
The cheapest falsifier was to rename the file to `orphan.ts` and remove the leading spaces from the directive.
The same command then named both paths and measured 162.
That confirmed a verifier defect in classification.
The scanner saw both files and assigned zero findings, so exact equality between the list and the measurements still held.
The missing invariant was that an entry must match the host’s actual selection rules before it can qualify.

| Surface at the reviewed revision | Detection gap | Change |
|---|---|---|
| `docs/sources.rs:199` in ac-cli | A route suffix alone seeded reachability anywhere in the source tree. | Require the configured route tree and recognize module references rather than arbitrary quoted paths. |
| `docs/sources.rs:169` in ac-cli | The prefix comparison ignored systemd whitespace handling. | Trim leading whitespace before inspecting service and timer commands. |
| `docs/command_test.rs:268` in ac-cli | Missing scope in the planted files, which used ordinary filenames and no unit directive. | Assert a path diagnostic for each of the two inputs through the CLI. |

With the repair, planting each file separately yielded exit 1 and its own path, as did an unrelated Python file.
Removing the plants returned exit 0 and 160 paths.
The same directory test covers layouts and pages.
The import scan is lexical and computed imports still need review.
The inventory compares counts only after classification, so the Lean count predicate cannot detect a missed source.
An existing Make recipe remains a whole-path measurement pending the build decision.
Outside the repository, the operating scripts belong to the separate landing migration.

## Rule placement and review

| Rule | Lives in | Boundary and evidence |
|---|---|---|
| Admission and count growth | [Lean](../../../crates/ac-cli/src/docs/spec/Contract.lean) | Git supplies history, modes and bytes. Rust extracts route paths, import edges and command forms from host syntax. The command test covers these format assumptions. |
| Hook eligibility | [Lean](../../../crates/ac-cli/src/conversations/spec/Contract.lean) | Rust measures markers, manifests and version output. The nested checkout test exercises both configured commands, tampering and fresh and stale capture. |
| Mutation failure and publication | [Lean](../../../crates/ac-cli/src/docs/spec/Contract.lean) | Rust runs Cargo, restores bytes and publishes files. The [publication checks](<Mutation Publication.md>) cover the process boundary. |

Two independent read-only reviews of `0a120e46` blocked shipment.
The source review identified both classifier defects.
The operations review identified the remaining handwritten failure decision and missing fresh hook and in-slot restoration evidence.
The repairs use the existing formal translator and CLI tests.
An isolated loopback probe used real slot claims, the Rust runner and workspace with stand-ins for case enumeration and Cargo.
It checked mutation in the claimed tree and restoration before release across survivor, successful, early failure, manual, build failure, apply failure and release failure runs.
The two runners produced identical modified bytes for all 533 mutations of the same generated sources after the failure predicate moved to Lean.
This compares mutations, without claiming 533 test executions or deployment to an installed service.
