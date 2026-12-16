The [workspace](../../../web/Workspace.md) on a phone can jump to goals already on screen or request the full board.
A capture must open the full board and keep the top of the page in view.

## Failure and cause

The [page](../../../web/src/routes/+page.svelte) offered **Open full board**, as the failed account reload test's accessibility snapshot confirmed.
Three consumers still waited for **Open goals and conversations**.
The [capture](../../../web/playwright.config.ts) timed out after 30 seconds before it could photograph the first screen.
The [reload test](../../../web/tests/repositories.spec.ts) never reached the account check, and the phone [review test](../../../web/tests/review-bound.spec.ts) never opened the board.
The desktop review ran successfully because it started with the full board.

The goal navigation test could pass throughout because it used the already rendered goals.
Running the three affected paths together exposed the separate callers of the renamed action.

## Verification

The account test now uses the [fixture](../../../web/tests/workspace-fixture.ts) locator and the standalone review mock requires the exact current name.
Only capture accepts both earlier labels as well, since it also photographs older installations.
The focused run passed all four cases, including both review widths.
The [capture test](../../../web/tests/look.spec.ts) checked all twelve photographs, the rendered rules and unchanged store contents.
The phone photograph showed the request field and decisions above the goals.
