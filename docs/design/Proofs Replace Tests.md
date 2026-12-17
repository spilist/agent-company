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
| Translate the elaborated Lean term of a definition to Rust, checked by one shared sample test | A rule has one text, the Lean definition its theorems are about. The translator is unproved, so it is the trusted base; one test compares every translated function with its Lean original over enumerated samples, exhaustively where the domain is finite. A construct no converted rule uses has no arm in the translator and fails the Lean build. | A translator of three files under 500 lines each emits 134 functions in thirteen Rust modules of seven specs; 687 lines of comparison tests and 159 lines of evaluator commands in two `Main.lean` files were deleted at first and 320 more test lines with the later domains, and all 35 single-operator, third-element, far-number, prefix and fact-count mutations of the first functions and all 84 comparison, branch, conjunct and joint-field mutations of the later ones failed the comparison. |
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
The supported shape is exactly what the converted rules use: Bool, Nat, String, Option, List, pairs, enumerations and structures as parameters and fields, `match`, `if`, `&&`, `||`, `!`, `==`, `≠`, `<`, `≤`, `≥`, `max`, `++`, list literals, `all`, `filter`, `map`, `flatMap`, `find?`, `findIdx?`, `findSome?`, `foldl` over a step written as a function of two, `contains`, `isEmpty`, option `any`, `filter` and `toList`, `toString` of a number, `+` on numbers, structure construction, `String.intercalate`, structural recursion over a list, and facts read as a function from an enumeration of guards.
Every arm of the translator is reached by a converted rule, and a later domain adds an arm together with the rule that exercises it; this is checked by review, by deleting an arm and seeing a spec fail to build, since no mechanical count exists.
Arithmetic other than adding to a number, `let`, characters and nested options have no arm; an addition past a `u64` stops the program and is never wrapped.
`==` is translated only where Lean knows it decides equality, and orderings and `max` only for the library's own on numbers.
Samples come from the types: every value of a finite type; the numbers 0, 1, 2, 2^32, 2^64 − 2 and 2^64 − 1 and those around each literal the definition mentions; the strings `a`, `ab` and `ac` and its literals; and for a list the empty list, each element, each ordered pair and each pair behind a repeated element.
The literals are added when a parameter holds a number or a string anywhere inside it, so a rule that compares a field of a structure is sampled at the strings it compares with.
A set of more than eight facts is sampled at all false, all true, the 342 assignments within two facts of either, and 300 fixed scattered ones.
The Lean build rejects pools over twelve numbers or eight strings. A function with just one `Nat` argument has no Cartesian product, so it can have up to 256 numeric boundary samples. When it exceeds twelve, the comparison includes all 256 byte values and every larger boundary. This covers the entire input of the worker’s [chassis classifier](../../crates/ac-cli/src/journal/spec/Rotation.lean).
The `cases` command rejects lists over twelve element samples and rules over 100,000 rows. No pool is truncated.
One harness, `compare` in `crates/ac-cli/src/testing/lean.rs`, runs a spec's `cases` command and calls the generated reader; each spec has one test, `every_translated_rule_matches_its_lean_definition_on_every_sample`, that names its modules, so a domain adds one line and no harness.

The recipe for a domain is: require the translator in the spec's `lakefile.toml`, import `Translate`, list the types and definitions under `rust_module`, replace the typed text in the emitter by the module's `rust`, add the module to the spec's `cases` command and to the domain's test, then delete the domain's `model_tests.rs`, its Lean evaluator and its `Main.lean` commands.
A test in `tests.rs` or a command test that only restates a theorem is deleted with the theorem named; where a test stood in for a missing theorem, the theorem is added as an equivalence that pins the definition.
Tests of files, SQLite, processes, HTTP and systemd stay.
A survey of the unit and process tests outside the slot and duty folders found none that only restates a theorem: each has a parser, a store, a process or a socket as its subject, so the reduction comes from the comparison files.

The transition, board, authority, delivery, publication, file and source-origin rules of the journal spec and the conversation, issue, slot, company and duty rules are converted, with the length rule and the relation vocabulary of the document spec.
The rest keep their comparison files until converted.

