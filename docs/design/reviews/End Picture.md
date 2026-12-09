Independent review of the [end picture](<../End Picture.md>) design before any implementation.

## End picture

One fresh reviewer examined commit `d7c795a` against the commander's comment `3c5c0b99-0015-452e-a456-65c325e8db3c`, his comment `15bb4063-8a3f-448f-93eb-1e4132db912c`, overlord at `c0ddd1c` and the page in this tree; the verdict is adopt with changes, and the first two findings change the recommendation.
Fresh-Eye Satisfaction: parent-delegated.
The reviewer ran nothing against overlord or the legacy runtime and typed into no pane; the dispositions are the reviewer's proposals, and the author's answers follow under Dispositions.

### Fidelity

- The recommendation is the adoption's "two origins, links only" with shared paint, and it does not cite the two statements that ask for more. Act Before Ship: the commander wrote "왜 오버로드의 좋은 UI (모바일 키보드 포함) 은 전혀 안보이는 거지? 그게 핵심 중 하나인데." at 2026-12-09T10:55Z, after the file link was committed (`cdf25ad`, 09:23Z), so links were already what he was looking at; he then said he wants ac to embed overlord's UI into one product, and main's reply promised "내장 방법과 순서"; the note must quote both and say plainly that option 1 is not an embed.
- Question 2 says a terminal inside the post-it "reopens two origins, links only", which is wrong for a frame. Act Before Ship: a frame keeps two origins and changes only "links only" (`Overlord Adoption.md:168`), so the question as written makes his request look like the costly choice.
- "Nothing in ac's origin can type into an agent" (line 97) is false as written. Act Before Ship: a comment posted from the board is typed into the receiver's pane by ac's server, because the typed text is the message (`Overlord Adoption.md:195`), and the page holds the commander's bearer token; the true and narrower claim is that ac's origin cannot send raw keys or reach a shell without an agent in between.
- The note cites ac's `default-src 'self'` as the barrier, but the same header allows `script-src 'self' 'unsafe-inline'` (`crates/ac-cli/src/workspace/server.rs:287`). Bundle Anyway: the barrier against agent text becoming script is the page's escaping, and the policy only stops a compromised page from calling overlord (`connect-src 'self'`), which overlord's own Origin check also stops (`src/daemon/routes.rs:112`).
- The security reason is sound against the proxy and the components, and does not separate the frame from the links. Act Before Ship: a framed overlord page stays in its own origin, the board cannot script it or send it keys, both pages are reached only under the commander's tailnet login, and the one added risk is a compromised board page drawing over the frame to steer his taps, which the note should name and weigh instead of deferring the frame on cost.
- The frame's cost is overstated. Act Before Ship: overlord's rule is two lines (`src/daemon/http_util.rs:129-130`), overlord already emits `frame-ancestors 'self' <origins>` for `/view/` and `/ext/` (`src/daemon/files_api.rs:179` and `:223`, `src/daemon/ext_api.rs:60-76`), ac's side is one `frame-src` in one header, and on a narrow screen overlord's terminal route already shows no list, since the list is a separate history entry (`web/src/App.svelte:414-418`); the one real constraint is that the allowed ancestor must not be added to `allowed_origins`, which would also admit its requests to `/api/keys` (`src/daemon/routes.rs:131-147`).
- The keyboard inside a frame on iOS is unverified in both directions. Valid but Defer: overlord's own keyboard sets `inputmode="none"` (`web/src/Detail.svelte:569`), so the system keyboard that disturbs a frame's viewport should not appear, and this needs one test on the phone and not an assumption either way.
- Step order puts what he called "핵심 중 하나" last: tokens at step 5 and the keyboard at step 8. Act Before Ship: the first step he judges should show overlord in or beside the board, or the note should say why four steps come before it.
- Requested elements are deferred without a question: areas and free-topic whiteboards (S6), a new conversation filing itself (S6), a wiki page created on completion with a decisions section (S7), and recent results on a goal board (S7); no step builds them and recommendation 5 waits for "an observed need". Act Before Ship: either a step or a question for each, since he asked for them.
- The note rules "never main driving tmux" where he wrote that main phones by "tmux ssh 를 직접 조작". Act Before Ship: this overrides his words in one line of prose and belongs among the questions with its reason.
- His direct question "(당직사관이 뭘 처리하기로 했더라?)" is neither restated nor answered. Bundle Anyway: one sentence from the [duty run](<../Duty Run.md>).
- Dropped from the restatement: main sets goals, conditions and priorities; a skill for reacting to comments; "아마도 깃헙 이용" for a member's report; the legacy structure chart as reference for the metaphor; and the company metaphor has no row in the element table. Bundle Anyway.
- S1 to S17 otherwise match the original, and each doubt he marked is kept. Accepted as written.

