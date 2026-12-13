---
profile: design
---

One store gathers several repositories under a single company view.
The [workspace contract](<../../crates/ac-cli/src/workspace/Workspace Contract.md>) describes the current repository records and host mappings.
The comparison below starts from the earlier single-repository implementation.
His words, in workspace comment `c43a623a-e044-4998-be4b-49af36fd479e` of conversation `ws-open-kept-page-style-20261209-task`: "ac 와 오버로드를 합친다면 당연히 타이틀, 파비콘, 알림 같은 것도 전부 통합. 원래 ac를 리포별로 구분시키려고 했는데 사실 오버로드는 모든 머신이니까 이것도 잘 설계해야 함. 지금 생각은 ac가 멀티 리포를 그냥 통합하는 한 레벨 줌이 더 있어야 할 것 같음."
He later specified: "푸시알림도 ac에 맞게 올라와야 함. 푸시알림을 오버로드에서 켤지, ac에서 켤지(완료 안된 포스트잇 댓글과 내가 할 결정 등)도 선택 가능해야겠고." (2026-12-10 terminal).
Main's reply proposed a top level, the company, above repository, whiteboard and post-it, with decisions and what needs him gathered there, and named the key choice: one store for all repositories, or one store per repository gathered from above.
This note answers that choice for the commander and for whoever builds it; it implements nothing and extends the [end picture](<End Picture.md>), whose levels 0 to 2 it shifts down by one.
ac was read at `a6dc4fe` and overlord at `d8f061b`; overlord facts come from a delegated reader, of which the push routes, the push URL, the service worker's click handler and the title were checked by the author, and "unverified" marks every claim nobody observed.

## Existing practice

What is keyed by repository today, under `crates/ac-cli/src` unless rooted.

