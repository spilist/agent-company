Independent reviews of comment writing on the workspace page: the `amend` operation, the delivery of corrections and schema 13 on the server, and writing, holding, sending and editing on the page.

## The implementation

One independent reviewer, arranged by the delegating session, examined commit `4127894` on `worker/comment-ux` for rules, records, delivery and migration, and recommended merging after four named fixes.
Fresh-Eye Satisfaction: parent-delegated.
The reviewer ran the workspace domain's proofs, models and process tests, drove a throwaway server against a stand-in overlord through orders of post, send, amend, acknowledge, refusal, failure, hook claim and reassignment, upgraded a copy of the live store, and applied 26 mutants.

What held: only the author amends, for the commander, an agent and an automated reporter alike.
The stored message keeps its body, source and digest, and every amendment is its own record that names what it amends.
Grants, commissions, bindings and interpretations that cite the message still verify against the original digest.
An amendment changes the conversation's coverage digest, so a proposal made before it cannot publish and adopted knowledge reads as outdated.
A message amended before its receiver was given it left once with its latest text; one amended after left once more as a correction, also through the hook, also after a refusal, and never to its author.
A copy of the live store with 143 messages and 125 acknowledgements upgraded with every message byte-identical, every acknowledgement holding the original, and the same view as the running service; the earlier build refused the upgraded store and read the kept one.
The new process test passed ten of ten runs.

- A hand `acknowledge` made after an amendment recorded the latest text as held, though the session had only been typed the original, and the correction was never sent: one post, nothing pending, the receiver named as holding the latest. Act Before Ship: an acknowledgement says which text was read, under a process test.
- A corrected request did not reach where intent is read: the mission's `original` kept the first words without a mark, and an interpretation made after the amendment could cite only the original, because the amendment's digest and id were both refused as a source. Act Before Ship: the commander's amendment is citable or the mission view carries the amendment, and the contract says which.
- An answer was amended after work was created on it, without the basis check the answer itself needed, and the question kept reading `answered` with no mark. Act Before Ship: an answer is superseded through its question, not amended, or the question shows the amendment.
- The bounded model was unchanged and holds no amendment, no held text and no hand acknowledgement, while the contract said its invariants cover a correction; that is true of typing a text once and of nothing else. Act Before Ship: the model gains the held text with amend, acknowledge and the restoring undo, or the contract states what is not modelled.
- Six mutants survived: an author fact that ignores the conversation, a blank amendment, a hand acknowledgement that records the original as held, one that never raises what is held, an amendment record that does not name its message, and an amendment stored with a wrong time. Act Before Ship: each is killed by a test.
- A message amended after adoption kept the mark `covered`, since the mark counts places and not texts. Valid but Defer.
- An intermediate text a receiver was given stays in the table but cannot be read through `show`, which gives the original and the latest. Valid but Defer.
- A correction whose request failed leaves the receiver recorded as holding it, and the same text cannot be amended in again. Valid but Defer: the contract's advice to post again is reworded for a correction.
- Amending back to the first text sends a receiver that never got the middle text a correction equal to what it holds. Valid but Defer.
- After a reassignment the earlier receiver, which was typed the original, gets no correction. Bundle Anyway: it no longer owns the conversation, and the contract says so.
- The hook's first line gives the original's time for a corrected text, and a correction's hold is counted from the original's time. Valid but Defer.
- The unread selection ignores a row it cannot parse and would then type the original text. Act Before Ship: it fails instead.
- The equal-text refusal lives only in Rust, and the page matches an attempt to the latest text by digest in handwritten TypeScript. Valid but Defer: both move to Lean with the next rule change.
- The SQLite function, its dependency feature and the repeated subqueries of the unread selection could be replaced by one read filtered with the generated rule, and the `posted` input of the status rule yields one constant label. Valid but Defer.

Not examined: the page and its browser tests, a real overlord or pane, the whole of `make verify`, two amendments racing from two processes, and an amended message that carries images.

## The page

A second independent reviewer, arranged by the same delegating session, used the page of commit `4127894` on a fixture server at 390x664 and 390x844 with touch, 1280x800 and 1920x1080, compared it with the legacy page's source, and applied 24 mutants to the page code.
The verdict was not ready for the commander's judgement: the three complaints were answered, with the input inside its conversation, the legacy keys and an editable sent message, and what was wrong lay around them.

