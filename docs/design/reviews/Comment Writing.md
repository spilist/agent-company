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