| Domain | What the comparison still checks |
|---|---|
| Duty keys and hidden characters | Lean generates key samples and proves that the expanded list equals the hidden predicate. The compiled Rust check compares every Unicode scalar with that list. This covers the emitter, while the choice of ranges and unsampled keys remain outside the check. |
| Document metadata | The rules read `Lean.Json` through `getStr?`, `getArr?`, `getObj?`, `getNat?` and `getObjValD`; it has no Rust form, a document is a recursive value keyed by more than eight strings, and `Shape` is recursive through `optional`. |
| Relation inference | Lean supplies the graphs and inferred edges. Rust checks JSON round trips, compares edge sets and reconstructs every path from real declaration indices. The support theorem proves existence without selecting the indices. |

Five restatements were needed and are not hidden.
The issue facts are thirteen Booleans, so every rule over them is compared at all 8,192 combinations: enough alternatives is read by the translated `enough`, and whether the placement table has rows and whether all of them are placed are read in the Markdown adapter through the translated `rule_row_placed`; `design_requires_alternatives` and `handwritten_rule_requires_reason_and_test` take the count and the rows the facts were read from.
`composable` and `forbiddenCycle` read two whole edges, whose samples number in the millions, so the Rust compares the endpoints, kinds and scopes by hand and calls the translated `transitive` and `acyclic`; the relation inference comparison covers that.

`attributeAll` stays the Lean statement of attribution in archive order, and the Rust loop that threads the seen deliveries through the translated `Row.sender` and `Row.counted` is handwritten, because a list of rows that hold lists has 1,204 element samples against the limit of twelve; the statement tests fail when the loop counts before it attributes or never counts.
A delivery is named by a string and its phase by its stored name, which `certain` reads; a build-time check holds those names to the submitted and received phases.
The journal transition has a `Refusal` for each reason the Rust gave as text, in the same order, and `a_command_is_refused_exactly_when_it_takes_no_step` pins it to `step`; a revision or generation at 2^64 − 1 has no next number, so the model refuses what the Rust refused as overflow, and the token comparison is its own rule so that a refusal is compared at 96,768 rows.

What the translation does not carry is stated here and not hidden: a Lean `Nat` becomes a `u64`, so a rule is compared only at numbers a `u64` holds, and a literal that does not fit fails the build.
The assumption most likely to change this choice is that rules stay inside the supported shape; a rule that needs a function-valued argument other than facts, or recursion over anything but a list, keeps its emitted table until the translator covers it.
`rebuild_from` recurses once per original and the label rules return owned strings; both are accepted for now and recorded in the [review](<reviews/Proofs Replace Tests.md>).
Reconsider Aeneas when a handwritten Rust function, not a rule, needs a proof.
The request is the commander's founding instruction to use Lean 4 and TLA+ so that test code shrinks; the comparison that followed it is recorded under [formal methods](<Initial Design Research.md#formal-methods>).

## Acceptance

`make verify` passes with fewer test lines and fewer emitter text lines than `e3a6812`: comparison files went from 1,304 to 617 lines and lines of emitter text in the journal and conversation specs from 290 to 155.
In that later measurement, handwritten Rust, Rust test and Lean lines together went from 28,837 at `bc9f724` to 28,453.
Count the remaining dedicated comparison files in the checkout with `git ls-files -z -- '*/model_tests.rs' | xargs -0 wc -l`.
This excludes comparisons embedded in other tests.
Changing one operator in a generated function fails the comparison, and so does changing a Lean definition without regenerating; where a theorem pins the definition, the change fails the Lean build first.
Every deleted test is listed below with what covers it; each is covered by the comparison rows of the named functions, and by the named theorem where there is one.

