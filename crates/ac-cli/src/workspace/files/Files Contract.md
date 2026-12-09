Machine files are a read-only view of explicitly exposed live filesystem entries through the existing workspace controller.
The [reviewed specification](<../../../../../docs/design/Machine Files.md>) owns the consumer journey, chosen adapters, exclusions and qualification targets.
The [Lean definition](../../journal/spec/MachineFiles.lean) generates the access, observation, content-version and viewer-lifecycle decisions in [generated.rs](generated.rs), plus the file section of `ac workspace rules`.
Those decisions are translated from the Lean definitions and compared with them over every input by the workspace's single rule comparison; kernel confinement, credential binding, HTTP cookies, response streaming and browser navigation remain tested adapters.

## Exposure and reads

The optional `AC_FILES_CONFIG` startup path names owner-supplied JSON containing a host label and nonoverlapping directory or exact-file exposures.
Absent configuration exposes nothing, and the browser cannot add roots.
Every authenticated workspace actor shares the configured audience.
The [operations guide](../../../../../web/Workspace.md#read-machine-files) owns the configuration example and restart procedure.

Each exposure retains its original directory anchor; exact files permit only their configured basename and never expose their parent.
An exact-file exposure rejects any replacement that is not a regular file before returning metadata or starting directory enumeration.
Linux `openat2` resolves the complete path beneath that anchor with no symlinks or magic links.
Path-only handles are classified before opening bytes, so devices and FIFOs cannot cause open-time effects.
Dot-prefixed components, traversal and absolute content paths are rejected; unsupported entries can appear as disabled directory entries.
The resolver maps existing absolute evidence references to those same exposures without widening them.
Other platforms fail closed for configured exposures; they are not qualified file hosts.

Metadata does not return content bytes.
Text, byte GET/HEAD, downloads and Range requests require a valid matching observation version.
The opaque version includes the controller epoch, root, path and descriptor metadata; it is not a content digest or immutable snapshot claim.
Bounded UTF-8 text reads additionally calculate SHA-256 and compare descriptor metadata before and after reading.
Large streams retain the opened descriptor through the existing `ServeFile` response body, using only a server-constructed descriptor alias.
In-place writes can still affect a stream already admitted; version checks do not retract delivered bytes.

Directory pages display at most 200 entries and examine at most 1,000 raw entries, including skipped names.
Each continuation is bound to actor, root, path, original directory observation and iterator position, expires after five idle minutes and is consumed once.
Limits are eight iterators per actor and 128 total; eviction or a lost response requires restarting the listing.
The complete directory path is reopened against the original root before and after each page, and changed or moved directories discard the pending page.
No complete-directory sort, scanner, watcher or file database is introduced.

## Native browser authority

`/api/files/roots`, `entry`, `resolve`, `list`, `text` and `session` require the workspace Bearer credential and the existing Origin policy.
The `session` POST reserves an inactive public ID before activation can grant native reads.
Activation sets an HttpOnly, Secure, SameSite=Strict cookie scoped to that ID's `/api/files/view/ID/` path.
Only GET/HEAD bytes use that cookie; it never authorizes general workspace reads or commands.
Every cookie read verifies the current original credential digest, active record, expiry, supplied Origin and Fetch Metadata.
The controller admits at most eight records per actor and 128 total, with a fifteen-minute reserved or active lifetime and fresh boot epoch.

Activate and renew update an existing record under the same mutex as close; neither recreates an absent or expired ID.
Disconnect advances the browser generation and stops content loads before closing known IDs.
Late inactive reservations cannot activate, and late Set-Cookie responses cannot restore a removed server record.
Public IDs awaiting confirmed closure survive tab reload in session storage; no cookie or credential is stored there by the file client.
Known viewer IDs remain pending until an explicit close acknowledgment, including after a controller restart.
Root observations are ordered and fenced against disconnect and newer reservation/activation/renewal receipts; a late response cannot forget a close obligation or replace current session state.
An uncertain close remains visibly unconfirmed until idempotent close succeeds.
This fences newly admitted requests; a response admitted before close and bytes already delivered remain distinct.

## Rendering and navigation

Markdown uses parser-event rewriting and sanitization with the existing renderer libraries.
Relative links and images must resolve to exposed entries, raw HTML is escaped, remote images are blocked, and only explicit HTTP(S) external links are offered.
Reconnecting an unchanged cached Markdown document rebinds only the viewer ID in its already-sanitized image URLs, retaining source bytes, digest, paths and observed versions.
Source views retain exact UTF-8 text with line numbers and include frontmatter; text over 1 MiB or invalid UTF-8 offers byte download.
Raster images, audio and video use native elements; PDFs use a new browser tab, with byte download available when a viewer is absent.
Images retain their natural width up to the pane width and scroll vertically, so a tall screenshot remains readable.
HTML, SVG and unknown formats are attachment downloads with a restrictive CSP preserved by the common response middleware.

The file pane retains the mounted originating conversation, disclosure state, scroll position and focus.
Root changes and browser history traverse file references without replacing that conversation.
The configured host remains visible on both desktop and mobile.
Directory pages and text remain last-observed view state while offline; visible polling and reconnect inspect metadata, and Changed requires explicit loading of the current version.
The browser suite declares full Chromium desktop and Pixel 7 touch emulation at 390px; it does not establish physical mobile behavior.
Installed HTTPS and original-work consumer observations remain separate from isolated fixture qualification.
