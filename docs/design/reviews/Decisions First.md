Review of branch `worker/decisions-first` at `64b89c7` against `origin/main`, written for the task `ws-open-decisions-first-20261210-task` and read as the commander's first screen on a phone.

Verdict: merge after named fixes.
Fixes 1 and 2 are small and are defects of the new first section; fix 3 is the one place where answering in place loses the person's words from view.

One independent reviewer read the diff, the task's requirements and report, the [end picture](<../End Picture.md>) and the [page guide](<../../../web/Workspace.md>), then ran probes in a claimed slot: throwaway stores, servers on free ports with their own runtime folders, and the browser suite's fixture server.
The probes and the screenshots are under `/tmp/decisions-review/` and are not on the branch.
The installed store was read through one `sqlite3 -readonly` backup into the slot's scratch, which was purged afterwards.

## Findings

Ordered by consequence.

1. One unbroken option label widens the whole page on a phone.
   An option `Delete_at_once_without_keeping_anything_at_all_even_when_a_failure_was_reported_in_between_runs` made the document 795 px wide in a 390 px viewport (`scrollWidth - innerWidth` = 405), so every section scrolls sideways and the touch viewport zooms out (`many-390x664-full.png`, `many-390x844-touch-full.png`).
   The question text wraps, because it is `.prose`; the option button does not.
   The same button overflows the post-it pane on `origin/main` (`many-postit-address-1280x800.png`), but there it stayed inside the pane, and now it is in the first section of level 0.
   The suite's test asks for `scrollWidth <= innerWidth` on the specimen page only, whose labels are short.
2. Ctrl or Cmd + Shift + Enter inside the answer box sends the written drafts and not the answer.
   With one written post-it draft kept and "My written answer" in a decision card's box, the shortcut sent the draft to its own conversation and left the question `yours` with the answer still in the box (`ctrl-shift-enter-in-answer-1280x720.png`).
   Enter and Ctrl + Enter in the box do nothing but add a line, so the box has no key that sends it, while the page-wide key sends something else from it.
   A composing Enter with the same modifiers is ignored, as it should be.
   Escape in the box closes the open conversation.
   The post-it's own answer box behaved the same before; the difference is that the box is now the first input of the page.
3. A refused answer takes the card, and the written answer, out of sight, and the notice names authority.
   With the page held at its old state and one new comment in the conversation, pressing **Send answer** returned 409; the card left the list, the section read "No decision is waiting for you.", and the notice read "The authenticated actor lacks authority, routing or current evidence for this operation" (`stale-held-after-click-390x664.png`).
   The written text remains only in `localStorage` under `ac.answer.<question>`, where no input shows it again: the post-it shows the stale notice without a box (`stale-held-postit-390x664.png`), and nothing removes the key.
   The second of two devices answering the same question gets the same notice and the same vanished card (`double-answer-second-device-390x844-touch.png`); one answer was recorded and the other refused, which is right.
   The server's refusal is unchanged; what is new is that the card is the only place the text was visible.
4. Several decisions push everything else off a phone, and half of each card is the written-answer box.
   Six decisions and two lines beside them put Goals at 2801 px and the first board at 3152 px in a 664 px viewport; one decision puts Goals at 427 px and the first board just below the fold at 666 px.
   A plain two-option card is 288 px on a phone, of which the label, the two-line box and its button are about 150 px.
   Whether six decisions should fill four screens is the commander's call, and "decisions first" argues that they may; the box in every card is what doubles it.
5. A question on cancelled work stays a decision.
   After `cancel` on a task whose conversation held a current question, `decisions` still listed it and the conversation still read `your_decision`, because cancelling does not move the basis the question was asked on.
   A reassignment of the conversation does make it stale.
   This is the rule `origin/main` had for `needs_me`; it is now the first thing on the page.
6. A question that goes stale disappears from the section without a trace, and a question asked again loses its place and its waiting time.
   Any new input makes it stale: another agent's comment, or the asker's second question on the same conversation without `supersedes`.
   The conversation then reads "Question must be asked again" with `needs_me` false, so nothing in the first section says a decision was withdrawn.
   The superseding question is listed last with its own `recorded_at`, so "the one that has waited longest first" means longest since the last asking.
   Requirement 3 asks that stale and superseded questions are not counted, so this is as ordered; the guide should say what the person sees.
