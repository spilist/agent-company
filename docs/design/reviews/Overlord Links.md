Independent security and correctness review of the links that join the board and overlord, the form step 1 of the [end picture](<../End Picture.md>) took after the frame was dropped; its [design review](<End Picture.md>) came first.

## Overlord links

One fresh reviewer examined ac `overlord/links` at `7103795` against `origin/main` and overlord `board-link` at `8e91810` against `ac` at `d8f061b`.
The verdict is ship with changes: the links add no way to call, read or redirect outside the board's origin, and four findings below should be settled first, one of them in overlord and older than this work.
Fresh-Eye Satisfaction: parent-delegated.
Commit `3e411ff` landed on the branch while this review ran and was read but not run: it says it links only a pane overlord is certain of, steadies the conversation test, and pins the prefix match, the stale observation and the encoding of host and pane, which would answer the second and fourth findings and the survivors M2, M5, M7, W1, W2 and W5; the tag is still built from the whole observation there (`server.rs`, `{panes:?}`).
Everything ran in throwaway daemons on ports 17677 to 17683 with their own store, home, runtime directory and `tmux -L links-review` server, against a stand-in that types nothing; no real pane received input and the services on 4817 and 7378 were not contacted.
The live store was read once, through a read-only SQLite backup into the scratch directory, to measure the state's size.

### Findings by consequence

- Any page in the commander's browser can read a file through overlord's `/view/` route. Act Before Ship, in overlord, older than this work: `check_access` admits a `GET` of `/view/` or `/ext/` whose `Origin` is `null` (`src/daemon/routes.rs`, `sandbox_view`, unchanged on `board-link`), and those paths answer with `Access-Control-Allow-Origin: *`; during the frame review a `sandbox="allow-scripts"` frame on a cross-site page fetched `/view/0/tmp/frame-review/files/secret.txt` and posted back `null-origin read status 200: secret-file-content`. The limits are the file kinds and hidden-path guard of `src/files.rs`, a pane number, and reach to overlord under the commander's tailnet login. It was not run against the live service, and whether a browser's private-network rules stop a public site was not checked.
- The spike's Rust test fails about half the time here. Act Before Ship: `a_conversation_shows_the_one_pane_of_its_receiver_and_the_state_tag_follows_it` failed 5 of 10 unmutated runs at `7103795`, each at `command_test/idle.rs:208` with `left: 200, right: 304`, and 4 of 18 on the earlier frame branch. The likely cause, inferred and not proven, is that the pane watch and the delivery tick are two two-second loops that each change the tag after one change of panes, so the tag the test just read is already old.
- The state tag changes when any pane overlord lists changes its state word, including panes no conversation shows. Act Before Ship: with the shown pane unchanged, flipping the state of a pane whose session is not registered turned the next conditional request from 304 into 200 with an identical view, while a control with nothing changed stayed 304; the tag is built from the whole observation (`server.rs`, `{panes:?}`), not from what the state carries. On a copy of the live store the state is 1,282,536 bytes (202,433 gzipped, and the server does not compress), of 40 conversations, 12 sessions and 140 comments, so every flip of any agent's pane while a page is open is a fetch of that size. Recommendation: drop the state word from the state and build the tag from the chosen panes only; the word is one glance of information and the conversation already shows delivery status.
- A pane overlord marks approximate is linked, with its state word. Bundle Anyway: with `state_approx: true` the state carried `{"ws-open-a-task": {"host": "review", "pane": "%0", "state": "working"}}`, while delivery refuses that pane as `Receiver::Approximate`, "overlord is not certain which session the pane runs"; `Watch::observe` drops the flag, and the mutant that leaves approximate panes out survives.
- `from` can leave the configured board address while staying on the board's origin. Bundle Anyway: `boardLink` compares the raw text with `startsWith`, and the browser then normalises the address, so `…/agent-company/../other/path?x=1` gave the item `Back to the board` resolving to `http://127.0.0.1:17683/other/path?x=1`, and `%2e%2e/%2e%2e/elsewhere` resolved to `/elsewhere`; `SECURITY.md` says the address is used "only when it begins with the configured board address". Comparing `new URL(from).href` with the board fixes it and makes the separate origin comparison unnecessary. The consequence is small while the board's origin serves nothing but the workspace.
- Any identity that can read the state receives overlord's page address and the pane and state of every conversation's receiver. Valid but Defer: the credential of `worker-b` read `{"ws-open-a-task": {"host": "review", "pane": "%0", "state": "idle"}}` for a conversation of `worker-a`; agents on the same host can list panes by other means.
- A link stays or vanishes with the watch. Valid but Defer: `Watch::panes` returns nothing once the last observation is ten seconds old, so the first state after a pause of about twenty seconds carries no panes and the link and the header's state reappear on a later request; the guide says so for a page opened after a pause.
- `'unsafe-inline'` remains in the board's `script-src` (`server.rs:308`). Valid but Defer: the frame branch had removed it with a hash read from `index.html`, and the page still holds the commander's token.

