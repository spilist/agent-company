Judge by consumer outcomes, repair causes, and enable more useful work with less machinery.

## Failure

- Repair causes structurally; a successful retry does not explain a failure.
- For critical behavior, name forbidden states and verify the riskiest event ordering at the real code boundary.

## Judgment

- A failure challenges both the product and its checker; decide which is wrong before changing either.
- Judge what the consumer received and verified; activity and green checks are proxies.
- Keep unknown states unknown; make the cheapest observation that can resolve the uncertainty.

## Workflow

- **Do things that don't scale.** Start with a useful manual step; automate recurring work.
- **Make it work, make it right, make it fast.** Deliver the simplest useful flow, establish correctness, then optimize measured bottlenecks.
- Make ownership visible and keep contracts beside their implementation; compose existing [primitives](primitives.yaml) before adding concepts.
- Reopen decisions when relevant evidence, constraints, or goals change; otherwise carry them forward within their stated scope.
- When blocked, name who can act and what observable change warrants another look.

## Less but better

Following [Tasteful software](https://wiki.g15e.com/pages/Tasteful%20software#h506d5fa9):

- **[Capabilities over features](https://wiki.g15e.com/pages/Capabilities%20over%20features).** Prefer a few orthogonal, composable primitives that enable more useful work; for the same capability, prefer fewer features.
- Given the same features, prefer less code.
- Given the same amount of code, prefer a greater share of open source.
- Given the same amount of code, prefer declarative over procedural code.
