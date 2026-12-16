Use six design questions to remove work while preserving the result people depend on.
Start with a repeated cost, choose the smallest change that could remove it, and try to break the guarantee before shipping.

## A one-minute design review

Name one result a person can verify and one wrong outcome that would still look successful.
Trace a single request from its original input through corrections, retries and final delivery.
Pick the question that addresses the largest repeated cost on that path.

1. **Tolerance.** Which part may be approximate, by how much, and in which direction?
2. **Sufficient state.** What is the smallest state that determines the next action?
3. **Selective work.** What can wait, happen once per batch, or run only when its inputs change?
4. **Multiple resolutions.** What cheap observation decides where to look closely?
5. **Separation.** What can proceed independently, and where must both sides agree?
6. **Safe omission.** What evidence proves that skipping work preserves the required outcome?

A useful answer often combines two questions.
For example, keep a list of pending decisions, then load the original evidence only for the decision someone opens.
If computing the list still reads every attachment, the response shrinks but the expensive read remains.

## 1. Tolerance and error budgets

A dashboard can estimate how many distinct readers opened a page.
A decision about whether a particular reader may open it needs exact authority.

- **Bloom filter** tests possible membership with a compact bit array.
  A positive needs confirmation when a false hit would hide real work.
  Trust a negative only when insertion coverage, deletion behavior and freshness justify it.
- **Count-Min Sketch** estimates frequencies and can overcount collisions in an insertion-only stream.
  Use it to find candidates for exact counting.
- **HyperLogLog** estimates distinct counts without retaining every identity.
- **Locality-sensitive hashing (LSH)** groups similar inputs for candidate retrieval.
  **Approximate nearest neighbor search (ANN)** trades recall for search cost and can miss the best match.

Set the tolerated error, fallback and audit sample before choosing an algorithm.
Measure false positives and false negatives separately, including rare cases.

## 2. Sufficient state and history

Ask whether two histories with the same summary could require different next actions.
If so, find the missing distinction or read the source again.

- **Sufficient statistic** preserves the information needed for a particular statistical inference.
  For an operational decision, specify exactly which future queries and transitions the summary supports.
- **Prefix sums** answer range sums by subtracting two cumulative totals.
  **Welford's algorithm** updates count, mean and squared deviations online to compute variance.
- **Exponentially weighted moving average (EWMA)** emphasizes recent samples.
  **Holt-Winters** models level, trend and seasonality when repeated cycles justify them.
  Keep individual deadline violations visible even when a smoothed trend looks healthy.
- **Materialized view** stores a derived answer for repeated reads.
  A **checkpoint** plus a replay position lets a new process resume from a known version.

Keep the source of truth recoverable under its retention policy.
Test a correction to an old input, a change of owner and a restart between reading and recording progress.
A cursor over new rows alone misses changes that never advance it.

## 3. Selective, deferred and incremental work

Identify the input that makes each expensive result stale.
Charge maintenance costs to the same workload as the reads they accelerate.

- **Lazy evaluation** defers computation until demand.
  **Batching** shares setup across operations.
  **Incremental computation** updates only affected outputs.
- **Memoization** reuses a result for identical inputs.
  Include tool versions, configuration and relevant environment in the key.
- **Amortized analysis** bounds total work over a sequence, including expensive steps.
  Geometric array growth gives constant amortized append cost while a resize can still delay one caller.
  **Path compression** shortens future traversals in union-find by redirecting visited nodes toward the root.
- **Tombstone** records a deletion so older copies cannot silently restore it.
  **Compaction** reclaims obsolete data once readers and replicas can safely do without it.
- **Copy-on-write (CoW)** delays copying shared data until mutation.
  **Structural sharing** lets versions reuse unchanged parts of a structure.

Measure cold starts, writes, retained bytes and worst pauses as well as typical reads.
Bound the age of a batch and the backlog of deferred cleanup.

## 4. Multiple resolutions and candidate selection

A search page can load titles first, snippets next and full documents on demand.
A filter that discards candidates needs a reason every required result survives.

