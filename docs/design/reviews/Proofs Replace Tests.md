Review of the [translated rules and single comparison](<../Proofs Replace Tests.md>) at its shipment boundary.

## First revision

The branch was reviewed at `37492db`; the verdict was to ship with changes.
The findings reached the author as one consolidated list from the delegating session, so the wording below is that list's and individual attribution is not kept.
The revision that answers them has not been reviewed again.

- Samples were thinned silently by stride when rows or pools passed a limit, and `Thread` stood at 28,672 of 40,000 rows. Act Before Ship: nothing is thinned; a pool over its limit fails the Lean build, and a list or a rule over its limit fails the `cases` command and the test.
- The fact assignments for `allowed` lacked all true and all false, and their count was stated as 344 when it was 342. Act Before Ship: both are added with 300 fixed scattered assignments, and the count is corrected.
- Twenty mutations of the generated Rust survived the rows: a third list element ignored, far numbers, comparison by first character, and facts needing three true and three false. Act Before Ship: lists add each pair behind a repeated element, numbers add 2^32 and the two largest of a `u64`, strings are `a`, `ab` and `ac`, and all twenty now fail.
- About fifty arms of the translator were reached by no converted rule, four of them wrong: the fold's type arguments, a returned pair, `let` outside a tail position and a literal receiver. Act Before Ship: every unreached arm is deleted, including arithmetic that differs from Lean above 2^64, so such a construct fails the Lean build.
- `contains` named its closure variable without binding it, so a rule variable called `candidate` compared the item with itself. Act Before Ship: the variable is bound like any other.
- `==`, orderings and `max` were translated whatever instance they used. Act Before Ship: `==` requires a lawful instance, for which the converted types now derive `DecidableEq` alone, and orderings and `max` require the library's own on numbers.
- `some none` and `none` had one sample encoding. Act Before Ship: a nested option fails the build.
- The keyword list was incomplete, `\r` was not escaped, a number literal past a `u64` was emitted, and a parameter could take an emitted function's name. Act Before Ship: the list is complete, `\r` is escaped, and the other two fail the build; `reviewReady` names its first parameter `needed`.
- Generated functions allowed every clippy lint. Act Before Ship: seven named style lints are allowed and correctness lints stay on.
- The note said an unsupported construct fails the build when unreached arms did not, and contradicted itself on recursion; the deleted tests were not listed. Act Before Ship: the note states the supported shape exactly, the rule that no arm exists without a converted rule reaching it and that it is checked by review, and lists each deleted test with what covers it.
- `make test D=journal` rebuilt the spec without running the comparison and `make test D=workspace` ran it without rebuilding. Act Before Ship: the target rebuilds every spec and runs the comparison for any domain.
- The translator file was 646 lines against the 500-line limit. Act Before Ship: it is three files, and the baseline entries this change shortened are lowered.
- The concern path cloned every task id and mission once per conversation and was about seven times slower. Act Before Ship: the journal's work list and the interpretations are built once per board read; the speed was not measured again.
- 838 generated lines are test-only readers. Valid but Defer: deriving serde under `cfg(test)` needs the Lean side to follow each type's serde renaming, which is not small.
- Labels are returned as owned strings where they were static. Valid but Defer: a static form needs the translator to know a result is built only from literals.
- `rebuild_from` recurses once per original. Valid but Defer: originals are a container's snapshots and few; a fold with a proof of equivalence would make it a loop.

## Second batch

The company, slot, issue and document vocabulary rules were reviewed at `67a9d17`; the verdict was to merge after one fix.
The findings reached the author as one list from the delegating session.
The revision that answers them has not been reviewed again.

- A structure with more than 32,768 combinations was sampled by varying two fields at a time, and 11 of 16 mutants that join three or more issue facts survived where the deleted test had run the full product. Act Before Ship: the pairwise path, `choices` and `productLimit` are deleted, so a structure over the row limit fails again; the issue facts are thirteen Booleans compared at all 8,192 combinations, and eleven joint-field mutants of `rule_holds`, `admits` and `check` now fail.
- Dropping the translated `acyclic` from the handwritten cycle check survived the relation tests. Act Before Ship: a `supports` relation from a document to itself is asserted to raise no error.
- `toString` of a number has an arm for one message. Accepted as is.

## Third batch

The source origin, duty and journal transition rules were reviewed at `e98c388`; the verdict was to merge after one fix.
The findings reached the author as one list from the delegating session.
The revision that answers them has not been reviewed again.

- The old and new transition agreed on 840,000 inputs, the theorems gained only the hypothesis that a number is below the limit, and the samples of the rules converted earlier are unchanged. No action.
- 35 of 37 mutants failed; the two that survived were in the handwritten `transition` wrapper, one naming another action in a refusal and one replacing its text. Act Before Ship: a journal command test asserts the text of a phase refusal of a report, and both now fail.
