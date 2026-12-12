The company structure is a standalone HTML view compiled from Svelte and the [canonical vocabulary](<../docs/Company Vocabulary.yaml>).
It shows the authored operating model; it is not a live roster or execution dashboard.

## Use

After `cargo xtask bootstrap`, run `cargo xtask company-view` and open `web/dist/company.html` in a browser.
The file works offline without a server, remote fonts or client JavaScript.
Select a diagram concept to reach its definition, or open the relationship list to read the same edges as text.
Diagrams scroll within their panels on narrow screens; their links remain keyboard accessible.

Edit the catalogue to change a label, responsibility, relationship or view selection, then rebuild.
`ac company describe` reads the same source as prose; `--json` provides the projection used by this view.
A custom source can be rendered with `COMPANY_SOURCE=/absolute/path/catalogue.yaml cargo xtask company-view`.
The source digest in the HTML identifies the exact authored bytes that were rendered.

## Ownership and verification

The [Rust reader and Lean contract](<../crates/ac-cli/src/company/Company Contract.md>) validate and project definitions before rendering.
[Svelte](src/Company.svelte) owns presentation and [Dagre layout](src/layout.ts) positions the selected nodes and edges.
The build script compiles Svelte for server rendering; there is no separately authored HTML diagram or relationship list.
The component can be reused by the later SvelteKit workspace without changing company meaning.

`cargo xtask web-verify` builds the projection, checks Svelte with TypeScript 7 diagnostics, and exercises the rendered file in Chromium.
The `@typescript/native` alias pins the stable TypeScript 7 compiler; `typescript` stays on 6 for Svelte's compiler API while `--tsgo` selects native diagnostics.
Run `cargo xtask web-browser` once to install the pinned Playwright browser; hosted CI installs its system dependencies too.
The browser tests cover offline navigation, narrow-screen containment, exact source labels and edges, escaping and the relationship between diagrams and definitions.
They qualify the presentation boundary, not runtime workflow behavior or arbitrary graph readability.
