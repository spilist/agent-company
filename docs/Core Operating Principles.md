Judge by consumer outcomes, repair causes, and achieve more useful outcomes with less effort.

## Evidence and correction

- Judge what the consumer received and verified; activity and green checks are proxies.
- Keep unknown states unknown; make the cheapest observation that can resolve the uncertainty.
- A failure challenges both the product and its checker; decide which is wrong before changing either.
- Repair causes structurally. A successful retry cannot explain a failure.
- At the first correction, trace the fact through every producer and consumer. Fix related failures before the user has to find them or repeat the same judgment. Contain repeated side effects, name the owner and verify that the signal reaches them and clears after recovery.
- For critical behavior, name forbidden states and verify the riskiest event ordering at the real code boundary.

## Workflow

- **Do things that don't scale.** Start with a useful manual step; automate recurring work.
- **Make it work, make it right, make it fast.** Deliver the simplest useful flow, establish correctness, then optimize measured bottlenecks.
- Make ownership visible and keep contracts beside their implementation; compose existing [primitives](<Company Vocabulary.yaml>) before adding concepts.
- Reopen decisions when relevant evidence, constraints, or goals change; otherwise carry them forward within their stated scope.
- When blocked, name who can act and what observable change warrants another look.

## Less but better

Before adding machinery, use the [design meta-patterns](<Design Meta-Patterns.md>) to identify work that can disappear and the evidence needed to remove it.
Before deleting a test, use the [Lean and TLA+ verification prompt](<Lean and TLA+ Verification Prompt.md>) to trace its claim through the model, executable code and real boundary.

- **Capabilities over features.** Prefer a few orthogonal, composable primitives that enable more useful work; for the same capability, prefer fewer features.
- When options provide the same capabilities and meet the required quality, prefer the one that leaves us less code to maintain.
- Given the same amount of code, prefer a greater share of open source.
- Given the same amount of code, prefer declarative over procedural code.
- Derive behavior, contract documentation, and proofs from [one formal definition](<adr/Specification Origin.md>); use verified implementation guarantees to retire redundant gates, retaining checks for uncovered assumptions and boundaries.
