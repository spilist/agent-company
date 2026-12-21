---
profile: design
---

A macOS worker cannot finish remaining local verification when the test launcher requires Linux Bubblewrap and strace, while removing isolation would let tests touch real home, repository or network, as recorded in [development](../Development.md) and the [verification efficiency design](<../design/Verification Efficiency.md>). The affected consumers are the macOS worker that must report what it ran and the queue that must admit a gate pass with the deferred isolation proof named, never claimed passed. Linux keeps Bubblewrap's read-only `/` and strace audit proving that tests cannot touch the operator home, store, service sockets or reserved ports.

## Existing practice

[`tools/isolated.rs`](../../tools/isolated.rs) already supplies one launcher: Bubblewrap with `--unshare-all`, a read-only `/` bind, a private `/tmp/home`, and strace recording audited for operator paths, service ports and installed clients (`audit`). Its refusal fixtures live beside it in [`tools/isolated/tests.rs`](../../tools/isolated/tests.rs). [`tools/xtask/main.rs`](../../tools/xtask/main.rs) routes the local suites and test commands through `target/isolated`, and [`tools/xtask/verify.rs`](../../tools/xtask/verify.rs) selects local verification. The product already owns its path defaults through `HOME`, `XDG_*` and explicit settings in [`crates/ac-cli/src/workspace/settings.rs`](../../crates/ac-cli/src/workspace/settings.rs), and test fixtures already inject temporary stores, settings and loopback endpoints. The previous macOS scope in `tools/xtask/reuse.rs` ran only format, documentation and web checks and skipped the remaining suites.

Legacy practice separates portable checks from Linux-only proof: the legacy pre-push hook gates the pushed tree while release passes run full checks; ceal's host-supported unit policy runs the portable default tests on Darwin and prints `DEFER Linux CI: <path> — <reason>` for Linux-only files (`scripts/unit-test-host-policy.ts:44-72`, `scripts/run-pre-push-execution-surface.ts:66`), and Linux CI runs the deferred requirements (`.github/workflows/ci.yml:278`). This repository already routes every suite through a launcher, so portable mode belongs there instead of a second runner.

Hosted and macOS fixture paths follow the same split. Disposable links to a utility keep the utility's basename because hosted Ubuntu 26.04 uutils rejects a mismatched invoked name (#968's repair); active fixtures use `/usr/bin/true` and `/usr/bin/false` because macOS lacks `/bin/true` and `/bin/false`; and fixture aliases that only need a successful command use a small executable stub instead of linking a utility.

Hosted and local Playwright invocations both pass `--output=../target/web-test-results/playwright`. The launcher bind-mounts only `target/web-test-results` writable, so Playwright's startup cleanup must remove a child inside that bind rather than the bind mount point from its read-only parent; the xtask self-test asserts the nested output in both modes.

## Comparison

| Option | Capability and tradeoffs | Evidence |
|---|---|---|
| **A. Portable injected launcher with the Linux sandbox as defense in depth (chosen)** | Reuses `tools/isolated.rs` and the `suite`/`test_command`/`verify_local` wiring. Linux keeps Bubblewrap + strace and every refusal fixture. On non-Linux (and the explicit `--portable` diagnostic on Linux) the launcher creates a private root, injects `HOME`, XDG config/data/state/cache/runtime and `TMPDIR`, clears operator env and endpoints, shadows installed clients on a guard `PATH`, exposes `node` and the real Playwright browser root, requires and compares a content-sensitive checkout snapshot, and removes the private root. `verify_local` runs on macOS, prints the canonical scope from `tools/verification_scope.txt` only after all phases pass, and names the deferred isolation proof. Remote CI installs the prerequisites, runs the Linux sandbox refusal fixtures, and runs the hosted suites through the same launcher before merging. | `tools/isolated.rs`, `tools/xtask/main.rs`, `tools/xtask/verify.rs`, `tools/isolated/portable.rs`, `crates/ac-cli/src/workspace/settings.rs`, ceal split above. Cost: private-root fixtures and a CI prerequisite step. Native macOS execution remains main's observation on the macOS worker host. |
| **B. Product-config injection only; drop the OS sandbox everywhere and detect violations only in hosted CI** | Fewer platform branches and no Bubblewrap/strace prerequisite, but Linux loses the local refusal proof and a test or tool reaching real home/store/network is no longer stopped or recorded locally; this violates the counterexample and leaves no local detector. | `tools/isolated/tests.rs` refusal fixtures and the hosted runner's disposable environment show why the proof cannot be inferred there for local runs. Rejected. |
| **C. Keep Linux-only full verify and the reduced macOS format/docs/web scope** | Smallest (no new code), but skips Rust tests, Playwright, Lean/TLC, hooks, Clippy, generated freshness and native observers on macOS instead of deferring only isolation proof; the macOS worker cannot show its remaining checks. | `tools/xtask/reuse.rs` previous scope; `docs/Development.md`; the macOS worker report `67c9e246` (recorded before `#946` merged) and main's `reply-100bd00a…`. Rejected. |