### The way back

- The item's address comes from `from` only when it starts with the configured board address: of 27 values tried, look-alike hosts (`board.example.evil.example`, `board.example@evil.example`, a trailing dot, an explicit `:443`, upper case), a missing or doubled slash, backslashes after the scheme, a leading space, `javascript:`, `data:`, a protocol-relative address and a foreign address that contains the board's were all ignored, and the item then led to the board itself.
- With two `from` parameters the first decides, and a foreign first one is ignored.
- Accepted and harmless: a query or fragment after the board address, a doubled slash inside the path, and markup characters, which the browser encodes.
- The value reaches the page as a Svelte `href` attribute and a `title`; nothing writes it as markup.
- The board acts on no address: `+page.svelte` reads only the path to choose a board and a conversation, and no query or fragment.
- `OVERLORD_BOARD` accepts only `http://` or `https://` and then letters, digits and `-._~:/[]`, with a host, and gets a final slash; a query, a space, `javascript:` and an empty host are refused by the test.
- `/api/peers` now also answers `"board":"http://127.0.0.1:17683/agent-company/"` to whoever could already read that route: 200 without `Origin`, 403 with the board's `Origin`, 403 with `Sec-Fetch-Site: same-site`.
- History behaves as described at phone width: with a valid `from` the load pushed no list entry (2 to 3, state `null`) and one back returned to the board; with none, a foreign one or `javascript:` it pushed the list (2 to 4) and one back showed overlord's list; at desktop width nothing is pushed either way.

### The pane a conversation names

- `host` is the name overlord gives itself in `/api/peers`, read once and kept for the life of the server; `pane` and `state` come from overlord's session list; none of them is text an agent writes on the board.
- The page encodes them: a pane of `../../f/review?file=/etc/passwd&from=https://evil/#` became the single segment `..%2F..%2Ff%2Freview%3Ffile%3D%2Fetc%2Fpasswd%26from%3Dhttps%3A%2F%2Fevil%2F%23`, and a state word of `<img src=x onerror=alert(1)> [x](javascript:alert(1))` was drawn as text with no element beside the link.
- No test would notice the pane or the host going into the path unencoded.
- An agent cannot register a session id: `register` requires the commander (`generated.rs`, `Action::Register`).
- An agent that may create a conversation can route one to any registered session, and the link then names that session's pane, which is the pane its comments are already typed into; the link adds no authority.
- The match is exact equality with the session id overlord reports for a pane; a second pane with the same id removes the link, and a pane with an empty or longer id did not match.
- Left as it was before this work: whoever runs a registered provider session id in a pane is that session, for the link as for delivery, so an agent that resumes a stale registered id in its own pane becomes the pane the conversation names once the original is gone; this was reasoned and not run.
- The same-tab links apply to an `http(s)` reference an agent writes in a report as well, which used to open a new tab; the tab now leaves the board for that address and back returns.

### Mutants

Twenty-four mutants ran in scratch copies: overlord's against its whole Rust and TypeScript suites, ac's Rust ones against the conversation test with up to three attempts because of the race, and the page's against the whole `workspace.spec.ts`; 12 were killed.
Survivors, verbatim:

