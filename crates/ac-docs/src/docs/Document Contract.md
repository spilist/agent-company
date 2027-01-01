Document profiles and ADR metadata rules are defined in [Rules.lean](spec/Rules.lean), interpreted by [Contract.lean](spec/Contract.lean), and compiled into Rust predicates by [Emit.lean](spec/Emit.lean).
The same definitions render predicates, repair guidance, and the readable contract through `ac docs rules`; [development](../../../../docs/Development.md) owns the commands.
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
The owner of each file over 500 lines splits it along its existing concern the next time that file is meaningfully changed.
The same run reads every comment line in Rust (`rust`, and `rust-doc` for documentation comments and attributes carrying `doc = "..."` or `reason = "..."`) and in TypeScript (`.ts`) and Svelte (`.svelte`) files under `web/src/` (`web`).
The [Rust lexer](comments.rs#rust_lines) is `ra_ap_rustc_lexer` from the compiler; the [web tokenizers](comments/node.rs#web_lines) are the existing web TypeScript compiler, Svelte compiler and CSS Syntax tokenizer. Hand-written language scanners and other languages are outside this check.
Without a readable repository-relative path prefix, a path not under `web/` is read as if it were under `web/`.
Vendored and generated files are not read; the name `generated.rs` and the folder `vendor/` are taken at their word, and no check here proves that such a file is reproduced or imported.
In the web kind a comment is a machine annotation when it is a directive of `commentDirectives` in [Contract.lean](spec/Contract.lean), that is, one of these tool directives: `@ts-expect-error`, `@ts-ignore`, `@ts-nocheck`, `@ts-check`, `oxlint-disable`, `oxlint-enable`, `eslint-disable`, `eslint-enable`, `svelte-ignore`, `@vite-ignore` or `<reference`.
Each is read only in the comment form its tool reads: `@ts-expect-error` and `@ts-ignore` when a line comment or a block comment's last line is exactly the directive after any comment markers, `@ts-check` and `@ts-nocheck` (matched ignoring ASCII case) in a leading line comment, the oxlint and ESLint directives in a line or block comment, `@vite-ignore` alone in a block comment, `svelte-ignore` in a Svelte HTML comment or a line or block comment that Svelte attaches as a leading comment to a script node, and `<reference` (matched ignoring ASCII case) in a leading triple-slash comment. Its directive lines and delimiter-only lines are not read, and spaces in this grammar are ASCII whitespace. Oxlint and ESLint rule names follow separated by commas with optional whitespace around commas, with the `-line` and `-next-line` forms of the disable directives, no `--` inside a rule name and no description; Svelte rule names contain only letters, digits, `_`, `$` and `-`, with a comma immediately after every rule except the optional trailing comma and optional whitespace after each comma. The gate follows Svelte runes mode and refuses the legacy whitespace-only spelling. TypeScript directives are bare, without a colon or trailing prose. A reference has one of `path`, `types` or `lib` with a nonempty quoted value, may add `preserve="true"`, and `types` may add `resolution-mode` set to `import` or `require`; or it has only `no-default-lib="true"`. A rule name is not checked to exist. Any other text in the directive comment is explanatory. A `///` comment holding a directive not read in triple-slash form, a `<!-- -->` comment holding a TypeScript directive and a CSS comment are all explanatory.
The [structure decision](<../../../../docs/adr/Issue Admission and Structure.md>) gives the reasons.
To adopt this check in another repository with Rust and `web/src` TypeScript and Svelte sources, run `ac docs check --profile files --lengths --base REV docs` at its root; it compares the comment lines of changed files with `REV` and names each file and kind holding new lines with a count and the first, and without a base every such comment line counts as new. The reading rules above are the full specification: use `ra_ap_rustc_lexer` for Rust, the installed `typescript`, `svelte/compiler` and `@csstools/css-tokenizer` packages for TypeScript, Svelte and CSS syntax (set `AC_COMMENT_NODE_PATH` to the directory holding all three packages when they are not under `web/node_modules`), keep `commentDirectives` as the only annotation allowlist, and move removed knowledge into a name, contract sentence or test in the commit that removes it.
[check](comments.rs#check) compares the files that differ from a base revision, together with the files the base does not hold: for each kind, every comment line now in them must also be a comment line of them at the base, text for text and as many times.
`commentsAccept` decides it and `comments_accept_iff` proves that this is the comparison, so removing comment lines never turns an accepted change into a refused one.
A comment therefore moves with its code into another file when its text is unchanged, and a reworded or new line is refused even when another line is removed in the same change.
The base is `--base REV` or the one the [source check](sources.rs#base) uses: the pull request base or the push predecessor in CI, locally the merge base with `origin/main`, and the first parent when that is `HEAD` itself.
Without a base every comment line counts as new, so a checkout whose history cannot be read is refused while it holds any.
The run prints the totals by kind, the number of files still holding comments and how to list them, and for each compared file how its count changed, so a reviewer can tick removed comments against the commit that says where their knowledge went.
With `--lengths` and `--comments` (with `--base REV` or the default base), the run also prints every remaining file and kind as `path<TAB>kind<TAB>count`, including files unchanged since the base, so the remaining scope is measured rather than hidden by the new-comment comparison; in the path, a backslash, tab, newline and carriage return are written as `\\`, `\t`, `\n` and `\r`.
Do not copy hand-written totals here because the check owns the current count.
The reduction commit that removes an area names where each removed comment's knowledge moved, and leaves the total lower than the parent commit.
The tokenizers decide what is a comment: strings, regular expressions, templates and other literals are not comments, Svelte markup and script comments come from its compiler's parse, and CSS comments in a Svelte style come from the CSS Syntax tokenizer.
Only Rust files and `web/src/` TypeScript and Svelte files are read; other languages, configuration files and extensions, including HTML, CSS and JSX TypeScript/JavaScript (`.tsx`, `.jsx`), are unread.
Prose moved into a string constant, a test name or another attribute argument, such as `note = "..."` of `deprecated` or the text of `must_use`, is not a comment and is left to review.
Reverting a commit that removed comments adds their lines back and is refused, so such a change is repaired forward or checked with `--base`.
A local result is only as current as the fetched `origin/main`; the run on the pull request's merge commit is the one that binds.
awiki owns ordinary Markdown structure and links.
The design profile adds no document rule: it checks common metadata and passes each note's presence, baseline membership, frontmatter and body to the [issue contract](<../issues/Issue Contract.md>), which owns design admission, note standing and the note template.
The [shared frontmatter parser](../../../ac-agents/src/frontmatter.rs) also serves issue drafts without importing either consumer's domain requirements.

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

## Implementation language

`ac docs sources` enforces the [language decision](../../../../docs/Decisions.md#implementation-language) by counting violations in each path.
A count may not exceed the lower of its counts at `HEAD` and at the base, so a removed violation cannot return.
A file moved without any change keeps the counts of its old path.
The base is the pull request base or push predecessor in CI, and locally the merge base with `origin/main`, or the first parent on main.
Missing history fails the check.

The [scanner](sources.rs) reads tracked and nonignored untracked files, vendored Overlord included.
It counts whole scripts, Make files and SQL files, workflow steps, package scripts, hook and unit commands, literal interpreter calls and scripts embedded in Rust.

These are not violations:

- Formal specifications and their checked outputs.
- Svelte components with the TypeScript, route and build entry points they need, and `web/render.ts` while it starts no process.
- The root `install.sh`.
- Workflow steps that call `cargo xtask` directly. Only the [CI planning commands](../../../../tools/xtask/meta_command.rs#MetaCommand) may use `cargo xtask-meta`.

A computed command, a dynamic import and hooks outside the checkout are left to review.

## Public repository

[Worker publication](../../../../docs/Landing.md#worker-publication), the pre-push hook and the ac queue use the [same check](public/mod.rs) on full commit IDs.
Git supplies every commit reachable from those IDs outside local `origin/main`, including side branches and earlier drafts.
For `ac docs public COMMIT`, queue publication and pushes to `worker/*`, `handoff/*` or `ac-report-*`, each outgoing commit must carry the [worker identity](../../../ac-agents/src/lib.rs) as both author and committer.
The check reads the original Git objects, ignoring local replacements and grafts. A mismatch identifies the commit and role while withholding the values.
Other hook destinations and `ac docs sources` retain the content checks for human contributions and hosted merge commits.
The hook skips deletions and refuses objects other than commits.
The checkout must have complete history and an up-to-date tracking ref.
`ac docs sources` runs the check against the event or local Git base and also scans tracked and nonignored worktree files.
The hook runs the checkout through Cargo and can be bypassed locally.
Verification after a push cannot undo publication.

The [scanner](public/scan.rs) reserves the top-level wiki and worker directories, the wiki directory under docs and both known manuscript filenames.
It checks paths, commit messages and text lines for common email syntax other than a package version such as `tool@7.1.0-beta.2`, home directories containing usernames, tailnet hostnames and machine labels.
The portable fingerprints cover this installation's machine names and aliases.
When those change, update the lowercase SHA-256 fingerprints and candidate lengths together.
An explicit `AC_SETTINGS` adds its machine and main labels locally.
An unreadable explicit settings file stops the check.
Binary content, encoded data, other commit headers, external text and the meaning of prose require human review.

Each [exception](../../../../tools/public-exceptions.txt) identifies a path, category, SHA-256 of the full matching line and the role responsible for removal.
Main removes a row in the same commit as its finding.
Repeated identical lines require repeated rows.
The generated `inventoryAccepts` rule requires exact counts bounded by every parent and by HEAD for the worktree.
Before adoption the fixed tree at `83037150` supplies the initial counts.
An intermediate commit whose entire ancestry predates the inventory is measured directly against that baseline.
The outgoing tip must carry the inventory, and removing it after adoption fails even if a later commit restores it.
