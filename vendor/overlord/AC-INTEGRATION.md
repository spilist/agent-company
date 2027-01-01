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
This tree uses pnpm here, as part of the workspace at the repository root: upstream's `package-lock.json`, npm commands and GitHub workflows are left out.
When an upstream update changes `package-lock.json`, copy its `package.json` change, run `pnpm install --lockfile-only` at the root and compare the versions it resolves with upstream's lock.
From the repository root, `cargo xtask install-overlord "$PWD/target/staged"` builds and installs the daemon without fetching another repository or changing the user service.
See the [deployment and qualification record](<../../docs/design/reviews/Native Worker Observations.md>).
The [worker contract](<../../crates/ac-worker/src/worker/Worker Contract.md#automatic-rotation>) describes the runtime dependency.

For local text fields, the optional `onpreview` callback projects a pending
character through a copy of the Hangul state and `clearActiveChars` cancels
pending contacts before a local edit or Write.
The terminal still receives text only through the original commit callbacks.
A letter held beside the arrow pad (ㅎ, `g`) is typed on release unless an arrow was picked; upstream drops it after 200 ms, also when only the page stalled.

With `OVERLORD_BOARD` set, `/embed/t/<host>/<pane>` serves the dashboard as one terminal that only the board's origin may frame (`frame-ancestors`), with no list, board link or history of its own; a sideways swipe moves to the next pane in Overlord's order, and it tells its parent which pane it shows and when its back is pressed (`web/src/embed.ts`), and every other page keeps `X-Frame-Options: DENY`.
Without a board that path answers 404.
On a phone a Hide keyboard button fills the empty strip under the terminal's virtual keyboard; upstream only hides it with a downward swipe.
The paste key reads the clipboard on touchend or click with this frame focused, and sends the text as one paste; upstream reads on pointerup, which a framed terminal and Safari refuse, and types each line break as Enter.
iOS refuses that read inside a frame. The paste box then opens without the system keyboard, which would cover it, and takes the paste by a long press; upstream's box raises the keyboard and has a second Paste button.
On a phone the same strip holds a second paste key, because the one in the number row shows only after a slide.
The terminal module exports a promise for its renderer; upstream awaits it at the top of the module, and Safari can hand such a module to a second importer before its classes exist.
The `module` setting in `tsconfig.json` refuses a top-level await for that reason.

The workspace enables the optional `showOtherLimits` on `QuotaBar` to keep a limiting named quota visible without hovering.
Overlord leaves this quota option off by default.
The workspace layout and Overlord stylesheet import the same [theme](web/src/theme.css) for the list and quota icons.

The Markdown reader takes a `typed` flag for conversation messages; without it file previews read as upstream.
It keeps line ends, leading spaces, underscores, dollar signs, dates and globs as written, and hands back the source of a link nobody can open.
List items carry the marker as typed, and the workspace draws it, so an amount such as `- 250 tokens` keeps its sign; a quote that starts with a number stays text because its `>` is not drawn.
The workspace builds elements from that tree in `web/src/messageText.ts`.
Keep the flag's cases with the message test in `web/tests/decision-rich.spec.ts` when the parser is updated.
The design page's sample agents live in `web/src/design-agents.ts`, so the workspace specimen can use them without naming an agent.

Returning to the page forgets unconfirmed session poll failures from before it slept, so short looks at a phone do not add up to "not answering" with the terminal input disabled. A confirmed outage stays until a poll succeeds.
A failed key send is reported as reconnecting only once its immediate retry has also failed.
The tailnet is asked about a host only once its outage is confirmed, the one time its answer is shown.
Upstream does none of these.

## Daily exchange

Reviewed upstream `8757330721ab9765b2780d47fd4cb7d8015c7fda` on 2026-12-31. Defer the headless notice pending an ac display contract.
The daily published mutation observation checks the public main ref and the vendor
files changed, apart from these notes, since this line last changed. Main compares
both directions and checks open upstream pull requests, then advances the commit or,
when local changes stay here, rewrites the date and short reason after the commit.
Keep the marker on a line of its own.
Record what was taken, already present, deliberately left out and offered back.
No automatic pull, push or installation follows a ref change.
After an import, run the package, terminal authorization and phone keyboard checks, and keep the prior revision for rollback.

### Changes since f1a13289

The upstream review covers the eight commits after `f1a13289` through `87573307`; the earlier note was checked at `717b20d` and rechecked on current main and upstream. Nothing from upstream was imported in this task.

| Upstream | Result |
| --- | --- |
| 717b20d | Defer. It adds a headless notice from the agent's own files (`Session.headless` and `test_session`/required keys); ac's shell embeds PaneTree and VirtualKeyboard, and a blank pane alone cannot establish where an agent sends output. Its `daemon/tests.rs` field addition is independent of pane identity but will need a merge-time test field update. |
| d6d6ce6, 7d329b7 | Left out: file toolbar, project/file API and tablet file reading changes; ac does not use these file drawer flows. |
| 6a05587, 6e2fcd6 | Left out: keyboard/VoiceComposer/typist component refactor and modifier letter display; overlaps local VirtualKeyboard, voice/typist and excluded input work. |
| f541310 | Left out: tiny_http dependency bump for security advisories; a dependency update is separate from this identity change. |
| 8038921 | Left out: quota detail slide animation. |
| 87573307 | Left out: upstream agent team messages, projects and list refactor; ac delivery and the board own that work. |

Open upstream pull requests 16, 24, 33 and 40 cover input refusal, dialog state, retry timing and free space. PR 16 changes `daemon/input.rs`, `daemon/tests.rs`, `file_state/input_box.rs` and `file_state/mod.rs`; PR 24 changes `tmux.rs`, `daemon/scan.rs` and dialog tracking, so later imports need ordinary merge-time comparison of those shared files; neither changes this seen-mark boundary. Compare the daemon tests in 16 and tmux parsing in 24 before changing pane identity: 16 adds `input_refusal`/`check_idle` and tests without changing seen state; 24 changes `capture_plain` visibility and dialog detection, not pane identity. The compact summary, missed drag, working directory, early refresh and service path fixes come from upstream. The macOS socket fixture is a separate contribution candidate. Keep the Linux service path checks local until a refused installation demonstrably preserves the service. No upstream change is imported or offered in this review.

Local pane-identity seen marks: this task takes PR #1439 commit `a69c929a969524419d6c9a4cb032a26ff1cb8cbb` (single parent `a56f04e51`) on current main, which adds server pid and pane pid to every `stop_fingerprint`, together with the empty-list guard first added in `5ad7525`/`a56f04e51` and reverted in `873f81168`. The earlier guard was reverted because a new tmux server reuses pane numbers and bell counts; with the server/pane identity prefix restored, a brief empty list now keeps reads while a restarted server or recreated pane with the same `%0` and bell still shows unseen. No other PR #1439 or `5ad7525` input/keyboard change is imported. Retention is bounded: a non-empty scan keeps only current stopped pane ids, and an empty scan keeps the existing map unchanged without adding entries, so retained entries stay bounded by the last observed stopped pane set. Limits: OS pid reuse, missing `#{pid}` setting `server_pid=0`, partial/non-empty list loss or transient `stop_fingerprint=None` still clears that pane's mark, and old `seen.json` entries without the identity prefix show unseen once after upgrade. `ensure_bell_hook`'s static `HOOKED_PID` also skips reinstalling the hook if a restarted server reuses the old pid.

A terminal read applies to the version the user saw. For shell and running panes
the bell counter belongs to the tmux window, so its identity includes the stable
window ID. A late bell on an unchanged stopped answer keeps the same identity.
An unread session carries an opaque `seen_version` derived from the pane and the
same fingerprint used for stored reads. Live frames carry the version observed
before capture. A polling client binds the request to its starting version.
Only a displayed frame in the selected foreground pane can acknowledge a match.
An unchanged snapshot after a swipe also counts once the preview is selected.
Plain text and polling have no resizable viewport to wait for. Browsing tmux
history gives that frame no read version. After Follow, the live frame must
be displayed even if a viewport resize delays the redraw. A parked
pane drops its old swipe offset before it can be selected again.

`POST /api/seen` requires both pane and version. A stale version gets 409 once
the replacement is observed. A cached match can only mark that older version.
During a mixed rollout, old clients must reload and older peers must upgrade
before new reads can be recorded. Existing shell and running marks without a
window ID may show unread once. Two title-only stops without distinct task,
response or log data still share the same stopped-answer identity.

### Changes since 9dcf8e6

The review covers 13 commits. It was read from upstream's history without building or running it, and nothing was imported with it.

| Upstream | Result |
| --- | --- |
| 602e186 | Worth taking, not yet taken: a Claude Code session that restarted in place or went to a background process keeps its state and session. It changes which session a pane reports, so the delivery tests run with it. |
| 23957b9 | Worth taking, not yet taken: the previewed page that cannot read other files and the changes view that does not lock git's index. Left out the push held for the quiet time, which sits on a push split we do not have, whole-file saves and voice. |
| 5ad7525 | Take the doubled `#` in a new pane's directory and the earlier look after a key. Leave out committing every held letter on Enter, Space or Backspace. This also commits a letter touched after Enter went down, so it can change the command being submitted. Leave out 512-byte raw input chunks. If a later chunk fails and the error reply is lost, a retry with the same ID reports success and a queued Enter can submit incomplete text. Leave out seen marks when no pane is listed because a new tmux server that reuses the same pane number and bell count would hide a new bell; later restored together with server/pane identity under Changes since f1a13289. Also leave out the screen sent as changed lines, typing kept across a lost connection, the separate WASM file, window moves, dialogs, quotas, voice and extensions. The turn cut short by the end of its process and the Stop hook wait change what delivery reads as idle, and are left until that is decided. |
| 2374be7 | Take the compact summary that does not set a resting agent to work. Left out the 503 while tmux does not answer, request-body threads, the doorbell, bells, link ends, diffs, window restore, extensions and quota ages. |
| db4f0ce | Left out. The rolled-key order needs the keyboard changes of 5ad7525 and collides with the local preview and modifier code; the rest is voice, drafts, the file panel, settings and Markdown. |
| 623c6ca | Escape service paths by hand and validate the replacement plist before loading it. Reject line breaks in paths and access settings before installation so shell substitution cannot change the configured directory. Left out ignoring a failed `install-quota-statusline`. |
| 8b712cb | Left out: a test we do not carry. |
| 0eff74c | Our merged pull request 47. Already present. |
| 053841d | Take no letter when a held key was drawn aside to no arrow. |
| bda2f6d, 8d1b037, e7ebc65, f1a1328 | Left out. Pane names and projects, an agent inbox, reverse links, the `collab` manual and the machine load list are upstream's own way to lead agents; ac delivery does that here. They change no existing field or route for those who leave them out. |

Nothing from this review is offered back upstream. Pull requests 16, 24, 33 and 40 are still open.

### Changes since 6e572b3

The review covers 1 commit.

| Upstream | Result |
| --- | --- |
| 9dcf8e6 | Take a paste of up to 1 MB, the four missing control keys, the notice that stays while refused input has stopped typing, changed files listed by their own names, and a listed file's diff looked up from the repository root. Left out unsaved drafts and the line-ending and encoding rules of the file editor: a large change that nobody asked for here. |

Upstream merged [PR 47](https://github.com/corca-ai/overlord/pull/47), the held-letter correction. Pull requests 16, 24, 33 and 40 are still open.

### Changes since 6a6b33e

The review covers 4 commits.

| Upstream | Result |
| --- | --- |
| 6e20b20 | Take the phone terminal pace: a coarse-pointer terminal asks for a screen at most every 150 ms, keeps 50 ms for one second after input, and desktop stays at 50 ms. Left out the live session feed, dashboard session stream, touch metrics interval and off-screen ring pause: the ac board draws its own list and stats, and the embedded terminal uses none of those screens. |
| 3e2f14e | Left out the lasting tmux control client for pane listing (`src/tmux/link.rs`) and the feed state schedule, file watchers and tracker changes, the Codex app server, the state accuracy script and other state-display work. The worker's isolated fixture measured 0.40 s of server plus child CPU per minute (24 tmux spawns), and main measured 0.67 s per minute on the live terminal server; removing all of it saves about 1% of one core, not 413 lines to maintain, so main takes the remaining server cost. ac runs no Codex app server, and the removed dashboard has no state screens. |
| b560714 | Left out with the same client: typing and reading through one tmux client (`display-message`, `capture-pane`, `send-keys`, `paste-buffer`) was not brought in after the link above was left out. Also left out the returning allocator, log buffer capacity and macOS shared argv buffer: memory savings were not measured for this task and the macOS path was not measured on this host. |
| 6e572b3 | Left out the new-pane directory settle, which only stabilises the link test left out above. |

None of these four commits was already present in this tree. Only the phone terminal pace from 6e20b20 was taken. Nothing from this review is offered back upstream.

### Changes since 2fa0178e

The review covers 28 commits.

| Upstream | Result |
| --- | --- |
| fabc3bd, d2e09e4 | Our merged pull requests 41 and 42. The local copies now match upstream. |
| 357a356 | Take gzip for text, JSON and live terminals. The daemon compresses scripts and styles when asked instead of at build time. The split icon font is left out because the board reads these font files by address. |
| 5183810, 54e82fd | Take the keyboard, focus and file search corrections. Leave out the keyboard for every field, the merged menu and the file browser's memory. |
| 1259152 | Take the installer's `--name`. ac does not use the deploy script. |
| cf874e0 | Left out. It reports a Claude Code session as working while only its subagents work, and [delivery](<../../crates/ac-delivery/src/delivery/Delivery Contract.md>) types only to an idle session, so messages would wait for the subagents. |
| b9ee0ea, 8cb09df, 745a0d8, 4811e2d | Left out. We do not load Markdown images, and hidden comments and a wider rule in file previews are cosmetic. |
| f4cdc05, bab6677, 6a6b33e, a1424da, 5aac001 and the remaining design, test and CI commits | New features or upstream's own structure. Nobody asked for them here. |

In the other direction, [PR 47](https://github.com/corca-ai/overlord/pull/47) offers the held-letter correction.

### Changes since d126b98c

The review covers 28 commits and 60 paths.
This marker records the comparison, including decisions to defer.
It makes no deployment claim.

| Upstream | Result and remaining qualification |
| --- | --- |
| 9e083db, af7d86d | Keep Codex's Ready transition across a final write on the same scan. A later write cancels recovery. Preserve Pi error state through checkpoint and tail recovery, reread legacy Pi transcripts once and skip redundant context reads. |
| 397e3f6, 5ca108f | Ignore failed accounts when scheduling reset retries. Keep explicit Expect headers while suppressing automatic POST negotiation. |
| d2b4d65, 3608362 | Cycle from the viewed pane using IDs and restore the window policy even after a layout error. The check covers stable layouts on Linux. A concurrent pane move between the two commands remains unqualified. |
| 7d23705 | Keep the existing per-start preview key and resource checks in the HTTP helpers. |
| 8c10cd6 | Delivery maintainers must preserve prompt recovery and duplicate suppression across lock eviction before importing per-pane locks. |
| 8f102ef, 7c7af7d | Daemon maintainers should replay a slow viewer disconnect and inherited pipe shutdown under isolation before changing stream queues and process groups. |
| deb620d, 2d46770, a8f87ab | On the next peer update, check targeted notifications across reconnect and key rotation, and wake metrics without restoring stale disk readings. |
| 39b9324, 437bf18 | Observer maintainers must separate pasted delivery IDs and interim briefings from receipts and final answers before expanding previews. Keep provider error text private. Activity labels cannot establish usage. |
| 700959c, 97a30fb, a493652, 144a940 | Dashboard maintainers should replay late settings writes, aborted requests and cancelled captures across embedded navigation before adopting the lifecycle changes. |
| ae6020f, 6fcc368, 7bee817, 6fc2e1f | At the next editor update, check read-only downloads, independent tab errors, narrow layouts and lazy language loading with the shared theme. |
| 901afa2, 24ebc36, 0982d7b | Check drag and insertion against pending composition and pane changes, and expandable accounts against local quota badges before enabling these controls. |
| 663f9d7, 2fa0178 | Keep Markdown image loading and element selection out until the preview owner verifies resource scope and external requests. |

The reverse comparison covers 18 paths since the previous marker.
Keep process discovery, channel publication and prompt recovery together in the local daemon, process adapters and OpenCode observer.
Revisit independent request observation after [PR 36](https://github.com/corca-ai/overlord/pull/36) and Pi input detection after the input guards in [PR 16](https://github.com/corca-ai/overlord/pull/16) and [PR 20](https://github.com/corca-ai/overlord/pull/20) settle.
Retain local account matching, quota labels and telemetry fixtures until upstream uses the same account groups.

### Previous review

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
  12-second idle and 4-second active checks for silent completions.
  Shorter jobs can still finish unseen.
  A peer that cannot be read keeps its previous snapshot, so a job that starts
  and ends in that gap is never seen.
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

