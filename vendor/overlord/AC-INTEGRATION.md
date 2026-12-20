# Overlord in Agent Company

This tree was imported with Git subtree from `corca-ai/overlord` at
`d8f061b7c9eaa2a7b6661e9861706ee28953f0e4`; the merge retains upstream history
and the upstream MIT license is in `LICENSE`. The ac shell imports the pane tree
and virtual keyboard directly. The pane tree's `readonly` input disables its
mutation gestures and shows an answered host without panes as "no panes" instead of a New session button, while keeping live status and selection; the direction type
was split from its controller to remove a type-only import cycle in ac's checker.
The ac-specific layout, API adapter and text editor adapter live outside this
tree. Future updates should compare against this base and carry these changes
forward deliberately; a generally useful fix can be offered upstream separately.

The ANSI row reader in `src/file_state/input_box/row.rs` is shared with the ac delivery diagnostic.
The input-box refusal reason in `src/daemon/input/refusal.rs` is shared with the ac delivery controller, which names that cause from it.
Overlord alone decides whether input is clear.
This repository carries the deployed `install-vkb` changes through `93c6f7664e7409620413755fdba4f762fbb90362`, native Muse and OpenCode observers, Muse quota collection and separate Go accounts.
From the repository root, `cargo xtask install-overlord "$PWD/target/staged"` builds and installs the daemon without fetching another repository or changing the user service.
See the [deployment and qualification record](<../../docs/design/reviews/Native Worker Observations.md>).
The [worker contract](<../../crates/ac-cli/src/workspace/worker/Worker Contract.md#automatic-rotation>) describes the runtime dependency.

For local text fields, the optional `onpreview` callback projects a pending
character through a copy of the Hangul state and `clearActiveChars` cancels
pending contacts before a local edit or Write.
The terminal still receives text only through the original commit callbacks.

With `OVERLORD_BOARD` set, `/embed/t/<host>/<pane>` serves the dashboard as one terminal that only the board's origin may frame (`frame-ancestors`), with no list, board link, swipe or history of its own; it tells its parent which pane it shows and when its back is pressed (`web/src/embed.ts`), and every other page keeps `X-Frame-Options: DENY`.
Without a board that path answers 404.

The workspace enables the optional `showOtherLimits` on `QuotaBar` to keep a limiting named quota visible without hovering.
Overlord leaves this quota option off by default.
The workspace layout and Overlord stylesheet import the same [theme](web/src/theme.css) for the list and quota icons.

## Daily exchange

Reviewed upstream `d126b98c4eeaf99c0420e7ff3cff52b926a2fcf5` on 2026-12-18 for home filesystem availability, load history during outages, three merged fixes and the local Go meter adapter.
The daily published mutation observation checks the public main ref and the vendor
files changed, apart from these notes, since this line last changed. Main compares
both directions and checks open upstream pull requests, then advances the commit or,
when local changes stay here, rewrites the date and short reason after the commit.
Keep the marker on a line of its own.
Record what was taken, already present, deliberately left out and offered back.
No automatic pull, push or installation follows a ref change.

The five commits since `b2e8dea0` add the home space gauge and merge three fixes
already carried here. The earlier import includes conditional session reads, file
streaming, link and preview repairs, short chart gap interpolation, live screen and
preedit repairs and keyboard spacing.

- From `c163207a` and `5e189ce`, each existing `/api/metrics?since=…` read includes
  the current total and user-available bytes on the daemon user's home filesystem.
  The working directory may be on another filesystem. The daemon reads this once
  per request, outside the sample lock, and keeps it out of the history journal.
- The dashboard and its Design Atlas share [MachineStats](web/src/MachineStats.svelte).
  **Home free** shows the available amount next to MEM. The fill includes reserved
  blocks and uses the local quota colors for the remaining fraction. Zero is
  `0 B`. Missing, invalid, offline and failed readings show a dash. A paused list
  or lost connection invalidates the disk value of an outstanding read. Valid
  CPU, GPU and memory samples still advance the history cursor. Session recovery
  alone cannot bring back the number. The next valid metrics read can update it
  even without new samples. The read-only ac sidebar keeps its own host status, and
  embedded terminals skip metrics polling.
- [PR 37](https://github.com/corca-ai/overlord/pull/37) filters unfamiliar quota
  providers before combining accounts. Keep the local theme and account badges.
  [PR 38](https://github.com/corca-ai/overlord/pull/38) matches the Rust and
  browser handling of international bare links and their shared examples.
  [PR 39](https://github.com/corca-ai/overlord/pull/39) matches the fixed
  12-second idle and 4-second active checks for [silent completions](<../../docs/design/reviews/Overlord Silent Completion.md>).
  All three merged upstream. Keep the targeted push delivery and the regression
  cases for an account ID collision and a silent task following prolonged idle.
- Local changes retain peer and board access checks, terminal renderer and font
  preloading, the accessible waiting message and safe-area spacing. Preview URL
  parsing and key generation live in [the HTTP helpers](src/daemon/http_util.rs).
  API dispatch and the OpenCode observer are split to meet the vendor's limits.

The extra protection against stale readings is local. Upstream's size-optimized
release profile still awaits an install build-time comparison. This review covers
source and isolated fixtures. Deployment and live observation remain separate.


Local OpenCode delivery adds a `delivery` string to `/api/sessions` (`prompt` when the private server is discovered, `none` when a readable process is not standalone, `unknown` when discovery fails or is incomplete, plus `typed` for typed-input CLIs) and a `delivery` list to `/api/capabilities`. For an idle OpenCode session whose standalone TUI child is found on Linux, `/api/keys` with `delivery: true` reads the child's loopback port and `OPENCODE_PASSWORD` from `/proc` and POSTs an idempotent queued prompt to `/api/session/{id}/prompt` without typing; other CLIs keep the guarded tmux path. The OpenCode observer also reads the latest delivered user message as `latest_request`. The daemon unit tests exercise the fake HTTP status split and idempotency; a real OpenCode observation remains deployment evidence.
