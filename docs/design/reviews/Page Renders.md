Review of the change that moves the page's decisions to the server, described in the [workspace contract](<../../../crates/ac-cli/src/workspace/Workspace Contract.md>), at its shipment boundary.

## First revision

Two independent reviewers read commit `6571a55`; both said to ship with changes.
Their findings reached the author as one consolidated list from the delegating session, so the wording below is that list's and individual attribution is not kept.
The revision that answers them has not been reviewed again.

- `inbox` contradicted `show` for one credential, because the journal was narrowed to the session before currency, standing and goals were read. Act Before Ship: every reading is taken from the whole journal before narrowing, and a process test compares the two.
- What an interpretation concerns was selected by handwritten Rust. Act Before Ship: `named` and `concerned` are in [Board.lean](<../../../crates/ac-cli/src/journal/spec/Board.lean>) with theorems for a named mission's tasks, a named task's mission, unrelated work and a sibling conversation's interpretation.
- Twelve of thirteen single-line mutations of the handwritten fact gathering survived the command suite. Act Before Ship: the existing command tests observe a link alone, a direct task conversation, unrelated work, a second frame, a publication with and without a basis, two conditions of different level, and consumer, owner, spoken and outdated each both ways; the mutations were run again and each fails a test.
- The theorems did not pin their definitions: a goal that never closes and an urgency that is always zero satisfied all of them. Act Before Ship: goal closure, currency and the uncovered and recent marks are stated as characterisations, urgency is strict, a finished task's standing excludes the four it must never read as without a side condition, and an unreadable time is stated unconditionally.
- Emitted Rust written as text had samples that missed an order-dependent copy. Act Before Ship: the model tests add entries with the late or unreadable time first, a goal with unfinished work in the middle, and the concern rule over links, targets, interpretations and journals.
- The `required == Some(0)` abstraction in the emitted critique label was unjustified. Act Before Ship: a theorem states that any selected critique reads as an unrecorded selection does.
- Each entry's time was parsed once per conversation that concerned it. Act Before Ship: a snapshot reads each distinct time once.
- The words for a task's phase existed in the page and in Lean. Act Before Ship: the snapshot serves `task_labels` and the page's copy is removed.
- The board's shared-question check read raw answer fields. Act Before Ship: it reads the served question state.
- The contract did not list the new fields' values, say which are display wording, or state the tie-break of condition order, and the delivery contract did not mention the attempt's new fields. Act Before Ship: both are stated.
- Whom a frame asks was matched with `matches!`, so a new value would silently read as none. Act Before Ship: the emitted match is exhaustive.
- An outdated interpretation still counts under **Needs me** after the commander answers by commenting, because that count reads whom the latest frame asked whether or not it is current. Valid but Defer: this is a wrong answer on the page, inherited from the page's own rule and kept unchanged here; it is on the [roadmap](<../../Roadmap.md>).
- Currency compares wall-clock times, so a clock stepped back can make a later entry look earlier. Valid but Defer: an order that does not depend on the clock needs frames and journal entries to share a sequence.
- `Board.lean` lives in the journal's specification, so `make test D=workspace/board` builds no Lean. Valid but Defer: the delivery, wiki, files and provider rules follow the same arrangement.
- The conversation pane selects its related links and tasks itself. Valid but Defer: it is not the same selection as what an interpretation concerns, since it ignores frame links and includes other conversations' interpretations of the same target, so serving it needs its own rule.
- The knowledge panel selects unadopted proposals and earlier publications itself. Valid but Defer.
- The page prints "You" for the commander whoever is connected. Valid but Defer.
- The latest-input status still gathers its facts in the page. Valid but Defer: it is the next change, and needs a status per message.
- Conditions of one level sort by byte order, so capitals come first. Over-Worry: subjects are written by checks in one style.

Two dispositions differ from the request.
The kind a name was given with, mission or task, is dropped from the concern rule without a proof that it is redundant: ids are request keys, which the journal keeps distinct, and the rule says so.
The emitted `status`, `frame_current`, `goal_closed`, `mark`, `named` and `concerned` stay written as text, not tables: `status` is finite but has 28,672 rows and its model test covers every one, and the others range over numbers and lists.
