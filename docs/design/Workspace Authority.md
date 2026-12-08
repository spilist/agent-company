---
profile: design
---

The commander's name on a workspace comment carries authority, and today any agent can write under it.
Five comments in the installed store are stored with actor `commander` although agent probes wrote them: request keys `open-live-pane-probe-20261208`, `open-live-codex-pane-probe-20261208`, `comment-live-codex-pane-probe-2`, `open-failed-unit-events-20261208` and `discuss-held-events-20261208`, sequences 50 to 53 and 55, all on 2026-12-08 between 01:32 and 02:27 UTC through the authenticated HTTP boundary.
Separately, any registered identity can comment in any conversation.
The commander, who must be able to trust that their name means their words, and a receiving session, which must weigh who is speaking, need both settled before main's conversation moves here.

## Existing practice

### This repository

The server derives the actor from the bearer credential alone: a token without a session prefix that matches `commander.key` is `commander` (`crates/ac-cli/src/workspace/credentials.rs:68-79`).
That file has mode 600 and belongs to the OS user that every agent on the host runs as, so every agent holds it.
The tailnet sign-in hands the same credential to the browser, once, after checking the proxy's socket owner and the `Tailscale-User-Login` header (`crates/ac-cli/src/workspace/server.rs:158-186`); later requests are judged by the credential only (`server.rs:133-156`).
`ac workspace admin-apply` takes the actor from the request file and so accepts `commander` while the controller is stopped (`crates/ac-cli/src/workspace/mod.rs:86-90`).
The key was also the shortest path for a probe: only `commander` has every capability without a grant (`crates/ac-cli/src/workspace/authority.rs:82-84`), so opening a conversation as anyone else needs a grant first.

The name has four mechanical effects.
A commander comment is archived with role `user`, the shape of a person's statement (`crates/ac-cli/src/workspace/operations.rs:446-451`).
It makes a held conversation due at once (`crates/ac-cli/src/workspace/delivery/store.rs:86`).
It selects main's conversation, where outages are raised (`crates/ac-cli/src/workspace/duty/mod.rs:162`).
It passes every capability check.

