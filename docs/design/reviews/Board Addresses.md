Review of the change that gives boards and conversations addresses, described in the [workspace guide](../../../web/Workspace.md) and planned as step 2 of the [end picture](<../End Picture.md>), at its shipment boundary.

## First revision

One independent reviewer read commit `019547b` on branch `board/addresses` and said to ship with changes.
The branch moved to `39357c4` during the review; its address logic in the page and the server differs from `019547b` only in one closure's type annotation, and nothing below was run again on it.
The work was done in a scratch copy outside the slot, with a throwaway server on port 4931 and its own store and runtime directory, and the copy was purged afterwards.
The unused `opens` definition and the malformed percent-encoding case were excluded at the delegator's request.

### Server

No finding in the server fallback.
Seventy-three requests were sent with a browser's navigation `Accept`, `*/*`, an image `Accept`, JSON and none.
Every `200` body was `index.html` or an existing asset; `..`, `%2e%2e`, `%2f`, `%5c`, a double slash and `%00` paths, including ones aimed at `commander.key` beside the store, returned the page for an HTML request and `404` otherwise.
`HEAD` on a deep address returns the page's headers; `POST`, `PUT`, `DELETE` and `OPTIONS` return `405`.
At the initial review every response, the fallback included, carried `cache-control: no-store`, the content security policy, `x-frame-options: DENY`, `nosniff` and the referrer policy.
`/agent-company/api/state` without a credential still returns `401`; `/agent-company/api/identity` returns the credential only with the tailnet login and source headers and `403` when `Sec-Fetch-Site` is `cross-site`, as before.
The `Accept` test is a substring match, so `text/htmlx` and `text/html;q=0` receive the page; a browser's script, style, image and `fetch` requests send no `text/html` and receive `404`, which is the property that matters.
The fallback response has no `ETag` or `Last-Modified` and adds `charset=utf-8`, unlike `/agent-company/`; with `no-store` nothing depends on that.
The page is read once when the server starts, so assets rebuilt in place under a running server leave deep addresses on the old page; an upgrade installs a new release directory and restarts, so only a development server sees it.

### Findings, by consequence

- The **Agent Company** link in the header leaves the address and the view disagreeing. With a conversation open, a click moved the address to `/agent-company/` and the history from 9 to 10 entries while the conversation stayed open; the next changed snapshot pushed the conversation's address again, entry 11. A reload or a copied link in between loses the place. SvelteKit's router handles that link, and the page's address effect runs only when its own state changes. Act Before Ship: the link clears the selection as `visit` does, or the page reads the address after that navigation.
- Six of twenty-one mutants survive `web/tests/addresses.spec.ts`, listed below; the two that matter are a push on every changed snapshot and a stale address that is pushed over, not replaced, since both are history defects the change exists to prevent. Act Before Ship for those two: count `history.length` across a changed snapshot and after a stale-board link.
- A conversation that moves to another board while open pushes its new address, so one press of back lands on the stale address, is corrected in place and shows the same conversation; the press does nothing. Observed with a patched snapshot; `threads.rs:174` shows a target can change. Valid but Defer: replace, not push, when only the board of the open conversation changed.
- A conversation that leaves the snapshot while open closes with no notice and pushes the board's address; one that arrives after its address was judged not found stays not found until reload, since the address is read once per landing. Observed with a patched snapshot. Valid but Defer.
- `/agent-company/api` and `/agent-company/api/` return the page to an HTML request, where `origin/main` returns `404`; the catch-all covers only paths below them. `/agent-company/index.html`, a normal page on `origin/main`, now shows the not-found notice. Valid but Defer.
- The snapshot's new `board` field per conversation is redundant with the page's `targetKey`: replacing `selectedThread.board` with `targetKey(selectedThread.target)` passes the test, and `arrive` and the board addresses already use `targetKey`. The key is therefore defined twice, in Lean and in the page, and the page mixes them. Act Before Ship or state why: either the page uses only the served key, or the field, the Lean `board`, its emitted Rust and the `types.rs` rewrite go, about 30 lines.
- Every id that reaches an address is a request key of ASCII letters, digits, dots, underscores and hyphens: ten session ids outside that set were refused, and document ids pass `validate_key`. `encodeURIComponent(...).replaceAll('%3A', ':')` therefore changes nothing today, and `root + place.join('/')` is equivalent. Over-Worry either way; a session named `..` gave `/agent-company/session:../ID`, which opened and reloaded correctly.

### Page behaviour observed