- Written text existed in one browser only, so a second browser showed no written count, and the main session accepted the reviewer's overruling of browser storage. Act Before Ship: written text is held on the server, in a table of drafts per identity outside the message record.
- An open edit was dropped without a word: sending while a written message was being edited sent its old text, Escape in the editor of a sent message closed the pane, and Ctrl+Shift+Enter there fell through to the page-wide send. Act Before Ship.
- The send arrow sent everything written on every post-it while looking local, was enabled with nothing typed, and stood beside a "Write" that did not explain itself; on a phone the header's "Send N written" repeated it out of thumb reach. Act Before Ship: the buttons say what they do in words, and a phone keeps one of the two.
- "Not sent" meant both what the commander had not yet sent and what the workspace had not yet put into the receiver's pane, one above the other on a post-it. Act Before Ship: two different words.
- A sent message landed off screen in a long conversation, a long written message pushed the input out of view, and nothing handled the on-screen keyboard or the safe area. Act Before Ship.
- Touch targets were under 44 px, Delete asked nothing and could not be undone, and pasted images showed as a word and not a picture. Act Before Ship.
- An empty board showed its open input and a "Write a message" card together, "New post-it" did nothing visible once the board held a written item, and an opened conversation focused its title. Bundle Anyway.
- Nine page mutants survived every page spec: the two composition guards, a refused message stopping the rest, the storage listener, one storage key for all identities, an in-flight guard that is probably equivalent, an empty edit deleting a written text, an unchanged or empty amend reaching the server, and a layout height. Act Before Ship for seven; the in-flight guard and the layout height were left.
- To remove: the always-null `draft` of a saved submission, the old per-conversation storage key, and the shortcut test written three times.
- Text typed but not yet written leaves no sign on the board once its pane closes, a goal's board is absent until its name is clicked, the phone input is 215 px wide, and the page is English throughout. Valid but Defer.

Not examined by the page review: a real phone, where the keyboard overlays the page, a real Korean input method, and Safari's storage eviction.

## Dispositions

The second worker session, `comment-ux-2`, answered both reviews on `worker/comment-ux-2`; each line names what settles the finding.

### Server

- Hand acknowledgement after an amendment. Fixed: `acknowledge` names the `digest` of the text read, the session then holds that text unless it holds a later one (`acknowledged` in `Delivery.lean`), and `a_hand_acknowledgement_names_the_text_it_read_so_a_later_text_still_arrives_once` types the correction once after the original was acknowledged and nothing after the latest was.
- A corrected request and intent. Fixed, both ways the review offered: a source names one text, so the commander's amendment is citable by its id and digest, and a mission revision that cites an earlier text carries `amended`; the workspace contract says which text is the basis, and `an_amended_request_is_citable_and_intent_read_from_an_earlier_text_shows_the_amendment` holds it.
- An amended answer. Fixed: an answer is never amended (`amending` in `Compose.lean`), and the refusal names the path through `supersedes`.
- The bounded model. Fixed by the model, not by wording: `Delivery.tla` holds each message's texts, the held text, the texts read, amendment, hand acknowledgement and the restoring undo, with the invariant that a text recorded as held is one a recorded attempt gave or the session read, and two new broken variants.
  The model found that the undo must take back only the text its attempt gave, which `restored` now states, and that a refusal undone after its attempt expired would record a text nobody gave; Lean proves the ten-second answer limit keeps the attempt in flight.
  The model has 1,912,116 distinct states and runs in about 35 seconds.
- Six surviving mutants. Fixed: each was applied again and fails `an_amendment_belongs_to_its_message_conversation_and_moment_and_is_never_blank`, the hand acknowledgement test or the intent test.
- The unread row that cannot be parsed. Fixed: the claim fails, under a unit test.
- The equal-text refusal in Rust alone. Fixed with the answer rule: `amending` holds blank, unchanged and answer, and the page reads the same table.
- A failed correction and the advice to post again. Fixed in wording: the author amends once more with a changed text.
- The mark `covered` after adoption, intermediate texts unreadable through `show`, amending back to the first text, the hook's first line and a correction's hold, the page's handwritten digest match, the SQLite function and the constant `posted` input. Deferred as the review proposed; none was changed.
- Reassignment. Unchanged, as the review proposed.

### Page

