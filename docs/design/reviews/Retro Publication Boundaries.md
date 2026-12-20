The [retro controller](../../../crates/ac-cli/src/workspace/retro.rs) owns this publication boundary.

The daily retrospective must publish once after the configured KST time and keep its recorded coverage even after downtime. The previous 24-hour elapsed rule delayed the next post after a late one. The previous timestamp-only window could also miss a record committed after the last post if the clock moved backwards.

The long-window repair introduced another failure: two valid 33,000-byte commander answers made the complete comment exceed the 65,536-byte limit. Main reproduced the same failure at three successive due ticks on the integrated candidate. The write transaction rolled back the post and its window together, so every retry selected the same records. The missing invariant was a bound on the complete published body, not merely on each input.

The repair retains exact section counts and complete selected rows within a body budget; omitted rows remain available through the workspace snapshot. The clock fixture exercises large answers, a backdated later answer and the next day's post. The process fixture checks retrieval of a full omitted answer. This establishes publication and retrieval, not a formal bound on the input store.

The journal, request and comment sequence checkpoints are the exclusive lower coverage boundaries once they exist, and advance in the publication transaction. A record committed in the same second just before that transaction is consumed and never recurs; one committed after it appears exactly once in the next post even if backdated. The display window remains start/end metadata and no longer selects rows, so overlapping second endpoints cannot duplicate counts. The first post after upgrading an existing store that lacks any required checkpoint reconciles all historical entries once and labels the broader scope, including entries predating installation. The existing store has no reliable insertion-order installation boundary to distinguish those from backdated later entries. This can repeat earlier entries but does not silently discard a backdated one. The minute wait addresses a normal polling boundary, not a stopped or arbitrarily delayed controller. The generated calendar rule assumes the supplied clock facts; it does not prove polling, body size or record collection.

Legacy retro collection tests window edges (`bin/test_retro_collect.py`); ceal's coverage workflow uses a fixed cron (`.github/workflows/coverage-floor.yml:10`). Neither supplies this database transaction or a durable publication boundary, so this change reuses the existing retro transaction and its generated eligibility rule. Friction uses the comment checkpoint, retrospective action freshness uses the journal checkpoint, and current open promises remain snapshots. The transition uses a conservative history rescan because timestamps alone cannot distinguish an old record from a backdated later commit.

## Recovering skipped records

The original read-back test knew the answer ID in advance.
It could retrieve that answer even when the published directions would miss it.
A reader following the displayed period after a clock rollback could select a different set from the publisher.
With a consumed lookalike and two large new answers, the old post counted two omissions but a reopened workspace returned no IDs.
The same ambiguity applied to journal records, linked tasks, open promises and grouped friction comments.

The [publication contract](<../../../crates/ac-cli/src/workspace/Workspace Contract.md>) now binds the skipped IDs to the post at the point where each row exceeds its budget.
The SQLite fixture checks the exact answer set and recomputes the digest after reopening.
The authenticated process fixture starts from the post and resolves the full answer despite another post containing a reference to an identical answer.
Design review identified the cost of repeating references to unresolved promises in successive snapshots.
The index stores IDs only and grows with omitted rows.
It preserves membership without freezing mutable record state or reconstructing older posts.
