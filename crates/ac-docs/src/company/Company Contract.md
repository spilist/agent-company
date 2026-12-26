The company reader validates an authored vocabulary and projects declared relationships into selected views without changing runtime state.
The [catalogue](<../../../../docs/Company Vocabulary.yaml>) owns natural-language meaning; [Contract.lean](spec/Contract.lean) owns the executable projection predicate and its proofs.

## Inputs and projection

`ac company describe [--json] [CATALOGUE]` defaults to `docs/Company Vocabulary.yaml`.
The YAML schema is `ac.company/v1`, with concepts, labelled directional relations, selected view members and implementation bindings.
Concept kinds distinguish roles, records, practices and views; catalogue entries do not imply separate database tables or implemented features.
References must resolve, identifiers and descriptions must be present, and duplicate assertions or view members are rejected.
Unknown fields and duplicate YAML keys are rejected instead of silently changing the diagram.

Each view includes all declared relations whose source and target both belong to its selection.
These domain descriptions are not the [document relation ontology](<../docs/Relation Contract.md>); no transitivity, authority or workflow state is inferred from their labels.
JSON includes the complete catalogue, selected views and the exact input's SHA-256.
The command writes nothing; invalid input produces no projection.

## Proof boundary

The Lean model proves that a projected edge is unchanged from a declared edge, has both endpoints selected, and that every declared internal edge is retained.
The visibility predicate is translated from its Lean definition and compared with it over every sample by the domain's single rule comparison.

YAML parsing, reference validation, serialization, natural-language truth and Svelte rendering are outside those proofs.
Boundary tests cover malformed and changed inputs. The board's [Organisation](../../../../web/src/Company.svelte) list repeats only the role labels and links the vocabulary for their meaning.
The model proves no runtime authority, task ownership, completion or event-delivery property.

## Concept map

The [concept map](<../../../../docs/Concept Map.md>) describes each core concept by name, purpose, state, actions and operational principle, which concepts each one needs, and the synchronizations between concepts.
Its single source is [Concepts.lean](../../../ac-cli/src/journal/spec/Concepts.lean); the map and the reference list in `concepts_generated.rs` are generated from it by the journal generator, so `cargo xtask verify` fails when either is edited by hand or falls behind the source.
The task concept's phases and actions are computed from the journal's [Contract.lean](../../../ac-cli/src/journal/spec/Contract.lean) and every Lean evidence is a name the compiler must resolve; a renamed definition, a new journal action without a description or a synchronization that names an unknown concept action stops the build.
The Cron wake principle renders the same [Worker/Observation.lean](../../../ac-cli/src/journal/spec/Worker/Observation.lean) predicate that generates the Rust continuation guard. Slot observation and cleanup remain outside that proof.
A Rust test checks that each vocabulary id the source gives exists in the catalogue and that each cited file exists.
Each concept must state its needs; an unknown name, a cycle or a need already implied by another stops the build, while the needs and their reasons remain human judgement.
The source may say a concept has no Lean backing; the map shades those concepts and labels unverified synchronizations instead of implying proof.
Not covered: generating Lean from the prose elements, whether purposes and principles are true, whether one concept really needs another, and the product apps, which this source does not describe.