7. `inbox` lists fewer decisions than `show` for the same identity, against the sentence the contract places above it.
   A question asked of `fixture-claude` in a conversation routed to `fixture-codex`: `show` as `fixture-claude` lists it and marks the conversation `your_decision`; `inbox` for `fixture-claude` returns `decisions: []`.
   `goals` is read from the whole journal for this reason (`store.rs`, the `all` branch); `decisions` is read from the narrowed questions.
   The process test asserts the empty list for the asker, where it is empty either way.
8. The proof does not pin what is listed beside the decisions.
   With `alsoNeedsMe t := needsMe t`, which would list every decision's conversation twice, every proof still builds, because `needsMe ↔ decision ∨ needsMe` holds for any reading of the first disjunct.
   The translated comparison and the process test catch it only after regeneration.
   The theorem's hypothesis `t.asked = asksViewer thread questions` is established by the handwritten `deciding(...).any(...)`, and no check joins the two.
9. The sample bound is real, and a smaller sample exists.
   `Asked` has 3 × 3 × 5 = 45 samples against `listLimit` 12 (`Translate/Sample.lean:34`), as the report says.
   A list of `String × Bool` (conversation, decides) has 6, so `asksViewer` could be emitted over that projection; the projection itself would then be the handwritten line, so the gain is one `any`.
   The report states the gap plainly, and the handwritten filter cannot disagree with `decides` itself, which is translated and compared.
10. The same answer has two boxes that do not see each other.
    With the post-it open, the card and the pane each hold a box for the question under one `localStorage` key and separate state.
    Text typed in the pane after the card was not shown by the card, and one more character typed on the card replaced the stored text with the card's older text (`two-answer-boxes-1280x720.png`).
    With six decisions and one post-it open the page has seven inputs labelled "Your answer".
11. The count under **Decisions** adds conversations that hold no decision.
    Six cards and two lines read "8 waiting for you".
    The guide says so; the component's comment says it "counts nothing itself", and it adds two lengths.
12. Smaller observations on the page.
    At 1280 px with a post-it open, the pane covers the right 16 px of each card, including the edge of **Send answer** (`many-postit-address-1280x800.png`).
    On touch, the enlarged link areas overlap their neighbours by 6 to 9 px: the post-it link over the first row of option buttons, and the board link over the post-it link.
    The board link "Main" is 29 px wide.
    The waiting time compares the device's clock with the server's `recorded_at`, floors at 0 and moves every 30 s; a device clock that runs ahead shows a longer wait.
    An option answers with one tap and cannot be withdrawn; on `origin/main` the post-it had to be opened first.

## What held

- Who sees what: each identity's `decisions` holds only the questions whose respondent it is; the commander, `fixture-claude` and `fixture-codex` each got exactly their own.
  `questions` already carries every question with its respondent to every identity, so the list shows nothing the state did not.
  `?session=` narrows the list with the conversations and does not change whose it is.
- Answered, superseded and stale questions leave the list; the order is the order asked; an answer by another identity and a blank answer are refused with 409.
- Two answers sent at once: one 200, one 409, one comment recorded.
- Compression: without `Accept-Encoding`, with `identity`, `br` or `gzip;q=0` the body is plain with `content-length`; with `gzip`, a browser's list or `*` it is gzip and chunked; the `ETag` is the same in every case and `vary: accept-encoding` is on both.
  `If-None-Match` answers 304 with no body with and without `gzip`, and with a weak form of the tag.
  HEAD answers the headers without a body.
  `/commands`, `/hook-claims`, `/identity`, the unknown route and the static files are not compressed; a 401 is not compressed because authentication is outside the layer.
  Oddities that cost nothing here: the 304 carries no `Vary`; `identity;q=0` alone answers 406 with the full plain body; a 409 on `/state` grows from 39 to 59 bytes when compressed.
  One strong tag for two codings departs from RFC 9110, which the requirement ordered and which matters only behind a shared cache.