| Thing | Keyed by | Evidence |
|---|---|---|
| Store | A folder the person chooses, one per `serve`, and one service per OS user reading one `workspace.env`; no record names a repository | `server.rs:48,64-65`; `deploy/agent-company-workspace.service:7-8`; "repositor" occurs 0 times in `workspace/types.rs`, `workspace/schema.sql` and `journal/spec/Workspace.lean` |
| Slug | `/agent-company`, fixed in the server and compiled into the page | `server.rs:105,132-134`; `web/vite.config.ts` `paths.base`; the operations guide calls it "the repository path" (`web/Workspace.md:182`) |
| Credentials | The store: `commander.key`, `administration.key`, `credentials/SESSION.key`; the commander's tailnet login is one setting of the service | `workspace/credentials.rs:31-40`; `server.rs:71-73` |
| Sessions and grants | The store; a worker's grant is scoped to its task's target, never to a repository | `workspace/worker/mod.rs:210-216` |
| Slots | The machine and user, `~/.cache/agent-company/slots`, for any repository a claim names | `slots/mod.rs:57-64,217`; [onboarding walk](<qualification/Onboarding Walk.md#another-repository>) |
| A worker's repository | The directory `ac worker start` runs in; the task does not name one | `workspace/worker/mod.rs:114` |
| Conversation archive | A store folder given to each command; captured input is one database per user with a `checkout` column per row | `conversations/mod.rs:80`; `conversations/context_hook.rs:19,108-112,164` |
| Areas file | ac's own `docs/Areas.yaml`, compiled into the binary, so every store shows ac's areas | `workspace/board/mod.rs:115-123` |
| Main links | The checkout the page was built in, guessed as the third ancestor of the assets folder | `workspace/links.rs:9-21` |
| Skills and hooks | Files committed in each repository: `.agents/skills/member`, `.claude/settings.json`, `.codex/hooks.json` | `workspace/worker/mod.rs:126`; onboarding walk |
| Verification | ac's `make verify`, named by the member skill; another repository has none unless a task names it | onboarding walk, step 22 |
| Delivery markers | The controller's endpoint, so controllers sharing a host keep separate markers | `workspace/delivery/Delivery Contract.md:48` |

So nothing is keyed by repository except by accident: the store and slug are one per service, and ac's own areas, links and skill are wired in.

Overlord shows every machine in one page by peers, not by a shared store: each machine runs its own daemon, the page asks its own origin for `/api/peers` and then fetches each peer directly (`routes.rs:248-256`, `web/src/protocol.ts:262-268`).
Its web push is per daemon: VAPID keys in `vapid.json` and subscriptions in `push-subs.json`, keyed only by the browser's endpoint, at most 16 (`src/push.rs:40-117`).
The daemon the browser subscribed to polls its peers and pushes `needs_you`, `error`, `idle` and `bell` with `{title, body, url, tag}`, where `url` is `/t/HOST/PANE` on its own origin (`src/push.rs:264-308,412-413`).
Its service worker focuses a window and navigates it to that URL, or opens one (`src/daemon/assets.rs:31-44`).
No route lets another process send a push: the POST routes are a closed list and `/api/push/test` sends fixed text (`src/daemon/routes.rs:227-245`); notifiers carry transitions out of overlord, never in.
Its title is `(N) Overlord`, N counting sessions that need the viewer (`web/src/App.svelte:484`), and its favicon gains a red dot when N is above zero.
ac's page is titled `Agent Company` with no count (`web/src/routes/+page.svelte:250`), and its favicon is already of overlord's family with the same dot while a decision waits (`web/src/favicon.ts`).

## Comparison

| Option | Capability and tradeoffs | Evidence |
|---|---|---|
| (a) One store; a repository record, named by goals and tasks, and a company level | The company level is the existing level 0 query, so decisions and needs-me gather with no new code; main's conversation with the commander, which belongs to no repository, has a home; one commander key, one login, one main, one controller, one watcher of overlord. Costs a field in the Lean model and the schema, an upgrade that files every existing goal and task under ac, a snapshot that grows with every repository (1,048,249 bytes on 2026-12-10, per the end picture) until the server filters by level, and one store whose loss stops every repository. | Grants are already task-scoped, so a worker of one repository gains nothing in another without a new authority dimension. |
| (b) One store and one server per repository; a thin company page gathering from each | Each repository's records and backups stand alone. Costs a service, port, Serve path, commander key, login setting and controller per repository, each controller polling overlord every 2 s; the gathering page needs a credential that reads every store; main is registered N times; a conversation about two repositories must pick one store; the base path must become configurable, which a SvelteKit build fixes at build time. | `server.rs:96-107`; `web/vite.config.ts`. |
| (c) One server serving several stores under several slugs, plus a company level in process | Keeps (b)'s separate stores with one service, port, login and watcher, and gathers without a cross-store credential. Still N commander keys and N registrations of main, the company conversation still has no store, and the server becomes a mount table of N writer locks and N controllers. | `server.rs:64` takes one writer lock per store. |

Common to all three, and not a reason to choose.

- Credential files stop no mistake: every agent runs as the commander's OS user and can read every store's keys ([workspace authority](<Workspace Authority.md>)), and a misread path already reached another worker's credential within one store (onboarding walk, the breach); separate stores isolate records, not authority.
- Slots and worker capacity are the machine's, as [worker sessions](<Worker Sessions.md>) counts them per host, whichever store a worker reports to.
- Machines are overlord's: ac never lists them; a store lives on one host and workers on others reach its endpoint over the tailnet, as worker sessions already says; a repository is a product, not a machine.

## Smaller alternative

Considered: a repository label on the page only, with a store per repository and no company level, the commander opening each slug.
Dropped because what he asked for is the level that gathers, and with N stores he would look in N places for the decisions waiting for him.
Considered: (c) with one store per repository but the company's conversations in ac's store.
Dropped because ac's repository would then be the company, and every cross-repository decision would read as ac's.

## Rule placement

| Rule | Lives in | Why a model cannot hold it | Remaining test |
|---|---|---|---|
| A task uses its own repository, then the mission's, then the home repository | Lean | | |
| Label cross-repository work and size the related board controls | Handwritten | The browser renders repository names resolved by the model and determines touch geometry. | At both widths check the work label, omit the home label and follow a related board button at least 44 pixels high. |
| Which address segment is a repository, a board or a conversation, and that a missing or stale repository segment resolves by the board to its current repository | Lean | | |
| The company level lists first the questions waiting for the connected identity, over all repositories, by the existing level 0 predicate | Lean | | |
| A worker's slot is claimed in its task's repository | Lean | | |
| A decision starts waiting for the commander or an agent adds a comment to an unfinished post-it; each enabled kind is eligible for a push | Lean | | |
| Each device has at most one selected ac route; event preferences and route selection determine its destination (proposed) | Lean | | Compare route and preference selection against the implementation, including disabled kinds. |
| Route switches and sends are ordered; an old-route send cannot begin after the switch commits | TLA+ | | The bounded one-device, one-event model explores switching, crashes and uncertain handoffs; tests cover the implementation boundary. |
| Enrollment, subscription, sending and opening the post-it | Handwritten | Browser subscriptions, push services and cross-service HTTP are outside the model. | Test authorization, origin and nonce checks, enrollment expiry, switching, uncertain responses and click navigation with both routes. |
| Reading a repository's checkout on this host from a per-host list and reading its areas file | Handwritten | Files and the host are outside the model. | One process test with two repositories in a fixture store. |

## Recommendation

Adopt (a): one store for the company, a repository record, and the repository as one zoom level between the company and its whiteboards.
The deciding reasons are that the commander's own conversations and decisions belong to the company, not to one repository, and that grants already scope work to a task, so one store adds no authority question while N stores add N keys and N mains.
The assumption most likely to change this is that one store stays fast enough; if the snapshot or the single writer becomes a measured bottleneck, the server filters by level first, and splitting stores is reconsidered only after that.

- A repository record holds a slug of `[a-z0-9-]` and its Git remote, made by the commander or by administration with a cited statement; each host maps slugs to local checkouts in a file under `~/.config/agent-company`, because a path is the host's fact and never the store's.
- Addresses nest: `/agent-company/` is the company, `/agent-company/REPO/` a repository, `/agent-company/REPO/BOARD/CONVERSATION` a post-it; the base path, the Serve handler and the build stay as they are.
- Today's `/agent-company/BOARD/...` keeps working, because a board segment holds `:` or is `other`, and a slug never holds `:` and is never `other`, `design` or `api`, and it redirects to its repository's address.
- ac's own slug is `ac`, not `agent-company`, so no address repeats the base; existing goals and tasks are filed under it by the upgrade, and main, sessions and documents stay at the company.
- The company level shows the decisions waiting for him first, then one rectangle per repository with its goals and areas inside, as a whiteboard holds post-its.

| Step | What the commander sees | Size | Deletes |
|---|---|---|---|
| 1 | A second repository, overlord's checkout, registered; `/agent-company/` shows its decisions and ac's together and a rectangle for each; a task opened for overlord starts its worker in an overlord slot from any directory | rust 120, lean 30, web 80, estimated and unverified | `slots::claim(Path::new("."))` in `ac worker start`, the compiled-in `Areas.yaml`, and the assets-path guess in `links.rs` |
| 2 | Each repository's areas, member skill and verification command read from its own checkout, and missing ones named on its rectangle | rust 60, web 20, unverified | The member skill's links into ac's own `AGENTS.md` and worker contract |
| 3 | A goal or task moved between repositories by one operation | rust 30, lean 10, unverified | Nothing |

Independent of the choice, and buildable first: step 2, the worker's repository from its task instead of the working directory, slots and capacity per machine, machines left to overlord, and everything below.
Step 1 lands after the board addresses already in flight, since it adds a segment to them.

### Title, favicon and notifications

The notification implementation follows the design below; actual phone receipt and switching remain for the commander to verify. The commander chooses on each device whether ac notifications use its overlord subscription or a separate subscription at the ac page. The routes are alternatives for ac events on that device. Switching away from overlord disables ac routing to that endpoint; it must preserve the overlord subscription and overlord's own notifications. Different devices may choose differently.

ac produces two independently enabled kinds of event: a decision beginning to wait for the commander, and a new agent comment on an unfinished post-it. The preferences apply regardless of route. Each notification identifies its event and carries the post-it address, so a tap opens that conversation. The command transaction captures new events when there are enabled devices. Capture failure is isolated from the workspace command and counted; a bounded outbox of 10,000 evicts oldest events on overflow and counts drops. Category activation cutoffs exclude events from before enrollment or while that category was disabled.

Enrollment uses an ac-origin device identifier and a commander-authorized settings request. For overlord, an ac page opens an overlord window with a fresh random, short-lived nonce. Overlord obtains its configured trusted ac origin, requires a user action to connect, and returns only the subscribed endpoint to that origin. ac accepts the reply only from the expected overlord origin and opened window with the matching nonce before expiry, then associates that endpoint with the device through the authenticated settings request. The nonce is single-use; cancellation, popup closure or expiry leaves the previously selected route intact. Browser storage loss creates a new identity and needs explicit recovery or removal of the old association; an endpoint is not proof of physical device identity across origins. The protected readiness check also requires the endpoint to be enrolled, web push enabled and the actual destination allowed; it is a point-in-time check, not a guarantee that settings or subscriptions will remain valid.

The switch prepares and validates the destination first, then atomically commits the selected route and preferences in ac's durable state. The sender serializes a device's route change with dispatch: after the switch commits it starts no new send to the old route. A send already accepted or in flight before the commit may still arrive afterward. It must be tracked through handoff, rather than also sending that event on the new route. Failed enrollment preserves the old route; a crash or lost response is recovered from durable selection and handoff state. Pending handoffs expire after 24 hours. The settings page shows the device’s retrying and uncertain counts, workspace-wide rejected, dropped, expired-uncertain and capture-failure counts, and missing subscription or transport errors.

The push service may accept a request while its response is lost, so exactly-once delivery cannot be guaranteed across that boundary. Use a stable event tag for retries on the same subscription so a platform that supports replacement can avoid stacking; this is not a cross-subscription deduplication guarantee. The dispatcher records uncertainty before attempting a handoff, retains ambiguous outcomes without automatic retry, and counts their expiry. A definite rejection is counted and retired; only a definite no-attempt or rate-limit outcome is retried. Verification must cover switching while a send is in flight, crash and lost-response states, and expiry and recovery of the handoff. The bounded TLA+ model checks one device and one event with two attempts; it does not prove Rust locking or push-service response classification. A crash after marking uncertainty but before sending can lose a notification. Actual browser delivery and tag replacement remain subject to the push service; the commander verifies receipt and switching on his phone.

The overlord route uses a local send API and service worker restricted to an authorized ac post-it address. The ac route has its own push subscription, sender and service worker. The external send API and enrollment bridge are changes to overlord and need an upstream pull request. The ac page provides a standalone web-app manifest and instructs iPhone and iPad users to add it to the Home Screen, open it there and allow notifications. Whether the overlord enrollment popup works in that installed context needs a phone check. The existing per-daemon endpoint-keyed subscriptions do not by themselves identify the same physical device across origins.

ac's title shows `(N) Agent Company` when N items need the commander's attention, following overlord's `(N) Overlord`; its favicon retains the shared visual family. The count must use the server's commander-facing attention semantics rather than inferring unread comments from browser state.

### One goal across repositories

A goal describes a result for the commander and has one home for navigation.
Each piece of work can name a different repository under [the repository rule](../../crates/ac-cli/src/journal/spec/Repository.lean).
An omitted repository on a new mission still resolves to `ac`.
The company can prioritize a goal once even though a repository-neutral mission identity remains an open design choice.
The [browser check](../../web/tests/repositories.spec.ts) exercises a board change and terminal work together.
Neither the work label nor its address changes the worker's permissions.

Registering a repository establishes identity and the host maps a checkout.
Discover local instructions, tools, checks and deployment conventions there before asking for additional configuration.
Keep a new manifest optional until a fact cannot be expressed by the existing sources.
The `$sync-quality` skill in `.agents/skills/sync-quality/SKILL.md` is a separate action with a reviewable plan and explicit scope before edits.

The desired release flow accepts a request on one machine and runs it where the target environment is available and authorized.
Record the repository, verified revision, destination and observed result.
On a lost response reconcile the deployed revision before considering another attempt.
Let the commander register development and deployment settings per repository through either the CLI or the web workspace.
Show required setting names and readiness in both places.
The local `ac vault` CLI stores encrypted values by repository and destination.
The [release protocol](<../../crates/ac-cli/src/workspace/Workspace Contract.md#repository-releases>) accepts readiness flags entered manually or projected from the vault for the commander to apply.
The combined attention count across products also remains open.

## Acceptance

- On his phone the commander opens `/agent-company/`, sees decisions from ac and overlord, each named by repository, answers one in place, and zooms into a repository and a post-it whose sent address reopens it.
- An old `/agent-company/BOARD/CONVERSATION` address lands on the same post-it under its repository.
- A task opened for overlord starts its worker in a slot of overlord's checkout when `ac worker start` runs from another directory, and that worker's credential is refused on a task of ac.
- A newly waiting decision and a new agent comment on an unfinished post-it each reach his phone when their respective kinds are enabled; each can be disabled independently.
- On the same phone he can select either the overlord subscription or a separate ac subscription, switch between them without duplicate delivery, and tap either notification to open its post-it. The commander judges actual phone receipt and switching.
- The ac tab shows the count of items needing the commander's attention, and the overlord change has an upstream pull request.
