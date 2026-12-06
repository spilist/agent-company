The next workspace result is to open the report, screenshot and code behind real work, then return to its conversation on desktop and mobile.
This specification for the [machine-files roadmap](<../Roadmap.md#machine-files>) was released for implementation after both independent bounded follow-up reviews passed the repaired subject `1fdfad06993f32c6b7cc35f36e3e1bf001d9a265`.
The [implementation contract](<../../crates/ac-cli/src/workspace/files/Files Contract.md>) owns the runtime adapters and their remaining qualification boundaries.
The [installed qualification](<Machine Files Qualification.md>) records the original-work journey, native browser observations, repairs and measured effort.
The original user approved the preceding assistant proposal; the operational delegation, this interpretation and any eventual technical assessment remain agent-authored.

## Consumer journey

1. Open a conversation's Work & evidence and select **Open file** beside an exposed local reference, or select **Files** and an explicitly exposed root.
2. See the host, root label, relative breadcrumb, observed time and file version before choosing a directory entry.
3. Read Markdown as rendered content or exact source, follow its relative links and images, inspect code as escaped text, or use the browser's image, PDF, audio or video support.
4. Use **Back to conversation** to recover the originating thread, evidence section, scroll position and focus; browser back also restores the previous file or directory position.

Desktop may keep the conversation alongside the file; mobile shows one pane at a time with the return action always available.
A direct file URL without an originating thread opens Files and does not invent a conversation relationship.
Opening, refreshing or downloading a file never changes its bytes, task outcome, assessment or publication status.
Unavailable or unexposed evidence retains the original reference with an explanation rather than a broken action.

The minimum actual result uses the installed prior completion task: its original `main-b-frame-currency-report.md`, a `production-caller/production-390.png` screenshot, and `web/src/workspace.ts` from the repository.
Use the existing conversation `ws-e58c9ef9-85d0-4181-b83b-b4699fc16062-thread`, its Work & evidence view and the report reference on task `ws-completion-main-b-frame-currency-work-20261206`.
Follow visible controls from that reference to the original report, the configured root picker, the exact `completion-mobile` screenshot entry, then `ac-source` and `web/src/workspace.ts`, and finally **Back to conversation**.
Root switching preserves the originating thread, evidence disclosure state, scroll and focus; browser Back also traverses the file and directory history without losing that context.
The checker must not inject prepared file URLs, rewrite the original report to add links, or create a substitute demo task.
The repository file is its current observed version, not a reconstruction of the report's historical commit.

## Exposure and ownership

The controller remains the one HTTP server and state writer.
An optional owner-supplied startup configuration declares a host label and a list of unique exposure IDs, labels and absolute paths; each path names either a directory or one exact regular file, and absent configuration exposes no files.
No browser or delegated command adds roots in this milestone, and changing the configuration requires a controlled server restart.
All existing authenticated workspace actors can read these shared roots; this is deliberately the same audience as the shared workspace, not a new per-task filesystem permission system.

The proposed initial host is `ceal-dev-linux`, with these explicit exposures:

| Exposure ID | Exact path | Consumer use |
|---|---|---|
| `ac-source` | `/home/hwidong/codes/agent-company` | Existing source, design and qualification documents |
| `completion-report` | `/home/hwidong/.local/share/agent-company/evidence/conversation-completion-20261206/main-b-frame-currency-report.md` | One original report file |
| `completion-mobile` | `/home/hwidong/.local/share/agent-company/evidence/conversation-completion-20261206/production-caller/production-390.png` | One original screenshot file |
| `file-results` | `/home/hwidong/.local/share/agent-company/evidence/machine-files-20261206/viewer-artifacts` | This change's deliberately selected output files |

The parent verifies these exact exposures before enabling them; `file-results` contains deliberately selected artifacts, not the surrounding operational intake and request records.
The rejected whole completion directory also contains retained native session/reviewer transcripts; none of that directory's other entries become exposed through the report or screenshot.
An exact-file entry opens directly from the root picker and has no browsable parent or children.
Its controller anchor is the configured parent directory handle plus one fixed basename, but only that basename is permitted; the parent is not a directory exposure.
References to siblings require their own explicit file exposure or membership in a separately configured directory exposure.
Neither home, the whole evidence collection, the ac store, credential directories nor a parent directory is an exposed root.
Dot-prefixed entries are excluded at every depth, including `.git`, `.env` and `.tools`; direct reads obey the same exclusion as listings.
Exposure is an owner decision about the contents of a directory, not a claim to detect every possible secret copied there by a trusted local writer.
The prior evidence remains original and read-only; no cleanup, relocation or rewriting of earlier experiment records is needed.

Configuration is read once and each directory exposure retains its original root handle; an exact-file exposure retains its private parent anchor and fixed basename.
The server rejects duplicate IDs, invalid entries and ambiguous overlapping exposures at startup.
Only regular files and directories are readable; symlinks, devices, sockets and FIFOs are shown as unsupported without following them.
Every path component is decoded once and validated as a relative component.
Absolute paths, `..`, NUL, encoded separator ambiguity and platform-specific escape forms fail before any filesystem read.
The final lookup uses the entire relative path against the original configured anchor in one kernel-confined resolution; an intermediate directory handle never becomes a new authority root.
The proposed Linux primitive is `openat2` with beneath, no-symlink and no-magic-link resolution, subject to an actual host probe before reuse is qualified.
Its [documented resolution restrictions](https://man7.org/linux/man-pages/man2/openat2.2.html) provide the intended primitive; unsupported kernels or ambiguous/escape resolution errors fail closed without a component-walk fallback.
Acquire a path-only handle and classify its type before opening data, so a FIFO cannot block and a device cannot run open-time behavior before being rejected.
Only the classified regular-file handle may be reopened for bytes through the server-constructed descriptor alias, with the original handle kept alive.
If an intermediate directory was opened for inspection, then moved outside the root, final lookup still starts from the original root and cannot follow that moved handle to newly installed outside bytes.
Directory continuations follow the same root policy described below; retaining an iterator does not authorize reads after it leaves the root.
These are adapter requirements, not properties established by a string-prefix check, no-follow alone, or `canonicalize` followed by a new path open.
The milestone qualifies this boundary on the existing Linux host; it does not claim a hostile OS-user sandbox or qualify another host's filesystem.

No new file database, scanner, watcher, scheduler or copied evidence store is introduced.
Filesystem entries remain owned by their original producers, while browser navigation and bounded directory cursors are disposable views.

## Existing components and the two missing adapters

| Existing component | Reuse and necessary change |
|---|---|
| [HTTP controller](../../crates/ac-cli/src/workspace/server.rs) and [credentials](../../crates/ac-cli/src/workspace/credentials.rs) | Keep loopback/tailnet exposure, exact Origin validation and actor credentials; add authenticated file metadata/listing and a narrowly scoped browser read session. |
| Existing `tower-http` filesystem service | Reuse MIME selection, HEAD, Range and streaming where the opened file identity is retained; do not mount an exposed directory as an unrestricted static tree. |
| [Markdown renderer](../../crates/ac-cli/src/workspace/wiki/view.rs) | Reuse `pulldown-cmark` and `ammonia`; add a separate file-context link resolver without weakening adopted-wiki rendering. |
| [Conversation evidence](../../web/src/ThreadPane.svelte) and [workspace state](../../web/src/routes/+page.svelte) | Add a file action and navigation pane; retain original evidence strings, task identities, drafts and board selection. |
| [Specification origin](<../adr/Specification Origin.md>) and existing journal generator | Generate access/version predicates and readable rules from the proposed [Lean definition](../../crates/ac-cli/src/journal/spec/MachineFiles.lean). |

The first missing adapter is native browser authentication.
The existing API requires an Authorization header, whereas a browser's native media, PDF and download navigation does not inherit the header used by JavaScript fetch.
Fetching every large file into a Blob would lose streaming and seeking, and putting the workspace credential or a bearer ticket in a URL is excluded.

The proposed adapter uses a bounded controller-memory record and two small authenticated operations: reserve a viewer identity without read authority, then activate that already known identity.
Reservation returns a public viewer ID, controller boot epoch and expiry; it sets no read cookie and cannot authorize bytes.
Activation of an existing reservation sets a random HttpOnly, Secure, SameSite=Strict cookie scoped to `/agent-company/api/files/view/VIEWER_ID/`.
The ID is a routing identifier and grants no access without both its active server record and cookie; each tab gets its own path and session.
The cookie is accepted only for GET/HEAD of file bytes under that path, never for workspace commands, root configuration or general API access.
Each request revalidates the original credential identity/digest against the current credential file and applies the same exposure and path checks as Bearer reads.
For cookie reads, the access predicate's authenticated fact also requires `viewAuthorizes` for the current unexpired record and a matching cookie; a valid actor credential alone cannot authorize a reserved or removed viewer.
Reserve, activate, renew and close require Bearer authentication and the existing exact browser Origin check; cookie reads reject a supplied foreign Origin and cross-site Fetch Metadata.
Every operation on a present record checks the same actor/credential binding and boot epoch; an authenticated close of an absent or old-epoch ID can only acknowledge that it has no current authority.
Reservation expires after 15 minutes; activation and renewal set a 15-minute active lifetime, and expired records cannot be activated or renewed.
Expired records are removed lazily, with at most eight reserved/active records per actor and 128 overall; a full table rejects admission rather than creating unbounded state.
Controller-minted IDs are never reused within a boot epoch, and restart selects a new epoch while forgetting all old records.
Expiry or credential rotation produces an authentication error and requires reconnection, not an uncredentialed fallback.

The [Lean lifecycle](../../crates/ac-cli/src/journal/spec/MachineFiles.lean) defines the existing-ID transitions; reservation of a fresh ID is separate from activation.
The controller linearizes each existing-ID mutation under its in-memory synchronization boundary.

| Operation | Existing state | Result |
|---|---|---|
| Activate | Reserved | Active; return its cookie |
| Activate retry | Active | Same active identity and cookie; no extension of lifetime |
| Renew | Active | Same active identity with a renewed lifetime |
| Close | Reserved, active or absent | Absent; acknowledge closure of this ID |
| Activate or renew | Absent, expired or old boot epoch | Rejected; never insert or recreate a record |

Disconnect first advances the tab's local closing generation, disables activation/renewal callbacks and stops its file loads, then closes every already known viewer ID.
A late reservation response from an earlier local generation is discarded without activation; its inactive record can expire or be closed without granting reads.
Activation/renewal is serialized within the live tab, while close may race with it and wins by removing the only record those operations can update.
If activation/renewal commits first, close subsequently removes it; if close commits first, the late operation rejects the absent record.
A delayed Set-Cookie response may still reach the browser after close, but that cookie cannot authorize a new GET, HEAD, Range or native PDF/media request without the removed server record.
The tab reports remote revocation only after an explicit close acknowledgment for each known ID.
The implementation retains those IDs across boot-epoch observations and fences root responses against newer requests and session mutations; a delayed old-epoch response cannot erase a newer close obligation.
An uncertain close is retried for the same ID; closing an absent ID is idempotent, since activate/renew cannot recreate it.
An uncertain activation is safe to close because the reservation identity was known before dispatch; aborting a client request alone is never treated as server cancellation.
If close cannot be confirmed, show **Remote close unconfirmed**, retain the IDs for reconciliation on reconnect, and do not treat a possibly superseded expiry as confirmed.
Only a confirmed expiry without an unresolved renewal can support an expiry claim; the UI may remain uncertain until it reconciles the lifecycle or observes a new boot epoch.
Revocation fences new reads, including later media ranges; already delivered bytes cannot be erased, and any response admitted before close is distinct from new authority.
The HTTPS installed origin is the qualification target; local test origins must qualify cookie behavior explicitly rather than silently dropping Secure.

The second missing adapter is streaming from a confined file handle.
The installed `tower-http` `ServeFile` accepts a path and opens it internally, so a checked user pathname cannot simply be passed to it after validation.
The first implementation probe will retain the safely opened Linux descriptor and use its server-constructed `/proc/self/fd/N` alias with `ServeFile::new_with_mime`, keeping the descriptor alive through the service open and stream lifetime.
The client cannot choose that alias, and precompressed sibling lookup remains disabled.
The probe must establish that HEAD, Range, cancellation and file replacement all use the same opened inode, and that library error responses do not disclose private paths.
If this cannot be established, report the gap before replacing it with a larger adapter; the alternative is a confined-descriptor response using the existing MIME and Range parsing dependencies, not a hand-written HTTP Range parser.
No new dependency version is selected by this design.

## Read interface and navigation

The proposed read surface provides root descriptions, one directory page, one entry observation, bounded text/rendering, and a GET/HEAD byte stream.
Public references contain a configured exposure ID and an encoded relative path; exact-file entries accept only their fixed file identity, and raw absolute paths are never accepted as a content route.
An authenticated reference resolver maps existing absolute evidence references to an exact-file entry or a path within a directory exposure using the same safe open procedure.
Outside-root references remain unavailable, even when the server OS user could read them.
The original evidence string is preserved and no database migration is required.

Directory pages contain at most 200 displayed entries and examine at most 1,000 raw entries, whichever limit is reached first, then return an opaque continuation identifier rather than an authorization token.
Skipped, hidden, unsupported and undecodable entries count toward the work limit; a page with no displayable entries may still offer continuation rather than falsely claiming the directory ended.
A continuation retains the open directory iterator, root, path, actor, observation and position in bounded memory; it expires after five idle minutes and after restart.
At most eight live iterators per actor and 128 overall are retained, with eviction reported as an expired listing that can be restarted.
No request sorts or reads the complete directory before showing its first page; entries use filesystem enumeration order and the UI does not imply global alphabetical sorting.
Before and after each page, reopen the directory's complete relative path against the original root with the same confined lookup, and require both its identity and observation to match the retained iterator's initial directory.
Entry classification also resolves against the original root, not the retained cursor handle.
A moved-out, replaced, missing, changed or unverifiable directory expires the cursor and discards the pending page before release; outside names or metadata must not escape through continuation.
The old iterator is never a capability to keep listing a moved-out directory; restarting requires a new authorized observation through the original root.
Unsupported names or entry types are counted and explained, not followed or silently treated as absent.
Only the selected directory is loaded, and navigation retains loaded pages and scroll as last-observed view state.

Text source and rendered Markdown are bounded to 1 MiB; larger or undecodable text offers byte download with the reason displayed.
The source toggle always shows the original bytes decoded as UTF-8, including frontmatter; rendering may parse frontmatter through the existing parser without changing the source.
Invalid Markdown frontmatter falls back to escaped source with an explanation.
Ordinary code is escaped text with line numbers; syntax highlighting is not required for the result.
Raster images and browser-supported audio/video use native elements; PDF has an **Open PDF** action using the browser's own viewer and preserves the original workspace tab.
Unknown formats, HTML, SVG and executable content download as attachments; they never execute in the application origin.
MIME guesses only choose among this bounded display policy, with `nosniff`, `no-store` and `no-referrer` retained.
Media decoding failure leaves an explicit download action rather than claiming the format was displayed.

Markdown links are transformed as parser events, then sanitized with the existing sanitizer.
Relative paths resolve against the document's original directory, then must map to an explicit exact-file exposure or remain within a directory exposure; normalized in-root `..` may be resolved before the content API receives its validated component path.
For an exact-file document, using its directory as the resolution base never exposes that directory or otherwise unexposed siblings.
Relative images use the same authenticated, confined file routes; a symlink or root escape remains unavailable.
After reconnect, cached rendered images receive the current viewer identity while preserving their original paths and observation tokens, document source and digest.
Same-document anchors retain the document context, and links to another supported file navigate through the file pane.
Only explicit HTTP(S) external links are offered, with noopener/noreferrer; remote images are not loaded implicitly.
Raw HTML scripts, event handlers, forms, iframes, embedded objects and active styles cannot survive rendering, and raw HTML/SVG files are download-only.
The default application CSP is retained; any media-source allowance is limited to the same authenticated file origin and is qualified with the rendering boundary.

## Observation and change

The [Lean definition](../../crates/ac-cli/src/journal/spec/MachineFiles.lean) is the sole source for the access conjunction, observation classification, metadata/content request distinction and existing-viewer lifecycle.
It is imported into the existing generator and runtime, with differential correspondence checks against the independent Lean evaluator.
Filesystem operations, credential comparison, cookie handling and facts extracted from file descriptors remain unproved adapters requiring real boundary tests.

An observed file version is an opaque token derived from the server/root epoch and descriptor metadata: device, inode, type, size and nanosecond modification/change times.
It is an observation identifier, not a cryptographic content digest or proof of an immutable filesystem snapshot.
Bounded text reads also record the byte digest and compare descriptor metadata before and after the read; unstable reads return Changed rather than rendered content.
Where a report already names a content digest, only a calculated matching digest can establish that stronger claim; a matching metadata token cannot do so.

An initial metadata/listing observation may omit an expected version and returns no file bytes.
Every content operation, including rendered/source text, download, byte GET, byte HEAD and media Range, requires a valid matching observation token separately from authentication.
The formal request input distinguishes metadata from content, and content carries one of absent, invalid, different or matching expected-version states.
Omitted or malformed content tokens reject the request; they can never fall back to the metadata-first case or silently load current bytes.
The server compares the token with the safely opened descriptor before returning bytes; a mismatch is Changed and requires an explicit **Load current version** action.
No old observation URL silently becomes the latest file.
Replacing a pathname after the descriptor is opened does not replace the opened content, and future observations identify the replacement.
In-place writes during a large stream can still affect bytes already sent; metadata checks and subsequent requests detect observable changes but cannot retract those bytes.
The UI labels such content as a live file observed at a time, never as verified immutable evidence; strict archival playback would require a different product capability.

Missing, Changed, authentication failure, unsupported entry and service unavailable are different outcomes.
A disconnected view retains its last observation and clearly says it is offline; it cannot claim freshness from cached data.
Reopening, explicit Refresh, visible-tab polling and reconnect obtain a fresh observation; the current three-second workspace timer can also inspect the selected file, without a background filesystem watcher.
Changed content is not silently replaced while the user reads it, and a reconnect does not discard the originating conversation or directory position.
If a selected root was removed or replaced at restart, the old root epoch cannot validate the previous observation.

## Forbidden outcomes and qualification

| Forbidden outcome | Smallest observation at the real boundary |
|---|---|
| An unauthenticated or expired media URL reads file bytes, or a file cookie runs a workspace command | Exercise the actual HTTP server with absent/expired/rotated credentials and GET, HEAD, Range and command requests. |
| A delayed lifecycle response revives authority after acknowledged Disconnect | Delay real reserve, activate and renew across close in both server orderings, deliver late Set-Cookie, and try fetch plus native PDF/media GET/HEAD/Range; distinguish acknowledged denial from unconfirmed cleanup. |
| A traversal, dot entry, symlink, moved directory or crafted reference escapes an exposure | Pause after intermediate inspection, move that directory out, install outside sentinels, then resume final GET/HEAD/Range and cursor continuation; no outside content, names or metadata may escape. |
| An exact-file exposure silently exposes its parent | Open the original report and PNG positively, then reject `retained/parent.jsonl` through listing, direct reference and relative-link resolution. |
| A missing content version is treated as initial observation | Send omitted, malformed and old tokens on real GET/HEAD/Range and text requests; a deliberate adapter mutation mapping omission to metadata must fail the checker while initial metadata and matching content still succeed. |
| Old version URLs return a replacement as if unchanged | Replace/truncate between metadata, content open and later range; compare observed states and received bytes. |
| Markdown or a mislabeled active file runs in the workspace | Test raw HTML, SVG, script links, remote images and escaping against the browser, including after source/render toggles. |
| A huge directory is fully scanned before the first useful result, or stale pages mix silently | Inspect a 10,000-entry fixture, including a long run of skipped entries; record raw entry-read count, first-page latency/memory, cursor expiry and a move before the next page. |
| A green synthetic test substitutes for the real consumer path | On the installed HTTPS site, follow the visible report, root-picker, screenshot and source sequence above on the declared desktop and emulated mobile targets; restore thread, disclosure, scroll and focus. |
| A disconnect or unsupported codec appears successful | Interrupt the real server connection during listing and playback, restore it, and test an unsupported file; retain the visible last observation and recovery result. |

The fixture checks cover positive progress as well as rejection: ordinary nested text, an in-root relative Markdown link/image, native PDF opening, audio/video seeking with real 206 ranges, and byte download.
Use a small locally generated media/PDF fixture only where the prior work has no such artifact; name it as a fixture and keep the report/screenshot/code journey on real work.
The consumer check records TLS and asset identity, returned MIME/Range behavior, browser errors, relevant screenshots and the exact installed revision.
The declared targets are Chromium desktop at 1440px and Playwright mobile touch/device emulation at 390px using the installed Chromium engine; retain the exact engine/version, device settings and context flags.
Run the whole real-artifact journey, native formats, background/visibility transitions and disconnect/reconnect on those declared targets.
This establishes the recorded desktop and emulated-mobile behavior, not physical iOS/Android browser qualification; that latter scope remains unobserved.
A resized desktop viewport alone is responsive-layout evidence, and a synthetic visibility event alone is not physical OS suspension evidence.
The implementation runs affected Lean/generation/correspondence, Rust HTTP/filesystem and browser checks, then the integrated candidate runs the repository's required verification once.
Adversarial probes establish adapter assumptions; passing formal predicates alone is not evidence that the server supplied truthful facts.

## Alternatives and review boundary

| Alternative | Reason for the selected direction |
|---|---|
| Mount the repository with `ServeDir` | Reuses streaming, but does not establish the selected root exclusions, observation binding or confined open under replacement. |
| Fetch every file to a Blob | Simple for small images, but buffers large media and loses useful native range/seek behavior. |
| Credential or signed bearer ticket in a URL | Conflicts with the existing credential boundary and exposes authority in browser history and references. |
| A service worker that injects credentials | Preserves Bearer headers but adds a persistent worker lifecycle and client-attribution boundary solely for media; prefer the bounded server read-session adapter for initial qualification. |
| An index/database and recursive filesystem watcher | No evidence that these are needed for the one-host navigation result. |
| Immutable copies of all opened files | Would make stronger archival claims possible, but adds storage and read latency beyond live file inspection. |

The parent's first independent lens should challenge the actual report-to-file-to-conversation flow, disclosure and mobile behavior against the approved proposal.
The second should challenge read-session authority, handle confinement, version meaning, renderer isolation and the ordering of changes versus reads.
Both review the exact reachable specification commit, its Lean source, existing code boundaries, exclusions and this qualification plan.
No runtime implementation, integration, deployment or GitHub merge is authorized by a review receipt alone.
The parent delivered and read the intent pass and state block for `0e4a40e6975c325e7b6abf229f0673a1bf825502`; those original judgments remain preserved in `reviews/design-intent.md`, `reviews/design-state.md` and `reviews/design-dispositions.json` under the milestone evidence directory.
Fresh-Eye Satisfaction: parent-delegated.
The parent classified P1 exposure, S1 confinement and S2 lifecycle as Act Before Ship, and bundled S3 request kinds, I1 navigation, I2 declared browser scope and the type/enumeration clarifications.
The bounded intent and state follow-ups both passed the repair commit; the parent read both and released implementation on the same task.
The original state block remains preserved, and the implementation release does not claim installed qualification or human acceptance.

The ongoing work uses an ac interpretation, task, claim, wait, report and current frame with `main-codex` as technical consumer.
Keep the original user source, assistant proposal, operational delegation, technical assessment and human acceptance separate.
Record wall time to each boundary, receiver/parent review activity, interruptions, rejected requests and available token/cost observations from their real ledgers; unknown active time or monetary cost stays unknown.
One implemented and independently observed consumer journey is the outcome unit; design activity, checks and coordination messages are effort, not additional delivered outcomes.
