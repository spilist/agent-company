The live SvelteKit workspace connects the commander and delegated sessions to requests, target conversations, independent evidence, technical assessments and adopted knowledge.
Its [workspace contract](<../crates/ac-cli/src/workspace/Workspace Contract.md>) owns persistence, authority, session pickup and recovery semantics.

## Run locally

Build with the repository's pinned toolchain:

```sh
cargo xtask web-bootstrap # first time only; not while workers link to this checkout
cargo xtask workspace-view
cargo xtask install
ac workspace serve "$STORE" "$PWD/web/dist/workspace" 127.0.0.1:4817 http://127.0.0.1:4817
```

Open `http://127.0.0.1:4817/agent-company/` and enter the value printed by `ac workspace key "$STORE"`.
Register an existing session with the commander credential before routing work to it; an unassigned request can be created first.
The browser keeps the capability for its tab; Disconnect clears it while retaining drafts.
Keep commander and session credentials in private files; do not paste them into requests, issues, source files or URLs.

## Page updates

**About this page** in Settings shows the full Git revision of the loaded client.
A visible tab or home-screen app checks the served revision every three seconds and on return, including reconnect and page restoration.
Allow one successful response after the next check.
After a failed check it keeps the page and tries again.
A tab opened before these checks shipped needs one manual reload.

An idle page reloads at its current address, restoring the board, conversation and article reading positions.
When an article reflows during reload, the reader keeps the visible block in place until you interact with the page.
While typing, **New version ready** appears until you send or leave the field.
Finish or cancel an open message edit first, and close Settings.
The page waits for uploads and writes and checks the version again before reloading.
If the server still delivers the old page, the notice stays visible and the tab stops automatic reloads for that pair of revisions.
Refresh manually after the server finishes switching builds.
For a screenshot, attach it while viewing the page you want to report.
The recorded client release identifies the page that attached the file, even if you send the draft on a later release.
An imported image by itself cannot establish the release at capture.

## Writing

On a phone at the workspace root, **New request** works alongside Decisions before the rest of the company loads.
A confirmed request shows **Request received** and keeps the next text in place; an answer chosen there shows **Answer recorded** with the chosen words. **Open it ↗** beside either opens the conversation that recorded it. **Open goals and conversations** loads every goal and conversation in short form.
The page also reads that form, with the conversation of the saved work, to recover previously saved work or check an uncertain delivery. Retry uses the original request key.
The initial Main whiteboard is available without creating a goal or supplying task metadata.
An input belongs to what it writes to: an open conversation has its **Message** input at the bottom of its own pane, in every view of the pane, a report card in it shows the replies recorded on that report and turns that input to the report, a goal's board and the board of everything else have **New post-it** at the bottom of the page, and home, a repository and an area, which have no conversations of their own, have **New request**; an answer to a decision takes pasted or attached images like any message, and they stay with the recorded answer.
Every place that writes is drawn by one [frame](src/ComposerFrame.svelte), at the bottom of its page or pane with the same controls in one row; the place only says where the words go and what each control sends. The field takes a row of its own only where the controls leave it too little width, as on a phone with the on-page keyboard open. Attached images stand before the field.
A choice answers a decision when a finger goes down on it after it has stood in one place on the screen for half a second, and up on the same choice. A card that moves, appears, is replaced or follows a send starts that half second again. The choices never look different meanwhile: a press that comes too early sends nothing and says so beside them. Enter counts on the choice of the same question that holds the focus.
A conversation has one input for as long as it is open, and its [target](src/answer-target.svelte.ts) is the conversation, one decision or one report. Only the person changes the target: **Answer the decision** above the input or a decision card on the board turns it to that decision, **Reply on this report…** on a report card turns it to that report, and **Write a message**, shown while the keyboard is closed, turns it back. Once the person's own answer is recorded, or the words left for a closed decision are sent, an input with nothing in it writes messages again; words left unsent there come back with it, and **Send** waits until the person touches the input, so a late second tap on **Answer** never sends them. A decision that arrives, closes elsewhere or is replaced never turns it, and an input that holds words or images stays where it is and says that its decision is answered or closed. The input names the decision it answers or the report it replies on. A reply is recorded with that report and its commit, and the input stays on the report after it is sent.
Reload and Back find what the person last turned the input to, also at an address that names a decision; a decision card or link opened anew turns it to that decision.
For half a second after a conversation opens, its input turns or something is sent, nothing there can be sent, chosen or turned, also with the send keys until something is typed, so the second tap of a double tap reaches nothing that appeared under the finger; the controls are dimmed for that time.
When that decision closes, the words and the cursor stay, nothing can be sent as an answer, and the input offers **Send as a message** and, for a decision that another one replaced, **Answer the new question**, which takes the words to that one once no image is still uploading.
What is typed and attached is kept per target in this browser. The control for the other target says when something there is not sent yet, and words left for a report or a closed decision stay reachable unless its recorded answer already carries them. Words whose save is not confirmed count as unsent there, and [one function](src/drafts.svelte.ts) decides this for the input, the decision card and the first read. When such a save fails while the input is elsewhere, the words return to their own target with the reason. Sent words leave their input when the workspace confirms them, also when the conversation closed or another view retried them, and words changed since stay. Words that move to another question are saved there before they leave this one, and a saved answer this browser cannot read never keeps its conversation from opening. An answer's text and images stay where earlier releases read them. An image keeps uploading for its own target when the input turns away or the conversation closes; if the page closes first, the input says so until the person dismisses it. An image refused in sight is told there and not remembered after a reload. The open decision keeps its own control; two or more other saved items fold into one row that opens a list with its own scroll. Everything the input shows besides the words being written and its buttons is in one part above them that scrolls by itself.
A choice in the card answers at once, but words written for that decision and not shown in the input are shown first, and it waits while such words are being saved. The choices wait for an image on its way to the answer.
While the input answers, **Comment** sends its words to main like any message, and the written-message keys below keep their meaning there: Ctrl/⌘+Enter keeps the words as a written message, and with Shift everything written is sent. Neither answers the decision.
No input floats over the page.
Writing and sending are two steps.
**Write**, or Ctrl/⌘+Enter in an input, keeps the text as written: the workspace holds it as a draft of the connected identity, outside the message record, so it shows where it was written and is counted on its post-it in every browser of that identity, and it can be edited there or deleted until it is sent.
The text leaves the input when Write is pressed and shows above it as **Writing…** until the workspace answers, so a slow answer is seen and nothing is written twice; what is typed meanwhile stays in the input.
A deletion offers **Undo delete** once, and a change made in another browser since the draft was read is refused and said at the input instead of overwritten.
An editor left open in one browser keeps its text while another browser saves the same written message, and once the page has read that save, saving the open editor replaces it without notice: the last save wins.
Text that is only typed can be lost when one input is open in two tabs: separate browser storage calls are not atomic and simultaneous edits are not merged.
The send button of an input says what it will do, **Send**, **Write and send all (N)** or **Send all (N)**, with the number written on other post-its beneath it, and is off while nothing is typed and nothing is written.
It and Ctrl/⌘+Shift+Enter anywhere on the page send everything written, on every post-it, in the order written; an open edit of a written message is saved first, and in an input that key first keeps the text being typed.
When an open edit cannot be saved, nothing is sent and its input says so.
A message the workspace refuses stays written with the reason shown, and the others still leave.
When the workspace cannot be reached or refuses, Write keeps nothing: the text returns to its input, before anything typed since, and the input says beneath it that the text was not kept and is still there.
Text typed and not yet written is remembered by that browser alone and shows nowhere once its conversation is closed.
A key that ends an input-method composition writes and sends nothing.
A new post-it sent by itself opens its conversation only on the board page where you pressed Send.
Only the original send opens it. Retrying leaves the current board or conversation open, even after a reload.
**Edit** on a sent message of your own replaces its text at once: the message shows the new text and **Edited**, **Original** opens the first text, and nobody but the author can do it.
Messages, report replies and answers draw Markdown: bold, lists, headings, code, tables, quotes and links. Line ends, dates, globs and names such as `snake_case` stay as typed, HTML stays text, and **Edit** opens the original.
In that editor every save key saves the edit and sends nothing else, Escape leaves the edit and not the conversation, a blank or unchanged text is not sent, and a message that answers a question offers no edit.
A conversation opens at its latest message unless a decision link names the reading position.
At the bottom it follows messages and images as they arrive.
Scroll up to keep reading in place and use **New messages** to return to the bottom.
A comment the workspace marks as a landing review record shows folded as **Landing review record** on its report card or in the conversation, apart from replies. Open it to read the record exactly as written, with its attachments. In the conversation, **Message options** shows the source and receipt, and the author can edit under the usual answer restrictions. Report cards and the reader keep records read-only. It is neither install approval nor the current merge state, raises no **New messages** and never stands in a conversation's preview.
When you send a conversation message, its text and image previews appear there as **Saving draft…** while the workspace keeps your text.
**Waiting for earlier messages…** means the message is queued behind another submission.
**Sending…** begins when its own request starts, and **Saved** lasts until the workspace shows the matching comment.
The 15-second receipt deadline starts with that request.
While reading above the bottom you can jump to the outgoing message with its status button.
These labels describe the submission only.
The delivery indicator reports what the receiver has seen.
A refused message remains editable above the input with its reason.
If the draft save fails after you reopen the conversation, the original text and pictures return before anything you have typed since.
**Receipt unknown** keeps the original request for **Retry saved submission**, even when a newer draft is in the input. Only that button sends it again. A 4xx answer other than 401 is a refusal and hands the words back. When another tab settled the same send, the next read of that conversation ends it here too, because that tab may have sent refused words again.
In an open conversation the retry button appears just above the input, leaving the first message in a short conversation in place.
A resize that brings the bottom into view while you read older messages does not restart automatic scrolling.
Written messages scroll in a bounded block above the input, and the pane ends where the visible page ends, so the input and its send stay in view above an on-screen keyboard.
A decision link and an explicit reveal of an editor keep scroll control instead of following the bottom.
The unknown receipt checks do not cover a server restart, a suspended page, an identity change during a send or a later input kept with Ctrl+Enter during a retry.
On a touch screen every control of these steps is at least 44 px, and attached images show as small pictures before and after writing.
A receiver that was already given the earlier text is given the correction once.
Pasted or selected images can be attached to a message before it is written; while the image is being preserved the composer shows its upload progress on a phone.
The company and repository views keep closed goals under their owning product. Expand the history to see the area, accepted and cancelled work separately, and the recorded acceptance date when available. A goal can close with every task cancelled. Closure alone says nothing about achievement.

