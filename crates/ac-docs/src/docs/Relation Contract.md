Typed document relations connect authored claims without turning every hyperlink into a dependency or treating metadata as adoption authority.
[Relations.lean](spec/Relations.lean) owns the vocabulary, declaration constraints, composition rules, and proofs; `ac docs rules` renders them from that source.

## Authoring

Declare a document relation in frontmatter:

```yaml
relations:
  - kind: depends_on
    target: "[State ownership](<State Ownership.md>)"
    scope: durable-context
```

Attach the same kind of assertion to the prose that makes a claim:

```markdown
This observation supports [local delivery](<Company and Conversations.md#choice>){rel="supports" scope="local-live-session-input"}.
```

Both forms describe the enclosing document's relation to a target, with a required scope; an inline declaration additionally identifies the claim's source span.
The scope names the context in which the assertion applies, and is compared exactly.
Declare a fact once; plain links can refer to it elsewhere without creating another assertion.
Inverse and transitive views are derived and retain the declaration IDs that justify them.
Code spans, fenced examples, images, and ordinary links are not relation declarations.

Targets use relative Markdown links and may include a fragment.
The optional `revision` property names a target revision; omission means the current document, and YAML null also means no revision.
Revision labels and fragments are retained as distinct endpoint identities, so a claim about an old revision or one section cannot silently become a claim about the current whole document.
The reader does not fetch or verify historical revisions, and target-file existence does not prove that the claimed evidence is true.
Use ordinary links for external sources.

Rich-link attributes follow the link immediately and stay on one line.
Use `rel`, `scope`, and optionally `revision`; values are strings, quoted values use JSON string escapes, and unquoted values end at whitespace or `}`.
Duplicate attributes and unknown relation properties are errors.
The common metadata profile checks frontmatter declarations; `ac docs graph` also checks inline declarations, resolves targets, and checks the combined graph.

## Derived views

Run `ac docs graph --json docs crates/ac-cli/src crates/ac-docs/src crates/ac-sessions/src` to inspect the repository's authored declarations and their consequences.
Inputs select source documents; target files can be referenced without being selected as sources.
The command reports only consequences of the selected declarations, not a complete account of every possible relation in the repository.
Frontmatter origins include a YAML pointer and byte span; inline origins include a line and byte span.
These locations and numeric declaration IDs belong to this observation and must be recomputed after edits.

Composition requires the same relation kind and scope, matching endpoints, and a vocabulary entry that permits transitivity.
Evidence support does not compose transitively.
Cycles in relations declared acyclic and duplicate assertions make the graph invalid; invalid output retains diagnostics and declarations but withholds inferred relations.
Derived replacement relations record claims about supersession and do not change decision status or runtime authority.

## Verification and ownership

Lean proves that composition preserves scope and the connecting endpoint, support does not chain, declared edges survive inference, and every inferred edge has a chain of declared support or is the inverse of one.
These statements concern normalized endpoints and declarations.
The Rust generator, Markdown and YAML parsing, path resolution, byte locations, and runtime traversal remain outside the proof.
The vocabulary's names, inverses, transitivity and acyclicity are translated from their Lean definitions and compared with them by the domain's single rule comparison.
Differential graph cases compare runtime inference with the executable Lean reference; boundary tests exercise both authoring forms and their diagnostics.
The same generated declaration checks serve frontmatter and rich links.

awiki owns Markdown structure, ordinary links, and rename behavior.
The shared [frontmatter parser](../../../ac-agents/src/frontmatter.rs) has no ADR requirements; [document profiles](<Document Contract.md>) compose the common and ADR-specific rules.
The [tool comparison](https://github.com/spilist/agent-company/issues/11) records why this narrow adapter supplements existing tools: Specdown trace uses document atoms and link-label prefixes, while a general RDF/OWL pipeline would still need the Markdown and provenance boundary.
