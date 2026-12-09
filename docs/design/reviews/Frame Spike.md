Independent security and correctness review of the frame spike, step 1 of the [end picture](<../End Picture.md>), after its [design review](<End Picture.md>).

## Frame spike

One fresh reviewer examined overlord `frame-ancestor` at `6940f95` against `ac` at `d8f061b`, and ac `frame/spike` first as `8b0f11f` with its uncommitted pane watch and then as `a5a7e1b` against `origin/main`.
The verdict is that the ancestor grant holds and the spike needed changes before it could ship: the grant lets the framing origin show the dashboard and call or read nothing through it, while five findings below are defects of the spike or of what it stands on.
Both branches were deleted during the review and the slot moved to `overlord/links` at `7103795`, which turns the frame into same-tab links; that replacement and overlord `board-link` at `8e91810` were not reviewed.
Each finding says whether it survives into the link variant.
Fresh-Eye Satisfaction: parent-delegated.
Everything ran in throwaway daemons on ports 17577 to 17583 with their own store, home, runtime directory and `tmux -L frame-review` server, against a stand-in that types nothing; no real pane received input and the services on 4817 and 7378 were not contacted.
The browser was headless Chromium from the main checkout's Playwright, at 127.0.0.1 on different ports, which is same-site and cross-origin as the live pair is.

### Findings by consequence

- Any page in the commander's browser can read a file through overlord's `/view/` route, with or without the grant. Act Before Ship, in overlord: `check_access` admits a `GET` of `/view/` or `/ext/` whose `Origin` is `null` (`src/daemon/routes.rs`, `sandbox_view`, the same on `ac`), and `handle` answers those paths with `Access-Control-Allow-Origin: *`; from `http://localhost:17581`, which is cross-site and no ancestor, a `sandbox="allow-scripts"` frame fetched `/view/0/tmp/frame-review/files/secret.txt` and posted back `null-origin read status 200: secret-file-content`. The limits are the file kinds and hidden-path guard of `src/files.rs`, a pane number, and reach to overlord under the commander's tailnet login. The board's own page could not do it, because its policy blocked the same attempt (`no answer (blocked)`). Survives: it is independent of the frame.
- The framed terminal is torn down and loaded again after any pause in state requests longer than about twenty seconds. Act Before Ship: with the conversation open, 23 seconds without `/api/state` requests replaced the marked frame element (18 of 20 samples) and caused one new overlord document load, while 8 seconds caused none; `Watch::panes` returns no panes once the last observation is ten seconds old, so the first state after a pause carries none and the next one brings the pane back. A phone tab that was in the background does this on every return and loses whatever the frame held. `web/Workspace.md` says a page opened after a pause shows the frame later, and does not say an open one is destroyed. Survives as the link vanishing and returning.
- A pane overlord marks approximate is shown. Act Before Ship: with `state_approx: true` on the one matching pane the state still carried `{'ws-open-a-task': {'host': 'review', 'pane': '%0'}}` and the frame stayed, while delivery refuses that pane as `Receiver::Approximate`, "overlord is not certain which session the pane runs"; `Watch::observe` keeps only the session id and the pane. Survives: `overlord/links` still drops `state_approx`.
- The spike's own Rust test is racy. Act Before Ship: `a_conversation_shows_the_one_pane_of_its_receiver_and_the_state_tag_follows_it` failed 4 of 18 unmutated runs at `command_test/idle.rs:208` with `left: 200, right: 304`, and twice more on the first attempt of mutants that otherwise pass. The likely cause, inferred and not proven, is that the pane watch and the delivery tick are two two-second loops that each change the tag after one change of panes. Survives: the test and line are unchanged at `7103795`.
- An HTML preview does not open inside the board's frame. Bundle Anyway for the frame, moot for links: overlord's `/view/` HTML and `/ext/` responses name only `allowed_origins` in `frame-ancestors` (`src/daemon/files_api.rs`, `serve_view`), and that rule is checked against every ancestor; the frame at `/t/review/0?file=/tmp/frame-review/files/page.html&preview=1` logged "Framing 'http://127.0.0.1:17577/' violates the following Content Security Policy directive: \"frame-ancestors 'self' http://localhost:17577 http://127.0.0.1:17577\"" and showed an error frame, which would have broken step 4's preview.
- The tests do not pin the daemon's wiring of the grant. Bundle Anyway: the mutant that adds every frame ancestor to `allowed_origins` in `build_http` survives, because the test builds `Http` by hand, so the acceptance's "overlord's allowed origins do not contain ac's, checked by overlord's own test" is not checked where the daemon builds them; the survivors are listed under Mutants.
- Any identity that can read the state receives overlord's page address and the pane of every conversation's receiver. Valid but Defer: the credential of `worker-b` read the pane of `worker-a`'s conversation; agents on the same host can list panes by other means. Survives.
- `'unsafe-inline'` is back in `script-src` at `7103795` (`server.rs:308`). Valid but Defer: the design removed it because of the frame, and the page still holds the commander's token.

