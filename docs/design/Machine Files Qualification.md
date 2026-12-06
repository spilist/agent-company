The installed workspace opens original work artifacts through a read-only file pane and returns to the originating conversation on the declared desktop and mobile-emulation targets.
This result implements the [machine-file specification](<Machine Files.md>) and its [runtime contract](<../../crates/ac-cli/src/workspace/files/Files Contract.md>); the [review record](<reviews/Machine Files Implementation.md>) preserves independent findings and their repairs.
The [evidence index](evidence/2026-12-06-machine-files.json) binds the exact runtime, original files, browser observations, checks, deployment preservation and measured effort.
Technical consumer assessment and independent review do not establish human acceptance.

## Actual consumer result

The prior installed completion task already referenced `main-b-frame-currency-report.md` in conversation `ws-e58c9ef9-85d0-4181-b83b-b4699fc16062-thread`.
Before this change, its evidence displayed that path as text without an Open file action.
On the installed HTTPS workspace, the observer followed visible controls from Work & evidence to that original report, switched the root picker to the original `production-390.png`, browsed `ac-source/web/src/workspace.ts`, traversed browser Back/Forward, and returned to the conversation.
No prepared file URL, rewritten report or substitute task was used.

| Original artifact | Browser download SHA-256 |
|---|---|
| Completion report | `f78a0686a20aa5b543d888d903befc03d824b429b84a69af0e56f0041925cc8b` |
| Completion screenshot | `e8338b3411194182cf5277bd9a6fd36ba695e74e03e14ed8882ce7d397c9c982` |
| Current `web/src/workspace.ts` | `e986a8711fc47fe1004396c261628fda2878aec3dd5d3bf5f53341f0cbec19a7` |

Both targets retained the selected thread, evidence disclosures, conversation scroll, focus on the original file action and an unsubmitted draft.
The source file is its current observed version, not a reconstruction of the report's historical revision.
Observed immutable web assets matched the installed release; TLS certificate validation stayed enabled, and the successful browser contexts recorded no workspace commands, page errors or credentials in URLs.

The original screenshot exposed a weakness in the first decode-only checker.
Its 390 × 5,279 pixels rendered only 48.015625 CSS pixels wide on desktop because images shared a video height cap.
The parent repaired that actual consumer problem in `cb8fe854af4494f422af6bdfbcf0c90bdb9d09dc`: images retain their natural width up to the pane width and scroll vertically; the video height cap remains.
The strengthened installed width assertion fails on the preceding revision and passes on the repair, at 390px desktop and approximately 356px mobile.
The entire original-artifact journey then passed again on both targets.

## Native formats, recovery and observation

The recorded engine is full Chromium `159.0.8154.6`.
Desktop uses 1440 × 1000 at scale 1; mobile uses Pixel 7 touch/device emulation, Android 14 user agent, 390 × 844 viewport and scale 2.625.
These observations do not qualify physical iOS or Android browsers.

| Boundary | Actual installed observation |
|---|---|
| Relative Markdown | Original source/render toggle, same-document anchor, adjacent-file navigation and image decoding succeed. |
| Reconnect | Intentional Disconnect denies the old image GET, HEAD and Range with 401; reconnect and a cached revisit decode a new authorized image URL while preserving the document digest, version and embedded observation query. |
| Audio and video | Native elements play, advance and seek to eight seconds; browser-originated media Range requests receive 206, and downloaded bytes match the selected generated fixtures. |
| PDF | The native desktop viewer renders and selects page 2. Narrow mobile emulation renders the fitted two pages with pagination hidden; mobile page selection is not claimed. |
| Unsupported display | HTML, SVG and unknown files download without executing. Deliberately invalid WebM bytes produce an explicit decode-failure message and retain download; this is not a codec-compatibility survey. |
| Authentication and exposure | Anonymous native reads and cookie-only workspace API reads reject; traversal, dot entries, exact-file sibling reads and omitted content versions reject. Native cookies are Secure, HttpOnly and SameSite=Strict. |
| Changed file | A controlled fixture replacement preserves the displayed old source and rejects its authorized old URL with 409 until Load current version. The fixture's original bytes are restored afterward. |
| Transport loss | Playback loses connectivity, the pane identifies its last observation as offline, and restored connectivity recovers native decoding and seeking. |
| Actual tab visibility | A native second tab makes the original document hidden, then visible again. A file changed while hidden remains the old displayed source until explicit loading after return. |

The visibility observer connects a native Chromium default context with `noDefaults`, avoiding Playwright's focus emulation; actual visibility events and before/after dimensions are retained.
A first visibility record had mobile scale 1 after a Playwright viewport reset and is not the declared-target evidence.
The corrected `visibility-exact.json` asserts the declared dimensions and scale throughout, using native screenshot capture.
Tab visibility is observed; physical OS suspension is not.

