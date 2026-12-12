A weekly pie could look healthy on the phone while the same account had an exhausted named limit.
The [workspace](../../../web/Workspace.md) must keep the lowest live allowance visible even when the provider names a period outside the grid.

## Reproduction

The [review of PR 254](https://github.com/spilist/agent-company/pull/254) flagged a possible loss of the lowest reading.
At 767ed7bf, given a weekly reading of 86%, a live Spark 5h reading of 0% and an expired limit, opening Tokens at 390 should show Spark with its reset alongside the weekly pie.
The cheapest disconfirmer was to look for Spark in the rendered account row.
From web, `../target/isolated node_modules/.bin/playwright test frame-currency -g 'named quota' --output=../target/web-test-results/named` used a private HOME at `/tmp/home` and PATH set to `/guard:/usr/bin:/bin`.
The first run stopped with a tracer error.
The next run reproduced the subject defect, with Spark in the title attribute and only the weekly pie visible.
This is an executable browser fixture, with no live provider call.

## Cause and detection

- The [Codex collector](../../../vendor/overlord/src/quota_collect/codex.rs) lines 15–27 can prefix the duration with a limit name or emit minutes.
  This is source evidence for possible labels.
- The [quota bar](../../../vendor/overlord/web/src/QuotaBar.svelte) at 767ed7bf lines 9 and 25–29 used three exact labels while its title listed all windows.
  The title confirmed that the fixture survived parsing.
  The workspace had replaced the old lowest-window display without a visible path for limits outside these columns.
- The [browser fixture](../../../web/tests/frame-currency.spec.ts) at 767ed7bf lines 113–136 sampled only standard periods.
  The missing scope was a tighter named limit beside a healthy standard period.
  Checking visible row content, the empty pie and the reset in that case would have caught the loss.

## Repair and boundaries

The workspace now opts into additional readings inside the same account row for live minima outside the three columns, including ties.
The same browser check shows Spark 5h, a 0% pie and a 3h reset alongside 86%, with the expired limit absent.
The two sidebar modes share this rendering.
The [Google collector](../../../vendor/overlord/src/quota_collect/google.rs) lines 13–28 also passes through unfamiliar names, covered by the same provider-independent rendering.
Standard periods still use Overlord's per-period selection.
The standalone Overlord page and worker scheduling are separate boundaries and retain their existing behavior.
The expanded label scope warrants fresh review of the phone rendering and window selection.