Back and forward through level 0, a board and a conversation restored each view and never changed `history.length`.
Opening the open conversation again and pressing Escape twice pushed nothing extra.
Three changed snapshots, and two polls whose `ETag` always changed, added no history entry.
`session%3Afixture-codex/ID` opened the conversation and was rewritten with the colon; extra segments and a wrong board segment were corrected; `/agent-company/main` became `/agent-company/`.
A deep address opened without a credential kept its place through the access key form.
An old `ac.canvas` holding `selected` and `target` was ignored at `/agent-company/` and rewritten as `{"depth":"evidence"}`; `depth` is the only key left, and step 3 of the end picture removes it.

### Mutants

Killed, fourteen: stale board not resolved; replace instead of push on selection; no `popstate` listener; never lost; `selected` and `target` written to `ac.canvas` again; colon left encoded; lost guard removed; board address not visited; missing conversation on a known board not lost; page for any `Accept`; page whenever an `Accept` header exists; no API catch-all; served board always `main`; no fallback page.
Survived, verbatim:

- `if (!lost) history.replaceState(history.state, '', address);` removed from `arrive`.
- `|| address === location.pathname` removed from the push effect.
- `.map(decodeURIComponent)` removed from `here`.
- `onclick={() => lost = false}` removed from **Go to the boards**.
- `else { selected = ''; target = { kind: 'main' }; }` replaced by `else if (found) visit(found.target);`.
- `accept.contains("text/html")` replaced by `accept.contains("html") || accept.contains("json")`.
- `[selectedThread.board, selectedThread.id]` replaced by `[targetKey(selectedThread.target), selectedThread.id]`, an equivalent mutant and the evidence for the redundancy above.

### Size

At `019547b` against `origin/main`: Lean 25 added, emitted Rust 11, handwritten Rust 32 added and 8 removed, page source 29 added and 6 removed, browser tests 53 added and 2 removed, documents 5 added and 1 removed.
The end picture budgeted web 60, Rust 15 and Lean 15 for this step.

### Not checked

Tailscale Serve was not exercised, so that it passes `:` and `%3A` in a path unchanged is unverified; the colon is never in the first path segment, and the page accepts both forms.
Nothing was judged on a phone.
`make verify`, the Lean build and generated freshness were not run; web lint and the Svelte check passed in the scratch copy.

### Dispositions

The delegator accepted the first four findings below and deferred the rest, and the revision after `39357c4` answers them as follows.

- Header link: accepted; the **Agent Company** link now clears the selection and the notice, so the address effect moves to `/agent-company/` with the view, and the test clicks it with a conversation open.
- History pins: accepted; the test counts `history.length` across a changed snapshot at level 0 and across a stale-board link, and the first fails with `|| address === location.pathname` removed.
- Other survivors: the test now opens the board as `session%3Afixture-codex`, presses **Go to the boards** and asks for a deep address with `*/*` and `application/json`; the survivor that replaces the level 0 branch of `arrive` is left.
- Served key: accepted the smaller way; the `board` field, the Lean `board`, its emitted Rust and the `types.rs` rewrite are removed, and the page derives every key with `targetKey`.
- Moved conversation: accepted; when the address already names the open conversation the effect replaces, so a changed board leaves no stale entry, and since this also corrects a stale link, removing the replace from `arrive` is now equivalent for a conversation's address.
- Known limit, deferred: a conversation that leaves the snapshot while open closes without a notice, and one that arrives after its address was judged not found stays not found until reload.
- Known limit, deferred: `/agent-company/api` and `/agent-company/api/` return the page to an HTML request, and `/agent-company/index.html` shows the not-found notice; a route for the API root was tried and did not take those two paths from the static service, so it is not a one-line fix.
- Not pinned: the replace for a moved conversation has no test, since no operation in the fixture moves a conversation.

## Reopening the board on a phone

The workspace now negotiates compression for static files. Only a successful 200 JavaScript or CSS response under `/agent-company/_app/immutable/` can be reused by the private browser cache for one year.
This relies on the build giving changed bundles new URLs. The entry page, HTML fallback, release manifest, API responses and errors keep `no-store`.
The [address check](../../../web/tests/addresses.spec.ts) requests a built script with gzip and checks the fallback under a missing immutable script URL.

In an isolated two-conversation Chromium run at 390 × 844, with fourfold CPU throttling, 90 ms latency and 10 Mbps down, the second frame after the first enabled board button took 1143 ms cold and 1115 ms on return.
With compression and caching it took 831 ms and 488 ms. The 266717-byte page script transferred 84803 bytes cold and needed no transfer on return.
These are individual observations. They do not establish a device latency bound or measure keyboard response.