### Facts

- "The phone's back returns" (line 67, step 4, acceptance) is wrong on a phone. Act Before Ship: on a narrow screen a direct load of `/t/<host>/<pane>` replaces the entry with `/` and pushes the terminal (`web/src/App.svelte:414-418`, called at `:473`), so the first back shows overlord's list and only the second returns to the post-it; option 1 therefore also needs an overlord change or an explicit return link, and "overlord untouched" does not hold for the acceptance as written.
- The keyboard takes only props and `localStorage`: confirmed (`web/src/VirtualKeyboard.svelte:31-44`, `:52`, `:509`; its imports are its own `Vkb*` files, `hangul.ts` and a type from `direction-pad.ts`), and 4,110 lines is exact for those files.
- The keyboard is not styled by the 13 tokens alone. Bundle Anyway: `vkb.css` also reads `--accent-fg`, `--accent-strong`, the safe-area variables and its own `--kh`, `--bu`, `--u`, which are in `web/src/app.css` and not in `/ext/theme.css`; and the composer needs the caret, `inputmode="none"` and Hangul composition glue that lives in overlord's `Detail.svelte`, so "web 40" for step 8 is low.
- 13 tokens in `/ext/theme.css`: confirmed (`src/daemon/ext_api.rs:13-27`, twelve colours and `--mono`), while the page's own ladder in `web/src/app.css:25-53` has about 26, so the board would take the smaller, extension-facing set.
- `Target` as the board parent with `main`, `mission`, `task`, `session`, `document`: confirmed (`crates/ac-cli/src/workspace/types.rs:31`).
- A hold batches only reporter engines and an agent's input never waits: confirmed (`web/Workspace.md:125-126`).
- `/design` exists as an atlas of real components: confirmed (`web/src/DesignAtlas.svelte`, `vite.config.ts:19`, `src/daemon/assets.rs:77`); "since its first commit" is true but weak, because the repository's first commit is an import dated 2026-12-08.
- The composer sends on Ctrl or Cmd with Enter: confirmed (`web/src/Composer.svelte:37`); the legacy client is 704 lines and has the page-wide Ctrl or Cmd with Shift and Enter (`analyze/report_comments_web/client.js:196`, `:668`).
- 86 files and 19,864 lines, no package entry, `X-Frame-Options: DENY`: confirmed; the head has moved from `fe53c9c` to `c0ddd1c` without touching the frontend.
- The page already has a three-depth switch labelled "Semantic zoom" (`web/src/routes/+page.svelte:22` and `:182`), stored as `depth` in `ac.canvas`, and the note does not mention it. Act Before Ship: step 1 deletes `selected` and `target` but leaves `depth`, so two zoom systems would coexist; say which the address replaces.
- Not checkable here: the embed statement itself, which is in no workspace record although S11 says every statement is recorded; ceal's atlas; the 257 and 232 session counts; the operation list for moving a thread.

### Steps

