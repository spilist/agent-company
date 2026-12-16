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
The default Overlord layout remains unchanged.
The workspace layout and Overlord stylesheet import the same [theme](web/src/theme.css) for the list and quota icons.

## Daily exchange

Reviewed upstream `b2e8dea0c40836a9b906d8920f774793a762879d` on 2026-12-16: took changes through this commit and offered the provider and URL fixes as PRs 37 and 38.
The daily published mutation observation checks the public main ref and the vendor
files changed, apart from these notes, since this line last changed. Main compares
both directions and checks open upstream pull requests, then advances the commit or,
when local changes stay here, rewrites the date and short reason after the commit.
Keep the marker on a line of its own.
Record what was taken, already present, deliberately left out and offered back.
No automatic pull, push or installation follows a ref change.

The recent links rail, diff selection, mobile file navigation, Go quota and Claude
idle support were already present. This pass takes the daemon resource changes,
conditional session reads, file streaming, link and preview fixes, short chart gap
interpolation, live screen and preedit repairs and keyboard spacing. Keep the theme,
board embedding, access checks and input adapters. Upstream's size-optimized release
profile is left out until main compares its install build time with the current one.
The provider compatibility fix is offered separately in
[Overlord PR 37](https://github.com/corca-ai/overlord/pull/37).
Upstream's ASCII-only host for bare links cut `https://café.example/guide` to
`https://caf`; the local fix in `web/src/url-host.ts` and `src/file_state/url_host.rs`
keeps international hosts whole and leaves an ambiguous one unlinked. It is offered
separately in [Overlord PR 38](https://github.com/corca-ai/overlord/pull/38).

The local push watcher keeps a fixed 12-second idle poll and 4-second active poll.
Upstream's idle backoff can span a silent task and miss its completion transition;
keep this difference until upstream provides an equivalent observation guarantee.
See the [silent completion diagnosis](<../../docs/design/reviews/Overlord Silent Completion.md>).