- Written text in one browser. Fixed: drafts are kept by the workspace per identity (`Compose.lean`, `workspace_drafts`, schema 14); the browser test writes in one browser context and edits and sends in a second, and the process test compares the message record before and after a draft.
- An open edit dropped. Fixed: a send first saves every open edit, the sent-message editor takes every save key, and Escape leaves the edit; one test at each size.
- The send button. Fixed: it reads "Send", "Write and send all (N)" or "Send all (N)" with the count on other post-its beneath, is off with nothing typed and nothing written, and a phone keeps only the input's send.
- Two meanings of "not sent". Fixed: send is the author's act and deliver the workspace's, in the generated labels.
- Scroll, long written text, keyboard and safe area. Fixed and measured at 390x664, 390x844 with touch and 1280x800; the overlaying keyboard is a stubbed `visualViewport`, since Chromium raises none, and no real phone was observed.
- Touch targets, deletion and pictures. Fixed: 44 px under a coarse pointer or phone width, "Undo delete" once, and thumbnails.
- The three small ones. Fixed.
- Surviving page mutants. M01, M03, M08, M21 and M22 were applied again and each fails a test; M14 in its new form, a draft kept elsewhere not picked up, fails too; M19 has no page form now, because the server sends no other identity's drafts, and the process test holds that rule. M20 and M24 were left as the review proposed.
- To remove. Removed: the `draft` of a saved submission, the old storage key, and the three shortcut tests, now one helper over the generated `keyAction`.
- Typed and unwritten text showing nowhere, the goal's board, the input's width and the page's language. Deferred; with drafts on the server the tab-title count and leave warning the review offered as a minimum were not added.
- Changed behaviour to know: Write needs the workspace, so offline the text stays in its input.

## Recheck, 2026-12-10

The same two reviewers examined commit `2ee540e` on `worker/comment-ux-2`.
Fresh-Eye Satisfaction: parent-delegated.

### Server

The reviewer recommended merging after two small fixes to the model.
It ran the workspace domain's proofs, models and 62 process tests, applied 27 mutants, drove the draft routes on a throwaway server and upgraded a fresh copy of the live store from schema 12 to 14.

The four server findings are closed in code and each is held by a test that fails when the defect is put back.
An acknowledgement that records the latest text whatever digest it names fails the hand acknowledgement test.
An amendment that cannot be cited, one cited from another conversation and a mission that shows no amendment fail the intent test.
An amended answer fails its own test.
The six earlier survivors and the unreadable amendment row are killed.
No sender of `acknowledge` exists outside tests, the page's instructions and the contract state the digest, and a client that omits it is refused with the missing field named.
A draft is read, changed, removed and sent by its author alone; another identity's post under its id is refused and leaves nothing in the request log; two sends started together record one message; a draft changes no coverage, delivery or journal entry.
The copy of the live store, 151 messages and 134 acknowledgements, upgraded with every row byte-identical and the same view as the running service.
The split of the delivery store moved lines without changing them.

- The undo's condition, that a refusal takes back only the text its attempt gave, is pinned by nothing: without it the model reports no error and the same 1,912,116 states, and the Rust call survives the same change, while the record above says the model found it. Act Before Ship: an invariant that a text acknowledged by hand is never taken back, with a broken variant and a process test of that order, or the sentence is corrected.
- The model takes 40 seconds and 775 MB at two messages where one message with one amendment gives 7,944 states in 2.4 seconds with all six broken variants still rejected. Act Before Ship: `Messages = {1}`, or two messages with two attempts at 5.9 seconds.
- A draft kept by one identity changes the state tag every identity reads, so every open page fetches the same view again. Valid but Defer.
- Two draft mutants survived, an id longer than 96 bytes and images not checked when a draft is kept; both are checked again when the draft is sent. Valid but Defer.
- An unknown image in a draft is refused with "Query returned no rows". Valid but Defer.

Not examined by the server recheck: the page and its browser tests, a real overlord or pane, the whole of `make verify`, and a draft or an amended message that carries an image.

### Page

The reviewer walked the page on a fixture server at 390x664 and 390x844 with touch and at 1280x800, reran the earlier survivors and applied nineteen fresh mutants, of which eighteen were killed.
The verdict was ready for the owner to judge on his desktop and phone: nine of the eleven hesitation points of the first review are gone, two have moved to something smaller, and nothing that remains loses text.

- A slow draft save shows nothing: with the request held for three seconds the text stays in the input and Write stays enabled, and typing on leaves the first text both written and at the start of the input, so writing again duplicates it. Act Before Ship.
- A refused save is announced under the top bar, far from the input, in the server's words alone, without saying the text was not written. Act Before Ship.
- One mutant survived: sending goes on although an open edit could not be saved. Act Before Ship: the send stops and says so, under a test.
- "Open the terminal" is 110x14 px on a phone. Act Before Ship: a 44 px touch target that leaves the desktop look alone.
- Text typed but not written is kept in that browser alone and shows nowhere once its conversation closes. Valid but Defer.
- Two devices editing one written message: the last save wins without notice. Valid but Defer.
- With a keyboard taking 300 px of a 664 px phone the conversation is 30 px tall, a long written block shows about two lines of its editor, "Terminals" truncates the update time at 390 px, "Original · edited" puts the time before the arrow on a phone, and writing on desktop shrinks the conversation without scrolling again. Valid but Defer.
- "New post-it" does nothing visible when its board holds a written item, a goal's board appears only after its name is clicked, and the message input, "Source & receipt", the company button and the view switch are under 44 px and older than this work. Valid but Defer.