The page is a left sidebar and a stage, the shape of overlord's, with a conversation docked to the right of the stage instead of covering it. The company is the stage at `/agent-company/`: the decisions waiting for the commander from every repository come first, each naming its repository, then what is stopped for everyone, then the table of goals, then the waits whose goal the table does not draw, and below them one line for each repository. That line counts the open goals, the tasks that run there for the goals of other repositories, and the closed goals with open questions. Without an open goal it also names one accepted task, the first of the list, with the goal it was for when another repository owns that goal, and the time of its acceptance only when it is recorded; it is never called the latest, since a later acceptance may lack its time. Inside a repository, without an open goal, a line says who it waits on (Lean `productDetail`; one count per session and conversation, including you once when the same conversation needs you and awaits your judgement). The page lists the work running there for the goals of other repositories, naming each goal, and lists the accepted work, newest first by the time of the acceptance of the report the task stands on and then the work whose acceptance time is not recorded, with who accepted it; with an open goal that list opens on request. The Decisions and Waiting of a repository hold the rows of the work that runs in it, so a row about overlord work under an ac goal is under overlord, not under ac. A task, its wait and a decision on it belong to the product the work runs in and a goal only to its own product (Lean `placeIn` and `productLine` in `Board/Work.lean`), so work run in overlord for an ac goal shows in overlord without adding a goal there, and each accepted task is listed once. The one whiteboard for everything else, which holds main, sessions and documents, comes last as one line that counts its conversations and those that need the commander, and opens them. A repository is the next level at `/agent-company/REPOSITORY`: its whiteboards are drawn as rectangles, one for each goal and one for each area of the `docs/Areas.yaml` of its checkout on this machine, and a checkout without that file has no areas. The conversations of a whiteboard sit inside it as small post-its with their last words, so which conversation belongs to which board reads at once; the server places each conversation on exactly one whiteboard, its goal's or the one for everything else, and the page only draws. A goal's whiteboard shows one square for each completion condition (■ met, □ not met, ◇ undecided, × dropped) and no count in words; an area names its goals, and no goal names its area yet, so the board of everything else says how many conversations and goals have no area, and nothing guesses one. The standing checks sit on the whiteboard of the area that owns them, the company's work, which they are evidence of in [Areas.yaml](<../docs/Areas.yaml>), and only a check that needs attention marks its rectangle. A whiteboard opens, zoomed in, at `/agent-company/REPOSITORY/mission:ID` or `/agent-company/REPOSITORY/area:REPOSITORY:ID`, or at `/agent-company/other` for the board of everything else, and a conversation under it at `.../BOARD/THREAD`; an address of the earlier shape, `/agent-company/mission:ID` or `/agent-company/mission:ID/THREAD`, is replaced by the address that names its repository: a goal's shows its conditions by the work that carries them, who works on each and the newest reports and wiki pages, then its post-its. The sidebar lists the whiteboards, a **Recent** view of conversations by their last words, and the **Links** page, which the server lists from the boards, each repository's documents and the wiki; it collapses to a rail, and on a phone it is a rail that opens over the page.

When a goal spans repositories, each visible work item names its repository if it differs from the goal's home.
The summary omits completed work and the detail page retains it.
Open that work from the goal to keep its conversation on the same board.

The navigation rail stays on the left when the sidebar opens, closes or switches between boards and terminals.
Home returns to the top of the company even when the desktop stage has scrolled independently; a conversation header keeps only Close, and adds Terminal only when its receiver has an attached Overlord screen.
On a phone, Boards opens the list over the stage.
On desktop, use the arrow on the bottom edge of the list to collapse or expand it.
The virtual keyboard control appears on touch devices.
**Recent** groups the conversations the commander started apart from its replies and decisions in other conversations. Each commander utterance beside the conversation shows its handling (Answered, Work, Declined, Resolved, or No outcome yet), and an opened conversation keeps its latest response and standing visible. Find still searches everyone's words.
Beside those, Recent shows what you typed to a main in a terminal, each marked **Terminal**. Those come only to your own view from the conversation archive of every session that held main, through the same person attribution as `ac conversations statements`, so deliveries and pasted notices stay out. A terminal statement lists every goal or commission record that cites its exact source, with the record, its revision and the first characters of the cited snapshot, and says **Goal opened**, **Goal revised** or **Main commissioned** only while that snapshot still holds the statement in the archive, else **Cited snapshot is no longer in the archive** (or **could not be checked** when the archive cannot be read). Without a record it says **No outcome record found**, which does not say it went unanswered or unworked. Answers, refusals and not-yet are not recorded for terminal words, so Recent never shows one; records of promises that cite a terminal source are the one more source to read once they exist. When the prompt hook has captured input for a main after what its archive holds, the server imports that main's provider log from the path recorded by the hook. A conditional board poll checks for a completed line even if no more input arrives. A log that is shorter than its archived head, or whose first archived bytes differ from the archived head snapshot, is never counted as having nothing new: Recent says the log changed after it was archived, shows the archived words and queues a replacement import, and a log too large to check in one poll says it could not be checked yet. A rewrite that preserves both length and modification time can still wait for the next hook or archive write. Large imports continue in the background and a later poll shows the words. Each main is counted against its own archive, so Recent says how many newer inputs the prompt hook captured that are still not shown, or that it could not count; one main's later import never hides another's pending input. Find still searches everyone's words.
When such an import fails, the server log names only the session, because the error can contain the log path.
Finished work threads (accepted or cancelled, with no commander question or decision and nothing newer than the last seen messages) fold by fact on the board and in Recent under finished; a new post or commander share opens them again. Seeing a conversation records its current messages without a manual Done control. This display fact leaves tasks, promises, delivery and reply obligations unchanged.

Tap **Capacity** on the left rail to see, in one [inline panel](src/RailPanel.svelte), how much of each account is left, which machines are up and where work can start.
It opens above the frame on Home, Recent, Boards, the file reader and conversations, never as a dialog, and Escape closes it before the conversation.

[Accounts](src/Capacity.svelte) come first, one row each, however many machines share one.
A pie and a rounded percentage show what is left of the 5-hour, 7-day and monthly windows, and the time beside them says when that window resets.
A 5-hour, 7-day or monthly pie is red when the share left is under 80% of the share of the window's time still ahead, so at this pace it runs out before it resets; an empty pie is always red, with a red **0%**.
A column appears only when an account has that window, and a window an account does not have stays blank.
A quiet note after the row holds what is not a window: banked resets, and, when the reading is not current, its age, **last reading failed**, **unverified** or **no reading**; **Exact values** gives the reason.
Pi shows the available OpenGateway credit of the newest current reading from a machine whose Pi is **Fit**, names that machine when there are several and counts the others **to check**.
When no machine is eligible it says **No eligible reading**; machine balances are never added together.
**Exact values** opens the unrounded percentages, reset times, banked resets, source and measurement time of every account, and each machine's credit, key state, spend and spending limits.

Each machine is one row: its CPU load, its agents by the state Overlord reports, and the CLIs that **can start** work.
Only agents that are all idle read **Idle**; **running** means Overlord sees the agent without knowing its state, and failed sessions and those waiting for you are red.
A CLI that cannot start shows [one reason](src/readiness.ts); one that is not installed appears only when you open the machine.
CPU load is the one-minute load average divided by the CPU count, so it can exceed a full bar; it turns red when the server calls the machine overloaded and holds automatic starts.
macOS hosts do not report it, so they show no bar.
When every CLI on every checked machine is skipped, one line above the machines says so instead of each row.
Memory, disk and GPU are not shown, because the workspace does not receive them.
A machine without a current check shows no CLI states, only when it was last checked, and still shows its sessions while Overlord can read them.
A failed sessions read says **unavailable**, never offline, because one missed answer does not show that a machine is off.

