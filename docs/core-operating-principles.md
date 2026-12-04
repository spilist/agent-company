Repair structure, judge by consumer outcomes, and keep the system simple.

## Failure

- Repair every defect structurally, rather than naively fixing and retrying.
- For critical behavior, name forbidden states and verify the riskiest event ordering at the real code boundary.

## Mental model

- A failure makes two claims: one about the product and one about its checker.
- Decide which was wrong before changing either; bending behavior to satisfy a wrong checker hides the defect.
- Judge by what the consumer received and verified; exit codes, state fields, merges, and green suites are proxies.
- Keep unknown states unknown; name the failed read and make the cheapest discriminating observation when within reach.

## Workflow

- Start with the simplest useful probe, command, or manual step; build a mechanism when the step recurs.
- Make ownership visible in folders and public entry points; colocate specifications and direct verification with their owner.
- Compose existing primitives first, extend their owning contract when necessary, and add a primitive only for a distinct responsibility.
- Use the [primitives map](primitives.yaml) to find a contract and its verification boundary, not to decide where code belongs.
- Admit work by observed user waiting time, not load averages or process counts.
- Reopen decisions when relevant evidence, constraints, or goals change; otherwise carry them forward within their stated scope.
- When blocked, record who can act and what observable change warrants another look instead of repeating the same check.

## Less but better

Remove features, abstractions, checks, documents, parameters, branches, helpers, exceptions, and tests whose absence loses no required behavior or proof.