- **Partial index** stores entries only for rows matching a predicate.
  Check the query plan and the write cost before maintaining another index.
- **Skip list** uses layers of forward links to shorten ordered searches.
  **Jump pointers** store shortcuts across several steps in a traversal.
- **Quadtree** subdivides space into quadrants.
  **Bounding volume hierarchy (BVH)** groups objects by enclosing regions so a query can reject whole groups.
- **Level of detail (LOD)** chooses a representation suited to the current view.
  A **cascade** sends ambiguous or high-impact cases to a more expensive stage.

Test a relevant item just outside the usual window, a sparse result and a candidate whose permissions change after selection.

## 5. Separation, concurrency and recovery

Prepare a new version alongside the one people are reading.
Validate it, switch the visible reference atomically and keep the old version until its readers finish.

- **Double buffering** separates the version being produced from the version being consumed.
  A **rendezvous** synchronizes participants at a handoff.
- **Backpressure** slows admission when consumers fall behind.
  Bound queue size and measure the age of the oldest waiting item.
- **Optimistic concurrency control (OCC)** checks for conflicting changes before commit.
  **Multiversion concurrency control (MVCC)** lets readers see consistent versions while writes proceed.
- **Fencing token** lets a resource reject commands from a superseded owner.
  **Idempotency key** identifies retries of one logical effect at a receiver that durably enforces it.

Break the connection immediately after the receiver commits.
Recover the receipt or reconcile the effect before retrying when the receiver cannot deduplicate.
A local record of intent alone cannot establish what happened remotely.

## 6. Safe omission and reusable evidence

Write down the condition under which the old and cheaper paths must produce the same observable result.
Include who may act, which version is current and how many external effects occur.

- **Invariant** describes a property that must hold in every reachable state.
  **Observational equivalence** compares what a consumer can observe through the agreed interface.
- **Refinement** shows how the implementation's allowed behavior fits a specification.
  A proof assistant such as Lean can check a decision rule.
  A model checker such as TLC can explore a bounded TLA+ model of retries and competing owners.
- **Differential testing** compares two implementations on the same inputs.
  **Shadow execution** computes a second decision without repeating the external effect.
  **Mutation testing** deliberately injects faults to see whether the checks catch them.

Reuse evidence only while all its dependencies match.
Re-evaluate authority and current intent at the effect boundary.
Keep checks for real storage, transport, clocks and other assumptions outside the model.

## Worked example — a reminder after a decision

A reviewer decides on the board while a reminder waits for delivery.
The result we want is one prompt for each outstanding decision and a readable history after it is settled.

1. Identify the request by its subject, evidence version and occurrence.
   A discussion can change from A to B and return to A as a new request.
2. Derive the pending list from the same rule used when claiming a delivery.
   Suppress only the exact occurrence answered by a valid decision from the authorized reviewer.
3. Recheck at claim time.
   Preserve unrelated messages in the same batch, corrections and unresolved decisions.
   Keep the original request and its evidence available.
4. Replay a decision just before delivery, an edited verdict, a handoff and the return to A.
   Compare the exact surviving request IDs and recipients.
   Deliberately match on subject alone and confirm that the new request disappears in the faulty version.
5. Count both redundant messages and unnecessary interruptions.
   Removing nine settled items from a batch with one urgent request still leaves one necessary interruption.

## Copy into a design note

- **Result** — Who can verify what, and what wrong result could look successful?
- **Baseline** — For the same completed result, count extra instructions, elapsed time, machine work, repeated checks or publications, handwritten code, false alarms and misses.
- **Change** — Which assumption can we relax, what existing mechanism can we reuse, and what work disappears?
- **Guarantee** — Which inputs, versions, authority and external effects must agree? What invalidates reuse?
- **Experiment** — Compare both paths on the same workload, including cold starts, typical and tail latency, writes, interruptions and recovery.
- **Exit** — What evidence permits deleting the old path? What discrepancy stops rollout, who responds, and how do we recover?
