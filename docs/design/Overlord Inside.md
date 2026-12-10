---
profile: design
---

This proposal asks how to make overlord an internal part of ac while retaining its useful terminal and giving ac the surrounding layout.
The commander must decide the integration and trust boundary before implementation; this note does not authorize a migration.
His latest terminal instruction says overlord need not remain unchanged, should be like an internal package, and should sit inside the product's style and layout, rather than simply being copied.
His original workspace comments `3c5c0b99-0015-452e-a456-65c325e8db3c`, `b2a73086-e3da-4fa8-b4c7-9bb356b8025a`, `adfea0b9-6538-4a6d-9d82-3d205176b0a7`, `15bb4063-8a3f-448f-93eb-1e4132db912c`, and `0ff5428f-ea77-4467-8da1-56da77bcca31` preserve the fuller request.

## Existing practice

[End Picture](<End Picture.md>) describes the present arrangement and its earlier link-based recommendation, which this new instruction asks us to reconsider.
Today ac and overlord serve separate applications at separate browser origins, with same-tab links to a terminal or file and a return address; the deployed settings and capabilities are described in [the workspace guide](../../web/Workspace.md).
The ac controller also calls the overlord daemon through `AC_OVERLORD` for delivery and terminal creation, independently of the browser link.
Overlord's Svelte frontend is embedded in its Rust daemon and has no library entry; its router, root-absolute paths, peer addresses and service worker make a path proxy more than a routing change.
The [end picture](<End Picture.md>) records the earlier inspection at overlord revision `fe53c9c`; these implementation details should be rechecked before migration.
The legacy orchestration board and ceal atlas are described in that note: the board supplies information density and the atlas demonstrates shared components, but neither already embeds overlord as a package.

The desired product has ac's own layout and style around imported overlord components, including the terminal, keyboard, session list and file explorer.
Ac owns and adapts that internal code for its product, rather than requiring changes to upstream overlord.
The commander described an overlord-like left sidebar with Decisions and Goals, a whiteboard on the right, an atlas at a URL, and no gratuitous login transition.
Terminal mode should retain overlord's strengths, while the board uses its restrained visual system, light mode, efficient space and the legacy board's Tufte and Few information design.
The mobile keyboard, file explorer and preview should also be usable from the board, with a convenient return from a post-it's temporary terminal.
A goal opens its own whiteboard and its threads remain visibly grouped; semantic zoom is optional where separate modes fit better.
Keyboard lag and dropped input need measurement and improvement, not an assumption that extracting the component fixes them.

## Comparison

Repository packaging and runtime placement are separate decisions: an npm workspace can coexist with any source ownership choice, and neither npm nor a monorepo alone creates a shared UI or a security boundary.

| Option | Capability and tradeoffs | Evidence |
|---|---|---|
| In-tree packages, with imported overlord history or a maintained subtree | One ac checkout and coordinated changes to shell, extracted frontend and Rust crates; extraction, build integration, license attribution and conflict resolution become ac's work. | Keep a traceable upstream remote and split portable commits or subtree changes into upstream PRs; integration-specific changes stay here. |
| Git submodule | Retains a separate upstream repository and clear revision pin; recursive checkout, two commit flows, coordinated releases and cross-repository refactors cost more, and local shell changes still need an exposed component API. | Portable changes can be made directly on an upstream branch, subject to maintainer review. |
| npm workspace with an overlord UI package | Shares Svelte components, tokens and versions with ac's frontend and permits one build; it does not package the Rust daemon, and extracting its app-coupled components, router and assets is necessary. | A workspace package can live in a subtree or submodule; upstream contribution depends on where its source and history live. |
| Move the whole overlord repository into ac | One owner can refactor frontend and daemon together and preserve history through a repository import; increases ac's build and release scope and makes later upstream synchronization a deliberate maintenance job. | Upstream remains possible through remotes and extracted patches, but diverging structure increases porting cost. |
| Keep two apps and links | Cheapest now and preserves today's origin separation; it leaves separate layouts and cannot share the keyboard in the board. | Existing separate upstream workflow remains. |

Recommendation: start with a traceable in-tree import or subtree and an npm workspace for extracted UI, retaining the upstream history and license; confirm the exact import mechanism after inspecting current upstream and licensing.
A submodule is preferable if regular independent upstream releases prove more important than fast cross-boundary refactoring.
No option guarantees upstream acceptance, and copying files without history would make attribution and later patch selection harder.

## Runtime and trust

Keep a daemon on each machine initially: it owns that machine's tmux panes, local processes and terminal operations, while ac owns the durable company records and decisions as described in [Extension Structure](<Extension Structure.md>).
The ac shell can select a machine and use a narrowly authenticated gateway to its daemon; define the machine identity, transport, authorization and failure behavior before exposing cross-machine operations.
Alternatively, fold daemon functions into the ac server, but that requires an ac runtime on every machine or a new remote execution protocol, couples releases and broadens the server's privileges.
A single central server cannot access a remote machine's local tmux merely by absorbing Rust code.

