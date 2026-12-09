---
profile: design
---

The commander's name on a workspace comment carries authority, and today any agent can write under it.
Five comments in the installed store are stored with actor `commander` although agent probes wrote them: comment sequences 50 to 53 and 55, stored by requests 146, 148, 149, 151 and 153 with keys `open-live-pane-probe-20261208`, `open-live-codex-pane-probe-20261208`, `comment-live-codex-pane-probe-2`, `open-failed-unit-events-20261208` and `discuss-held-events-20261208`, all on 2026-12-08 through the authenticated HTTP boundary.
Separately, any registered identity can comment in any conversation.
The commander, who must be able to trust that their name means their words, and a receiving session, which must weigh who is speaking, need both settled before main's conversation moves here.
The [review record](<reviews/Workspace Authority.md>) holds the findings that shrank this note to its present scope.

## Existing practice

### This repository

The server derives the actor from the bearer credential alone: a token without a session prefix that matches `commander.key` is `commander` (`crates/ac-cli/src/workspace/credentials.rs:68-79`).
That file has mode 600 and belongs to the OS user that every agent on the host runs as, so every agent holds it.
The tailnet sign-in hands the same credential to the browser, once, after checking the proxy's socket owner and the `Tailscale-User-Login` header (`crates/ac-cli/src/workspace/server.rs:158-186`); later requests are judged by the credential only (`server.rs:133-156`).
`ac workspace admin-apply` takes the actor from the request file and so accepts `commander` while the controller is stopped (`crates/ac-cli/src/workspace/mod.rs:86-90`).
The key was also the shortest path for a probe: `commander` has every capability without a grant (`crates/ac-cli/src/workspace/authority.rs:79-81`), so opening a conversation as anyone else needs a grant first.

Of the 33 requests stored under the commander's name, 26 are setup (7 register, 5 commission, 4 revoke commission, 4 grant, 3 cancel, 2 bind, 1 hold) and 7 stored words (4 open, 2 discuss, 1 comment).

The name has these mechanical effects.

- It passes every capability check (`authority.rs:79-81`) and the commander guard of register, grant, revoke, commission and attestation (`crates/ac-cli/src/journal/spec/Workspace.lean:29`).
- Its comment is archived with role `user` (`crates/ac-cli/src/workspace/operations.rs:446-451`), which is what makes it eligible as a mission's intent (`crates/ac-cli/src/journal/intent.rs:102`); an `open` by the commander uses its own comment as that source (`operations.rs:170-174`).
- It makes a held conversation due at once (`crates/ac-cli/src/workspace/delivery/store.rs:86`).
- It selects main's conversation, where outages are raised (`crates/ac-cli/src/workspace/duty/mod.rs:162`).
- A delivery read shows it as the actor, and as the standing instruction when it is a conversation's first comment (`delivery/store.rs:462-466`).
- It may bind any commission (`crates/ac-cli/src/workspace/lifecycle.rs:56`), record and read source attestations (`crates/ac-cli/src/workspace/store.rs:24-27`, `server.rs:280`) and author a wiki proposal as `commander` (`crates/ac-cli/src/workspace/wiki/mod.rs:139`).