The current original-artifact and visibility observations use installed `cb8fe85`.
Native-format, authentication and reconnect observations use independently released `9debe2c` and are reused only for unchanged behavior.
The intervening commit changes one image-sizing CSS rule and one owning contract sentence; the native binary and other runtime behavior are identical, and the affected image behavior is reobserved at the current revision.

Two further checker failures remain preserved separately from product defects.
The first version-change checker captured a cached pre-reconnect URL before inspection rebound it and correctly received 401; the corrected checker establishes a current authorized HEAD 200 before changing bytes and expecting 409.
An added cleanup step tried to click the global Files button behind the mobile conversation overlay after all consumer assertions had passed; it now reopens through the visible original evidence action before Disconnect.
The failed attempts, original checker bytes and successful reruns remain indexed.

## Installation and preservation

The configured host is `ceal-dev-linux` at the existing tailnet HTTPS workspace.
Exposures are the source repository directory, one exact original report, one exact original screenshot and a deliberately selected fixture directory.
The private parent of each original file, the surrounding evidence collection, the store and credential directories are not exposed.
Absent startup configuration exposes no files.

Both controlled restarts stopped delivery connectors, observed the existing native Main idle with empty queues, stopped the controller and backed up all three SQLite databases, persistent files and configuration.
Every table's cell hash and all 61 persistent files compare equal immediately across each restart.
The same native provider and connectors resumed; no provider was replaced and no old uncertainty or STOP record was rewritten.
Immutable releases, their manifests and both backups remain available; rollback restores the prior binary, assets and startup configuration without silently overwriting subsequent journal work.

The installed and global CLI binary SHA-256 is `f688e51410e170bc43dff3187cfe33620911403e49e01779f9b245182a479484`.
The optional file configuration and web assets changed without a database schema migration.
Only selected fixtures were changed during observation, and their original bytes were restored; the prior report and screenshot remain untouched.
All 127 indexed artifacts from the preceding completion milestone still match their recorded hashes.

## Verification and operating use

Full integrated verification at `504fdbd` passed 78 Rust tests and 30 browser scenarios, together with proof builds, generated freshness, bounded models, document/structure checks and configured analysis tools.
The independent recovery findings were then repaired in producer `794fd0f`, integrated as `9debe2c`, with four HTTP tests, four library tests, ten file-browser scenarios and affected build, lint, documentation and structural checks passing.
The library checks include 1,280 access cases and nine lifecycle cases against the independent Lean evaluator.
The unchanged verification scope is reused; the final image-only integration passed its production build, documentation checks and actual installed failure-before/success-after observation.

The actual work follows the preserved original human instruction through an ac mission, one task, revision-fenced claims, review waits, reports, ordinary feedback and current frames in the already-running Main session.
The final producer report is `ws-machine-files-main-b-recovery-report`, on task `ws-machine-files-main-b-work` at revision/generation 3/3.
The parent owns integration, the image display repair, installed observation and technical consumer assessment; those roles are explicit rather than presented as human acceptance.
At `2026-12-06T08:03:23.292Z`, authenticated `main-codex` accepted that report as `ws-machine-files-installed-technical-assessment-20261206`, preserving revision/generation 3/3 and moving the task to Complete.
Fresh installed desktop and mobile observations display Complete and the explicitly labeled technical assessment, with no browser command submission.
Both independent installed lenses passed the frozen runtime and evidence boundary; their unread scope and original blocks remain in the review record.

## Effort and remaining scope

The six-actor usage cutoff at `2026-12-06T07:55:50.573526+00:00` is 6,800.817526 seconds after the original approval.
It records 590 completed responses, 66,655,383 input tokens including 65,297,408 cached input tokens, and 409,597 output tokens.
Raw usage records are retained and deduplicated by response identity; cached input is included in input, not added again.
Later closure review, documentation, CI and incomplete inference are excluded from this cutoff.
Human/agent active time, monetary cost and a comparable productivity baseline remain unknown; no productivity improvement is claimed.

This qualifies one Linux host, shared authenticated read-only exposure, the recorded native formats and the declared Chromium targets.
Live metadata versions do not make files immutable; already-admitted streams cannot retract delivered bytes, and in-place writes remain an explicit limit.
Filesystem operations, cookies, credentials and HTTP streaming are tested adapters, not proofs derived from the finite Lean predicates.
Physical mobile browsers, other hosts, file writes/uploads/deletes and terminal rendering remain outside this result.