## Smaller alternative

Deleting the non-Linux launcher refusal and running commands with the inherited environment is smaller, but exposes operator `HOME`, settings, sockets and service ports to macOS tests and does not satisfy the product-configuration injection contract. Extending the existing launcher with a private injected root is the smallest change that keeps Linux's refusal proof and gives macOS a real remaining-check run.

## Rule placement

| Rule | Lives in | Why a model cannot hold it | Remaining test |
|---|---|---|---|
| Non-Linux selects the portable injected launcher; Linux keeps Bubblewrap/strace; `--portable` is an explicit diagnostic | Handwritten | OS namespaces, tools, filesystem paths and child environment in `tools/isolated/portable.rs`, `tools/isolated.rs` and `tools/xtask/main.rs` are external observations outside Lean/TLA+ | Portable fixtures (private HOME/XDG, cleared operator env, guard PATH, browser root, checkout-change refusal, failure cleanup) and retained Linux refusal fixtures |
| macOS scope names the deferred isolation proof and never claims it passed | Handwritten | The text in `tools/xtask/reuse.rs::scope` and `tools/verification_scope.txt`, printed by `verify_local`, is evidence attached to an external run; queue admission keeps the existing `serial_entry`/gate path | `scope_for("macos")` assertion and `serial_queue` fixture reading the same canonical scope file; putting a "passed" claim on deferred isolation fails |
| Browser-aware verification reuse observes usable Playwright CLI and installed headless shell on both platforms | Handwritten | Browser installation contents and modes in `tools/xtask/reuse.rs` are filesystem observations outside the Boolean reuse theorem, and the browser root is platform-specific | `playwright_version` missing/failing/usable fixtures, browser-key replacement/removal fixtures and platform root selection |

No Lean theorem or TLA+ property is changed; `verify_reuse_iff` -> `generated::verify_reuse` remains the reuse decision. No hand test is deleted.

## Recommendation

Choose A. It is the smallest reuse of the existing launcher and verification wiring that keeps Linux's refusal proof while letting macOS run everything that does not require Linux namespaces, names the one deferred proof, and enters the existing queue through the existing scoped gate. The assumption most likely to change it is native macOS availability of the remaining checks (Java/Lean/Playwright/observers); a missing or failed phase exits before the passing scope line, so it cannot be reported passed. The workspace's review and report records remain the authority for the delivered commit.

## Acceptance

- A portable child sees private `HOME`, XDG paths and `TMPDIR`; operator env and endpoints are absent; installed `ac`/`overlord`/`tmux` are shadowed while `node` and the Playwright browser root resolve; private state is removed after exit; removing any injection fails the portable fixture.
- A portable command that changes the checkout (including a same-status rewrite of an already-dirty tracked file) or starts without a Git baseline fails the checkout guard; Linux still refuses operator files, clients, sockets and reserved ports through Bubblewrap/strace and its retained fixtures. The boot identifier and performance journal-open fixture have portable macOS paths instead of unconditional Linux `/proc` reads.
- A macOS scope names the deferred isolation proof exactly and never says it passed; a failed remaining check exits before any passing scope line; the same canonical text enters the real queue admission fixture.
- Hosted Linux CI executes the sandbox refusal fixtures and routes hosted suites and Playwright through the linux launcher with prerequisites installed; full local verification runs to completion on Linux; native macOS execution is named as the open observation for main.