### The ancestor grant

- Every call from the ancestor origin was refused: with the dashboard framed at `/t/review/0`, 21 attempts from the framing page reached no route, the pane never contained the typed word and no file was written.
- The server answered 403 to a no-cors `GET` of `/api/sessions`, `/api/file`, `/api/screen` and `/api/live`, to a simple `POST` of `/api/keys`, `/api/terminal-create` and `/api/file` with and without credentials or a referrer, to `sendBeacon`, to a form `POST` (`origin=http://127.0.0.1:17581`), to a form `GET`, and to a `POST` from a null-origin frame; fetches with CORS, the JSON `POST` with its preflight, `EventSource` with and without credentials and a `WebSocket` failed in the browser, and an image and a script were blocked by the browser.
- Overlord has no websocket route; `/api/live` is an event stream, refused by `Origin` when the page asks with CORS and by `Sec-Fetch-Site: same-site` when it asks without; overlord sets no cookie, so same-site adds nothing.
- The refusal of a request that carries no `Origin` rests on `Sec-Fetch-Site`, which `curl` showed (200 with neither header, 403 with `same-site`); a browser that omits that header would let a framing or any other page open `/api/live` or touch `/api/sessions?active` unread, which is older than the spike and was not run in such a browser.
- The page cannot read the frame: `contentDocument` was `null` and `location.href` threw `SecurityError`.
- Messages do nothing: seven `postMessage` shapes left the frame unchanged, and overlord's two listeners compare `e.source` with their own child frame (`ExtPreviewFrame.svelte`, `Preview.svelte`).
- The page can point the frame at any overlord address, as the design accepted: another pane (`/t/review/1`), any file as `/f/review?file=…` or `/t/review/0?file=…`, the list, and `/design`; `/api/file` and `/api/sessions` as the frame's address answered `{"error":"cross-site request"}`.
- A non-ancestor origin was refused the frame: "Framing 'http://127.0.0.1:17577/' violates … \"frame-ancestors 'self' http://127.0.0.1:17581\"".
- The setting's parsing is safe: an entry needs `http://` or `https://` and then only letters, digits and `-.:[]`, so `*`, a path, `null`, `javascript:` and `x;script-src *` are dropped and the value is lowercased; `https://a:b:c` and `https://.` pass and match nothing.
- The rule is on every response that passes `add_security_headers`: 14 kinds, among them 404, 421, 403, `/sw.js`, the manifest and `/api/` answers, each sent `frame-ancestors 'self' <ancestors>` and no `X-Frame-Options`.
- Three kinds differ and all are older than the spike: the `/api/live` stream sends neither header, `/view/` of a file that is not HTML and `/ext/` send no frame rule (any site framed `/view/0/…/secret.txt`), and `/view/` HTML names the allowed origins only.

### The board's side

- `'unsafe-inline'` was gone from `script-src` on every kind of response of the spike: the page, an asset, 401, 404 inside and outside `/agent-company`, 405 and the API.
- Inside the page an injected inline script and `eval` did not run, and `fetch`, `WebSocket`, an image, a `<base>` and a frame of another origin were refused by the policy.
- What remains: `style-src 'unsafe-inline'`; no `form-action`, so a form `POST` to overlord left the page and overlord answered 403; `frame-src` names overlord's whole origin, so any path may be framed; and the frame is given `clipboard-read; clipboard-write`.
- A script in the board page could repoint the frame, add further overlord frames and draw over them, and each steered tap on overlord's on-screen keyboard is one key, with "New window" and "New pane" in the framed page; that is the risk the design accepted, and it reaches a shell with no agent in between by taps alone.
- Markup alone, without script, would be enough to add an overlord frame or cover one, since `frame-src` and inline styles allow it; removing `'unsafe-inline'` from `script-src` does not cover that.
- No injection was found: a comment body holding `<script>`, an `<iframe>` of overlord and a link rendered as text (one frame in the page, no script, no extra link), wiki HTML passes `ammonia` (`wiki/view.rs`), and a pane id of `../../f/review?file=/etc/passwd#` from overlord became the single segment `..%2F..%2Ff%2Freview%3Ffile%3D%2Fetc%2Fpasswd%23`.
- The only requests to overlord not made by the frame's own document were the ones this review injected.
- By reading and not run: an `AC_OVERLORD_PAGE` the policy rejects leaves `frame-src` out while the state still carries `overlord` and `panes`, so the page would draw a frame its own policy blocks; a value ending in `/` passes and yields `//t/`; and the script hash is read once at start, so assets rebuilt in place need a restart, which `ac workspace upgrade` does.