- Cost on a copy of the installed store, release build, 30 requests each: 1,264,537 bytes and 55 ms of server CPU per request plain; 251,182 bytes and 91 to 96 ms compressed; 2.3 ms for a 304.
  A page that polls every 3 s pays the extra 40 ms only when the state changed.
  `ac workspace show` does not ask for gzip, so the command line reads the plain body as before.
- The eight new packages are `adler2`, `async-compression`, `compression-codecs`, `compression-core`, `crc32fast`, `flate2`, `miniz_oxide` and `simd-adler32`, all under MIT, Apache-2.0, Zlib or 0BSD choices.
  `cargo deny --locked --all-features check advisories sources`, the form `make verify` runs, passes.
  `make verify` checks no licences: `deny.toml` has no licence section.
- The split: the moved code differs from `origin/main` in two lines, the visibility of `identity` and the path to `credentials::key`.
  The router differs in the compression layer on `/state` and the handler's path; the body limits, the authentication layer and their order are unchanged.
  The five identity process tests pass.
  `server.rs` is 411 lines; `operations.rs` is 498 of 500.
- The specimen page shows one, several and none at 390 and 1280 px without sideways overflow (`specimen-*.png`).
- The new process tests passed 10 of 10 rounds and the new browser tests 20 of 20 runs.

## Mutants

Twenty-five mutants of the Rust and the page in a scratch copy, each against the workspace library tests, `workspace-command` and, for the page, the whole browser suite; four more of the Lean against the proofs.
Twenty-one of the twenty-five were killed.

Survivors, verbatim:

- R6, `board/mod.rs`: `let missions: Vec<String> = Vec::new();` in place of `let missions: Vec<String> = journal.missions.iter().map(|m| m.id.clone()).collect();`.
  No test asks a question in a conversation about a goal, so that branch of `goal_of` is reached only by the sample comparison.
- P5, `+page.svelte`: `<Decisions {data} {root} {send} disabled={false} {open} {visit} />`.
  No test presses a card while the page is disconnected or a submission is unconfirmed.
- P7, `Decisions.svelte`: `onclick={e => inside(e, () => {})}` on the goal or board link.
  No test presses that link.
- P10, `QuestionCard.svelte`: `&& answer === body) answer = answer;`.
  No test reads the box or the stored text after an answer was sent.
- L2, `Board.lean`: `def alsoNeedsMe (t : Thread) : Bool := needsMe t`.
  Every proof builds; see finding 8.