| Deleted test | Covered by |
|---|---|
| board `generated_standing_matches_lean_for_every_combination_of_facts` | `status`, `needs_me`, `status_name`, `status_label` over all 28,672 combinations of facts. |
| board `generated_question_goal_message_and_condition_readings_match_lean` | `asking`, `phase_label`, `goal_closed`, `mark`, `urgency`; `a_goal_closes_exactly_when_it_has_work_and_all_of_it_is_finished`, `a_message_is_uncovered_exactly_from_the_count_adoption_read`. |
| board `generated_interpretation_currency_matches_lean_around_equal_later_and_unreadable_times` | `earlier`, `frame_current`; `an_interpretation_stands_exactly_on_its_basis_with_every_entry_read_and_earlier`. |
| board `generated_concern_matches_lean_for_links_targets_interpretations_and_unrelated_work` | `named`, `touches`, `concerned`; `what_an_interpretation_names`, `what_an_interpretation_concerns`. |
| workspace `generated_authority_matches_lean_across_each_fact_and_pair` | `required`, `allowed`; `an_action_is_allowed_exactly_for_an_identified_actor_with_every_required_fact`. |
| workspace `generated_grant_and_review_predicates_match_lean_exhaustively` | `granted`, `review_eligible`, `review_ready` and their three equivalences. |
| workspace `standing_authority_matches_lean_including_replaced_and_revoked_bindings` | `commissioned`; `a_commission_holds_exactly_for_a_grant_at_the_current_generation_of_an_enrolled_session`. |
| workspace `generated_freshness_matches_lean` | `fresh`; `a_reading_is_fresh_exactly_within_its_validity`. |
| delivery `generated_delivery_transitions_match_lean_exhaustively` | `step` over every phase, action and fact. |
| delivery `generated_batch_exclusion_matches_lean_for_receipt_and_recovery_facts` | `blocks`; `an_attempt_blocks_exactly_on_the_current_route_with_a_conflict_or_an_unreceived_open_phase`. |
| delivery `generated_native_start_eligibility_matches_lean` | `can_start`; `only_observed_idle_can_start`. |
| delivery `generated_due_rule_matches_lean` | `due`; `input_is_due_exactly_when_direct_or_held_long_enough`. |
| delivery `generated_attempt_reading_matches_lean_for_every_phase_route_and_receipt` | `shown`, `label`, `note`. |
| wiki `generated_conclusion_proposal_and_critique_readings_match_lean` | `reading`, `conclusion_label`, `proposal_label`, `critique_label`. |
| wiki `generated_publication_decisions_match_lean` | `decide`. |
| files `generated_file_decisions_and_lifecycle_match_the_lean_evaluator` | `accessible`, `observe`, `permitted`, `bytes_readable`, `view_step`, `view_authorizes`. |
| conversations `generated_selection_and_range_predicates_match_lean_at_numeric_boundaries` | `classify`, `classify_head`, `valid_range`, `before_cut`; `selected_range_is_bounded`. |
| conversations `generated_store_action_matches_lean_at_length_boundaries` | `past_of`, `store_action`, `holds`. |
| conversations `generated_rebuild_choice_matches_lean` | `rebuild_from`. |
| company `projection_matches_lean_for_every_endpoint_and_selected_subset` | `visible`; `projection_has_both_endpoints`, `projection_keeps_every_internal_relation`. |
| slots `emitted_slot_rules_match_lean` | `valid_count`, `overgrown`, `step`, `releasable`, `choose` and the three limits; `the_chosen_slot_is_exactly_the_first_free_one`. |
| issues `generated_admission_matches_lean_across_flags_alternative_boundaries_and_rule_rows` | `rule_row_placed`, `enough`, `rule_holds`, `admits`, `note_rule_holds`, `check`, `check_note`; `a_draft_is_admitted_exactly_when_nothing_is_told`, `a_note_is_admitted_exactly_when_nothing_is_told`. |
| source inventory `source_origin_decisions_match_the_lean_contract` | `classify`, `permits_human_source`. |
| source inventory `statement_origin_decisions_match_the_lean_contract` | `certain`, `standing`, `marked`, `mention_claim`, `merge`, `sender_of`, `counts`, `row_claim`, `row_sender`, `row_counted`; the loop over rows by `statements_are_the_persons_messages_and_deliveries_are_not`. |
| journal `generated_transition_matches_lean_for_all_phases_actions_guards_and_token_matches` | `action_rule`, `bump`, `tokens_match`, `advance`, `refusal`, `refusal_message`; `a_command_is_refused_exactly_when_it_takes_no_step`, `an_advanced_number_stays_within_the_limit`. |
| duty `emitted_duty_rules_match_lean`, all but keys, hidden characters and `kept` | `change`, `outage`, `owner`, `tell`, `placed`, `label`, `lasting`, `settling`, `valid_unknown_seconds`, `valid_settle_seconds`. |
