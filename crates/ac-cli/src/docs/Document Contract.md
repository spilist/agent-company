Document profiles and ADR metadata rules are defined in [Rules.lean](spec/Rules.lean), interpreted by [Contract.lean](spec/Contract.lean), and compiled into Rust predicates by [Emit.lean](spec/Emit.lean).
The same definitions render predicates, repair guidance, and the readable contract through `cargo xtask rules`; [development](../../../../docs/Development.md) owns the commands.
The [relation contract](<Relation Contract.md>) owns common typed metadata, rich links, and graph inference.

## Proof boundary

Lean proves that failures match violated rules, acceptance requires all rules, adding rules cannot weaken acceptance, and accepted decisions have sources.
It also proves that ordinary documents need no metadata, ADRs require it, and accepting an ADR implies accepting its common metadata.
These properties apply to decoded values and the declared rules, not to the truth or completeness of a decision.
Proofs use Lean's standard axioms; compilation rejects warnings, including admitted proofs.

The Rust emitter, predicate helpers, YAML parser, compiler, and filesystem remain outside the proof.
Differential tests compare generated execution with the Lean reference; boundary tests cover real Markdown, YAML, file selection, and CLI exit status.
The optional metadata profile knows no ADR fields; the ADR profile composes common mapping requirements with decision requirements.
The files profile describes selected files by name and byte size, and refuses archive names and sizes above the declared limit.
With `--lengths`, it also counts repository source lines and refuses growth against the merge-base record using the generated admission rule; vendored files under `vendor/` are counted but not length-enforced.
The same run reads every comment line in owned code: Rust (`rust`, and `rust-doc` for documentation comments and attributes carrying `doc = "..."` or `reason = "..."`), TypeScript and JavaScript (`.ts`, `.mts`, `.cts`, `.js`, `.mjs`, `.cjs`), Svelte (`.svelte`), HTML (`.html`) and CSS (`.css`) under `web/` (`web`), Lean (`lean`, and `lean-doc` for docstrings), TLA+ modules and model configurations (`tla`), SQL files (`sql`), shell scripts (`shell`) and YAML and TOML configuration files (`config`).
Only Svelte reads `{...}` expressions in markup and attributes; plain HTML keeps braces and slashes in them as text.
A shell script's first-line `#!` interpreter line, its quoted literals (including ANSI-C `$'...'`), arithmetic shifts and its heredoc bodies are not read, while command substitutions inside double quotes are read; SQL quoted literals use doubled-quote escapes, `E'...'` escape strings use backslash escapes, block comments nest and PostgreSQL dollar-quoted literals are skipped. `.githooks` hook scripts are read as shell.
In YAML a `#` after whitespace or at a line start is a line comment; in TOML a `#` outside quoted strings is one. Multiline strings are read as quoted text, a YAML quoted scalar opens only at a scalar position, and a block scalar body is not read below its content indentation, while a comment after its `|` or `>` header is.
Without a readable repository-relative path prefix, web extensions are read as web code wherever they appear.
Vendored and generated files are not read; the name `generated.rs` and the folder `vendor/` are taken at their word, and no check here proves that such a file is reproduced or imported.
In the web kind the first line of a comment is not read when it is exactly a directive of `commentDirectives` in [Contract.lean](spec/Contract.lean), in the comment form that tool reads: the TypeScript, oxlint and Vite directives in a line or block comment, including inside a script in HTML, `svelte-ignore` in a Svelte HTML comment and `<reference` in a triple-slash comment. Oxlint rule names follow separated by commas with optional whitespace, with the `-line` and `-next-line` forms of the oxlint directives; Svelte rule names follow separated by whitespace; one `key="value"` follows a reference. A rule name is not checked to exist. A `///` comment holding another directive, a `<!-- -->` comment holding a TypeScript directive and a CSS comment are all explanatory.
In a TLA+ model configuration the first line `\* violates NAME` is not read, and in a module it is; the same line later in a configuration is explanatory.
The [structure decision](<../../../../docs/adr/Issue Admission and Structure.md>) lists the directives with its reasons.
[check](comments.rs#check) compares the files that differ from a base revision, together with the files the base does not hold: for each kind, every comment line now in them must also be a comment line of them at the base, text for text and as many times.
`commentsAccept` decides it, `comments_accept_iff` proves that this is the comparison, and `comments_accept_removal` proves that removing comment lines never turns an accepted change into a refused one.
A comment therefore moves with its code into another file when its text is unchanged, and a reworded or new line is refused even when another line is removed in the same change.
The base is `--base REV` or the one the [source check](sources.rs#base) uses: the pull request base or the push predecessor in CI, locally the merge base with `origin/main`, and the first parent when that is `HEAD` itself.
Without a base every comment line counts as new, so a checkout whose history cannot be read is refused while it holds any.
The run prints the totals by kind and, for each compared file, how its count changed, so a reviewer can tick removed comments against the commit that says where their knowledge went.
A [scanner](comments/scan.rs) outside the proof finds the comments: it skips string, character, template and regular-expression literals, reads markup tags and comments inside quoted or unquoted `style` and `on*` attribute values, reads Svelte `{...}` expressions in markup and in an attribute, reads HTML comments `<!-- -->`, and reads classic script `<!--` and line-leading `-->` line comments.
It reads `<script` and `<style` as whole tag names without regard to ASCII case, and reads comments in Lean interpolated string expressions.
It tracks the previous token through literals, comments and templates to decide whether `/` starts a regular expression: after a condition `)` and after a function, class or other statement block it may, after an expression value and after an object literal it is division, and expression-leading keywords permit one; a regular expression in another position can hide a comment on its line.
Only the extensions above are read: source outside these extensions is not, including TypeScript outside `web/` and JSX TypeScript/JavaScript (`.tsx`, `.jsx`).
Prose moved into a string constant, a test name or another attribute argument, such as `note = "..."` of `deprecated` or the text of `must_use`, is not seen and is left to review.
Reverting a commit that removed comments adds their lines back and is refused, so such a change is repaired forward or checked with `--base`.
A local result is only as current as the fetched `origin/main`; the run on the pull request's merge commit is the one that binds.
awiki owns ordinary Markdown structure and links.
The design profile adds no document rule: it checks common metadata and passes each note's presence, baseline membership, frontmatter and body to the [issue contract](<../issues/Issue Contract.md>), which owns design admission, note standing and the note template.
The [shared frontmatter parser](../frontmatter.rs) also serves issue drafts without importing either consumer's domain requirements.

Generated freshness is checked once by the build gate.
Proofs and differential execution cover pure rule implications, so separate example tests of those same implications are unnecessary.

## Representation

YAML frontmatter is decoded into JSON values for validation.
Absence, a decoded value, and malformed input remain distinct; present null, scalar, and list values fail the common mapping requirement.
Other tools may own additional metadata keys; this profile does not reject them merely for being unfamiliar.
Blank text means spaces, tabs, carriage returns, and newlines in both implementations.
The parser rejects duplicate keys; includes and property interpolation are disabled.
Generated Rust stays committed as a build input, while readable rules and JSON IR are rendered on demand.
The generated function's formatting annotation preserves exact regeneration.

## Limits

The checker validates metadata shape and declared relations, not calendar correctness, source truth, alternative quality, or runtime adoption authority.
Source-link existence and document structure are checked by awiki under the [documentation rules](../../../../docs/Documentation.md).

## Public repository

[Worker publication](../../../../docs/Landing.md#worker-publication), the pre-push hook and the built-in GitHub provider for this repository use the [same check](public/mod.rs) on full commit IDs.
Git supplies every commit reachable from those IDs outside local `origin/main`, including side branches and earlier drafts.
The hook skips deletions and refuses objects other than commits.
The checkout must have complete history and an up-to-date tracking ref.
`ac docs sources` runs the check against the event or local Git base and also scans tracked and nonignored worktree files.
The hook runs the checkout through Cargo and can be bypassed locally.
Verification after a push cannot undo publication.

The [scanner](public/scan.rs) reserves the top-level wiki and worker directories, the wiki directory under docs and both known manuscript filenames.
It checks paths, commit messages and text lines for common email syntax, home directories containing usernames, tailnet hostnames and machine labels.
The portable fingerprints cover this installation's machine names and aliases.
When those change, update the lowercase SHA-256 fingerprints and candidate lengths together.
An explicit `AC_SETTINGS` adds its machine and main labels locally.
An unreadable explicit settings file stops the check.
Binary content, encoded data, Git author metadata, external text and the meaning of prose require human review.

Each [exception](../../../../tools/public-exceptions.txt) identifies a path, category, SHA-256 of the full matching line and the role responsible for removal.
Main removes a row in the same commit as its finding.
Repeated identical lines require repeated rows.
The generated `inventoryAccepts` rule requires exact counts bounded by every parent and by HEAD for the worktree.
Before adoption the fixed tree at `83037150` supplies the initial counts.
An intermediate commit whose entire ancestry predates the inventory is measured directly against that baseline.
The outgoing tip must carry the inventory, and removing it after adoption fails even if a later commit restores it.
[Boundary observations](<../../../../docs/design/reviews/Public Repository.md>) describe the failure and the proof limits.
