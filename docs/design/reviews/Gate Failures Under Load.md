On 2026-12-18 six workers each saw `cargo xtask verify` fail on a test their change did not touch and pass on the next run of the same commit.
Their reports give a load average between 20 and 42 on the machine five of them used; the sixth machine's load was not recorded.
A gate failure should name a defect in the change, so each test was diagnosed before it was repaired.

## What failed and why

Each cause below was reproduced with an injected delay or a held resource, not with repeated runs.

- `drafts::a_draft_is_its_authors_alone_stays_out_of_the_message_record_and_leaves_exactly_as_stored` compared the whole `delivery` projection before and after saving a draft.
  The server's two-second delivery clock writes its first reading of each receiver into `delivery.receivers`.
  A pause of 2.5 seconds between the two reads failed the test every time with "Not delivered: AC_OVERLORD is not set" on one side only.
  The test now compares `delivery` without `receivers`.
- `delivery_noise::a_listener_lost_after_idle_before_the_post_leaves_input_pending_for_reconnect` closed a listening socket and expected the next connection to be refused.
  A process that another test thread is starting holds a copy of every open socket until it executes its program.
  While that copy lives the port still accepts; the connection is reset when the copy closes, and the product rightly records a send that connected as an uncertain attempt.
  Alone under contention the test failed 0 of 6 times; with its module on six threads it failed 1 of 3 times with `Connection reset by peer`.
  Holding a copy of the listener in the test reproduced the failure every time.
  The test now calls `shutdown` on the listener, which stops every copy from accepting.
  It also waits for the refused send in the server's log.
  A pause of 2.5 seconds before the peer's answer had let a later refused read satisfy the old wait without any send, and the receiver's detail keeps the refused send only until the next read of the lost host about two seconds later.
- `landing_parallel::two_reports_merge_concurrently_and_install_serially` recorded two reports while the supervisor was running and waited 30 seconds for both merges.
  The supervisor advances each report by one step per pass, in a fixed order, and the fixture's install waits for a gate file.
  A second report recorded one pass after the first therefore stays behind the first report's install.
  The test passed only when the first pass that saw one report saw the other too; a pause of five seconds between them failed it every time, with the waiting install left running.
  With the fixture holding the second report exactly one step behind, the provider log stopped at the first report's merge and the test failed.
  The test now records both reports before it starts the supervisor.
- The test launcher wrote each `Test isolation refused` line with three writes, and the traced test writes to the same stream.
  It now writes each line in one call.
  This failure was seen on another machine and did not recur here in 180 runs on one contended core, so the repair rests on the observed write calls, not on a reproduced failure.

## What each test still catches

With the repairs in place and the following defects injected into the product, each test failed.

| Defect | Failing check |
|---|---|
| Saving a draft also posts its message | `a draft changes no comments`; with that check removed, `a draft changes no delivery` |
| A refused send is recorded as an attempt | `attempts` is not empty in the listener test |
| The supervisor advances only the first report in each pass | `both reports must merge while installs wait` |

## What stays open

- A report recorded one pass after another waits for the earlier report's install when a generic provider installs inside the pass.
  The [provider contract](<../../../crates/ac-cli/src/workspace/landing/Provider.md>) says merges for different reports run concurrently.
  The built-in adapter launches its install as a separate unit and is not affected.
- Three browser tests failed once on another machine: an edit and save order, a locked database on a direct fixture write, and a repeated draft save.
  Repeated here on two contended cores they passed 40 of 40 runs, so no cause was found and they are unchanged.
- The daily retro writes a comment and a conversation at its hour, so a before-and-after comparison of `comments` or `threads` that spans that moment differs.
- The launcher waits three seconds of wall-clock time for leftover processes after a test exits.
- The listener test fails with a timeout that names the refused send when its own thread stalls for more than the product's two-second read limit between the server's connection and the answer to its read.
  Before, that order passed without any send.
  Between losing the host and binding its address again, another test thread can be given the same port.
  Stopping a listening socket with `shutdown` is Linux behaviour, and these process tests run only on Linux.
- A step error in one report's landing pass skips the reports after it in that pass, which puts them one pass behind.

## Why the gate does not take the lock

Workers had serialized full runs by word of mouth; their gate observations name two different lock paths, one in the shared Git directory and one in the cache folder.
A gate that took a lock by itself was built and not adopted on 2026-12-14.
Its measurements are on the conversation of the task `ws-open-verify-capacity-1214-task`: two model runs took 72.067 seconds side by side and 160.346 seconds in turn, and one run behind a wrapper's lock spent about 2,633 seconds outside its 712 seconds of checks, a figure that includes starting Cargo.
On 2026-12-18 one worker reported a run that failed the landing test while it held a lock, at a load average of about 45.
The delays that reproduce the drafts and landing failures need no second gate, so a lock cannot remove them.
[Development](<../../Development.md#setup>) therefore names one path and leaves the lock optional.

## Detection gap

Nothing ran a test beside a delayed or busy sibling, so a dependence on the two-second clocks or on another thread's child processes surfaced only as a failed gate on an unrelated change.
[Development](<../../Development.md#setup>) now says that such a failure shows a defect in the test, its fixture or the product and is recorded before the gate runs again.
