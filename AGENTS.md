# agent-company

ac is a software factory and operating system for an agent company: a military company whose members act within commander's intent.
Build ac early enough to use it for its own development.

## Documentation guide

Read the smallest owning document first; [core operating principles](docs/core-operating-principles.md) govern every change.
Use the [decision index](docs/adr/README.md) for accepted choices, [primitives](docs/primitives.yaml) for domain meaning and contracts, and [development roadmap](docs/development-roadmap.md) for the next implementation boundary and its evidence.
The files under `design/` preserve research and discussion; accepted ADRs take precedence over older proposals.
Run `make verify` for the implemented document contract; use `make generate` after changing its Lean rules.

Put each Markdown prose sentence on its own source line, keeping a link and its explanation together.
Use the [common frontmatter](docs/document-format.md) for documents under `docs/`.
Keep code, specifications, and their direct verification near the domain that owns them.
Read `AGENTS.local.md` last if present; keep machine-specific paths, accounts, and permissions there.