Open a machine for each CLI's explanation, the quota evidence of that machine's own survey (**OK**, **Limit**, **Stale** or **unconfirmed**), the exact time and identifier of its last report and test, its [host facts](<../crates/ac-cli/src/workspace/worker/Worker Contract.md#host-facts>), its members and, for the commander, the agent sessions there that are [not registered with ac](<../crates/ac-cli/src/workspace/worker/Worker Contract.md#every-machine-in-one-reading>), each with what it lacks.
While it stays open, [Reach](src/Reach.svelte) reads that list again when the machine's survey or the seat switch changes and every 30 seconds besides, one at a time, with ten seconds each and never while the page is hidden.
A later reading that fails leaves the last sessions in place, dated, under the failure; its request and refusal lines go, because only a reading can tell their age.

The commander can also open **Capacity → AC usage & weekly change** without Overlord.
Choose the last hour, day or seven days and use **Refresh** to read new records.
The first read indexes local Codex and Claude logs for registered sessions and their discovered children, and reads OpenCode messages from its local database.
Subsequent reads resume from stored offsets and message update times.
Switching periods while another report is indexing waits for that report to finish.
If a separate writer prevents refresh, the selected period shows saved readings with a warning.
Use **Refresh** after the writer finishes to include new usage and weekly samples.
Each event counts under the role its session held at that moment, recomputed on every read.
Main runs from a bind of the main commission until the next bind or its revocation, and worker lasts while a work grant is unrevoked; anything else is unknown.
Enrollment alone and manage grants never make a session main.
A child counts once even if registered.
Nested subagents use the role of the session at the root of their spawn chain at each event.
Their own grants cannot change that role.
An unresolved chain gives an unknown owner.
For the same provider session, main takes precedence over work.
The observed subtotal includes new input, cache writes and output, with cache reads shown separately.
Missing fields, unreadable sessions and remote work limit coverage.
A skipped cumulative record breaks comparison, even when the preceding counters were complete.
The next higher reading starts a new baseline without a charge; an equal one does not, because it may be a replay.
Weekly percentages cover whole accounts, including use outside the workspace.
Each local account number stays fixed across periods.
The change in percentage points starts at the first sample in the selected period with the current reset time.
Samples come from the enabled seat timer and on-demand reads and expire after seven days.

Expand the acceptance line to follow a task to its evidence.
The period uses the consumer acceptance date.
The landing record confirms installation for the accepted report but does not date the installation.
For a new user-visible result, the consumer can use an assessment evidence reference of `ac:product:<stable-outcome-name>` with the observed result.
Reuse that name within the repository for the same benefit and omit it on rechecks and administrative closure.
The ratio counts distinct installed changes with a passing gate, review and evidence from the consumer's acceptance.
A name is optional and identifies the subset explicitly linked to a product outcome.
A repeated report commit, reviewed head or outcome name in the same repository cannot earn credit again in a later period.
The numerator covers local AC logs. Missing sources, incomplete records and unobserved peers make the ratio a lower bound.
Other acceptances stay visible, including those without surviving installation records.
The ratio includes carried work and does not attribute a particular task's cost or prove freedom from regressions.

The panel does not open when you expand the sidebar or select Terminals.
Terminals joins the machine survey to Overlord by exact host name. A fresh survey can show ready CLIs. Only Overlord supplies pane links. A surveyed host missing from the terminal list is unavailable, while a host that answered with an empty list has no panes.
Opening and closing the panel preserves the stage scroll position, including scrolling while the panel was open.

The [commander response](../crates/ac-cli/src/workspace/worker/machines/limits.rs#panel) groups local and shared readings by provider and exact account identifier before removing identifiers.
An unrecognized provider cannot replace a supported provider’s account with the same identifier.
An account shows its weekly usage number when the local ledger has a matching record.
An account without that record stays unnumbered.
Conflicting local readings for one identity leave its allowance unknown in either input order.
The display never assigns a shared account to a host by name.
Unrecognized bucket names receive numbered labels to keep private text off the wire.
The server uses the worker [observation rule](../crates/ac-cli/src/workspace/worker/rotation.rs#observed) for current readings.
The panel checks the accounts and the terminal list on opening, every 15 seconds after a response while visible and on return from the background.
After a failed read it says so, keeps the last readings with their age until recovery and clears them on denied access.
A Pi credit that is suspended, empty or at its hard spending limit is the reason shown on that machine, and it clears on the next successful survey.
A credit that failed to refresh, expired or belongs to another survey reads **credit unknown**, never **can start**.
A soft limit, or a window whose reset has passed, does not block it.
The workspace uses stored machine surveys, preserves the existing allowlist admission rules and never sums machine values or converts them to percentages.

Goals are grouped under the area whiteboard each belongs to, in board order, with goals in no area last. The area names in `docs/Areas.yaml` are the commander's plain words: 대화, 화이트보드, 중대, 규칙 and 개발.
While another person owes a visible answer, the goal names the respondent and links to the question’s conversation once, even when that question holds several tasks. The respondent sees the decision card.

The server's bounded `home` projection feeds the phone's first home and `ac workspace look`: open promises in deadline order with overdue first, each unsettled goal's accepted/total and latest accepted result plus working/ready/awaiting-assessment/waiting/held/queued counts, blocked, held or waiting tasks each with its recorded reason, stalled facts (missing live main, goal limit reached, attention/unknown standing checks), each machine's working and idle CLIs, and commander conversations with no task made since their latest message. Decisions and their cards come from the same snapshot; the `Go to goals` shortcut is gone.
The first screen answers three questions in this order: what the commander must decide or repair, how far each goal is and what stopped it, and where everything else is.
[Goals](src/Goals.svelte) is one table. Each row shows the tasks accepted per day over seven days, one mark per task on a scale shared by every goal, how many tasks are in progress, ready and waiting, and how many are stopped or undecided when any is, and two unfinished tasks with the recorded reason of each: stopped ones first, then undecided and waiting ones, each oldest first. Age and order follow the start of the stop where a record holds it (`home.blocked[].stopped`: the hold, the question or answer, the end of the worker's last turn, the start that keeps the task). Another time names itself, as in `taken 3d 0h` or `ready 1h 0m`, and stands after the known ones. The numbers open every unfinished task with what was recorded of its reason, holder and age, and the last check in words when the server sent one. A last check that failed, is late or saw a task stand still is one line before any tap, and so is the number of further tasks in an unknown state. The width of the stage, not of the window, decides between the wide and the stacked rows, so an open sidebar and conversation give the same rows as a phone.
[One module](src/goals.ts) gives each task exactly one state from what the server recorded: an open question, then the block of `home.blocked`, then the phase. A delivered report counts as waiting, with the server's words, until its judge has assessed it, because no record says that anyone opened it. Its reason and holder come from the same records, joined by task; `work.holder` names who acts next where the server knows it, and for undecided work who must answer. An undecided row points to Decisions only while the question stands there; a question listed elsewhere opens its own conversation, and a question that no longer fits names main, who must ask again. A row of taken work says Taken, because no record says that a worker is at it now. A task without a recorded reason, holder or time leaves that place empty, and the phone's first read knows only the tasks it was sent. Work released from its wait is ready for any member and keeps its next step. A goal kept from a narrowed read carries no work list, and its row reads from `home` as on the first read. `home.goals[].undecided` lets the phone count as the full board does; without it that number stays out. A ready task that only waits on the backoff of the whole machine has block state `paused` and stays ready, and so does one whose start record cannot be read (`unread`). The unmet conditions of a task are on the goal board. The phone's first read has no daily counts, and says how many tasks are only on the goal board.
A worker registered without a name is named by its engine, the current holder as main and a past holder as former main.
Accepted does not mean installed: Settings states the installed build and whether its measured start confirms it, and nothing claims that a task's commit is in it.
A goal whose work is all accepted or cancelled with no recorded outcome remains on the board as remaining, marked Awaiting goal outcome; a closed goal with undecided work keeps its row, marked Achieved, Stopped or Legacy closed without claiming a decision is pending on the goal, until its questions settle, and the count beside Goals names such closed goals with open questions apart from the open ones. An accepted or cancelled work list alone never marks a goal closed; `conclude_goal` records whether an achieved or stopped goal is closed, and a goal already closed before outcomes were recorded shows as legacy closed.
`ac workspace look` leads with the same `home` facts, prints promise ids/threads/deadlines without promise body text so the MCP status board still holds no message text, prints the `next` unmet goal condition route and the `uncovered` goal condition a member with `create` on the goal opens, when they exist, and prints the state-build level as a drill to `.perf` without the installed hash. The remaining waiting, worker, pane, gate and machine summaries stay as drills; the first screen and look share the same viewer's `.waiting` list from `ac workspace show`, and the first screen leaves out of Waiting every row whose goal it draws.
A report names its judge and a conditional wait names the session assigned to its conversation.
A product counts queued reports separately from people. A recorded installation hold takes precedence over both. The goal and the waiting list retain the judge and show the hold, and the product counts it once under On hold.
For queued reports the goal table on the phone and full board names the final judge as the row's holder and shows the publication queue state; a held report names its judge and says it awaits judgment instead of waiting for a worker.
Waiting lists only waits whose goal is not in the table above it; the head of the table has a jump to it and to the replies while either exists.
The phone home's blocked rows show the reason (`why`, else `standing`) that [one calculation](../crates/ac-cli/src/workspace/board/stops.rs#stops) records once for every list.
The phone home and the company board draw the same [alerts](src/WorkSummary.svelte) between the decisions and the goals: only what is stopped for everyone, with one thing to do. Nothing is drawn while new work starts normally.
The first screen counts ready tasks once, in the table. A failure shows the recorded reason and the time of the next try where one is recorded, and its heading says whether it tries again on its own or waits until someone acts. An unknown reason stands as it was written. The server records what the failure stopped (`seat.failing`): only some tasks, every task until its own next try, or every task until someone acts, and only the last is red. When Settings skips every CLI on the machine of the seat loop, the line says so and opens Settings; what other machines report never changes it. A deliberate setting is not red. A slot whose last preparation failed is named whatever else holds new work, until it is prepared again.
While new work does not start normally, the recorded reason of the last check and the machines are one open away. On a healthy board Settings holds the last check and the Machines panel the machines. Standing checks names the first check that needs attention in at most one line, two on a phone, and its whole record one open away.
A Waiting row shows the reason it waits.
Board speed appears only while a reading is not healthy: near or over its limit, not measured enough, failed, or older than three poll intervals. A failed or old reading also names the verdict before it.
An independent request for a reply still counts. A question takes precedence, and installation returns the report to assessment.
The narrower `main_brief.waiting_tasks` lists tasks in the journal's waiting phase.
Waiting shows elapsed time from the record that began the turn (`since`) and identifies a missing time explicitly.
The board input precedes its work history and stays behind an open conversation.
After Send saves the draft, the virtual keys close on boards and on short screens if the field is still empty.
Only the virtual keyboard surface suppresses the browser's touch and context menu defaults, leaving the editor available for text selection.

A bound, authorized, running receiver interprets the preserved conversation into goals and work when needed and records its current understanding on the post-it.
New input visibly ages that interpretation and any prior adopted knowledge.
Changes to linked work or goals also mark an earlier interpretation visibly stale while preserving the original text and actual outcome.
The server reports each conversation's standing, whether its interpretation is still current, and each question's and message's reading for the connected identity; the page shows them without deriving them.
A post-it shows its title and the first line of the last thing said, who said it and when; opening a conversation retains the surrounding board and its arrangement. A conversation with work shows one line of it above its messages, the work's state and its latest report, which opens to the report, its evidence and the last assessment; there is no separate work tab.
Search states its omitted scope.
The **Decisions** heading counts the cards in the current view.
Open **History** beside **Decisions** to read past answers, withdrawals and replacements in this view, newest first by the time each decision closed.
For a choice recognized from a comment, the decision closes when the choice is recorded.
A later question explicitly replacing an answered question leaves the original decision time intact.
The page never reads all messages. Each update brings the conversation that is open, then one conversation whose text a shown view still lacks. A long conversation draws its newest messages first, and a phone does not draw the board under it until that board is seen. Search looks through the names and messages loaded here at once and [asks the controller](src/find.ts) about all others; it says so while it waits, and says that nothing matches only after that answer. **Recent** first reads only the conversations the commander wrote in and draws them while the rest of the board follows, unless a phone opens a conversation over them; until then Find still says that it is loading. It lists the commander's own messages and says that it is loading, or that the rest could not be loaded, while the open conversation still arrives. For another reader it says that older ones may be missing. It says that there are no messages only when all are here.
History uses the questions and answers of the whole company. On a phone’s first visit, tapping **History** loads them and opens the list even when no decision is waiting. An opened row reads its conversation when the page does not hold the text yet.
Expand a question to see its outcome and grounds. **Open in conversation** goes to the original question, including attached evidence.
**Commander** includes choices recognized from a commander comment. **Main** appears when at least one answer qualifies and includes only answers whose linked comment records the respondent as main when written (`main_at_write: true`).
Answers without that evidence remain under **All** with their respondent. History never adds to the waiting count or grants approval.
**Decisions** lists questions waiting for the connected identity, longest wait first.
Each card shows up to three lines of the question, a direct link to its subject when known, a link to the full decision, then the waiting time, repository at company level when known, and goal or board.
On a phone or touch screen those facts share one row and long names end in an ellipsis, sharing the space that is left evenly; the replacement note takes its own row.
At 650px and narrower the words Repository, Goal and Board are left to screen readers; a shortened name stays whole in its link text and title, and a repository's also in its address.
Use `ac workspace ask THREAD "TEXT" --about wiki:PUBLICATION_ID` or `--about thread:THREAD_ID` to name the subject.
Use the `id` of a published entry in `wiki.publications` or a conversation in `threads` from `ac workspace show`.
An explicit subject takes precedence. Otherwise a distinct page title in the question or grounds supplies the link.
An exact page title in a message also becomes a link. Surround it with quotation marks or spaces to separate it from adjacent words. Ambiguous titles stay plain.
**Read grounds** opens the conversation at the full question with its Markdown grounds, static evidence page and up to eight images expanded when present.
A question without grounds uses **Open decision**.
Before a phone loads the whole company in short form, either one opens the question in place with its choices under the grounds: a choice answers without loading the board, nothing can be chosen in the first half second so that a double tap sends nothing, no poll reads the board while the answer is on its way, and a question with saved words is answered in its conversation instead. When such an answer gets no receipt, the card stays and Retry sends the kept answer without loading the board; a reload reads that conversation to check. If the short form then arrives, for any reason, the conversation opens at that question, unless you used anything outside the decisions, other than a notice such as **Reconnect**, went back, wrote or sent meanwhile, and never over the menu, a panel or a terminal you opened.
A choice sends the optional opinion with the answer. **Comment** sends text for main to review. **Note only** leaves the question open and excludes the note from answer recognition.
A choice or **Answer ↗** closes the question and removes it from the list.
If the question changes before submission, the conversation shows its current state.
When a question replaces another, its card counts the wait from the original question.
A question whose subject changed (a changed requirement, mission revision or adopted conclusion), that a later question replaced, or whose work was cancelled is not listed as a decision; the person responsible for asking again sees **Question must be asked again** beside the decisions.
A new question replaces the open one in that conversation.
The earlier message shows who replaced it, and a withdrawn question shows who withdrew it and why.
When the withdrawn question is the last message, the post-it previews the withdrawal reason.
The waiting time compares the device's clock with the time the question was recorded, so a device clock that runs ahead shows a longer wait.
A conversation that needs the connected identity without a question, a question that must be asked again, a result they are named to judge or an interpretation that asks the commander to look, is one line under the cards that opens it.
The **Decisions** heading counts question cards when present. Otherwise it counts conversations needing the reader, or says **No decision is waiting for you.** when both lists are empty.
A task's own conversation uses its current title unless a frame names it. A separate discussion of that task can still take its title from its first message.
The server lists the decisions and marks those conversations; the page draws that list and filters nothing itself.
Completed and cancelled tasks retain their outcome when no conversation receiver is assigned; the post-it footer shows routing separately.
An inline question accepts a choice or written response only against its current subject and intended respondent.
Technical assessment remains distinct from human acceptance.
The company panel shows current main ownership and authority; agents administer those records through authenticated commands.

## Phone layout

The [workspace shell](src/routes/+page.svelte) stays in document flow and the document stays still.
The notice takes its own row above the frame.
The frame anchors the rail, board composer, menu, file viewer and conversation.
On phones the shell gives the on-page keyboard one full-width row below the frame.
The frame fills the space above that row and takes it back when the keyboard closes.

| While using | What scrolls | What stays in place |
| --- | --- | --- |
| Boards | The stage | The rail and a docked board composer |
| Conversation | The [reader](src/ThreadPane.svelte) inside the pane | The header, tabs, [composer](src/Composer.svelte) and on-page keyboard |
| Menu or files | The open list or file contents | The frame and the covered board |

Below 900 px a conversation covers the board and the stage becomes inert. When quota usage is configured, the rail stays accessible beside it. Otherwise the conversation uses the full width.
Closing it returns to the same board position.
On the phone, the status bar inset stays outside scrolling board content even after a long scroll.
The open menu covers the frame without changing the board width.
Only the visible view is pressed in the rail.
Tapping Links from the menu reveals Links in one tap, even if it was already underneath.
An attachment or saved text alone cannot summon the system keyboard when the menu closes.
Long drafts, written messages and attachment lists have their own bounded space inside the composer.
With the Message keyboard open, the pane reserves one eighth of the fitted app height for the reader up to 120 px.
On shorter phones the quota table scrolls.
With Tokens open on a short portrait screen the title yields space to the active editor.
At heights up to 500 px the title and tabs return on keyboard dismissal and the reader has a 30 px minimum.
The written list shares composer space while typing a new message.
Editing a written item with the keyboard open gives that list a bounded row above the keys.
A swipe in the reader stops at its ends.

[Overlord's viewport fit](../vendor/overlord/web/src/viewport.ts) sets the shell height and top from the visual viewport, with a dynamic viewport fallback.
Standalone mode requests the full CSS height at rest, including when the on-page keyboard is open.
The shell caps it at the smaller of 100vh and the dynamic viewport height plus the top safe inset.
This accounts for an installed page starting below the status bar even when 100vh counts that bar.
On phones, **About this page** in Settings also shows the viewport measurements.
iOS zooms the page into a focused field whose text is under 16 px and does not zoom back, so one rule in [the layout](src/routes/+layout.svelte) gives every field that size on a narrow or touch screen, those from Overlord included.
At rest the rail pads its controls above the bottom inset and the stage ends above it.
When the on-page keyboard opens, the panel takes that inset and the stage and rail give it back.
The [keyboard dock](src/keyboard.svelte.ts) has one active field with `inputmode="none"`.
Changing fields or crossing the 900 px breakpoint commits pending composition before handing off the keys.
Below 900 px every editor supplies its keys to the same shell row, including New request, New post-it, Message, opinions and edits.
The key rows use Overlord’s side insets and the shell takes the bottom safe inset once.
The stage and rail reserve only the height of the fixed board composer above the keys so the last post-it and rail controls stay reachable.
At desktop widths the ordinary composers keep their own keys and a field in scrolling content uses the bottom of its pane or shell.
The field stays in context and scrolls into view once when the keyboard opens.
Use Hide keyboard beside an answer or edit to return to the conversation without submitting.
Recovery actions stay available when the ordinary Message controls are hidden.
Covering the board releases its keyboard.
Opening the phone menu or Settings over a conversation commits any pending syllable and removes the panel while the editor is covered.
Returning to that conversation restores the editor and its keys.
For a system keyboard, a focused system input and a height loss greater than both 120 px and one fifth of the full height select the visible rectangle even in standalone mode.
When the browser resizes the whole page the frame already fits the shorter page.
At normal scale the fit also corrects browser focus panning in standalone mode or while editing a system field.

Mouse hover styles and shortcut hints require a fine hover pointer and no coarse pointer.
Touch releases after a hold cancel the action without showing a hint.
Write and Send expose their shortcuts through accessible descriptions.
In a simulated phone, a tap on Home while Find was focused missed because the rail moves as Find loses focus; no test covers it and it is unconfirmed on a real phone.
An unexpected focus in Find was once reported on iOS while writing, and its cause remains unproven.
Browser tests, including WebKit on a Mac, cannot establish what the real system keyboard, changing visual viewport, safe areas or installed home-screen mode do on an iPhone.

## Reply from a delegated CLI

Main can review possible answers from commander comments with `ac workspace look ENDPOINT KEY` and read their text in `.main_brief.possible_answers` in `show` or `inbox`.
Save `ac workspace show "$ENDPOINT" "$KEY" > show.json` in a private scratch directory and review the question, grounds, alternatives and full conversation there.
When a commander comment clearly settles the question, record it with main's credential.
Set `CHOICE` to the exact offered option. For a choice expressed in other words, set `RATIONALE` to the reason those words select that option.
For example, “Keep the current dates” can select “No schedule changes” because the commander explicitly asked to retain the dates.
For a question without options, leave `CHOICE` unset to copy the complete answer from the comment.
For [installation](../docs/Landing.md), confirm the exact reported version and the commander's intent in context.
When the commander added further comments, list the later IDs for this question from `possible_answers` in order as a JSON array in `REVIEWED` (explicit notes are excluded) and explain in `RATIONALE` why the decision still stands.
Never infer consent from a status inquiry, or proceed after a withdrawal.
The [workspace contract](<../crates/ac-cli/src/workspace/Workspace Contract.md>) gives the evidence checks.

```sh
jq --arg q "$QUESTION" --arg c "$COMMENT" --arg choice "${CHOICE:-}" --arg rationale "${RATIONALE:-}" --argjson reviewed "${REVIEWED:-[]}" --arg key "$REQUEST_KEY" '
  . as $view | .main_brief.possible_answers[] | select(.question==$q and .comment==$c) |
  .thread as $thread |
  {key:$key,command:{operation:"recognize_answer",thread:$thread,question:$q,comment:$c,
    choice:(if $choice=="" then .body else $choice end),
    rationale:(if $rationale=="" then null else $rationale end),reviewed:$reviewed,
    basis:($view.threads[] | select(.id==$thread) | .basis),
    digest:($view.comments[] | select(.id==$c) | .source.snapshot)}}' show.json > REQUEST.json
ac workspace apply "$ENDPOINT" "$KEY" REQUEST.json
```

If the comment is conditional or ambiguous, keep the question open.
To end an obsolete question without recording an answer, use `withdraw_question` with the thread, question ID and reason.

For a conversation assigned to main, the controller supplies a current route to the CLI through the runtime directory. Alternatively set both `AC_WORKSPACE_ENDPOINT` and `AC_SESSION_CREDENTIAL`; ambiguous routes are refused. `ac workspace reply THREAD "TEXT"` posts a comment. `ac workspace ask THREAD "TEXT"` posts a level-0 decision (`--option TEXT` for choices, `--grounds TEXT` or `--grounds-file FILE` for Markdown grounds, `--evidence-file FILE` for an HTML evidence page shown inside the decision, `--image` or `--image-file` for pictures, `--respondent SESSION` for a question main answers itself, default the commander); to ask the commander to decide use `ask` (ask needs manage), otherwise use `reply`. `ac workspace resolve THREAD COMMENT DIGEST "REASON"` records why the observed text in `owed_replies` needs no reply. If the text changes before the request commits, resolution is refused. If an outcome is uncertain, repeat the same command with the `AC_REPLY_KEY` printed in the error to recover the receipt. If the conversation was reassigned or main changed, set the original endpoint and session credential explicitly for that retry. Keep the credential file private.

To request a reply from main, set `AC_WORKSPACE_ENDPOINT` and `AC_SESSION_CREDENTIAL` for your own registered session.
Run `ac workspace reply --request THREAD "TEXT"` in a conversation routed to main.
The waiting list shows the requester and recipient. A normal worker comment records progress without requesting a reply.
Main uses the comment ID and current digest from `owed_replies` with `ac workspace reply --to THREAD COMMENT DIGEST "TEXT"` or `ac workspace resolve THREAD COMMENT DIGEST "REASON"`.
Each action handles one request and leaves any commander message open.
When main turns a conversation into work, its conversation in `ac workspace show` or the `status` of `ac workspace mcp` lists that work under `derived`, with who took each task last and what came back, so a participant need not ask again.

## Use a delegated CLI

Ordinary commands use the same authenticated server as the browser:

```sh
ac workspace apply "$ENDPOINT" "$CREDENTIAL_FILE" request.json
ac workspace show "$ENDPOINT" "$CREDENTIAL_FILE"
ac workspace inbox "$ENDPOINT" "$CREDENTIAL_FILE" main-codex 30
ac workspace describe bind interpret work frame take revise report comment
```

The endpoint includes `/agent-company`; request JSON contains `key` and `command`, without an actor field.
The server derives the actor from the credential.
Use the current thread basis returned by the snapshot when proposing knowledge, and the journal task basis for pickup or reporting.
`workspace admin-apply` and `journal apply` are explicit stopped-controller administration; they cannot substitute for a delegated flow.
A session takes the main role with the `relieve` skill in `.agents/skills/relieve`, which sends `revoke_commission`, `commission`, `bind` and `hold` in order; the [relief design](<../docs/design/Relief.md>) records why it is not one operation. When main returns after an interruption, `ac workspace show` carries one `main_brief`: `instructions` split into `valid`, `superseded` and `uncertain` (each with its commander message id; a superseded instruction is never delivered as current, an uncertain one is never guessed), plus `open_work`, `open_promises`, `waiting_delivery` and `waiting_tasks` in that one place for the incoming main.
The [contract](<../crates/ac-cli/src/workspace/Workspace Contract.md>) defines capabilities, original source evidence and operation fields.

## Open-goal limit

At most five goals stay open by default, and the page says when that many are open and new goals are paused.
At the limit `open` and a new-mission `interpret` are refused with the open count and the limit, while `work` under an existing goal still opens.
The commander changes the limit in the company panel (gear button) or with `{\"key\": \"set-wip\", \"command\": {\"operation\": \"wip\", \"limit\": 8, \"reason\": \"…\"}}`; the limit is 1 to 100 and a reason is required.
`ac workspace show` carries the same numbers under `wip`.

## Daily retro

The daily retro appears first on the Everything else board. It summarizes the window's accepted work, waiting reports and commander answers, all open promises and available goal capacity. Legacy activity is estimated from task names until a migration ledger exists.
For each [PR friction cause](../docs/Landing.md#pr-friction) first recorded on a task since the previous retro body, the retro lists the cumulative distinct tasks and their first comment IDs.
The first retro uses its stated time window. Later retros follow comment order so that delays and observations within the same second cannot skip or repeat a cause.
A later observation supersedes an explicit smooth run. Silence leaves the outcome unknown.
When a cause reaches two tasks, main checks the cited reproductions and records one change, its owner, baseline and next comparable task on that retro.
When that task reports, main adds the owner’s result to the same conversation with the task and evidence IDs, cost before and after, and whether friction recurred. Keep an unobserved result open.
When the cause is a redundant check, link the existing test review and its result instead of collecting checks again; the [2026-12-20 review](<../docs/design/reviews/Daily Test Review 2026-12-20.md>) lists what it completed and carried.

Main uses this record to choose the next work. A scheduled retro leaves earlier decisions alone and requires no commander reply.
The commander changes the schedule with `{\"key\": \"set-retro\", \"command\": {\"operation\": \"retro\", \"hour\": 9, \"minute\": 0, \"period_hours\": 24, \"reason\": \"…\"}}`; the hour is 0 to 23(KST), the minute 0 to 59 and the period 1 to 168 hours, and a reason is required. This is the only operation that changes the schedule.
`ac workspace show` carries the schedule and the boldest retro under `retro`.

## Promises and outcomes

When main or a worker tells the commander they will do something, send the promise as the comment itself: prepare `promise.json` with a unique `key`, `operation: "promise"`, `thread`, `body` (the words said), `source` (the commander's comment ID in that conversation), and `deadline` in UTC `YYYY-MM-DDTHH:MM:SSZ`. The authenticated session is the owner. Send it in one line:

```sh
ac workspace apply "$ENDPOINT" "$CREDENTIAL_FILE" promise.json
```

This records the words and promise together. On the first page, open promises are ordered by deadline and overdue ones are marked, and closed promises are listed below them with their evidence or reason; the commander's message shows its promises and their outcomes. `ac workspace show` exposes the same records.

A promise may also bind one observable outcome by adding `outcome_kind` (`task`, `comment`, or `commit`), `outcome_reference` (the task id, the comment id, or a full 40-character Git commit id), and for `task` also `outcome_phase` (the journal phase, such as `accepted`, that completes it). The page and `show` report `checkable` (whether kind, record, and phase can be judged) and `outcome_holds` (whether the bound record has matched). A condition that cannot be judged or is wrong stays open and the page shows the promise as `확인 불가`. When the bound outcome is observed exactly matching, the next write closes that promise and records the matching record id as its evidence, shown on the page's closed promises; the write that binds or rebinds a promise does not close it, so correcting a condition rejudges without a silent close. A commit is judged in the promise's repository checkout (the host's `repositories.json` mapping): the exact match is the commit being an ancestor of `origin/main` (`git merge-base --is-ancestor`). A commit that exists but is not on main stays open and checkable; without the checkout, or when git cannot answer, it stays open as `확인 불가`. The human path is unchanged: to finish a bound promise, `resolve_promise` must carry the bound reference as `evidence` after the outcome happened. Resolving records only that promise. For an unbound promise, a person must still judge whether the cited evidence proves completion, or a cited response or refusal is adequate, since only the form of a commit ID and the existence of a task or comment are checked. To finish one, send `resolve_promise` with `thread`, `promise` (the promise comment ID), and either `evidence` (an existing task or comment ID, or a full 40-character Git commit ID) or `reason` (for withdrawal), leaving the other null. Resolution posts a comment in the conversation. Only the promise's owner may resolve it.

For work that can start, create the task with `work.in_reply_to` before reporting progress.
For a check that must wait, main can use `ac workspace reply --promise THREAD SOURCE YYYY-MM-DDTHH:MM:SSZ 'TEXT'` in a main conversation.
Use the commander comment ID as SOURCE and specify the deadline in UTC.
The schedule records an unbound promise once after its deadline even without new writes.
For a promise made by main in a main conversation it posts a reminder there in the same transaction.
Only current main can receive it, and resolution or binding before claim suppresses delivery.
Bound promises keep their first overdue write marker.
`notified_at` does not establish receipt.
Its owner can fix a wrong condition with `rebind_promise` (`thread`, `promise`, `outcome_kind`, `outcome_reference`, `outcome_phase`); the promise stays open, keeps its first notification, and the next `show` rejudges the new condition. A closed promise cannot be rebound.

On a reply, supply `in_reply_to` with the commander message ID; use `outcome: "declined"` and a nonblank `reason` when it will not be done. On a `work` request, supply `in_reply_to` to link the created task in the same operation. To link a result already recorded, use `message_outcome`, naming `thread`, the message ID as `source`, `kind` (`answered`, `work`, or `declined`), and `reference` to the existing reply comment or task. For `declined`, also supply a nonblank `reason`. Messages without such a link say no outcome is recorded; older messages are not guessed from adjacent text. `ac workspace describe promise resolve_promise rebind_promise message_outcome` gives the operation fields.

## Deliver input through overlord

The controller types a conversation's unread input into the receiver's CLI through the [vendored Overlord](../docs/Install.md#overlord) daemon on its own host; the [delivery contract](<../crates/ac-cli/src/workspace/delivery/Delivery Contract.md>) owns the rules and the reasons for the choice.
Set `AC_OVERLORD=http://127.0.0.1:7378` in `~/.config/agent-company/workspace.env` and restart the controller; without it nothing is delivered and pending input reads "Not delivered: AC_OVERLORD is not set".
A receiver is a registered session whose `provider_session` is the id overlord reports for its pane on the default tmux server; no pane, host, unit or credential is configured for it, and overlord alone knows each agent CLI.
Overlord lists Claude Code with its session id about two seconds after it starts.
Main authority survives a closed client. A client attached to the shared Codex server stays approximate even when its title names the thread, so it never receives typed input. To reopen main, use the resume helper of the `relieve` skill in `.agents/skills/relieve`: it waits up to 90 seconds for the shared server to release the thread writer, then opens the same UUID with `--no-daemon`. While the writer stays held, read the board manually.
For exact identification with a free thread writer, Overlord requires a Codex receiver to be started as `codex --no-daemon -c 'tui.terminal_title=["spinner","run-state","thread-id"]'`, because it learns the thread only at its first turn and is certain of it only while the pane title names it.
Every two seconds, while input waits or a typed text is unseen, the controller reads overlord's sessions and types only when exactly one pane runs the session, certainly identified, idle, with no question open and an empty input box.
Anything else leaves the input pending, and the page and `delivery.receivers` in `ac workspace show` say why and `action` names the action now needed; when overlord refuses a send, `action` follows the refusal's cause (an input box overlord reports not clear, an overlord that cannot be reached, or the reason overlord gave), and the controller asks again at the next reading.
When pending input for main waits under a state that needs action, the home first screen and `ac workspace look` show the main receiver reason, pending count and action instead of leaving it only inside a conversation.
`delivery.pending[].messages` in `ac workspace show` and main `main_brief.waiting_delivery` list each unread row's ID, actor, latest original text, latest digest and amendment time; read those with the existing `acknowledge` one by one, using the latest digest, and never bulk-acknowledge history.
The conversation shows delivery beside each commander message, including a report reply.
When a decision also goes to main, the answer shows both receipts independently.
The controller retries a refused connection automatically when the receiver becomes ready.
The typed text is the message: the line `Agent Company delivery ID`, the conversation, then each unread message with its author, time and id above its quoted body, at most fifty messages and 12 KiB.
The receiver reads nothing back and acknowledges nothing; the messages count as delivered when the text is recorded as sent, and that text is never typed again.
A session receives no second text until the first is seen in the provider's own record or thirty seconds pass.
The page says send only of what the author does and deliver only of what the workspace does: a message reads "Written; not sent" while it is its author's draft, and once sent it is posted and reads as posted with no receiver, waiting to be delivered with the reason, delivered and not yet seen, or seen; a text that stays "Delivered; not yet seen" may not have arrived, so its sender or a person posts again.
The commander's input also reaches a Claude Code session inside a running turn, through the [hook channel](<../crates/ac-cli/src/workspace/delivery/Delivery Contract.md#the-hook-channel>): the session must have started in a checkout whose `.claude/settings.json` carries the two hooks and whose `cargo xtask context-hook-build` has run, and the controller needs `XDG_RUNTIME_DIR`, which a systemd user unit has; the page says when the channel is off.
`/clear` in Claude Code starts a new provider session: the registered session then reads "the session id changed or its pane closed", its input waits, and nothing rebinds it until someone registers a session with the new id; `/compact` and resume keep the id.

Upgrade in this order:

1. Run `systemctl --user disable --now agent-company-pane@NAME` for every name that `systemctl --user list-units 'agent-company-pane@*'` lists; the upgrade restarts every active `agent-company-*` unit and fails when one does not stay running, and `delivery pane` no longer exists.
2. Upgrade with `AC_OVERLORD` unset, so nothing is typed and every pending input reads "Not delivered".
3. Read `delivery.pending[].messages` and acknowledge, with the `acknowledge` operation and the latest digest of each text that was read, what must not be typed: whatever stays unread is typed once its receiver is ready.
4. Add the overlord check below to the host's standing checks; it is required, because an unreachable overlord otherwise shows only beside pending input.
5. Set `AC_OVERLORD`, restart `agent-company-workspace`, and reload every open workspace page.
6. Delete `~/.config/systemd/user/agent-company-pane@.service` and the env files under `~/.config/agent-company/delivery/`, which nothing reads.

The store upgrade is one-way: going back means restoring the backup taken by the upgrade and losing what was recorded since.
Unsetting `AC_OVERLORD` and restarting stops all typing without going back.

## Show standing conditions

A condition that holds for a while, such as a red main branch or a stalled deployment, belongs above the boards as a current level, not in a conversation.
As the commander, register an identity for the reporter with an engine naming its kind and create its credential with `ac workspace key`.

```json
{"key": "register-host-watch", "command": {"operation": "register", "session": "host-watch", "engine": "watch", "provider_session": "HOST:watch", "label": "Checks on HOST"}}
```

Write the checks for that host in a file.
Each command prints at most one summary line and exits 0 when nothing needs attention, 1 when something does and anything else when it cannot tell; it must only read, and it has ten seconds, after which it and anything it started are ended.
`valid_seconds` is at least twice `every_seconds` plus ten seconds for each check.

```json
{"every_seconds": 60, "valid_seconds": 600, "unknown_seconds": 900, "settle_seconds": 300, "checks": [
  {"subject": "failed units", "owner": "SESSION", "command": ["sh", "-c", "out=$(systemctl --user list-units --failed --no-legend --plain 'myapp-*') || exit 2; [ -z \"$out\" ] || { echo \"$(printf '%s\\n' \"$out\" | grep -c .) failed\"; exit 1; }"]},
  {"subject": "overlord", "owner": "SESSION", "command": ["sh", "-c", "curl -fsS -m 5 -H 'X-Overlord: ac' -o /dev/null 'http://127.0.0.1:7378/api/sessions?watcher=1' || { echo 'overlord does not answer'; exit 1; }"]}
]}
```

```sh
ac workspace watch "$ENDPOINT" "$WATCH_CREDENTIAL_FILE" "$CHECKS_FILE"
```

The company's-work whiteboard shows what needs attention and what is unknown among the checks and opens to every row; `ac workspace show` and `inbox` list the same rows under `conditions`.
Keep a summary stable while nothing changes, because every changed summary is a new report and a stored request; the row's `since` already tells how long.
A condition that turns to needs attention, or stays unknown longer than `unknown_seconds`, begins an [occurrence](<../crates/ac-cli/src/workspace/Workspace Contract.md#occurrences>) that lasts until the condition has been reported fine for `settle_seconds`.
The reporter posts the summary once per occurrence under its own identity to the check's optional `owner`, a registered session other than main with a conversation targeting that session.
Without an eligible owner the occurrence waits on the board by default.
Set `"notify_main_if_unowned": true` on a critical check to send that one comment to main when no owner is available and the reading still needs attention or is unknown.
Open the owner's conversation as the commander with `discuss`, target `{"kind": "session", "id": "SESSION"}` and that session as receiver.
`ac workspace show` names main's conversation as `main_conversation`: the operational conversation on main that the commander did not open.
The page says beside each open occurrence who was told and since when: `told` and the owner, `no owner · raised to main`, or `nobody notified · waiting` when nobody was notified.
A reporter that stays silent longer than `unknown_seconds` past its validity is one outage, and the workspace controller tells main once, under the name `controller`; the outage ends when the reporter has been back for `settle_seconds`.
`ac workspace show` counts the occurrences of the last seven days under `occurrences`; `told_main` plus `untold` is the number nobody owned, and outages are counted apart.
The report itself is delivered to no session.

Before installing a release with occurrences on a workspace that already shows conditions, do two things, because every condition already at attention begins an occurrence and posts at the first report.
Name an `owner` in the checks file for each check that has one, and open that owner's conversation.
Read `main_conversation` from `ac workspace show` and set a [hold](#hold-automated-input) on it with the `hold` operation, so that what remains reaches main as one batch and not as a turn each. It is the operational main conversation the commander did not open; controller notices never enter commander-opened conversations.
The legacy loop still wakes main for the same conditions, so these posts are additional until a legacy line is stopped.
If the reporter stops, its rows turn unknown after `valid_seconds` and say when the last report arrived.
To supervise it, install [`agent-company-watch@.service`](../deploy/agent-company-watch@.service), write `AC_WORKSPACE_ENDPOINT`, `AC_SESSION_CREDENTIAL` and `AC_CHECKS` to `~/.config/agent-company/watch/NAME.env`, and start `agent-company-watch@NAME`.
To remove a reporter's rows, stop it and apply `{"key": "clear-host-watch", "command": {"operation": "observe", "valid_seconds": 60, "readings": []}}` with its credential; rows left alone stay listed as unknown.

## Hold automated input

A process registered with one of ac's reporter engines, `watch` or `systemd`, posts automated input with `comment` like any other identity; any other engine is an agent, whose input never waits.
For automated input that may wait, give its conversation a hold with the `hold` operation, such as `{"operation": "hold", "thread": "CONVERSATION", "seconds": 600, "reason": "Informational events may wait"}`.
Automated input then waits until its oldest message is that old and leaves as one batch of at most fifty, while anything the commander, the current main, an answer to the current main's question, or a report or wait notice to main is still delivered at once; worker comments are never typed and wait as conversation records.
Create that conversation with `discuss` on the receiving session and state in its first comment what it is for; a typed text carries only the new messages and the number of earlier ones, which the receiver reads with `ac workspace show`.
The conversation's `hold_seconds` in `ac workspace show` confirms the hold, pending input reports `due_at` while it waits on purpose, and the conversation's delivery panel on the page shows the same time.
A hold is at most 86400 seconds, and `seconds` 0 removes it.

## Run behind Tailscale

Run a release binary and its matching built assets outside the development checkout.
The [user-service template](../deploy/agent-company-workspace.service) reads `AC_STORE`, `AC_ASSETS`, `AC_BIND` and `AC_ORIGIN` from `~/.config/agent-company/workspace.env`, which `ac workspace init` writes from the machine's per-machine values (tailnet suffix, commander login, machine names) and checks with `ac workspace init --check`.
Point its release symlink at a directory containing `ac` and `workspace/`; set `AC_ASSETS` to that release's workspace directory and use a loopback `AC_BIND`.
Set `AC_ORIGIN` to the exact HTTPS origin shown by Tailscale, without a slash or repository path.
Install the template as a user service, reload systemd and enable `agent-company-workspace.service`.
The store is the company's, one for every repository, and a repository is a record in it: the commander or main registers one with the `repository` operation, which takes a `slug` of lowercase letters, digits and single hyphens that begins with a letter (not `other`, `design` or `api`) and optionally the Git `remote`, and `ac` exists from the start as the home repository, which every goal and task made before repositories existed belongs to without being rewritten.
`open`, `interpret` and `work` take an optional `repository` that names a registered one; a task belongs to the repository it names, else its goal's, else `ac`.
Each machine says where it keeps the checkouts in `~/.config/agent-company/repositories.json`, or the file `AC_REPOSITORIES` names: a JSON object of slug to absolute path, such as `{"ac": "/home/USER/codes/agent-company", "overlord": "/home/USER/codes/overlord"}`.
The service reads it for the areas and the documents the **Links** page lists, and `ac worker start` reads the starting machine's own copy to claim its slot in the checkout of the task's repository, whatever directory it runs in; a slug the file does not map has no areas, no documents and no worker on that machine, and the page says so on its rectangle.
Set `AC_COMMANDER_LOGIN` in the same file to the commander's Tailscale login, exactly as `tailscale status --json` reports it and in the same letter case, to open the page from that account without entering an access key; restart the service afterwards.
The page asks the server on load, after a rejected stored key and when a file view reconnects, and shows the access key form for any other identity, a tagged device, a direct loopback visit or a browser on the machine that runs the service.
The form appears only when the server clearly refuses (401, 403 or 404) or after Disconnect; while the service is slow, restarting or unreachable, the page says it is connecting and asks again by itself.
After five identity asks in a row get no answer, the page also offers **Enter an access key**; it keeps asking, so it still opens without a key once the server recognizes the commander.
The [identity reader](src/identity.ts#identityReader) keeps one ask at a time until the board read it leads to ends, so a credential that read rejects is asked again on the next wake, and it drops an answer that a Disconnect has overtaken.
A change that got no confirmed receipt says so on the screen being used, Settings included, with Retry.
[Settings](src/CompanySettings.svelte) opens on whatever the page has read, and a value not read yet says so in its own row.
Under **Automatic starts** it says when they were last checked and what came of it.
Each control saves by itself, and an entry removed there keeps its place until Settings closes, so no row moves under a finger.
A row shows either the value last read or the tapped value marked **Saving…**, and no other control works until a read made after the save has arrived.
**Every machine** turns a CLI off wherever automatic starts run, machines added later included.
A refused change says why in its row; if Settings was closed meanwhile, the board says it.
What this browser refuses to store is said not to be kept.
Controls are disabled while nothing can be sent.
Disconnect returns to that form, where a session credential can be entered; reloading the page signs the commander in again.
The server gives the credential only to a connection owned by the OS user Tailscale runs as, root unless `AC_IDENTITY_PROXY_UID` names another, so a local process cannot claim a login by writing the header itself.
A browser on that machine is not signed in by login, because Tailscale attaches the machine owner's login to every local account's connection; enter the commander key in the form at the same address.
The loopback page is served and gets the same form, but its writes carry a loopback Origin that `AC_ORIGIN` refuses.
Use this only where the Tailscale origin serves nothing but the workspace, because another page on the same origin could ask on the commander's behalf.

To install a later revision, run `./install.sh` from a clean checkout of it.
It builds the release and runs `ac workspace upgrade` from the new executable, which stops the active `agent-company-*` user units, copies the store without its write-once evidence and source snapshots to `backups/TIME-before-REVISION`, switches the release, starts the same units and fails if one does not come back within thirty seconds.
The upgrade also atomically replaces the executable found as `ac` on PATH with the release binary; its previous contents and PATH location are kept in the backup. The invoking account needs write access to that directory. When PATH has no `ac`, install it before using the reply hook.
It then removes every release except the new one and the one it replaced, and every such backup except the three newest, so repeated upgrades do not grow the disk; after a failure it removes nothing.
A page that was already open reads the previous snapshot shape and must be reloaded after an upgrade that changes it, as the revision that replaced `task_labels` with each goal's `work` did.
To roll back a published upgrade, stop the units and keep the live store, which holds everything people wrote since.
Point `runtime/current` at the release named in the backup's `previous-release`.
In the current settings file set only `ASSETS` and `AC_ASSETS`, to the `workspace` directory of that release, because a repeated upgrade can have backed up values that already name the new one. Keep every other line, so that a paused queue stays paused and a changed `AC_LANDING_KEY` stays changed.
If `path-ac-location` is present, atomically copy the `ac` of the release named in `previous-release` to the path it records, preserving its executable mode, because after a repeated upgrade `path-ac` can already be the new binary.
Restart the previously active units and check the served revision.
Only if the previous release refuses the live store, stop the units again, keep a complete copy of the live store, move its `journal.sqlite3`, `journal.sqlite3-wal` and `journal.sqlite3-shm` aside without deleting them, do the same with the `-wal` and `-shm` files of any other database you restore, and then restore the backup's store entries. Reconcile every later write, including people's messages and decisions, before admitting new work.

Use [Tailscale Serve](https://tailscale.com/docs/reference/tailscale-cli/serve) to proxy only the repository path to the loopback service, retaining `/agent-company` on the upstream request:

```sh
tailscale serve --bg --set-path /agent-company http://127.0.0.1:4817/agent-company
```

Verify the resulting URL, asset requests and API calls from a tailnet client; inspect `tailscale serve status --json` to confirm the exact handler.
This deployment uses Serve's tailnet scope, without enabling Funnel for the workspace or its port.
Do not reset unrelated Serve handlers when deploying or removing this service.
Without `AC_COMMANDER_LOGIN`, the browser capability remains required in addition to tailnet membership.

## Remote conversation entry

The [HTTP entry](<../crates/ac-cli/src/workspace/Workspace Contract.md#connected-conversation-over-http>) lets a hosted client read the board and one conversation, and in `write` mode leave statements there.
To send original messages to main for a reply, configure the [dedicated statement relay](<../crates/ac-cli/src/workspace/Workspace Contract.md#dedicated-statement-relay>) and check the unverified messages in Recent. Send an edit with the same event ID, a new revision ID and the source-provided `previous_revision`. If the source does not identify the previous version, report the edit as unconfirmed.
Opening it beyond this machine is the commander's decision, as are the path, the mode and the session.

The token is the boundary only for a client that has no other way in.
A device that joins the tailnet as the commander's own user is the commander to the [identity route](<../crates/ac-cli/src/workspace/Workspace Contract.md>) and reaches every tailnet-only service the policy allows it.
Before connecting such a client, give its device a tag, which carries no user login, and a tailnet policy that allows the tag only this entry's port; then confirm from the device that the workspace and the terminal service no longer answer.
Repeat that check whenever the client's device is replaced, because a device that joins again starts without the tag.

1. Register a session used only for this entry as the commander with the `register` operation, which `ac workspace describe register` explains, under a name that says it is remote, create its credential with `ac workspace key STORE SESSION`, and choose the conversation it connects to.
2. Start the entry on its own loopback port; the first start creates the token file.

   ```sh
   ac workspace mcp-http 127.0.0.1:4819 TOKEN_FILE http://127.0.0.1:4817/agent-company SESSION_CREDENTIAL THREAD read
   ```

3. Publish only `/mcp` of that port, on a port that serves nothing else.
   A client whose device has joined the tailnet needs only Serve:

   ```sh
   tailscale serve --bg --https=10000 --set-path /mcp http://127.0.0.1:4819/mcp
   ```

   A client that can call only from its provider's servers needs [Funnel](https://tailscale.com/docs/features/tailscale-funnel) instead, which the tailnet policy must allow for this machine and which puts the hostname in certificate transparency logs:

   ```sh
   tailscale funnel --bg --https=10000 --set-path /mcp http://127.0.0.1:4819/mcp
   ```

4. Confirm with `tailscale serve status` and `tailscale funnel status` that only this handler has the scope you chose and the workspace port keeps its tailnet scope.
5. Give the client the URL with this machine's full tailnet name, the port and `/mcp`, and the header `Authorization: Bearer` followed by the token.
6. From the client's side, repeat one call without the header, with one character of the token changed and with the token; only the last may return anything but `401`.

   ```sh
   curl -s -o /dev/null -w '%{http_code}\n' -H 'Authorization: Bearer TOKEN' -H 'Content-Type: application/json' -d '{"jsonrpc":"2.0","id":1,"method":"tools/list"}' https://MACHINE.TAILNET:10000/mcp
   ```

   On the Serve path a request from outside the tailnet must fail to connect at all.
7. When the client's own calls fail with the token, read the entry's standard error.
   A `403` means the client sends an `Origin` header, and a `400` that it names a protocol version other than the one the entry answers; either line shows the value.
   When there is no line, the token did not match; repeat the previous step.
   Neither has been observed with a real hosted client, nor has a client that disconnects after `initialize`.

The client's provider stores the token.
A holder of the token reads the whole connected conversation and the board, which names goals, tasks, sessions, panes, conversations, questions, standing conditions and reports.
In `write` mode it also posts there as the session, which wakes the receiver without limit, and can take a relay identity before the real statement arrives.
A statement left through the entry is an unverified quote by that session and opens no work.
The client sees an answer only when it reads the conversation again, because the server cannot call it.
The entry's standard error shows each admitted message and how many requests were refused without the token in between; a caller who holds connections open can deny the entry, which reads and writes nothing for them.

### Farm-name service and board-approved access

For a client that must not depend on one machine's name, publish the entry as a Tailscale Service and let the board change the access rule.
[Remote MCP](<../docs/Remote MCP.md#publish-a-fixed-address>) owns those steps, including moving the address to another host.

### Close the entry or change its token

To close the entry, remove the token file on every serving host and stop every entry process; drain and clear each Service handler with `sudo tailscale serve drain svc:ac` then `sudo tailscale serve clear svc:ac`, and remove a machine-name handler separately with `tailscale serve --https=10000 --set-path /mcp off` or `tailscale funnel --https=10000 --set-path /mcp off`. Removing one host's file closes only that host while another provider remains open.
A call already handed on is not recalled by either step and may still write for up to a minute.
To change the token, give every serving host the same new token file and update the client's header together (or stop all entries, remove the files, let one entry create the new token and copy it to the others); starting each host with its own missing file creates different tokens and clients get `401` depending on the route.

## Recovery

A disconnected page shows its last observed state. A short network disconnection keeps a quiet stale time and retries; only a failure that persists (three failed observations after the single Safari miss, nine seconds), an uncertain saved input, or a login need shows the alert notice. Opening the page refreshes on reconnect or return from suspension. Every board read asks for the narrow screen and merges only the rows that changed; the controller sends [only what differs](src/screenMerge.ts) from the answer the page received last, so a board change on a 1 MB/s link does not wait behind a board-sized response or raise the reconnect notice. A read is lost only after [ten seconds without a byte](src/silence.ts), however long the whole answer takes; a page in the background counts none, and its count starts again when it returns. An answer that is still being built is waited for without a notice. The open conversation receives full new messages and corrections in bounded contiguous cursor order; while more remain it says the rest is loading, a closed preview is labelled and never editable as full, and Save stays unavailable when the message is still loading or its digest changed.
An unconfirmed write remains in the browser's saved submissions until its receipt is known; retry sends the same payload and key, and the draft it sent leaves the written list when the workspace recorded it.
A rejected stale command requires rereading current state and issuing a new intended operation.
A successful replay returns its original receipt, so the subsequent shared snapshot determines the current status.

For a binary upgrade, stop the service, back up the persistent directory and retain the current release.
Start the new binary with its matching assets and verify the original records before admitting new work.
Schema 4 preserves original records while exposing general conversations and delegated authority; schema 5 adds delivery records, schema 6 permits multiple conversations per parent and adds commissions, interpretations, questions and images; schema 7 permits provider-neutral session identifiers while retaining the existing Codex-only delivery boundary.
Schema 8 adds retained source attestations and schema 9 adds conversation holds; both only add a table.
Schema 6 retains all old conversation identities and routes; it does not infer main routing from a matching session identity.
Legacy coverage remains unknown and legacy pending publications become superseded; a new evidenced proposal establishes current knowledge.
Rollback to a release that refuses the current schema requires restoring a consistent previous store and reconciling later work.
To rotate commander access, stop the service, move `commander.key` to a private backup and restart; the controller creates a fresh key.
Session credentials live in `credentials/SESSION.key`; preserve or rotate the intended session file explicitly and bootstrap its replacement with `ac workspace key STORE SESSION`.
Use `journalctl --user -u agent-company-workspace.service` for service diagnostics.

## Open a stored path

The page serves no file; overlord does.
Set `AC_OVERLORD_PAGE` in `~/.config/agent-company/workspace.env` to the browser origin of overlord's page on this host, such as `https://HOST.TAILNET.ts.net:7377`, beside `AC_OVERLORD`, and restart the controller.
A reference in a report, assessment or interpretation that is an absolute path, optionally ending in `:LINE`, then opens `AC_OVERLORD_PAGE/f/HOST?file=PATH&line=LINE` in the same tab with `&from=ADDRESS`, where `HOST` is the name overlord gives itself; any other reference, and every path while the setting is absent or overlord has not answered, is text.
Overlord refuses source and data types such as `.json` and `.log` on a dot-path unless a directory in `OVERLORD_FILE_ROOTS` holds them.
Overlord previews text and source up to 2 MiB, images and PDF up to 16 MiB and HTML up to 32 MiB, and refuses a larger file even under a listed root.
List the store's `evidence` folder there when installing overlord, for example `OVERLORD_FILE_ROOTS=$HOME/.local/share/agent-company/evidence scripts/install.sh`, which writes it into the overlord unit.
The link opens only on a device that can reach overlord's page, which on this tailnet waits for the host tag.
Remove `AC_FILES_CONFIG` from `~/.config/agent-company/workspace.env` and delete the JSON file it named; nothing reads either.
Diff is in overlord: the file explorer here is commander-only and provides search, text and raster-image previews from the registered checkout, and its **변경사항 보기** link opens overlord's file screen for that host (`/f/HOST`) in the same tab when overlord is configured, where changes and diff are shown in the pane drawer for the pane in that checkout; nothing here renders changes or diff, and SVG, PDF and images over 1 MiB have no preview.

## Open a receiver's terminal

With `AC_OVERLORD` and `AC_OVERLORD_PAGE` set, an open conversation whose receiver's registered session runs in exactly one overlord pane shows **Terminal**, which opens that pane inside this page as below; its address is still `AC_OVERLORD_PAGE/t/HOST/PANE?from=ADDRESS`, where `ADDRESS` is the conversation's own address, for a new tab. No temporary terminal creation button appears when no receiver screen is attached.
A command to copy still appears below the controls; there is no temporary terminal creation button or uncertain-opening warning.
A stored path opens in the same tab with the same `from`.
Overlord started with `OVERLORD_BOARD` set to this page's address shows an item that returns to `from`, and on a phone its back returns in one press.
The controller asks overlord for its panes every two seconds while a page has requested the state within the last ten, and never inside a request; the state carries the choice as `overlord` and `panes`, its tag changes only when a conversation's chosen pane does, and the page only draws it.
Every identity that can read the state sees Overlord's page address and the host and pane of the receiver of every conversation in it.
A page opened after a pause, or a phone tab returning from the background, therefore shows the link a few seconds later, and a pane that closed keeps its link for up to about five seconds.
A pane overlord is not certain of gets no link, as it gets no typed input.
`AC_OVERLORD_PAGE` must be an exact origin as the browser origin is, or the server does not start.
The page asks overlord nothing itself. When both settings are present, **Terminals** in the sidebar draws the imported Overlord pane tree for this host and every peer its overlord lists in `/api/peers`.
While the list is open and the page is visible, the browser asks the authenticated ac endpoint `/api/sidebar` once, then again five seconds after each answer, whatever the number of hosts; only the commander credential may read it.
The controller reads each host's sessions at the same moment with its own two-second limit and sends no ac credential to any of them, so a slow or absent host delays the answer by at most that limit and hides no other host.
A host that answered with no panes shows **no panes**; a host with no answer shows **unavailable**, and one that answered before keeps its last panes dimmed under **unavailable** once it has missed three readings in a row, as in Overlord.
Selecting a pane opens it inside this page.

### The terminal inside the page

A chosen pane is drawn over the stage in a frame of Overlord's own screen for one terminal, `AC_OVERLORD_PAGE/embed/t/HOST/PANE`: its live screen, toolbar and HTML keyboard are Overlord's, and every key goes from that frame to Overlord directly.
This page holds no Overlord credential, sends it nothing and reads nothing from the frame but what the frame says it shows; the page's policy allows frames from `AC_OVERLORD_PAGE` alone, and Overlord allows only `OVERLORD_BOARD`'s origin to frame that screen, while its dashboard, terminal and file pages still refuse every frame.
Putting terminal code and the board in one origin removes that browser-origin isolation: a compromised board script could use whatever terminal authority the same page holds.
A script in the board page could repoint the frame, add further Overlord frames and draw over them, and each steered tap on Overlord's on-screen keyboard is one key, so taps alone reach a shell with no agent in between.
Markup alone, without script, would be enough to add an Overlord frame or cover one, since `frame-src` and inline styles allow it; the script policy does not cover that.
The bar above the frame names the host and the window as Overlord's own list names them, then the pane number, so `%1` on two hosts never reads alike; once the frame reports its pane, the bar shows what Overlord says it shows, and a frame showing another pane reads as gone.
On a phone the frame covers the whole page; on a desktop the sidebar stays, and choosing another pane takes the first one's place. Going to a board or another conversation closes the pane, and back then returns to where it was opened. Voice input is not offered to the frame, since a browser grants the microphone to this page's origin; use it in Overlord's own page.
Close, Escape outside the frame, Overlord's own back button inside it, or one press of the browser's back returns to what was on the page, the open conversation with its unsent draft and its scroll as they were; the frame keeps no history of its own, and Close ends its live stream.
A pane that is no longer open, or a host that stops answering, is said in the bar's notice; a frame that never starts within eight seconds reads "The terminal did not open here" with **Retry** and **Open in Overlord**, Overlord's own page in the same tab.
That happens when Overlord does not answer, is older than this page, or was started with a different `OVERLORD_BOARD` origin than the one the commander opens, so check after installing: `curl -sI "$AC_OVERLORD_PAGE/embed/t/HOST/1"` must show `Content-Security-Policy: frame-ancestors` with that exact origin.
Install Overlord before ac: an older ac never opens the frame, and an older Overlord answers the frame with a refusal, which the notice above names.
Overlord in the frame keeps its own browser storage, which a browser may keep apart from the full dashboard's, so its font size and keyboard choices can start at their defaults there.

Opening another page cancels a request in flight at once on Safari while the old page is still shown, so a single network failure of the workspace observation waits for the next observation, three seconds later, before the page reads as disconnected.

Tap the text field on a phone to open Overlord's HTML keyboard.
The microphone in a message input opens the phone's own keyboard on the same field, and its microphone key dictates into the draft. ac records no sound and asks for no permission. The button changes `inputmode` while the field still has the focus, because [WebKit](https://github.com/WebKit/WebKit/blob/main/Source/WebKit/WebProcess/WebPage/WebPage.cpp) drops the change after a blur and then raises no keyboard. Speech recognition in the page is not used, since [home-screen web apps do not have it](https://bugs.webkit.org/show_bug.cgi?id=225298). Tapping the field returns to the on-page keyboard. A swipe on Space does nothing here; Overlord's own page keeps its menu there.
Only the active editor shows the Hide keyboard button. Messages, decisions and edits share that control.
In a conversation, pressing a letter shows it at the selection immediately, including the next Korean syllable.
The keyboard resolves swipes, cancellations and overlapping presses before the letter becomes part of the draft.
A cancelled press restores the prior text and selection.

The browser groups changes to a conversation draft for up to 180 ms before saving to local storage.
It saves the current Korean composition too, including when the page hides, the conversation closes or a Write starts or finishes.
An abrupt process exit can lose the last unsaved changes.

The script policy permits the built Svelte bootstrap by hash and does not permit arbitrary inline scripts.
What the content security policy leaves open: `style-src 'unsafe-inline'`; no `form-action`, so a form `POST` can leave the page for any address (Overlord answers such a `POST` 403); and the terminal frame is given `clipboard-read; clipboard-write`.

## Implementation

[SvelteKit's static adapter](https://svelte.dev/docs/kit/adapter-static) builds the client and prerendered connection page; Rust serves the assets and API, so a Node server is not needed at runtime.
The Vite configuration owns the `/agent-company` base path and generated script CSP hashes.
The UI polls one consistent projection every three seconds while visible and keeps boards and conversations in stable identity order.
A whiteboard's address is `/agent-company/BOARD` and a conversation's is `/agent-company/BOARD/CONVERSATION`, where `BOARD` is `mission:ID`, `area:ID` or `other`; level 0 is `/agent-company/`.
Selecting a whiteboard or conversation changes the address, so reload, a sent link and the browser's back keep the place, and back climbs one level at a time.
A conversation is found by its id alone: a link whose board is stale opens the conversation's current board and corrects the address, and an address that names nothing shows level 0 with a not-found notice.
Known limit: a conversation that leaves the snapshot while open closes without a notice, and one that arrives after its address was judged not found stays not found until the address is opened again.
The Agent Company favicon gains a red dot while a decision waits.
On the company board the request field groups attachment, Write and Send. The Decisions section below owns device enrollment.
At company level, [decision alerts](src/DecisionPush.svelte) show the commander retrying and unconfirmed deliveries across the workspace.
Before the first decision, the page shows when no device is enabled or the count is unknown. Supported browsers offer enrollment to an unregistered device without prompting for permission until the commander taps.
While a decision waits, the page shows historical losses separately and checks this browser’s enrollment even when another device is enabled.
On an unregistered device, **Enable decision alerts on this device** starts Agent Company enrollment directly. Allow the browser’s permission request if prompted. On iPhone or iPad, add the page to the Home Screen and open it there first.
[Settings](src/PushSettings.svelte) lets the commander choose one route per device, Agent Company, Overlord or Off. Enrollment applies to future decisions. The shortcut preserves saved choices and directs the commander to Settings if replacing an existing browser subscription would be necessary.
Agent Company sends no alerts for comments, reports or waits. Overlord manages its own notifications independently.
The page shows no time of its last update; it says so only when the connection is lost, and until the first answer it draws an empty frame, which says it is retrying when no clear answer arrives, so the access-key form appears only when the tailnet identity is not recognised.
While an already-drawn page is on the notification's exact conversation, tapping the notification refreshes it in place: the frame stays visible and active, the focused editor, live Korean composition and local draft remain, and a compact updating status appears without taking pointer input. The service worker checks the page’s current address before choosing and again before refreshing a tab. A newer tap supersedes any earlier tap still waiting for a reply. When no tab confirms the target, it asks the browser to open the conversation and leaves existing drafts in place. A new page keeps its loading indicator until the target conversation appears.
The server answers a path under `/agent-company` that is no file and no API route with the page, only for a request that accepts HTML.
An address with a malformed percent-encoding does not open the page.
The zoom depth and open evidence sections survive refresh; pending write payloads and the text typed in each input survive reload in that browser, and written messages come from the workspace.
The first workspace targets small records loaded in memory; pagination and event streaming should follow measured need.

The [structure view](Structure.md) remains available as an offline projection.
Run `cargo xtask web-verify` for the Svelte check, all builds and real browser boundaries.

## Publish a conclusion

Open **Links** to browse **Wiki** and **Documents**.
Wiki opens with the latest current publication and its opening line.
**Earlier publications** holds the remaining current pages, newest first.
**Archive** holds outdated, historical and unavailable pages.
Expand **Documents** to browse each repository’s `docs` folder and its listed subfolders. A single repository opens automatically. On phones the list shows filenames without preview lines.
Links and Files open checkout Markdown in the same reader without reloading the app. Back returns to the selected row. **Source** and **Preview** switch views of the same response. The file opens as soon as the checkout authorizes the read. References and **Linked from** can arrive later with the board.
Choose **Copy Markdown** to copy the complete source, including formatting. A published wiki page offers the same button for its verified Markdown. If the browser blocks clipboard access, copy the selected source manually.
A conversation, its report cards and replies link the documents they name explicitly: a `docs/…` path, a registered GitHub document address, a workspace reader address (in full, or in the short `?wiki=…` or `?read=file…` form) or a published wiki title. A path opens in the checkout the work runs in. Without a work repository, only paths listed for exactly one checkout become links. A wiki title never makes such a path ambiguous. A reader address opens at the section it names and keeps its cited GitHub version only when that version is the same document; citing a page at a section still counts in its **Linked from**. Tapping one opens the same reader at once, without loading the page or waiting for the board, and Back returns to the same link in the conversation, even after the message was corrected meanwhile. Document titles and record IDs stay plain words there. A decision card, **Links** → **Wiki** and a goal's wiki heading open their pages the same way once the full board is loaded.
Use **Files** to explore the rest of the checkout.
**Other links** holds the remaining groups and the company index.
Its **Waits, last 7 days** counts each wait from the receipt that made the task wait to the one that started a worker, recorded a report, or accepted or cancelled it; an open wait counts up to the end time shown. While Links is open the page reads the statistics again every minute, and at once on opening Links, even when nothing was written. After two failed reads it says that the shown statistics are older.
Only an open question names who holds that time, when its respondent is the commander or the session holding main; a direct answer closes it at its comment and a recognized comment at its recognition; after an answer or a ready receipt the next start is main's or automatic resume's, and the rest stays unattributed.
Only the latest current page can show **Unread**.
The marker clears when the verified article opens for this account in a visible tab.
The workspace remembers the publication for this account across devices. Previous browser-only marks are not imported.

Select a published title in **Knowledge**, **Links** or the goal’s recent work to read it.
For articles with multiple section headings, **Contents** follows the section in view and lets you jump to another.
On a phone, tap **Contents** to expand it.
Use **← Files** or **← Links** to return to the list you opened, or **← Back** to the conversation. A direct visit offers **← Links**. If you close the file drawer and go forward to the document, **← Back** returns to the workspace.
Share the browser address `/agent-company/?wiki=PUBLICATION_ID` to keep that revision, including after a later publication.
Follow a link in the article to read another publication, a repository document, a conversation or a decision in the same column.
A unique title or document path in inline code opens the same way.
An ambiguous name stays plain, and a checkout document gives its own repository to the paths it cites.
Use **Back** and **Forward** in the reader or your browser to return to the previous passage during a reading session.
**Conversation** opens the source messages. **Decisions Made** opens the recorded question and answer. Use **Open in conversation** for attachments and replies.
**Linked from** lists referring published articles and, for a publication, decisions and conversations that link to it. It does not scan checkouts.

| Rule | Owner | Observation |
|---|---|---|
| Follow an explicit destination and infer only a unique title | [Repository.inferPage](../crates/ac-cli/src/journal/spec/Repository.lean) and the [reader index](src/readerLinks.ts) | The index counts distinct published heads and listed document addresses. An explicit publication ID keeps its revision. |
| Interpret a whole inline code span | [Repository.codeReference](../crates/ac-cli/src/journal/spec/Repository.lean) and the reader index | A published path identifies its revision. Other indexed names use the unique title rule without retrying their parts. Checkout paths start at the repository root unless an explicit `./` or `../` uses the source directory. Unlisted public paths can still reach the file service. |
| Browse and leave the reader | [Links](src/Links.svelte) and [reader navigation](src/WikiArticle.svelte) | Native disclosures group the server’s document rows by checkout and folder. A direct visit keeps a static link to the list. |
| Resolve references and backlinks | The [Rust renderer](../crates/ac-cli/src/workspace/wiki/view.rs) preserves relative Markdown targets as inert data. The reader matches browser URLs and text in the sanitized DOM. | The commander can follow Markdown and YAML paths in registered checkouts. A GitHub document link opens the working copy and keeps the cited URL available. Code blocks and unrelated sites stay unchanged. |
| Restore a visit | [Browser history](src/Reader.svelte) and [layout measurements](src/release.svelte.ts) | The [reader test](tests/company-stats.spec.ts) covers separate visits, late file responses, repeated titles and diagrams. |
| Open a conversation's document in place | [Reader navigation](src/Reader.svelte) takes a plain click on a reader link in the capture phase, before SvelteKit's link handling; [conversation text](src/Message.svelte) links explicit references and the wiki titles it always linked | The [conversation link tests](tests/repositories.spec.ts) opens, copies and returns with every board response held and the page never reloaded, at phone and desktop widths. Without the full board, a decision card's wiki link still loads the page. |
Open **Knowledge** in a conversation to read adopted Markdown, its sources, review evidence and outstanding input.
Agents prepare and publish conclusions through authenticated `propose`, `review`, `disposition` and `publish` operations; the human need not fill in publication metadata.
A conclusion proposed while its task still runs is Knowledge "In progress" at once, and one proposed after acceptance is settled and replaces it; the status line says which, and a newer message shows an in-progress conclusion outdated like any other.
The proposal records why independent critique is or is not selected.
Publication requires an active scoped grant and the exact current message prefix; accepting a report does not publish knowledge automatically.
Required independent reviews and parent finding dispositions must be recorded before adoption.
**Download Markdown** returns the verified file, which is also directly readable under `STORE/wiki`.
The [wiki contract](<../crates/ac-cli/src/workspace/wiki/Wiki Contract.md>) owns paths, provenance, content checks and recovery.

A lost response retains the identical browser submission for retry.
A manual retry leaves the current conversation or board open, even after a reload.
A pending publication remains visible in the evidence; an authorized successor can use `reconcile` without the original publisher's credential.
Reconciliation uses the original authority and binding and preserves file bytes; a replaced binding terminates the old attempt without adopting it.
If input, reviewed evidence, context, authority or previous adoption changed, the old proposal cannot publish; begin a new proposal from the current conversation basis.
Agents use `revise` or `assign` when task criteria or ownership change; a new message already invalidates the old conclusion without inventing a task revision.
Historical files remain readable, while missing or externally changed files are marked unverified and their verified download is disabled.

The board uses [Overlord’s palette and the workspace layout rules](<../docs/design/Workspace Visual Language.md>) from `src/tokens.css`.
The [renderer](render.ts) embeds the text of tokens.css verbatim into every journal and company export, which must carry their own styles, so that file takes no import.
Only the [workspace layout](src/routes/+layout.svelte) asks the bundler to include the shared theme.
Open `/agent-company/design/?only=stack&theme=light` or choose Dark in the atlas to compare the request, decisions, goals and waiting rows together.
Run `cargo xtask web-lint` to check component styles, notices and web sources, or `cargo xtask web-verify` to also check the rendered page.

The on-page keyboard must enter layout after the touch reaches the textarea.
Opening it earlier moves the field before the click, which then focuses a key.