- L1: boardLink: the origin comparison is removed, the prefix alone decides
- L6: board(): userinfo is accepted in OVERLORD_BOARD (https://board@evil/)
- L7: /api/peers never carries the board
- L8: App.svelte pushes the list entry even when opened from the board
- L9: the daemon reads another variable name, so OVERLORD_BOARD is ignored
- L10: boardLink: an address that only resolves under the board after normalising is the only kind refused (raw prefix kept, so ../ still returns)
- M2: shown: a pane whose session id merely starts with the registered id matches
- M5: watch: an observation of any age is still shown
- M7: watch: a pane overlord marks approximate is left out
- W1: terminal link: the pane goes into the path unencoded
- W2: terminal link: the host goes into the path unencoded
- W5: terminal link is drawn from the first pane in the state when the thread has none

Killed: L2 any address of the board's origin returns, L3 the item leads to a refused `from`, L4 a query in `OVERLORD_BOARD`, L5 an empty host, M1 one or more panes shown, M3 the state word dropped, M4 the tag ignores the panes, M6 a session that is not the receiver, W3 `from` unencoded, W4 the file link without `from`, W6 Terminals without `from`, W7 the state word not drawn.
L10 is worded badly: it adds acceptance of a `../` address that the code already accepts, so it shows only that no test names such an address.

### Less but better

- The state word: one field in the watch's tuple, in the state and in `ThreadPane.svelte`, two test assertions and a clause of the guide; dropping it removes most tag changes.
- The origin comparison in `boardLink` (5 of its 20 lines) decides nothing the prefix does not, as L1 shows; one comparison of the normalised address replaces both and closes the `../` case.
- The Lean `shown` with its theorem (7 lines, 9 generated) restates `matching == 1`; the existing `receiver` rule already separates none, one and several panes and knows the approximate case.
- The pane watch (7 Lean lines, 9 generated, about 32 in `store.rs`, 9 for its thread in `server.rs`) is a second two-second poll of overlord beside the delivery tick, and the source of the race and of the vanishing link; it stays only because the tick asks overlord when a delivery waits.
- The `install.sh` pass-through of `OVERLORD_BOARD` is 6 added and 3 changed lines in the shape of the three settings beside it.
- A test through `build_http` and `/api/peers` with the variable set would kill L7 and L9 in fewer lines than a second unit test.

### Not checked

- A real phone, the live services, the tailnet names and HTTPS, Firefox and Safari.
- How often state words flip on the live overlord, since it was not contacted; the cost above is size per flip, not a measured rate.
- The Lean build, since `lake` is not installed here, so `generated.rs` was taken as emitted; and the full `make verify` of either repository.
- The test's failure rate on another machine or a release build.

### Dispositions

Main accepted the verdict; ac `overlord/links` after `d50da56` and overlord `board-link` at `bcde487` answer it as follows.

- State tag and state word: the word is gone from the state and the post-it, and the tag is built from the conversations' chosen panes only; the conversation test flips the state word and session of the listed panes and requires 304.
- Racy test, approximate pane and survivors M2, M5, M7, W1, W2 and W5: answered in `3e411ff` as the record's note says; the choice goes through the `receiver` rule, `shown` is deleted, the observation is forgotten once no page has asked for ten seconds, and `AC_OVERLORD_PAGE` must be an exact origin or the server does not start.
- `from` leaving the board path: overlord compares the address as the browser resolves it against the board address, the origin comparison is gone, and its test names `../`, encoded dots and backslashes after the scheme (L1, L10).
- Survivors L6 to L9: tests name userinfo in `OVERLORD_BOARD`, the variable reaching the `/api/peers` answer through the function the daemon builds it with, and the rule that a terminal opened from the board gets no list entry; the call of that rule in `App.svelte` is observed in the browser run and not pinned by a test.
- `install.sh` pass-through: removed; a host sets the variable in its unit.
- The `/view/` read through a null origin: not changed here; it is overlord's, older than this work, and stays open.

Deferred, and known limits of what ships:

- Any identity that can read the state sees overlord's page address and the pane of every conversation's receiver.
- `'unsafe-inline'` remains in the board's script policy.
- An `http(s)` reference an agent writes now opens in the board's tab.
- The pane watch is a second two-second poll of overlord beside the delivery tick, running while a page has asked within ten seconds.

### The frame, before it was dropped

The frame version was overlord `frame-ancestor` at `6940f95` and ac `frame/spike` at `a5a7e1b`, both deleted since.

- The grant held: with the dashboard framed, 21 kinds of call from the framing page (fetch with and without CORS and credentials, simple and preflighted `POST` to `/api/keys`, `/api/terminal-create` and `/api/file`, `sendBeacon`, forms, `EventSource`, `WebSocket`, an image, a script, a null-origin `POST`) were refused with 403 or blocked by the browser, nothing was typed and no file was written.
- The page could not read the frame (`contentDocument` was `null`, `location.href` threw `SecurityError`), and seven `postMessage` shapes did nothing because overlord's two listeners compare `e.source` with their own child frame.
- The setting dropped wildcards, paths, `null`, `javascript:` and `x;script-src *`, and 14 kinds of response carried the rule without `X-Frame-Options`.
- What made it risky was what it accepted, not a hole: the framing page could point the frame at any pane or file, add further frames and draw over them, each steered tap on overlord's on-screen keyboard is one key, and "New window" and "New pane" are in the framed page, so a shell with no agent in between was reachable by taps alone; markup without script would have been enough to add or cover a frame, since `frame-src` named overlord's whole origin and inline styles were allowed.
- It had its own defects: the framed terminal was destroyed and loaded again after about twenty seconds without state requests (23 seconds replaced the frame, 8 did not), an HTML preview did not open inside the frame because `/view/` names only overlord's allowed origins as ancestors, and the mutant that added every frame ancestor to `allowed_origins` in `build_http` survived overlord's tests.
- Not framed, overlord's history was unchanged; framed, its Home and pane choice worked inside the frame and a pane chosen there added an entry to the shared history.