- Steps 1 and 2 depend on no open question and on neither choice. Accepted as written, with the board segment's form stated, since he asked "slug? Id?".
- Steps 3 and 4 are not independent of the choice. Act Before Ship: their Rust (a session's pane, the terminal request) serves both, but "same tab" and "back returns" are the link choice itself, fail on the phone as shown above, and would be rebuilt for a frame; build the request and leave the opening to the decision, or decide first.
- Sizes: step 5 at 150 lines is low for a page with 220 colour literals of 90 distinct values and a new atlas page; step 1 and step 4 are plausible; steps 9 and 10 are other designs and unsized.
- Less: the Lean rule for the host of a terminal has one host until adoption step 5; question 5 and its rule can go; step 7 joins two unrelated results; step 10 is two results and neither is sized. Bundle Anyway.

### Questions

- Question 1 is his only in part, since "스타일 자체는 오버로드 UI 스타일로" already answers it; keep it as a notice that the white look of 2026-12-08 ends.
- Question 2 is his and is the main one, but it should be asked with his own words first and before step 3. Act Before Ship.
- Questions 3 and 4 are his own stated doubts. Accepted as written.
- Question 5 is not his; he wrote "특정 프로젝트 slug" and asked nothing, and the recommendation is to do nothing. Bundle Anyway: delete.
- Missing: what "one product" must mean to him on the phone (one address, the terminal on the post-it's screen, or one look); areas and free whiteboards now or later; phone by direct tmux; and whether the cron and member skill of S12 is the best form, which he marked as unsure and the note answers with step 9.

### Dispositions

Main accepted every finding, and the revision after `d7c795a` answers them as follows.

- Recommendation: the frame is now the recommendation, both embed statements are quoted, links are the named fallback with the phone back defect, and the first revision is the dropped smaller alternative.
- Security: the false sentence is replaced by the narrower claim, the script policy is named as no barrier, the ancestor is never added to `allowed_origins`, and the risk of drawing over the frame is named and accepted with its mitigation.
- Order: addresses and decisions first are marked independent, the frame spike with one phone test is step 3, tokens step 5 and the keyboard under the composer step 6.
- Elements: goal results and the wiki decisions section are step 8, a conversation filing itself step 11, areas and free-topic boards question 2, and the member skill question 3.
- His words: "tmux ssh 를 직접 조작" is restored and step 13 records the act; the duty officer question is restated and answered; the dropped parts of S5, S11 and S12 and a metaphor row are back.
- Facts: the depth switch is folded in and deleted at step 2; the token and keyboard sizes are corrected; "since its first commit" is removed.
- Less: the host rule and the old question 5 are deleted, the old question 1 is a notice under step 5, and the joined steps are split.
- Not done: the embed statement made in the terminal is still in no workspace record, and the keyboard inside a frame stays untested until step 3.
- After the review: the commander's comment `4d2ded4c-f79b-48ed-8d74-0d7d3ab0c512` closed the self-check question, kept the comment handling question open and moved the composer into the post-it at step 2.

### Recheck

The reviewer's recheck at `6b0386f` closed all ten findings and raised five, each answered in the next revision, which also renumbers the steps so that the spike is step 1, addresses step 2 and decisions first step 3.

- The phone back defect also applies inside the frame, since overlord pushes its list into the shared history (reasoned, not run). Act Before Ship: step 1's overlord change skips that push when framed, the phone test presses back, and "a narrow `/t/` shows no list" is marked as an inference the spike must observe.
- The acceptance line counted the frame's own document load as a forbidden request. Act Before Ship: it now names overlord's `/api/` routes and keeps the `allowed_origins` check.
- The recorded phone call had no rule for who may invoke it. Act Before Ship: a rule-placement row limits it to a session holding main's commission, and the page's token reaches no route that sends keys.
- The draw-over risk had a mitigation in no step. Act Before Ship: step 1 removes `'unsafe-inline'` from ac's script policy, question 1 says what the commander accepts, the note states that a compromised page can point the frame at any pane and after step 4 ask for a shell, and that `X-Frame-Options` is dropped when an ancestor is configured.
- The spike was third while the recommendation said first, and the note claimed the reviewer confirmed all overlord facts. Act Before Ship: the spike is step 1, the dependency sentence is corrected, and the confirmation is limited to the facts the record lists.

### Decisions since

The commander decided the following after the note was merged; the note's recommendation, security paragraph, steps and acceptance were rewritten on 2026-12-10 to follow them, and the findings above are kept as they were written, for the frame revision they judged.

- 2026-12-09, comment `2fe22124-73ff-4a1d-b4d5-cb637258f366`: "one product" meant the repository, and overlord's domain stays overlord's, which closes question 1; every product must have the areas its developers care for; and the legacy never ran an interactive session under a member skill, so main, without cron, may start sessions with one line, as an experiment.
- 2026-12-09, comment `fb12748a-e941-4059-9ee3-2649983791fd`: no overlord screen under a post-it, a link is enough, and ac should still feel like one product, for which overlord's sidebar may be adjusted without going upstream; start with the five areas, as disjoint as possible, after reading how the legacy managed them; worker CLIs always start in their no-ask mode and what cannot be undone is raised to him.
- The frame, recommended after this review's first finding, is now the dropped alternative. Its spike worked in headless Chromium at a phone's width and on a desktop, with overlord's keyboard typing in the frame and back returning, and no real phone, iOS or WebKit was observed; it was dropped by his decision and not by a defect, so the first finding's reading of "내장" as drawing inside the board is what he corrected.
- The recheck's draw-over risk and the frame's ancestor rule no longer apply; the phone back defect of the second fact finding stands and is repaired on our overlord branch; removing `'unsafe-inline'` stays worth doing and was dropped from the rework with the frame.
- Question 2 closed for areas: the list is [Areas.yaml](../../Areas.yaml) with its [design](<../Areas.md>), and step 16 draws it; a free-topic board stays in step 11.
- Question 3 became his experiment, and the note withdraws the condition it drew from 257 legacy sessions of which 232 opened no pull request, because those were non-interactive runs; main conceded this in reply `reply3-end-picture-20261210`.
- Recorded with main's stated position from reply `reply4-end-picture-20261210`: no extension point for irreversible acts or deployment is built until a second product needs one.
- 2026-12-09, comment `55e02f5c-aa04-49e9-9a04-3ea5ccce4e6b`: the area names stay for now and the fifth area includes onboarding.
- Step numbers were kept and their order changed to 1, 5, 2, 3, 4, since the same look is what makes two pages one product.
- Not reviewed: these changes were made by the author of the areas design and no fresh reviewer has read this revision.