A comment needs only the `participant` guard (`Workspace.lean:37`), and that fact is true for the commander and for every registered session (`operations.rs:67`).
The [workspace contract](<../../crates/ac-cli/src/workspace/Workspace Contract.md#occurrences>) lists this as an open limit for a reporter's credential.
A duty post is protected by its key only: `keyAllowed` checks that the key has the author's name and a number (`crates/ac-cli/src/workspace/duty/spec/Duty.lean:349-356`), not where the post lands or whether that occurrence is open.
The shipped trigger path has an automated source post with `comment` into a conversation made for it ([operations guide](<../../web/Workspace.md#hold-automated-input>), [delivery class](<Delivery Class.md>)); comments 54 and 56 to 58 by `unit-trigger` came that way.
Source attestation exists as an operation, and its receipt says it has no authority effect because source enforcement is not enabled (`operations.rs:113`).
Process and browser tests already run on throwaway stores, so the five comments came from probes of the installed service, not from tests.

### Legacy runtime

Read at `~/.cache/ceal-orchestration`, revision `b55b2fbcb5`.
Only the web page checks who writes: a Google sign-in maps one email to `operator` and the company domain to `member` (`analyze/google_login.py:146`), and a shared password is also `operator` (`analyze/server.py:93`).
A comment's author is one of two values, `operator` or `main` (`analyze/report_comments.py:50`), and the reply command stores `main` for whoever runs it (`report_comments.py:670`).
A visitor's comment reaches main tagged `visitor-untrusted` (`bin/main_events.py:197`); watch lines reach main under the heading `Watch events (automated, not the operator)` (`mods/ceal-orch/hooks/register.tsx:406`).
Tests run in a mount namespace with empty writable state so they cannot reach the live root (`design/test-hermeticity.md:7-9`); there is no test author name.
No rule against writing as the operator was found in `AGENTS.md`, `directives`, `seats` or `claude-hooks`.

Taken from it: the person's name comes only from the page's sign-in and is never a writer's default, a mark that tells the receiver how far to trust a message, and isolation of tests by store.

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
  The path alone cannot tell the commander from a tool, so the tool's use must be recorded.

No statement in that session says who may speak for the commander.

## Comparison

| Option | Capability and tradeoffs | Evidence |
|---|---|---|
| Attested speech, an administration identity for the key file, and a rule for where an automated source writes | With a login configured, the commander's name needs the tailnet identity on the request itself; the key file alone sets up and never speaks; stored commander words carry an attested flag that every effect of the name reads. Costs one reserved identity, one stored flag, and the commander's voice from the command line. | The check that the proxy owns the connection exists (`server.rs:164-166`); 26 of the 33 commander requests are setup that agents performed. |
| Move the commander key out of the agents' reach with a separate OS user for the controller | A real file boundary. Every host needs a service account; `ac workspace key`, `upgrade` and `admin-apply` need privilege that agents do not have; setup returns to the commander's hands. | Agents performed the setup above; the tailnet path is a separate boundary this does not touch. |
| Only members of a conversation may write in it | Closes the second problem by refusal. A reporter's duty post, a reviewer and a session asking another would each need membership first, which someone must grant. | A duty post is written by the reporter into its owner's conversation; `review` is a non-assignee's act; the commander wants anyone with the context able to answer. |
| Convention and audit | No code: forbid the key in the guides and scan for commander comments. | The legacy runtime ran on convention; here the contract already says the credential is not evidence of a person, and the five comments followed. |

## Smaller alternative

Considered: one guard that refuses `comment`, `discuss` and `open` from the commander key when the request is not attested, and nothing else.
Dropped because it misses `answer`, which also stores the commander's words; because setup by agents would stay recorded under the commander's name; because the stored comments would keep every effect listed above; and because it does not address the second problem at all.

## Rule placement

| Rule | Lives in | Why a model cannot hold it | Remaining test |
|---|---|---|---|
| Speaker of a request: when a login is configured, `commander` only for an attested request and `administration` for the commander key without attestation; local administration is never `commander`; without a configured login the key is `commander` as today | Lean | | |
| A store that holds an attested request is not served without a configured login | Lean | | |
| Reserved names `commander`, `controller` and `administration` in one list used by registration and credentials | Lean | | |
| What `administration` passes: register, grant, revoke, commission, revoke commission and bind, and no other action | Lean | | |
| Whether stored commander words count as the commander's: attested when stored, or the subject of a later attested source attestation | Lean | | |
| A held conversation is due early only for unread input from a provider session or from the commander with words that count | Lean | | |
| Main's conversation is ranked by the latest commander comment that counts; among conversations with none, the later-created, as today | Lean | | |
| A workspace comment is a person's source for intent only when it counts as the commander's | Lean | | |
| An automated source passes `comment` only in a conversation that admits it by a grant in scope, or as a duty post, and never `discuss` or `open` | Lean | | |
| A duty post needs the author's own key, an open occurrence of that number, and the conversation the duty rule selects for it | Lean | | |
| Reading attestation from the kernel socket table and the request header, and reading the flag, grants and occurrences into the facts above | Handwritten | The proofs start from declared facts; the socket table, HTTP and SQL are outside the model. | The process tests named under Acceptance. |

No TLA+ row: a claim reads the flag and the unread input in the one transaction that makes it, so there is no interleaving to check.

## Recommendation

Adopt the first option, in three parts.

### Attested speech

Nobody speaks for the commander.
When the controller is started with a commander login, a request is `commander` only if it arrived on a connection the proxy owns and carries that login, checked on every request with the rule the sign-in route already uses.
An agent that relays the commander writes under its own name and cites the preserved statement as its source.
The commander thereby loses speech from the command line and from loopback: `ac workspace apply` with the key file no longer writes their words.
When Tailscale or the proxy is down, their voice is the pane, typed to main and archived as a person's statement.
The recovery section of the operations guide is to say so, and to say that `commander.key` is an administration credential.

### Administration

The key file without attestation, and `admin-apply` with any actor that is not a registered session, act as the reserved identity `administration`.
It passes exactly register, grant, revoke, commission, revoke commission and bind.
It holds no capability, so it is refused every action that stores a comment event (open, discuss, comment, frame, question, answer, interpret, work, propose) and answer, assess, review, dispose, publish and source attestation.
Context, assign, revise, cancel and hold need `manage` and are likewise refused: cancelling and revising are judgements about work, and a hold is tuning by whoever manages the conversation, so a registered session with a `manage` grant does them under its own name.
An administration request names the registered session that is acting, and the receipt records it; the name is checked to exist and, since the [worker launch recheck](<reviews/Worker Launch.md#recheck>), is proved by that session's own credential accompanying the request.
Grants and commissions by administration stay permitted, because agents issue them today, no page exists for the commander to issue them, and each already cites a preserved source (`authority.rs:141`).

### Stored words

Each stored commander comment carries an attested flag; every existing one starts unattested.
An unattested commander comment does not count as the commander's at five sites: the early-due rule (`delivery/store.rs:86`), main's conversation (`duty/mod.rs:162`), a person's source for intent (`intent.rs:102`, `operations.rs:170-174`), the actor and standing-instruction mark of a delivery read (`delivery/store.rs:462-466`), and the comments of `show` (`store.rs:93`).
At the last two it is shown as `commander (unattested)`.
Nothing is rewritten, so digests and the records that cite them stay valid.
An existing comment starts to count only through a source attestation made by an attested request; a key holder cannot make one.
In the installed store no conversation whose target is main holds a commander comment, so main's conversation is already chosen by creation order and the flag does not move it.
A mission that was accepted on an unattested comment, such as the one that cites comment 1, keeps its record and is shown with its intent unattested; nothing is cancelled, and no new mission may cite that comment until it counts.

The five probe comments need no separate correction: they stay unattested.
Their three tasks are already cancelled by requests 161 to 163.
Comment 55 heads `ws-discuss-held-events-20261208-thread`, still open on the live session `codex-worker` with a sixty-second hold set by request 154, and is the conversation of the [delivery class qualification](<Delivery Class.md#qualification>).
Its source is removed and its observation is recorded, so it should be closed and its hold removed; until then its first comment stops being shown as the commander's standing instruction.

### Automated sources

An identity registered with a kind outside the providers passes `comment` only in a conversation that admits it, which is a grant naming it in the scope of that conversation's target, and never `discuss` or `open`.
The trigger path in the operations guide keeps working with one added step, the grant, when the conversation is made.
A duty post is accepted only with the author's own key, for an occurrence of that number that is open, in the conversation the duty rule selects: its owner's, or main's.
Any provider session may still comment anywhere, because refusing it would cost the shared record and the cheap question between sessions that the commander asked for; such a comment is a note without authority, as every comment already is.

### Limits and precondition

This is not a security boundary against an agent that runs as the commander's OS user: it can edit the database or restart the controller with another proxy user.
The aim is that no provided path yields the commander's name, and that a receipt says how each request arrived.
Attestation is only as good as the rule that an agent host can never present the commander's login.
A reviewer observed that from the installed host the tailnet address reaches a local web server that answers 404, so the rule holds today by accident of routing.
The rule becomes a precondition: from each agent host, as the agent's OS user, a header-only request to the identity route must not answer 200; the check reads the status and never the body.
Tagging the host makes this hold by construction, at the cost that the node loses its user identity: the commander cannot open the page as themselves from that host, and access rules written for their user no longer cover it.
The assumption most likely to change the choice is that agents keep running as the commander's OS user; if they move to their own, the second option becomes cheap and stronger.

### Deferred

- A `visitor` standing for comments by sessions with no role in a conversation.
  One comment in four days would have been labelled; reopen when a count by query shows such comments reaching main's conversation weekly.
- A probe identity class.
  A probe registers as an ordinary session and receives a grant from administration.
  Reopen if probes again reach for the key; the class would then come from the registered kind, create its own conversations without a grant, and never touch main's conversation.
- Grants and commissions that must cite a person's statement.
  Reopen when source enforcement is enabled.
- A general attribution correction.
  Reopen when a wrong attribution appears that the attested flag cannot express.

### For the commander

1. Is comment 48, of 2026-12-06 18:41 with an image and "이거 잘 보이는지 테스트", theirs?
   Recommended: confirm it on the page, which attests it.
2. Should the agent host be tagged, at the cost above?
   Recommended: yes, once the commander has another device for the page.
3. Should the live `codex-worker` probe conversation and its hold be closed?
   Recommended: yes.

This design follows [company and conversations](<../adr/Company and Conversations.md>) and extends the [tailnet identity review](<reviews/Tailnet Identity.md>) and the [duty run](<Duty Run.md>).

## Acceptance

Each item runs in `make verify`.

- Lean proves that with a login configured an unattested request is never `commander`; that `administration` passes no action outside its six; that an unattested comment is never direct, never ranks main's conversation and is never a person's source; that an automated source passes no `discuss` or `open` and no `comment` without admission or a valid duty post; and that a duty post with another destination or a closed occurrence is refused.
  Dropping the attestation term from the speaker rule, adding `comment` to administration's list, or dropping the destination term from the duty post rule must each fail the build.
- The differential tests compare each generated rule with the Lean evaluator over every combination of its facts.
- One process test starts the controller with a login: the key from a local client with the right header is refused a comment and an answer, its register is stored as `administration` with the acting session in the receipt, the same comment on the proxy's connection is stored as `commander` and attested, and a restart without the login is refused.
- One process test holds a conversation, stores an unattested commander comment as its first, then claims and reads: nothing is claimed before the hold ends, the read shows the comment unattested and not as the standing instruction, `show` agrees, main's conversation is unchanged, and an `open` citing the comment as intent is refused.
  The same test attests the comment through the proxy's connection and observes each of the five reverse.
- One process test has an automated source refused a comment in a conversation without a grant, accepted with one, and refused a duty post into another conversation and for an occurrence that has ended.

Qualification on the installed store is a separate step after the upgrade: every existing commander comment reads unattested, the five probe keys among them; the identity route answers a header-only request from the agent host with a status other than 200; and the recovery text names the pane.
