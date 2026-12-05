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
The same endpoint definitions emit the Rust predicate.
Differential cases compare the Lean executable with generated Rust for every subset of a small identifier set and known, missing and empty endpoints.

YAML parsing, reference validation, serialization, natural-language truth, Dagre layout and Svelte rendering are outside those proofs.
Boundary tests cover malformed and changed inputs; the [Svelte view](../../../../web/Structure.md) checks actual rendered navigation, escaping and source changes in a browser.
The model proves no runtime authority, task ownership, completion or event-delivery property.
