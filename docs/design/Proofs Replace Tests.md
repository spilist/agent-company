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
| Translate the elaborated Lean term of a definition to Rust, checked by one shared sample test | A rule has one text, the Lean definition its theorems are about. The translator is unproved, so it is the trusted base; one test compares every translated function with its Lean original over enumerated samples, exhaustively where the domain is finite. An unsupported construct fails the Lean build. | A 646-line translator emits 58 functions in six Rust modules of two specs; 687 lines of comparison tests and 159 lines of evaluator commands in the two `Main.lean` files were deleted, and 15 of 15 single-operator mutations of emitted functions failed the comparison. |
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
The supported shape is Bool, Nat, String, Option, List, pairs, enumerations and structures, with `match`, `if`, Boolean and comparison operators, the list and option combinators a converted rule has needed, structural recursion over a list, and facts read as a function from an enumeration of guards.
Samples come from the types: every value of a finite type, numbers around each literal the definition mentions, strings from its literals, and lists up to two elements.
One harness, `compare` in `crates/ac-cli/src/testing/lean.rs`, runs a spec's `cases` command and calls the generated reader; each spec has one test, `every_translated_rule_matches_its_lean_definition_on_every_sample`, that names its modules, so a domain adds one line and no harness.

The recipe for a domain is: require the translator in the spec's `lakefile.toml`, import `Translate`, list the types and definitions under `rust_module`, replace the typed text in the emitter by the module's `rust`, add the module to the spec's `cases` command and to the domain's test, then delete the domain's `model_tests.rs`, its Lean evaluator and its `Main.lean` commands.
A test in `tests.rs` or a command test that only restates a theorem is deleted with the theorem named; where a test stood in for a missing theorem, the theorem is added as an equivalence that pins the definition.
Tests of files, SQLite, processes, HTTP and systemd stay.
A survey of the unit and process tests outside the slot and duty folders found none that only restates a theorem: each has a parser, a store, a process or a socket as its subject, so the reduction comes from the comparison files.

The board, authority, delivery, publication and file rules of the journal spec and the conversation rules are converted.
The rest keep their comparison files until converted.

| Domain | Comparison lines left | What conversion needs |
|---|---|---|
| Source origin | 104 | `attributeAll` recurses once per archived row and copies what it has seen; restate it as a fold with a proof of equivalence so the Rust is a loop, and name deliveries by string. |
| Journal transition | 79 | The Rust returns a message for each refusal and checks overflow; model the refusal reasons in Lean first. |
| Provider name | 29 | A character automaton; the translator has no characters. |
| Duty | 68 | Ten of fourteen rules are in the supported shape; the key and hidden-character rules read characters. |
| Documents and relations | 211 | The rules are interpreted from an intermediate language over JSON values; the translator has no JSON value type. |
| Issues | 62 | `Rule.rust` is a second copy of `Rule.holds`; emit `Facts` from Lean and sample a wide structure by varying two fields at a time, since its full product is too large. |
| Slots | 38 | Left to the work that owns the slot folder. |
| Company | 26 | Not examined. |

What the translation does not carry is stated here and not hidden: a Lean `Nat` becomes a `u64`, so addition and multiplication agree only below 2^64, and subtraction is emitted saturating as in Lean.
The assumption most likely to change this choice is that rules stay inside the supported shape; a rule that needs recursion or a function-valued argument keeps its emitted table until the translator covers it.
Reconsider Aeneas when a handwritten Rust function, not a rule, needs a proof.
The request is the commander's founding instruction to use Lean 4 and TLA+ so that test code shrinks; the comparison that followed it is recorded under [formal methods](<Initial Design Research.md#formal-methods>).

## Acceptance

`make verify` passes with fewer test lines and fewer emitter text lines than `e3a6812`: Rust test lines went from 10,102 to 9,498, comparison files from 1,304 to 617, and lines of emitter text in the journal and conversation specs from 290 to 155.
Changing one operator in a generated function fails the comparison, and so does changing a Lean definition without regenerating; where a theorem pins the definition, the change fails the Lean build first.
Every deleted test is listed with the theorem or generated artefact that covers it.
