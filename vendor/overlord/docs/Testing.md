Verification combines fast Rust and TypeScript unit tests, an inert Design Atlas component gallery for visual checks, local git hooks, and a parallel GitHub Actions pipeline.

## Rust tests

- Run `cargo test --workspace` for all Rust unit tests (covering agent log parsing, viewport geometry, push crypto, daemon routes, quotas, file guards, and `overlord-core` extension contracts).
- Tests of the per-OS readers live in the module they test ([`src/procs/linux.rs`](../src/procs/linux.rs), [`src/metrics/macos.rs`](../src/metrics/macos.rs), and their siblings), so they compile only on that OS and inspect the test process itself.
- Unit tests do not require a live `tmux` server or network access; `unwrap` and `expect` are permitted inside test modules via [`clippy.toml`](../clippy.toml).

## Frontend tests

- Run `pnpm test` (`tsx --test tests/*.test.ts`) or `pnpm run test:coverage` for all frontend unit tests covering terminal input/swipe gestures, virtual keyboard/Hangul composition, pane trees, protocol parsing, extension capabilities, and file drawer logic.
- Tests target pure modules and lightweight DOM harnesses rather than full browser E2E, keeping runs under ~10 seconds.

## Visual verification (Design Atlas)

- Open `/design` on a running daemon or `http://127.0.0.1:5173/design.html` under `pnpm run dev` to inspect production Svelte components rendered with privacy-safe fixtures from [`web/src/design-fixtures.ts`](../web/src/design-fixtures.ts).
- The atlas follows the device's light/dark setting; the topbar toggle (or `?theme=light|dark|system`) switches it, and the `light-dark` area renders the same specimens in a light and a dark frame at once through scoped `data-theme` containers.
- Pass `?only=<panel>` (e.g. `dashboard`, `keyboard-arc`, `markdown-preview`, `settings`) to isolate a panel and `&capture=1` for clean screenshot framing.

## Git hooks and checks

- Enable local hooks once per clone with `git config core.hooksPath .githooks`.
- [`.githooks/pre-commit`](../.githooks/pre-commit) runs incremental lint, type-check, format, OKLCH, `cargo clippy`, `cargo deny`, `shellcheck`, and `gitleaks` checks on staged files (see [Coding standard.md](<Coding standard.md>)).
- [`.githooks/pre-push`](../.githooks/pre-push) runs `cargo test`, `pnpm test`, `knip`, and `cargo machete`.
- In Agent Company, `cargo xtask worker-observers` and the hosted Verify workflow at the repository root build and test this tree.