A comment needs only the `participant` guard (`crates/ac-cli/src/journal/spec/Workspace.lean:37`), and that fact is true for the commander and for every registered session (`operations.rs:67`).
The [workspace contract](<../../crates/ac-cli/src/workspace/Workspace Contract.md#occurrences>) already lists this as an open limit for a reporter's credential.
`commander` and `controller` are reserved in two handwritten lists (`credentials.rs:21`, `operations.rs:137`), and request keys under `duty-` belong to their author by a Lean rule (`crates/ac-cli/src/workspace/duty/spec/Duty.lean:355`).
Statements in the archive are attributed as person, sent by ac, automated or unknown (`crates/ac-cli/src/journal/spec/SourceOrigin.lean:71`); that rule covers provider logs and does not reach workspace comments.
Process and browser tests already run on throwaway stores, so the five comments came from probes of the installed service, not from tests.

### Legacy runtime

Read at `~/.cache/ceal-orchestration`, revision `b55b2fbcb5`.
Only the web page checks who writes: a Google sign-in maps one email to `operator` and the company domain to `member` (`analyze/google_login.py:146`), and a shared password is also `operator` (`analyze/server.py:93`).
A comment's author is one of two values, `operator` or `main` (`analyze/report_comments.py:50`), and the reply command stores `main` for whoever runs it (`report_comments.py:670`), including the separate sessions a timer starts to answer a thread.
A visitor's comment keeps the visitor's email and reaches main tagged `visitor-untrusted` (`bin/main_events.py:197`); watch lines reach main under the heading `Watch events (automated, not the operator)` (`mods/ceal-orch/hooks/register.tsx:406`).
Tests run in a mount namespace with empty writable state so they cannot reach the live root (`design/test-hermeticity.md:7-9`); there is no test author name.
No rule against writing as the operator was found in `AGENTS.md`, `directives`, `seats` or `claude-hooks`.

Taken from it: the label that travels with a message and tells the receiver how far to trust it, the two-valued idea that the person's name is never the default for a writer, and isolation of tests by store.
Not taken: an author that is fixed by which command ran, which made every answering session `main`.

### The commander's statements

Read from session `036fee75-d4c8-4406-a018-c8bf51aee459` with `--sender person`, 31 statements in the installed archive.

- `8c345c51`: "내가 보는 것처럼 너도, 팀도 볼 수 있어야 한다. 이건 댓글이든 뭐든 같다." and "기존 맥락만 메인처럼 받아가면 (정보 방열기 등) 누구나 답할 수 있잖아."
  Everyone reads the same record, and anyone with the context could answer.
- `5564450f`: "'아무나 답변할 수 있는' 상태도 최선인지 모르겠다."
  Whether anyone may answer is not settled.
- `7df49ac3`: "당직사관. 그러면 메인의 주 역할은 나와의 소통이고."
  Main's first role is conversation with the commander.
- `fadd9183`: "나와 팀 사이의 의사소통이 효율적으로 되고 컨플릭만 안 나면 (...) 어떻게 되든 상관없긴 해."
  The inside may take any shape that keeps communication efficient and free of conflict.
- `fb06980b`: "접속 액세스 키 그러고보니 왜 필요한거야? 어차피 내 테일스케일 네트워크에서만 접속되는데." and `e57a8af3`: "자동으로 키가 입력되어 열렸음. 나는 이렇게 되면 만족."
  The tailnet identity is the commander's sign-in.
- `94da8d66`: "로그만으로는 내가 한거랑 구분이 어려울거임. 이건 ac가 메시지 보내는 툴 사용할 때 기록 남기게 할 수밖에ㅜ없지 않나 싶다".
  What ac sends must be recorded as sent by ac, because the path alone cannot tell it from the commander.

No statement in that session says who may speak for the commander; the questions under Recommendation are therefore theirs.

## Comparison

| Option | Capability and tradeoffs | Evidence |
|---|---|---|
| Attested speech, an administration identity, and writer classes with a stored standing | The commander's name needs the tailnet identity on the request itself; the key file alone acts as `administration`, which sets up and never speaks; probes and reporters are classes confined by rule; other sessions may write anywhere and each comment records whether its author had a role there. Costs one reserved identity, one reserved prefix, one stored field and a correction record. | The check that the proxy owns the connection exists (`server.rs:164-166`); 26 of the 32 requests stored under the commander's name are setup: 7 register, 5 commission, 4 revoke commission, 4 grant, 3 cancel, 2 bind and 1 hold. |
| Move the commander key out of the agents' reach with a separate OS user for the controller | A real file boundary. Every host needs a service account; `ac workspace key`, `upgrade` and `admin-apply` need privilege that agents do not have; setup returns to the commander's hands. It does not cover the tailnet path. | Agents performed that setup; this host carries no tailnet tag, so a local client that reaches the tailnet address may carry the commander's login. |
| Only members of a conversation may write in it | Closes the second problem by refusal. Reporters' duty posts, reviewers and a session asking another would each need membership first, which someone must grant. | A duty post is written by the reporter into its owner's conversation; `review` is by definition a non-assignee's act; the commander wants anyone with the context able to answer. |
| Convention and audit | No code: forbid the key in the guides and scan for commander comments. | The legacy runtime ran on convention and stored every answering session as `main`; here the contract already says the credential is not evidence of a person, and the five comments followed. |

## Smaller alternative

Considered: one guard that refuses `comment`, `discuss` and `open` from the commander key when the request is not attested, and nothing else.
Dropped because setup by agents would stay recorded under the commander's name, and a probe would still have no path of its own, so the next probe meets the same wall with the same key in reach.

## Rule placement

| Rule | Lives in | Why a model cannot hold it | Remaining test |
|---|---|---|---|
| Speaker of a request: `commander` only when the request is attested, or when no login is configured and the store has never recorded an attested request; the commander key otherwise is `administration`; local administration is never `commander` | Lean | | |
| A store that has recorded an attested request is not served without a configured login | Lean | | |
| Reserved names `commander`, `controller` and `administration`, and the prefix `probe-`, in one list used by registration and credentials | Lean | | |
| What `administration` may do: register, assign, cancel, bind and hold; grant and commission only with a source whose sender is a person; nothing that stores words or a judgement | Lean | | |
| Class of an identity from its registered kind and name: provider session, automated source or probe | Lean | | |
| Where a class may write: an automated source only under its own duty key; a probe only in a conversation a probe opened on a session target; a provider session anywhere | Lean | | |
| Standing of a stored comment: `participant` for the commander, the assignee, the target session and the holder of a grant or commission in scope; `visitor` otherwise | Lean | | |
| A held conversation is due early only for unread input from the commander or a participant provider session | Lean | | |
| Author in force: an attribution correction supersedes the stored actor for display, the due rule, main's conversation and the sender of a statement | Lean | | |
| A correction, a reassignment and a delivery claim in any order: no claim is made early for input whose author in force is not direct, and a delivery already claimed is not recalled | TLA+ | | |
| Reading attestation from the kernel socket table and the request header, and reading assignment and grants into the facts above | Handwritten | The proofs start from declared facts; the socket table, HTTP and SQL are outside the model. | The identity process tests, extended with a local client that holds the commander key and the right header, and one process test per class for a refused write. |

## Recommendation

Adopt the first option.

- Nobody speaks for the commander.
  A statement bears their name only when the request that stored it arrived through the identity proxy with their login, checked on every request with the rule the sign-in route already uses.
  An agent that relays the commander writes under its own name and cites the preserved statement as its source.
- The key file is an administration credential.
  Its holder is recorded as `administration`, may set up sessions and routing, and may issue a grant or commission only by citing a person's statement.
  This keeps what agents do today and removes the commander's name from it.
- A probe has its own identity.
  A session named `probe-…` writes only in conversations a probe opened on a session target, so a real pane can still be probed; such a conversation is never main's, never a task or mission, and its comments never count as a person's.
  Tests keep using throwaway stores.
- An automated source writes only its own duty posts, which closes the limit the contract lists.
- Any provider session may still comment anywhere.
  Refusing it would cost the shared record and the cheap question between sessions that the commander asked for.
  A comment from a session with no role in the conversation is stored as `visitor`, is shown and delivered as such, and does not end a hold early; it remains a note without authority, as every comment already is.

The five comments are not rewritten, because three of them opened a task and each is identified as a source by its digest.
One correction record per comment names the author in force as `probe`, the reason and who recorded it; the three tasks are cancelled if they are still open.
Two older commander comments cannot be told apart by the store: sequence 1, which says the operations officer recorded it for the commander, and sequence 48 of 2026-12-06.
They and every commander request before this change are shown as unattested until the commander disposes of them.

This is not a security boundary against an agent that runs as the commander's OS user.
Such an agent can edit the database, restart the controller with another proxy user, or, on a host without a tailnet tag, perhaps reach the page as the commander.
The aim is that no provided path yields the commander's name, so a wrong attribution needs deliberate circumvention and leaves a receipt that says how the request arrived.
The assumption most likely to change the choice is that agents keep running as the commander's OS user; if they move to their own, the second option becomes cheap and stronger.

Questions only the commander can decide, each with the recommended answer.

1.
   May agents keep issuing grants and commissions with the key file?
   Yes, as `administration` and only citing a person's statement, until a page lets the commander issue them.
2.
   Should a visitor's comment in a conversation without a hold still start a turn in its assignee?
   Yes for now; count visitor comments in main's conversation for a week before deciding to hold them.
3.
   Is sequence 48 the commander's own test and sequence 1 an agent's record?
   Assumed so; confirm, and sequence 1 then gets a correction naming `main-codex`.
4.
   Should hosts that run agents carry a tailnet tag so they never present the commander's login?
   Yes.

This design follows [company and conversations](<../adr/Company and Conversations.md>) and extends the [tailnet identity review](<reviews/Tailnet Identity.md>), the [duty run](<Duty Run.md>) and the [delivery class](<Delivery Class.md>).

## Acceptance

- Lean proves that an unattested request never speaks as `commander` once a store is attested, that `administration` passes no action that stores words or a judgement, that a probe passes no write outside a probe conversation, and that an automated source passes no comment outside its own duty key.
- A process test starts the controller with a commander login: the commander key from a local client is refused a comment and is stored as `administration` for a register; the same comment through the proxy's connection is stored as `commander` with the attestation in its receipt; restarting without the login is refused.
- A process test registers `probe-a`, probes a registered pane session, and finds the probe's comments absent from main's conversation selection, from the early-due rule and from statements of a person.
- A process test shows a visitor's comment stored as `visitor` and a held conversation still waiting after it.
- On a copy of the installed store after migration, `ac workspace admin-show` lists the five request keys with author `probe` and the original actor retained, and reports no commander comment that is neither attested, corrected nor marked unattested.
- `make verify` passes with the Delivery model checking the correction and claim orders.
