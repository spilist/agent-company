A reader needs the same proposal status, visible follow-ups and publication history after a refresh.
The [workspace read](../../../crates/ac-cli/src/workspace/store.rs) already loads the visible threads and their bases in a single transaction.
The [wiki projection](../../../crates/ac-cli/src/workspace/wiki/view.rs) used to build the basis again for each proposal, read its reviews for both the status and the table, and fetch current decisions once per proposal and once per thread.

The projection now indexes the reader's threads and their decision ranges in thread order.
It keeps answered threads with no proposals.
One read supplies both a proposal's recorded history and its readiness.
Writers still load current evidence in their own transaction.
Publication compares the adopted head separately and reads decisions at the historical cutoff in the [wiki contract](<../../../crates/ac-cli/src/workspace/wiki/Wiki Contract.md>).
A new head makes the old proposal stale even when its published page is current.

## Measuring the work

In two isolated in-memory comparisons on Linux, a full wiki projection took 994 and 1028 ms before the change.
Reusing facts took 418 and 427 ms without an index.
Indexing disposition history alone took 806 and 818 ms.
Combined, the reads took 312 and 316 ms.
These projection times precede the additional removal of repeated publication and obligation reads below.
Installation, the rest of the state read, transport and rendering have separate costs.
No cause for an individual slow installation follows from this comparison.

Each comparison serialized the old and new wiki from the same snapshot.
All bytes matched on four full reads and 94 selections per run, including session filters, empty selections and subsets of threads, with and without the index.
A separate trial with a question index saved only 16 to 24 ms once decisions were read per thread.
That index and an extra prepared statement were omitted.

SQLite formerly scanned all dispositions for each review.
The optional index on `review` preserves explicit sequence order.
With 8192 synthetic rows it added 39 pages of 4096 bytes and took 2.4 to 2.7 ms to build in memory.
Warm batch inserts cost about 15 ms with the index and 12 ms without it.
Read-only use of a populated database still works before initialization.

## Repeated reads after proposal reuse

In the [thread reader](../../../crates/ac-cli/src/workspace/threads.rs), lines 84–127 supply coverage and the current head in each observed basis.
Proposal reuse left two other consumers of those facts in the same transaction.
The publication loop fetched the head, rebuilt the basis through the writer's freshness check and checked coverage again.
The outstanding work loop fetched the head even for a conversation with no publication.
Identical output masked the extra work.

A temporary SQLite statement trace counted reads inside the projection separately from loading the threads.
For one matching adopted page, the projection repeated one basis lookup, two coverage queries and three head queries.
One outstanding conversation with no page repeated a single head query.
Using the observed basis for both loops reduced all three counts to zero in both fixtures.
The page still needs its own file observation and historical answers, and [recovery](../../../crates/ac-cli/src/workspace/wiki/publication.rs) still checks the original grant in its write transaction.

Across 91 synthetic comparisons the original, intermediate and final readers serialized identical wiki bytes from the same transaction.
The selections included reordered subsets, conversations without proposals, successive adoptions, legacy records and two conversations about one task.
A hidden follow-up with an unresolved review blocked the full report while leaving the restricted reader's passing report and wiki unchanged.

## Failure checks

A temporary process probe compared the full wiki before removing the index, after removal and over two server starts.
It checked that two dispositions kept their order and the latest resolution won.
A malformed visible review failed the read, while a session excluding that thread still saw its previous wiki.
The first probe attempted to read the default repository configuration and the isolation runner refused it.
Pointing the probe at the fixture's own registry fixed the harness.
Changing visibility to all threads exposed a hidden follow-up.
Reversing dispositions blocked a valid adoption.

In the [completion test](../../../crates/ac-cli/src/workspace/command_test/wiki_completion.rs), replacing the recorded answer broke both the old and shorter checks.
Ignoring the previous adoption passed the old selection and failed the shorter one.
The test now reuses the proposal snapshot and checks the superseded proposal and the adopted page together.
Both versions initially missed an omitted answer ID in the source line because the label and metadata also contained the ID.
The mutated file was adopted with a blank reference.
Comparing the final source line with the expected thread, question and answer catches that omission in the same test.
The [publication proof](../../../crates/ac-cli/src/journal/spec/Publication.lean) covers the decision on supplied facts.
It cannot guarantee the SQL selection, the preceding head supplied by the reader or the contents of a file.
No additional test process is needed.