C4, a 304 answered only when `Accept-Encoding` is exactly `gzip`, passes the new process test and is killed by the browser test of the unchanged poll.
Killed: `decides` widened (sample comparison), no filter, any decision asking every conversation, newest first, no goal, `also_needs_me` as `needs_me`, stale read as asked, one work only, no compression, compression moved to `/commands`, compression only above 60 kB, no floor at 0, hours not wrapped, count of cards only, every `needs_me` beside the cards, Goals first, no touch padding, the page deciding the list itself, the line beside the cards opening nothing, the wait read from another question, and three Lean mutants (`decides` with stale, `alsoNeedsMe` without the commander's attention, `goalOf` with the task first).
The last of these was killed by the shape of its proof and not by its statement, which allows either order.

## Less but better

- The written-answer box in every card is the largest cost and the source of findings 2, 3 and 10.
  A card with the options and the link to its post-it, where the box already is, would be about half as tall and would leave one box per question.
- `Asked`, `decisions`, `asksViewer` and their three theorems in `Board.lean` are a model of two handwritten lines that nothing joins to the Rust.
  Either emit `asksViewer` over the projection of finding 9, or keep `decides` with its theorem and drop the model.
- `also_needs_me` is `needs_me` without a listed decision; the state could carry the conversations beside the decisions in `decisions`' neighbour list and drop the field from every conversation's standing.

## Named fixes

1. Let an option label wrap, and add a long unbroken label to the specimen so its overflow assertion covers it.
2. In the answer box, make Ctrl or Cmd + Enter send the answer and keep Ctrl or Cmd + Shift + Enter from sending the drafts from there.
3. When an answer is refused because the question changed or was answered, say that, and keep the written text where the person can read and copy it.

Findings 4 to 7 need a decision or a sentence in the guide and the contract, and can follow.

## Not checked

- A real phone, Safari, and a real input method editor; composition was checked with one synthetic key event.
- A device clock that differs from the server's; read from the code only.
- The compressed state through the tailnet proxy.
- The CPU figures compare one release build of the branch with and without `Accept-Encoding: gzip`; no build of `origin/main` was measured.
- `make verify` as a whole; the workspace library tests (17), `workspace-command` (66), the browser suite (65) and the advisory check were run, and Clippy, formatting, the models and the documentation checks were not.
- The worker's thirteen screenshots were not compared with these.
- During the CPU measurement the first run aimed about 150 requests at port 4899, which another local program held; they carried only the throwaway copy's fresh key and were answered 404.
  The measurement was repeated on a free port.

## Dispositions

The delegator chose "less but better" for the cards and dispositioned every finding; the revision after `64b89c7` answers them as follows.

- Findings 2, 3, 4 and 10, the written-answer box: accepted the smaller way; a card has no box.
  It shows the question, its options as buttons, how long it has waited, its goal or board, and the link to its post-it, where the one answer box for the question is.
  A question without options shows **Answer in the conversation**, linking to its post-it.
  The asker's name left the card with the box, since the post-it shows it.
  With no box, the drafts shortcut, the hidden written text and the second box have nowhere to arise; a plain two-option card is about 212 px on a 390 px phone, from 288.
  `QuestionCard.svelte` is back to `origin/main` but for wrapping option labels and its touch heights.
- Finding 1: accepted; an option label wraps inside its button, on the card and in the post-it.
  The browser test asks a question with a long unbroken option and asserts that the document is exactly as wide as the viewport at 390 × 664, 1280 × 800 and on the touch phone.
- Finding 3, a refused tap: accepted; when the server refuses an option because the question changed or was answered elsewhere, the list is read again and the card's place reads "This question changed; open the conversation", the last words a link to the post-it.
  The test makes the question stale while the answer is on its way, and checks the words, the link, that no answer was recorded and that the card's buttons were disabled while the answer was unconfirmed.
- Finding 5: accepted; `decides` in `Board.lean` takes the phase of the conversation's work, and a question in the conversation of cancelled work is not a decision.
  Two theorems state it, and the process test `inbox_and_show_list_the_same_decisions_and_cancelled_work_asks_nothing` cancels work with an open question and finds the question still `yours` in its post-it but neither listed nor `your_decision`.
- Finding 7: accepted; `inbox` reads `decisions` from the whole journal, as `goals` is read, and the same process test asks a question of one session in a conversation routed to another and compares `show` and `inbox` for that session.
- Findings 8 and 9, and the note on the Lean model: accepted the smaller way; `Asked`, `decisions`, `asksViewer` and the theorems over them are removed.
  `decides` and `goalOf` stay translated and compared.
  Rust reads both a conversation's `asked` fact and the list from one filter over `decides`, and `alsoNeedsMe` is pinned by a theorem that a decision's conversation is never also listed, which fails under `alsoNeedsMe := needsMe`.
- Finding 11: accepted; the count beside **Decisions** counts the cards alone, and on touch every link and button of the section is at least 44 px tall without enlarging past its box, so no two touch areas overlap; the test checks both over every control of the section.
- Survivors: R6 is killed by a question asked in a goal's own conversation; P5 by the disabled buttons during an unconfirmed answer; P7 by pressing the goal link, which moves the address to the goal's board; P10 by reading the post-it's stored answer after a written answer was sent.
  L2 fails the build of the proofs.
- Finding 6 and the rest of finding 12, recorded limits: a question that goes stale leaves the list without a notice, and one asked again is listed last with its new waiting time; one tap on an option answers and cannot be withdrawn; the waiting time reads the device's clock.
  The [page guide](<../../../web/Workspace.md>) says all three.
- Recorded limits of the compression: a `304` carries no `Vary`, and `identity;q=0` alone is answered `406`; the [workspace contract](<../../../crates/ac-cli/src/workspace/Workspace Contract.md>) says both.
- Not done: the overlap of the open post-it pane over the cards at 1280 px and the 29 px board link were not changed.
