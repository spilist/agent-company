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
  A further attempt restored the three-write form and made the traced child emit 400 noisy lines; the failure still did not recur in 15 runs (`noise_attempt_failures=0/15` in the local probe log). The exact substring assertions remain.

## Browser failures

Two full runs on 2026-12-18 reported these failures: the first reported the three browser failures, and the second reported the launcher output mixing. Both trees predated the draft/ETag fixes already on main. The four failures are classified here; gateflake's 40 repeats did not reproduce the three browser failures, and the launcher failure had 180 contended runs plus the 15-run noisy attempt below. Original load occurrences are therefore separated from deterministic mutation or write-count evidence.

- `web/tests/first-screen.spec.ts` `each goal reads accepted of all...` (`database is locked`) — **cause: test**.
  The test ran a direct SQLite `UPDATE` on `journal.sqlite3` with a 5-second busy timeout while the fixture server held the store's writer lock. Holding a writer for longer than 5 seconds made the old direct update fail after about 5 seconds with `database is locked`; a remaining external writer still fails after the fix's timeout option is removed. The test now stops the fixture server with the existing `Fixture.stop()`, edits the offline fixture store, closes it, and restarts the same origin with `Fixture.restart()` before `show()` and page assertions. With the server stopped and no writer present the edit and existing mixed-history assertions pass; injecting a wrong pulse rule (`latest_known` true when an accepted result's assessment is absent) still fails the test. The offline edit is a fixture-only mutation outside the normal `controller.lock` path, matching existing tests such as `seat-loop.spec.ts:558-568`.
- `web/tests/comment-ux.spec.ts` d1280 edit/save ordering — **cause: product (inferred); original load occurrence and recorded d1280 signature unreproduced**.
  The recorded signature (Beta held for later replaced by Beta plan, with the edited Alpha present) matches a board answer that began before a local draft write and skipped its drafts while keeping its ETag; later 304 answers would omit the other draft so the send count stays `Send 1`. Main fixed this in `42746299`, `355747e1` and `05e19cca`. Restoring the old ETag rule makes the deterministic regression `comment-ux.spec.ts:276-305` fail at line 289 with `Send 1` instead of `Send 2`; the click at line 290 is not reached, so only that count failure is observed and the later send consequence is inferred. Temporary probes running the recorded d1280 sequence against a build with the old ETag rule and holding a `/api/state` response across the local draft save passed in 4.5 s, 12.2 s, 12.9 s and a re-run in 12.6 s; the recorded d1280 failure itself remains unreproduced. The product classification is inferred from the matching main fix and related regression protection, not from a reproduced d1280 failure.
- `web/tests/mobile-conversation.spec.ts` typing burst duplicate save — **cause: product; original load occurrence unreproduced**.
  The draft-save effect tracked the parent `thread` prop, so a conversation refresh re-ran it and saved the unchanged draft again (`[aaaaaa, aaaaaa, aaaaaaㅎ]`). Main fixed this in `048a0a62` with `conversationDraft` (`Composer.svelte:170,239`). Restoring the old `!thread` condition makes the current typing-burst test fail with the exact extra `aaaaaa` write; with the current code it passes, including the refresh and `pagehide` order added in the same test.
- `tools/isolated/tests.rs::ignored_descendant_errors_fail_the_run` output mixing — **cause: fixture (test launcher)**.
  `eprintln!` wrote a diagnostic in three calls while the traced test shared stderr, so an interleaved line could break exact substring assertions. `dcfc15ce` writes each line in one call. The original failure was not reproduced in 180 contended runs; the noisy-child attempt above also passed 15 runs. The repair rests on the observed write calls, and the exact substring assertions are unchanged.

## Failures seen on 2026-12-20

- `delivery::idle::device_read::push_settings_route_switch_with_constant_counts_changes_the_state_tag` failed in CI with 409 and "Connection reset by peer" — **cause: fixture**.
  The product's readiness request writes its head and body in two calls. The fixture's Overlord stub answered after its first read and closed with the body unread, which resets the caller.
  A stub that read only the head reproduced the CI message in two of three runs.
  All three fixture stubs now share one reader, `whole_request` in the [delivery tests](../../../crates/ac-cli/src/workspace/command_test/delivery.rs), which reads to the declared body length; two stubs already had private copies of that loop.
  It passed five of five runs with one-byte reads. With the device registry removed from the state tag the test still fails.
- `terminal_poll_test.rs` `mixed_tail` failed in CI with "expected last, got null" — **cause: test**.
  A read waits at most 250 ms for the queued import and the [terminal poll contract](<Recent Terminal Polls.md>) promises eventual delivery. Twelve poll, reach and outcome tests expected the new row in the first 200.
  A 400 ms delay before every import failed all twelve.
  The tests now poll until the wanted answer is followed by 304, with a 30-second watchdog. Every full answer on the way must carry the right pending count, so a transient false zero cannot be replaced by a later correct answer.
  The failed-import test waits until the server reports the failed import before it restores the archive. The import queue now writes one stderr line naming only the session, because import errors can contain the log path. A failed write cannot stop the queue.
  With the delay, all 23 pass. They still fail when a grown log is never imported again, when a pending partial tail counts zero, and when unimported complete rows count zero.
- `frame-currency.spec.ts:719`, the machine-survey test, failed at 1280 px with "expected 4 quota windows, received 0" — **cause: test**.
  The page clock kept running in real time, and the second reading resets 20 seconds after the survey. If more than four seconds passed before the poll, the windows had already expired.
  A five-second real delay reproduced the failure at both widths.
  The clock is now installed a minute early and paused at the survey time, so only `fastForward` moves it. It passed with three seconds between install and pause and five before the poll. Without the resume poll it still fails at "Reset passed".

## Failures seen on 2026-12-21

- `web/tests/frame-currency.spec.ts:719` at 1280px failed deterministically after the clock was paused: `connectOverlord` returned after clicking Connect but before the first `/api/state` response, and the test assigned `data.seat.machines` afterwards.
  A fast response serialized the empty machines while the paused clock suppressed the later poll, so `.sample OK` had count 0.
  The machine setup now runs in a pre-navigation callback; 20 repeated runs at both widths passed.
- The shared `pauseClock` helper and the direct `page.clock.pauseAt` calls in `one-question.spec.ts` and `repositories.spec.ts` captured a target only 1 s ahead of the running page clock.
  A 1.5 s scheduling gap between capture and `pauseAt` failed with `Cannot fast-forward to the past`.
  The helper captures the target first, installs the clock one minute early and pauses at that target; the affected tests passed with a 2 s injected gap.
- `web/tests/decisions.spec.ts:400` asserted exactly the phone's first state read `['first']`, while its 3 s poll could legitimately add another first-view read before the checks finished.
  A 4 s pause before the assertion reproduced `['first', 'first']`.
  The test now pauses its page clock before login, so the exact assertions `['first']` and the later `['board']` remain unchanged and deterministic.
- `web/tests/phone-layout.spec.ts:745` waited four fixed 120 ms periods after advancing the paused clock, then tapped Reconnect while a poll started by the final 9000 ms jump could still be pending.
  A 500 ms delay before each route answer failed the old test at the stale notice; the test now wraps `/api/state` fetch and JSON consumption in a page probe and waits for the product continuation to finish before each next advance, including the final 9000 ms jump.
  The same 500 ms delay passes, and the probe records both banner and stale flashes through the isolated cancellation and its recovery; removing first-miss suppression or the successful-read reset fails at that assertion.
- `web/tests/mobile-conversation.spec.ts:72` failed once in a full gate at 42ed4b20: after the first touch previewed `ㅎ`, the second touch began before the first tap had committed, so the next preview contained `ㅏ` and the expected `하` sequence shifted.
  The test now waits for each tap's committed field value before the next touch, keeping every first-frame and final-value assertion; repeated normal, slow-motion and loaded runs passed.
- `web/tests/decisions.spec.ts:400` holds the intercepted board request until the exact `['board']` read assertion has run, so a delayed request event cannot make the read list look empty.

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
[Development](<../../Development.md#when-a-check-fails>) now says that such a failure shows a defect in the test, its fixture or the product and is recorded before the gate runs again.

The later [duty timing origin](<Duty Timing Origin.md>) review records the remaining receipt timing mismatch.