Today ac's browser origin is excluded from overlord's allowed origins, so a board script cannot directly call the raw key endpoint; ac can still submit recorded comments that its server delivers to an agent.
Putting terminal code and the board in one origin removes that browser-origin isolation: a compromised board script could use whatever terminal authority the same page holds.
A proxy alone does not restore the boundary, and an allowed origin, CORS or a hidden button is not user authorization.
A same-origin design therefore needs authenticated per-user and per-machine authorization, an explicit short-lived terminal capability scoped to a selected pane and operation, server-side validation on every key or websocket action, and protection against cross-site requests and websocket origin abuse.
Keep daemon credentials server-side, restrict daemon access to authenticated gateways, validate destination and pane ownership, expire and revoke capabilities, and record terminal-opening and authorization events without logging typed secrets.
Harden script execution with a nonce or hash based CSP without unsafe inline scripts and safe rendering, and test XSS, unauthorized pane access, replay, cross-origin requests and stale capabilities at the real HTTP and websocket boundaries.
These controls reduce exposure but cannot make a compromised script in an actively authorized page equivalent to the old separate-origin boundary; preserving that stronger boundary requires a separately isolated terminal origin or equivalent isolation.
Tailnet identity is not by itself proof that every script on a shared origin is entitled to type, and the current workspace-only tailnet login assumption must be reviewed before serving terminal routes there.

## Upstream and divergence

Import overlord into ac with its upstream revision, history where practical, and license attribution recorded so the common base and later differences remain traceable.
Ac owns the imported package and may reshape it for its shell, including components, layout, styling and interfaces, without asking upstream to accept those changes.
Keep ac-specific adaptations in identifiable commits or a maintained patch series, separate from general fixes, and record the upstream base and the reason for substantial local divergence beside the package.
Offer a general fix upstream only when it is independently useful there, with its own reproduction and tests; a dropped-keystroke fix is a candidate, while ac-specific navigation stays local.
Upstream acceptance is not required for ac to use a fix, and a rejected or unsubmitted change remains maintained here.
Review upstream releases and security fixes when they are published, and also before a planned integration or dependency upgrade; do not automatically replace ac's package on every upstream commit.
Select a tested upstream revision when it contains a relevant security fix, bug fix or capability, then compare it with the recorded base, import or cherry-pick the useful changes, and reconcile local adaptations explicitly.
Run the package, terminal authorization and phone keyboard checks on the combined result, update the recorded base and divergence notes, and retain the prior revision for rollback.
If upstream changes conflict with ac's product direction, keep the ac behavior and document the skipped change and reason rather than assuming upstream is authoritative for ac.

## Smaller alternative

A linked terminal with a shared color palette is the smallest change and can retain the current boundary, but it does not deliver the requested internal package, shared layout or board keyboard.
An iframe can retain origins, but it needs explicit framing policy and leaves distinct app navigation and an overlay risk; it is a possible security fallback, not the recommended package architecture.

## Rule placement

This design introduces or changes no decision, transition or selection.

## Recommendation

Any implementation must separately specify authorization, pane selection and lifecycle rules in their owning contracts and place modelable decisions in Lean, concurrent behavior in TLA+, and browser or network boundaries under integration tests.

First extract a small Svelte package with the actual overlord sidebar, tokens and mobile keyboard, adapting them under ac ownership of the layout and style, and expose explicit inputs and callbacks instead of importing its app root.
Adapt its text, key and composition callbacks to the existing composer and verify IME behavior and editor semantics.
Compose it inside an ac-owned shell and retain per-machine daemons; do not promise direct terminal input until the authorization design and tests above pass.
Keep ac-specific integration, layout and styling changes in ac, and offer corca-ai only fixes that benefit overlord and other users, such as a verified dropped-keystroke fix.

1. On a phone, open one ac URL and see the real shared sidebar or rail, Decisions and Goals navigation, a board pane, and the real overlord keyboard attached to the ac post-it composer, using its existing submission controls; label terminal input and cross-machine access as not yet connected.
2. Measure keyboard latency, dropped input and typo rate on the commander's phone, compare with current overlord, and fix observed regressions; verify light mode and an addressable atlas using the same components.
3. Extract the terminal, file explorer and preview behind stable interfaces, retaining their existing per-machine daemon API; establish authenticated and scoped input before enabling a real pane.
4. Connect a post-it to an authorized temporary terminal and back, then add other machines and progressively replace the separate app navigation after phone and security verification.

## Decisions for the commander

1. Which import mechanism and daemon placement should implement the established ac-owned internal package? Recommended: a traceable in-tree import or subtree and per-machine daemons, without inventing remote tmux access.
2. Is the reduced same-origin isolation acceptable after the scoped authorization and browser hardening above, or must raw terminal input keep a separate isolated origin? Recommended: retain isolation for live input until the alternative has a reviewed threat model and boundary tests.

## Acceptance

The commander can judge the first shell on his phone, including the sidebar, board and real keyboard in the post-it composer, while the page clearly indicates that no live terminal is connected.
A later live-input release must demonstrate permitted input to the selected pane, refusal for another pane or expired capability, cross-origin and websocket rejection, and an easy return to the originating post-it.
