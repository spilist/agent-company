Review of [the design](<../Review Before Return.md>) at commit `c20b854fac3fe7a7def99abb022c612fd37f46a5`. Fresh-Eye Satisfaction: parent-delegated.

Native reviewer starts failed with `invalid_request_error` before reading, so main directed non-interactive runs on other providers. Claude (`claude -p --model sonnet`, read-only tools) returned defer: the one-lens rule contradicts the member skill and `wiki/reviews.rs`, dropped guidance had no replacement, and the new adapter keys are read by no code. OpenCode (`opencode run --model opencode-go/deepseek-v4.1-flash`) returned block: `open-gateway-pi` is no worker name, the "already selects affected checks" claim is wrong for full verify, and deliverables (h), (j) and (l) are not executed by this slice.

Dispositions. Act Before Ship: provider list now names the worker names, two lenses are required again, the stimulus and Fresh-Eye lines are restored, and the verification claim is corrected. Valid but Defer: the first deletion batch, Playwright claim map, reuse key and macOS receipt fixes, the arrival gate and the `reviews.rs` one-lens change; the design assigns them to later slices and this slice claims none of them. Over-Worry: provider keys read by no code, since the adapter states them as requirements and no runner is claimed.

## Verification evidence and review rounds

Playwright reported version 1.65.2 with an empty browser directory while launch failed with “Executable doesn't exist”. The isolated launcher mounts the cache separately from the CLI. Both lookups in [verify.rs](../../../tools/xtask/verify.rs) trusted the CLI version in [reuse.rs](../../../tools/xtask/reuse.rs), and the writer sampled only after execution. A passing run could therefore certify a different installation. The marker now requires the same observed shell payload before and after execution. This checks the endpoints and cannot detect a transient replacement restored between samples. The same scope string describes fresh and reused macOS checks because documentation verification runs structural checks without Doctor.

The [reuse theorem](../../../crates/ac-cli/src/docs/spec/Contract.lean) covers the dirty and forced boolean examples through generated Rust. Both old examples called the predicate directly, bypassing status and environment reads. Remove those two assertions. Keep marker parsing and tree and environment comparisons, and exercise replacement and removal against the browser key with the CLI unchanged. These filesystem observations lie outside the theorem.

The member procedure bounds result reviews while retaining exact commit evidence. Four rounds at 25 minutes each would become two, saving about 50 minutes. Ten rounds over six hours would save about 4 hours 48 minutes at equal cost per round. These estimates exclude any additional blocker repair or independent review. Deferring minor changes keeps the reviewed commit intact. A final blocker repair can leave the new head without internal coverage, which must remain visible.

A temporary Git fixture called the marker writer and both the clean-tree and reuse adapters with fixed tool versions, a synthetic browser manifest and a disposable shell file. Clean and restored inputs reused the marker. A dirty file, deleted shell and forced execution each prevented reuse. The permanent case selects a headless revision distinct from the regular Chromium revision.

## Package observation on macOS

The platform guard excluded the package version along with the installed browser. The existing deletion case called the browser hasher directly, so it missed the guard. Both reuse lookups and the marker writer share the fingerprint. Each needs a working package CLI even when the browser is outside the local scope.

A temporary fixture on Linux selected the macOS branch of the marker writer and reader with a fixed clean tree. Before the repair, reuse succeeded both before and after removing the executable. After the repair only the first lookup succeeded. This exercise did not run native macOS checks. The permanent verification lane cases remove the CLI and shell independently and exercise a failing CLI. The version probe cannot detect arbitrary changes to package contents under an unchanged version.

### Hosted scope self-test

The plan job in [run 50537951309](https://github.com/spilist/agent-company/actions/runs/50537951309) stopped with “Requested utility `playwright` does not match executable name”. The [CI self-test](../../../tools/xtask/ci.rs) runs the same [lane cases](../../../tools/xtask/verify.rs) as local verification. The [package fixture](../../../tools/xtask/reuse.rs) invoked a temporary link to `/bin/echo` under a different name. GNU echo accepted that name locally. Ubuntu 26.04 uutils checks the name before printing a version, so the failure prevented scope selection and the aggregate rejected the run.

Keep the disposable link's basename equal to the utility name. Running the CI self-test binary with uutils 0.10.0 in an isolated filesystem reproduced exit 1 with the original link and exit 0 with the matching name. The same test still removes and reinstalls the link independently of the browser. No other xtask fixture links to echo. The production probe continues to invoke Playwright by its installed name. Hosted verification remains a separate observation.