### The pane choice

- An agent cannot register a session id: `register` requires the commander (`generated.rs`, `Action::Register`).
- An agent that may create a conversation can route one to any registered session, and that conversation then frames that session's pane; this is the pane its comments are already typed into, so the frame adds no authority, only a title the commander might misread.
- A second pane that reports the same session id hides the frame (`two` matching panes gave no frame), which is a denial and not a redirection.
- The match is exact equality (`generated::runs`), and no test would notice a prefix match.

### History

- Not framed is unchanged: on a narrow screen a direct load of `/t/review/0` gave length 3 and state `{"detail":true,…}`, and one back gave `/` with `{"list":true}`; on a wide screen there is no push.
- Framed on a narrow screen there was no push (top history 3 before and after, frame state `null`).
- Overlord's own navigation works inside the frame: Home showed the list in the frame with the board untouched, choosing a pane there added one entry to the shared history (2 to 3), and one browser back then moved the frame to the list and not the board.
- In the first snapshot opening a conversation on the board pushed nothing, so one back from the post-it left the board; the board addresses merged later were not rerun.

### Mutants

Thirty-one mutants ran in scratch copies, each against overlord's whole Rust suite or its TypeScript suite, or against the spike's Rust test and browser test with up to three attempts because of the race above; 14 were killed.
Survivors, verbatim:

- O7: frame_ancestors accepts a wildcard host such as https://*.example
- O8: frame_ancestors accepts a bare scheme with no host (https://)
- O9: handle() passes no ancestors to the header function, so the setting does nothing
- O10: a request with no Origin and Sec-Fetch-Site: same-site reaches /api/ (the framing page's no-cors GET)
- O11: the daemon reads another variable name, so OVERLORD_FRAME_ANCESTORS is ignored
- O12: App.svelte pushes the list entry when framed too
- O13: frame_ancestors accepts an entry with a path
- O14: the daemon's allowed origins include every frame ancestor (build_http)
- A3: policy: AC_OVERLORD_PAGE accepted with any characters (directive injection through the value)
- A4: policy: AC_OVERLORD_PAGE accepted with a path
- A7: shown: a pane whose session id merely starts with the registered id matches
- A9: watch: an observation of any age is still shown
- W2: address puts the pane into the path unencoded
- W3: address puts the host into the path unencoded
- W4: the frame is given microphone and camera beside the clipboard
- W5: the link to overlord keeps the opener and referrer
- W6: the terminal is drawn for a thread that is not the open one (first pane in the state)

Killed: O1 any characters after the scheme, O2 case kept, O3 `X-Frame-Options` still sent, O4 `'self'` dropped, O5 an ancestor counts as an allowed origin in `allowed_origin`, O6 an unlisted `Origin` refused on pages only, A1 `'unsafe-inline'` back, A2 `frame-src` with `*`, A5 no script hash, A6 one or more panes shown, A8 a session that is not the receiver, A10 overlord asked whether or not a page asked, A11 every thread gets the first pane, W1 the pane keeps its `%`.

### Less but better

- Overlord's `test_http` fills 13 fields of `Http` by hand in 26 lines and misses O9, O11 and O14; one test through `build_http` with the variable set would be shorter and kill all three.
- `allowed_origin` and the widened `check_access` (about 13 changed lines in `routes.rs`) exist for that test's reach.
- The Lean `shown` with its theorem (7 lines, 9 generated) restates `matching == 1`; the existing `receiver` rule already separates none, one and several panes, and using it would have applied the approximate rule too.
- The pane watch (7 Lean lines, 9 generated, 30 in `store.rs`, 9 for its thread in `server.rs`) is a second two-second poll of overlord beside the delivery tick, needed only because the tick asks overlord when a delivery waits; it is the source of the reload and of the race.
- The Enlarge button is about 5 of `Terminal.svelte`'s 19 lines, 3 test lines and one sentence of the guide; the phone needs it for the keyboard to fit, so it stays if the frame does.
- The `install.sh` pass-through is 6 added and 3 changed lines in the shape of the three settings beside it; a unit drop-in would replace it, at the cost of a setting that installs unlike its neighbours.

### Not checked

- A real phone: iOS Safari's keyboard inside the frame, its back button, and its treatment of a background tab.
- The live services, the tailnet names and HTTPS; whether a browser's private-network rules stop a public site from the `/view/` read; Firefox and Safari.
- The Lean build, since `lake` is not installed here, so `generated.rs` was taken as emitted; and the full `make verify` of either repository.
- Overlord's two `files::tests` failures seen once came from this session's temporary directory lying under a hidden folder, and passed with `TMPDIR` under `/tmp`.
- The link variant on `overlord/links` and `board-link`, including its `from` address.