Not examined by the page recheck: a real phone's keyboard, where `interactive-widget=resizes-content` and the visual viewport were only emulated, a real Korean input method, and whether the send row clears the home indicator.

### Dispositions of the recheck

The third worker session, `comment-ux-fix`, answered the recheck on `worker/comment-ux-2`.

- The undo's condition. Fixed by pinning it, in the model and in the product.
  `Delivery.tla` gains `kept`, the highest text a hand acknowledgement recorded as held, the invariant `HandKept` that an undo never lowers what is held below it, and the constant `OwnText`; the variant `Delivery-UndoAny`, which restores what the attempt corrected whatever is held by then, violates `HandKept`.
  The invariant is narrower than the reviewer's wording: an acknowledgement that raised nothing, of the refused text itself or of an older one, is still dropped with the refused attempt, which the delivery contract already accepts.
  `a_refused_attempt_takes_back_only_its_own_text_and_not_one_acknowledged_by_hand_since` holds the stand-in overlord's answer while the original is in flight, amends, acknowledges the amendment by hand and then refuses the original: the acknowledgement stays and nothing is typed. With `restored` replaced by `message.corrects` at its call that test fails.
- The model's size. Fixed: the model and all seven variants run with `Messages = {1}`, `Attempts = 2`, `Runs = 2` and `Amendments = 1`, 1,876 distinct states and about one second each, most of it the start of the Java machine; every variant violates its named invariant there.
  They still do with one run, but one run leaves the controller stop out of the model, so two were kept.
  The whole model was also run once at the earlier constants, two messages, three attempts and three runs, with `HandKept`: 1,912,116 states and no error in 43 seconds.
- A slow save. Fixed: the text leaves the input when Write is pressed and shows above it as "Writing…" until the workspace answers, what is typed meanwhile stays in the input, the send button counts the text being written, and the browser remembers a text whose answer has not come and returns it to the input on the next load unless the workspace kept it.
  `comment-keep.spec.ts` holds the draft request, and a second test answers it only after the page has read the draft from the workspace, where it must show once.
- A refused save. Fixed: the refusal is said beneath the input, once, as "The written message was not kept; it is still in its input." followed by the workspace's reason, and the text returns to the input before what was typed since; a refused edit, deletion and undo of a deletion are said there too.
- Sending past an unsaved edit. Fixed: the send stops, the edit stays open and its input says "Nothing was sent: this edit could not be saved."; the surviving mutant now fails `sending stops and says so when an open edit cannot be saved`.
- The terminal link. Fixed: under a coarse pointer or phone width its touch target is at least 44 px each way, reaching up over the title and not into the view buttons, and its line stays where it was; desktop is unchanged.
- Twelve page mutants of these four fixes were applied and each fails a test of `comment-keep.spec.ts`.
- Recorded limits, not built: text typed but not written is kept in that browser alone and shows nowhere once its conversation closes; with one written message open in two browsers the last save wins; a draft kept or removed changes the state tag of every identity, so every open page reads its view again; a draft's id length and images are checked when it is kept but no test holds that, and the send checks them again. The page's instructions and the workspace contract now state them.
- The text of the unknown-image refusal and the remaining layout points. Deferred as the reviewers proposed; none was changed.

## Holding a send across navigation

The [reopen test](../../../web/tests/workspace.spec.ts) once found the submitted text as a saved message while still waiting for its outgoing preview.
Fetching the command before delaying its receipt allowed a state poll to observe the commit.
[Outgoing comments](../../../web/src/workspace.ts) remove the preview when that key appears in the conversation, so waiting longer cannot restore it.
The navigation case now holds the request before commit while checking the preview and its lack of an edit control.
The same-conversation case still delays the receipt after commit.
Both check the new draft after reload and one stored copy of the submission.
Three paired runs passed with the original assertion deadlines.

## When a board read overlaps a draft change

In the [open edit test](../../../web/tests/comment-ux.spec.ts), a phone showed **Send 1** even after the server returned both drafts.
A read started before the amendment receipt and its retry crossed the next draft save.
[Refresh](../../../web/src/routes/+page.svelte) protected the local edit by skipping the drafts but kept the response ETag.
Repeated 304 responses left the send list incomplete.

A skipped draft list invalidates the board ETag so the existing retry requests a full response.
The first view has its own validator and never populates the send list.
With the second read held across the save, both a stale answer and one already containing both drafts led to a fresh read that preserved the open edit.
The next unchanged poll returned 304.
The test checks the scope before sending and every new destination and body afterward, since the last two bodies alone could hide a duplicate or swapped destinations.
