Manual landing uses a single operator and the repository's existing worker and GitHub commands.
The [guide](../../Landing.md) owns the procedure.
The [Lean rules](../../../crates/ac-cli/src/journal/spec/Landing.lean) require distinct blocker coverage, choose the latest applicable decision in workspace order and require all six observed merge conditions.
The GitHub and workspace adapters own the wire formats, effect requests, durable hold and recovery observations.

## Edited review reproduction

The first implementation at `d6fb6bf` accepted an answer written before the latest review edit.
Given a new finding in an edited review, the author must address it before a successful receipt can reach main.
The cheapest disconfirming check for the ordering assumption was to compare the review update time with the reply creation time on PR 228.
The review was updated at 23:57:09 UTC after a reply at 23:55:54 UTC on December 11, 2026.
The observed new head had no blocker.
This observation establishes edit order only.

The fake GitHub case in `manual_tests.rs` used that order with a replacement blocker and failed at “answer predates latest edit” on the first implementation.
The provider lists comments in creation order even after an edit.
The parser kept only body and author, so an old reply below the review passed the order check.
The receipt kept the comment ID and count, so a different finding in the same comment could also match old evidence.

## Prevention and limits

| Surface | Detection gap | Check |
|---|---|---|
| `landing/external.rs:94` | The fixture only covered order in the list | Preserve timestamps from the API at line 215 and require a later creation time for each answer |
| `landing/manual.rs:48` | A different base could reuse a head review | Match both revisions |
| `landing/manual.rs:64` | Same count and ID could hide new text | Include the body digest and compare the fresh evidence at line 275 |

The edited-review fixture now rejects the earlier answer and a different base, and changed text yields different evidence.
The manual merge fixtures check for zero merge writes on missing approval or review, recovery after a lost reply and a held red main after a green rerun.
The optional automatic adapter shares the timestamp and answer checks.
Receipt matching belongs to the manual report handoff.
The PR author and reviewer can share a login, so the human check of provenance and answer quality remains necessary.
The existing worker lifecycle tests cover prompt delivery, while installation and production merge behavior remain operator checks.

Two independent read-only design reviewers requested explicit worker publication authority, recovery across relief and positive main verification.
Two fresh shipment reviewers of `d6fb6bf` requested the edit and base checks above, directory sync for both holds, modeled question selection, bounded review polling and a replacement worker procedure.
The implementation and guide incorporate these changes.

## Ordinary questions

The independent review on PR 229 found that an answered scheduling question could hold a routine merge.
At `89880a9f`, the workspace adapter passed every commander question about the report to the precedence rule, even when its options had no installation choice.
The existing conflicting-answer fixture used two installation questions and missed this input class.
The smallest check, `ordinary_answer_leaves_routine_and_approved_landing_clear`, failed on the routine case.
The rule now requires the exact install option before replacing a previous decision.
The fixture covers ordinary answers on routine work and after explicit approval.
A separate pending-question check still holds unresolved related work.
The same review prompted a check of the actual merge parents before installation.
The hold survives a mismatch, which an operator must reconcile.
