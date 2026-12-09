---
profile: design
---

The commander asked for Lean and TLA+ to be used hard enough that test code shrinks, with code derived from the model and not the model from the code.
The opposite happened: at `e3a6812` the Rust tests hold 10,102 lines, 1,304 of them `model_tests.rs` files that compare generated Rust with the Lean evaluator, and the Lean emitters hold 473 lines that write output text by hand.
Two causes were found in review.
An emitter types a rule's Rust as text beside the Lean definition, so the rule has two copies, and each copy needs its own comparison with its own sample inputs; a mutation of that text survived them.
Each domain's `model_tests.rs` also builds its own harness: a case encoder in Rust, a decoder and evaluator in Lean, and one command per rule in the spec's `Main.lean`.
The consumers are the authors and reviewers of rules, who should change one definition and have nothing else to keep in step.

## Existing practice

The legacy runtime at `~/.cache/ceal-orchestration` holds no Lean or TLA+ source; `find` for `*.lean` and `*.tla` returns nothing there.
Its queued prompt `state/job-queue/orch-rust-core-first.prompt.md` asks for a focused TLA+ model of one transition and says not to add tests that mirror the implementation; nothing enforces either, and no mechanism is taken from it.
In this repository the [specification origin](<../adr/Specification Origin.md>) already says to retire gates that repeat an established guarantee and to use a small intermediate language when it lowers the total burden.
The emitters at `e3a6812` use three techniques.
Tables printed by evaluating the Lean definition over a finite domain, such as `asking`, `granted`, `commissioned` and the delivery steps, have one copy of the rule and a hand-written printer per table.
Structure printed from Lean lists, such as enum variants and the journal transition arms, has one copy.
Rule bodies typed as Rust text have two copies: `frame_current`, `mark`, `status`, `needs_me`, `goal_closed`, `named`, `concerned` and `assessing` in `Board.lean`, `fresh` and `review_ready` in `Workspace.lean`, and others in the delivery, publication, file, source and slot specs.
All three are checked by per-domain differential tests, including the tables that cannot differ from their definition.

## Comparison

| Option | Capability and tradeoffs | Evidence |
|---|---|---|
| Translate the elaborated Lean term of a definition to Rust, checked by one shared sample test | A rule has one text, the Lean definition its theorems are about. The translator is unproved, so it is the trusted base; one test compares every translated function with its Lean original over enumerated samples, exhaustively where the domain is finite. An unsupported construct fails the Lean build. | A 540-line translator emitted the 17 board functions and 5 types; the shared test passed on the first run over 8 MB of rows, and the 177-line board comparison file and its 43-line Lean evaluator were deleted. |
| Aeneas, Rust to Lean | Proves properties of the Rust that runs, with no translator to trust beyond Aeneas and Charon. It goes from code to model, the direction the commander rejected, and the theorems would be restated over its monadic output with bounded integers. It needs an OCaml 5 build, a pinned Charon, and its Lean package on a matching toolchain. | Read from the project's README; it was not installed or run here, so whether it accepts the iterator closures in `frame_current` on Lean v4.36.0 is not established. |
| A deeply embedded expression language interpreted in Lean and printed as Rust | The printer is ordinary Lean and could be proved against an evaluator. Every rule and theorem would be rewritten over the embedded syntax, and `simp`, `decide` and `omega` would work through an interpreter. | Not built; the 40 theorems in `Board.lean` are stated over ordinary definitions. |
| Keep hand-typed emitters and share only the harness | Removes the repeated harness code. The second copy of each rule remains, and so does the need for samples chosen per rule. | The surviving mutation was in an emitter's text. |

## Smaller alternative

Considered: one generic table printer over finite domains, with no translator.
Dropped because the rules that were typed by hand are the ones whose domains are not small: `status` reads 28,672 combinations of facts, and `frame_current`, `mark`, `named` and `concerned` read numbers, strings and lists.

## Rule placement

This design introduces or changes no decision, transition or selection.

## Recommendation

Adopt the translator in `crates/ac-cli/spec/Translate.lean` as a Lake dependency of each domain's spec.
A spec lists its types and definitions in a `rust_module` command; the command walks each definition's elaborated term and produces the Rust source, a test-only reader for each type, and the rows of each rule over its samples.
The supported shape is Bool, Nat, String, Option, List, pairs, enumerations and structures, with `match`, `if`, Boolean and comparison operators, and the list and option combinators a converted rule has needed.
Samples come from the types: every value of a finite type, numbers around each literal the definition mentions, strings from its literals, and lists up to two elements.
The single test `every_translated_rule_matches_its_lean_definition_on_every_sample` in `crates/ac-cli/src/testing/lean.rs` runs each spec's `cases` command and calls the generated reader, so a domain adds one line to its table and no harness.

The recipe for a domain is: import `Translate`, list the definitions under `rust_module`, replace the typed text in the emitter by the module's `rust`, add the module to the spec's `cases` command and to the test's table, then delete the domain's `model_tests.rs`, its Lean evaluator and its `Main.lean` commands.
A test in `tests.rs` or a command test that only restates a theorem is deleted with the theorem named; where a test stood in for a missing theorem, the theorem is added as an equivalence that pins the definition.
Tests of files, SQLite, processes, HTTP and systemd stay.

What the translation does not carry is stated here and not hidden: a Lean `Nat` becomes a `u64`, so addition and multiplication agree only below 2^64, and subtraction is emitted saturating as in Lean.
The assumption most likely to change this choice is that rules stay inside the supported shape; a rule that needs recursion or a function-valued argument keeps its emitted table until the translator covers it.
Reconsider Aeneas when a handwritten Rust function, not a rule, needs a proof.
The request is the commander's founding instruction to use Lean 4 and TLA+ so that test code shrinks; the comparison that followed it is recorded under [formal methods](<Initial Design Research.md#formal-methods>).

## Acceptance

`make verify` passes with fewer test lines and fewer emitter text lines than `e3a6812`, counted per domain in the change's report.
Changing one operator in a generated function fails the single test, and so does changing the Lean definition without regenerating.
Every deleted test is listed with the theorem or generated artefact that covers it.
