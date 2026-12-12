Two checks on the wiki landing tree compared different states because their fixtures did not establish which event they were measuring.
Both failures were reproduced in a work slot with the [isolated launcher](../../../tools/isolated.rs), private HOME at `/tmp/home` and PATH set to `/guard:/usr/bin:/bin`.

## Home after resize

Given a collapsed desktop sidebar resized to 844 by 390, opening Boards must leave Home visible in exactly the same place.
[Run 48915140888](https://github.com/spilist/agent-company/actions/runs/48915140888) saw y change from 488 to 158 at [first-screen.spec.ts](../../../web/tests/first-screen.spec.ts) line 361 of 3d1c1225.
Sixteen ordinary local trials passed.

To distinguish a wiki interaction from a stale measurement, I built the web assets at 0fa2b741 and 3d1c1225 and ran the same Playwright fixture with each.
I held writes to `--visible-height` during resize, then restored them and dispatched resize before clicking.
Both builds reproduced the exact failure.
The narrow media query already displayed Boards while the rail still measured 720 pixels.
The [viewport handler](../../../web/src/routes/+page.svelte) at lines 373–380 sets the height used by the [sticky sidebar](../../../web/src/Sidebar.svelte) at lines 148–160.
Home takes the free space above it as margin.
Delivering the height update alone moved Home to 158 with a 390-pixel rail, where it stayed through the click.

The test now waits for the entire sidebar and Home to fit before sampling.
Both builds passed under the same delayed delivery with exact box equality.
This establishes the timing defect without identifying the exact schedule on the hosted runner.

## Pane change before close

Given a recorded shell that disappears between the two reads in [worker pass](../../../crates/ac-cli/src/workspace/worker/pass.rs) at lines 22 and 173, the command must refuse to close it and send no keys.
The [lifecycle test](../../../crates/ac-cli/src/workspace/command_test/worker.rs) at line 367 of 3d1c1225 instead reported `left_work` in the earlier local gate.

To reproduce, insert `stand.rounds()` immediately after `stand.then(vec![])` on that tree and run `make rust-test TEST_ARGS='--test workspace-command a_worker_is_recorded_before -- --nocapture'`.
The [server](../../../crates/ac-cli/src/workspace/server.rs) at lines 123–130 observes recently requested panes every two seconds.
It shared the [stand-in](../../../crates/ac-cli/src/workspace/command_test/delivery.rs) that advances on any watcher read at lines 105–111.
With the worker command still pending, read 38 saw the shell and consumed the transition, then read 39 saw no pane.
The isolated test failed with `left_work`, the [expected state](../../../crates/ac-cli/src/workspace/worker/generated.rs) at lines 131–135 when a marked dirty slot has already lost its pane.
The earlier failure had no caller trace.

Only the closing worker now reads the scripted listener.
With the same intervening server observations the test passed, requiring two reads, the specific refusal and zero posts.
Restoring the shell then produced `ended` and both expected close keys.
The temporary observer wait and logging are absent from the permanent test.

## Detection and review

| Surface | Gap | Prevention |
| --- | --- | --- |
| Browser geometry, lines 354–361 | The horizontal inset did not establish vertical readiness. | Require full intersection before recording the baseline. |
| Worker fixture, lines 365–373 | An unrelated read could advance the script and an unrelated error could satisfy the null check. | Give the script one reader and check the refusal and both effects. |

Both were verifier defects.
The desktop fold comparison has no viewport change, and the reverse resize already waits for the desktop control.
The wiki download check now compares the downloaded Markdown with the published file at both widths.
The pane script is the only use of this stand-in's one-shot transition in the command tests.
Ordinary delivery polls intentionally share current state.
The browser and worker are independent examples of sampling before a prerequisite holds.
Neither experiment justifies changing the shared layout, production polling or generated transitions.
Independent review covers the risk of masking movement or accepting a failed close for the wrong reason.
