A cache build outlived the required aggregate by 68 seconds on [Verify run 49161118731](https://github.com/spilist/agent-company/actions/runs/49161118731).
The aggregate finished at 20:42:00 UTC and the seed finished at 20:43:08.
Three other pushes (49158211172, 49152941011 and 49149990864) had tails of 39, 37 and 41 seconds.

## Completion boundary

Removing the seed from the aggregate's dependencies had left it inside the same workflow.
[Landing](../../../crates/ac-cli/src/workspace/landing/verify.rs) waits for a completed successful workflow, so an optional job could still delay or fail the release.
Testing the aggregate alone missed that boundary.
The [plan](../../../.github/workflows/verify.yml) now passes its existing seed decision in the name of the successful scope self-test on skipped pushes.
The [follow-up](../../../.github/workflows/lean-seed.yml) checks out the triggering commit and probes the existing Lean key without downloading caches.
On a miss it checks the successful plan step for the same SHA and original run attempt before building Lean.
The full push already saves its own cache.
Running another planner could observe different PR evidence and start a second build.
The generic GitHub adapter also needs to observe pushes specifically so a follow-up cannot replace the main verdict.

## Check the cost on hosted runs

Count checkout and cache lookup against runner time even on pushes with no marker.
Compare the push start, aggregate end, workflow end, cache save and first subsequent PR restore for that base, including restores before the save.
Check the restored key against the main entry and record proof time and cache use.
A missing marker, failed seed or early restore can leave only a prefix match.

On the original run the main key ending in c0a405ddbf33c2fdf21660617c108df06036d8e0712a354d360a80c323599851 was saved at 20:43:06.
The intervening PR run 49161193185 still targeted the previous base.
[PR 409](https://github.com/spilist/agent-company/actions/runs/49161681587) restored the exact key at 20:47:07 and ran proofs in one second.
Replaying the 99 seconds from seed start to save after aggregate completion projects a save at 20:43:39 before scheduling and transport costs.
Only the next hosted run can establish the new elapsed time and cache hit.

## Recover the original push after a rerun

The [push reader](../../../crates/ac-cli/src/workspace/landing/verify.rs) originally required attempt one on the mutable latest run and jobs.
The old test rejected every rerun without supplying a separate original response.
With two successful attempts on the same merge, the isolated `merged_recovers_original_proof_after_a_green_rerun` test reproduced “Missing original Verify push proof” in `check_merged`.
Both land and merged share this reader.
PR timing and the cache request have separate purposes and grant no installation authority.

On run 49161118731 the attempt-one metadata and jobs endpoints returned the same run ID, commit and successful first attempt.
The [landing fixtures](../../../crates/ac-cli/src/workspace/landing/manual_tests.rs) serve those responses separately from the latest result.
They exercise the [recovery rules](../../Landing.md#installation-and-recovery) with mismatched evidence, missing history and human clearance.
The additional metadata read costs one API call on ordinary pushes.
A rerun also requires the latest jobs.
These local checks do not measure hosted landing time.
