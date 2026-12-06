The next workspace result is to open the report, screenshot and code behind real work, then return to its conversation on desktop and mobile.
This is a proposed specification for the [machine-files roadmap](<../Roadmap.md#machine-files>), awaiting the parent's two independent reviews before runtime implementation.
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
The check follows the existing report reference, opens the screenshot and code, and returns to the same existing conversation without a substitute demo task.

## Exposure and ownership

The controller remains the one HTTP server and state writer.
An optional owner-supplied startup configuration declares a host label and a list of unique root IDs, labels and absolute directories; absent configuration exposes no files.
No browser or delegated command adds roots in this milestone, and changing the configuration requires a controlled server restart.
All existing authenticated workspace actors can read these shared roots; this is deliberately the same audience as the shared workspace, not a new per-task filesystem permission system.

The proposed initial host is `ceal-dev-linux`, with these explicit directories:

| Root ID | Directory | Consumer use |
|---|---|---|
| `ac-source` | `/home/hwidong/codes/agent-company` | Existing source, design and qualification documents |
| `completion-evidence` | `/home/hwidong/.local/share/agent-company/evidence/conversation-completion-20261206` | Original prior report and installed screenshots |
| `file-results` | `/home/hwidong/.local/share/agent-company/evidence/machine-files-20261206/viewer-artifacts` | This change's deliberately selected output files |

The parent verifies the contents of these exact roots before enabling them; the third is created for published artifacts, not the surrounding operational intake and request records.
Neither home, the whole evidence collection, the ac store, credential directories nor a parent directory is an exposed root.
Dot-prefixed entries are excluded at every depth, including `.git`, `.env` and `.tools`; direct reads obey the same exclusion as listings.
Exposure is an owner decision about the contents of a directory, not a claim to detect every possible secret copied there by a trusted local writer.
The prior evidence remains original and read-only; no cleanup, relocation or rewriting of earlier experiment records is needed.

Configuration is read once and each root is retained as an open directory handle.
The server rejects duplicate IDs, invalid directories and ambiguous overlapping roots at startup.
Only regular files and directories are readable; symlinks, devices, sockets and FIFOs are shown as unsupported without following them.
Every path component is decoded once, validated as a relative component, and opened relative to the retained parent descriptor with no-follow semantics.
Absolute paths, `..`, NUL, encoded separator ambiguity and platform-specific escape forms fail before any filesystem read.
Renaming or replacing an intermediate directory must not redirect the subsequent content open outside the retained root.
This is an adapter requirement, not something proved by a string-prefix check or by a prior `canonicalize` followed by a new path open.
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

The proposed adapter exchanges an already authenticated Bearer request for a short-lived, read-only browser session held only in controller memory.
It returns a public viewer ID and sets a random HttpOnly, Secure, SameSite=Strict cookie scoped to `/agent-company/api/files/view/VIEWER_ID/`.
The ID is a routing identifier and grants no access without the cookie; each tab gets its own path and session.
The cookie is accepted only for GET/HEAD of file bytes under that path, never for workspace commands, root configuration or general API access.
Each request revalidates the original credential identity/digest against the current credential file and applies the same exposure and path checks as Bearer reads.
Session creation requires Bearer authentication and the existing exact browser Origin check; cookie reads reject a supplied foreign Origin and cross-site Fetch Metadata.
The session expires after 15 minutes, is renewed by a live authenticated tab, and is removed on Disconnect when reachable; a controller restart forgets it.
Expiry or credential rotation produces an authentication error and requires reconnection, not an uncredentialed fallback.
If Disconnect cannot reach the controller, the UI stops loading files and reports that the browser read session expires at its recorded deadline; it does not claim remote revocation.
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
Public references contain a configured root ID and an encoded relative path; raw absolute paths are never accepted as a content route.
An authenticated reference resolver maps existing absolute evidence references to a configured root using path components and the same safe open procedure.
Outside-root references remain unavailable, even when the server OS user could read them.
The original evidence string is preserved and no database migration is required.

Directory pages contain at most 200 entries and return an opaque continuation identifier, not an authorization token.
A continuation retains the open directory iterator, root, path, actor, observation and position in bounded memory; it expires after five idle minutes and after restart.
At most eight live iterators per actor and 128 overall are retained, with eviction reported as an expired listing that can be restarted.
No request sorts or reads the complete directory before showing its first page; entries use filesystem enumeration order and the UI does not imply global alphabetical sorting.
Before and after each page, a directory observation checks for change; a changed or expired scan restarts explicitly instead of merging pages as a coherent snapshot.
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
Relative paths resolve against the document's directory within the same root; normalized in-root `..` in a Markdown link may be resolved before the content API receives its validated component path.
Relative images use the same authenticated, confined file routes; a symlink or root escape remains unavailable.
Same-document anchors retain the document context, and links to another supported file navigate through the file pane.
Only explicit HTTP(S) external links are offered, with noopener/noreferrer; remote images are not loaded implicitly.
Raw HTML scripts, event handlers, forms, iframes, embedded objects and active styles cannot survive rendering, and raw HTML/SVG files are download-only.
The default application CSP is retained; any media-source allowance is limited to the same authenticated file origin and is qualified with the rendering boundary.

## Observation and change

The [Lean definition](../../crates/ac-cli/src/journal/spec/MachineFiles.lean) is the sole proposed source for the access conjunction, observation classification and decision to return a requested version.
It is not yet imported into the generator or runtime; implementation after review will extend the existing generator and add differential correspondence checks.
Filesystem operations, credential comparison, cookie handling and facts extracted from file descriptors remain unproved adapters requiring real boundary tests.

An observed file version is an opaque token derived from the server/root epoch and descriptor metadata: device, inode, type, size and nanosecond modification/change times.
It is an observation identifier, not a cryptographic content digest or proof of an immutable filesystem snapshot.
Bounded text reads also record the byte digest and compare descriptor metadata before and after the read; unstable reads return Changed rather than rendered content.
Where a report already names a content digest, only a calculated matching digest can establish that stronger claim; a matching metadata token cannot do so.

Every version-specific byte request, including subsequent media ranges, carries the observation token separately from authentication.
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
| A traversal, dot entry, symlink, directory replacement or crafted reference escapes a root | Deterministically replace components between resolution and open; assert outside sentinel bytes never reach the HTTP response. |
| Old version URLs return a replacement as if unchanged | Replace/truncate between metadata, content open and later range; compare observed states and received bytes. |
| Markdown or a mislabeled active file runs in the workspace | Test raw HTML, SVG, script links, remote images and escaping against the browser, including after source/render toggles. |
| A huge directory is fully scanned before the first useful result, or stale pages mix silently | Inspect a 10,000-entry fixture, entry-read count, first-page latency/memory, cursor expiry and a mutation before the next page. |
| A green synthetic test substitutes for the real consumer path | On the installed HTTPS site, open the prior report/screenshot/code from its actual work evidence at 1440px and 390px; return with thread, evidence and focus intact. |
| A disconnect or unsupported codec appears successful | Interrupt the real server connection during listing and playback, restore it, and test an unsupported file; retain the visible last observation and recovery result. |

The fixture checks cover positive progress as well as rejection: ordinary nested text, an in-root relative Markdown link/image, native PDF opening, audio/video seeking with real 206 ranges, and byte download.
Use a small locally generated media/PDF fixture only where the prior work has no such artifact; name it as a fixture and keep the report/screenshot/code journey on real work.
The consumer check records TLS and asset identity, returned MIME/Range behavior, browser errors, relevant screenshots and the exact installed revision.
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
The delegated Main reports this specification in ac and waits for the parent's two delivered judgments and dispositions before implementing on the same task.

The ongoing work uses an ac interpretation, task, claim, wait, report and current frame with `main-codex` as technical consumer.
Keep the original user source, assistant proposal, operational delegation, technical assessment and human acceptance separate.
Record wall time to each boundary, receiver/parent review activity, interruptions, rejected requests and available token/cost observations from their real ledgers; unknown active time or monetary cost stays unknown.
One implemented and independently observed consumer journey is the outcome unit; design activity, checks and coordination messages are effort, not additional delivered outcomes.
