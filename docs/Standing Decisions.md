---
profile: guide
---

Decisions the commander or main has already made, so that a worker does not stop to ask them again.
A task's requirements or a later message on its thread override a line here.
Main adds a line whenever it answers the same question for a second worker.

## Asking and stopping

- Report only when the conditions are met or a real block stands.
  A large task is not a block, and neither is an unclear detail that a line here or the commander's words settle.
- Do the task alone; do not wait for a free ac slot to start helpers, since slots belong to other tasks.
- A real phone is never required; show emulated phone widths, and the commander judges on their phone after installation.
- Before building a mechanism, look up how the earlier system (`~/.cache/ceal-orchestration`, read only, nothing run) and ceal (`~/codes/ceal`, including its CI) solved the same problem.
  Cite the file and line, and adopt it or say why not.
- A worker that changes CI pushes its branch, opens a pull request without merging, and reports only after that run is green.
- When `show` does not hold a terminal statement yet, read it from the requirements' verbatim quote or main's transcription on the thread, and name that source in the report.
- Duplicate-code findings are [advisory](<Development.md#structural-review>); an external reviewer and main judge sharing.

## Publishing and outside effects

- The commander allows general Overlord improvements and security fixes to go upstream to corca-ai/overlord as issues or pull requests.
- A security fix's description says what changed and never how to exploit it.
- Put no names, emails, machine names, tailnet addresses or internal paths into anything public.
- The private original, credentials, account names, machine addresses and other personal or commercial material stay outside the repository.
- What cannot be undone goes to the commander first: rewriting pushed history, deleting the installed store, or publishing outside beyond the lines above.
- The installed store, the operating Overlord and real agent panes are read-only for a worker; main installs.

## Product choices

- Overlord's terminal opens inside the board as Overlord's own screen, in a frame that only the configured board may hold.
  Its other screens open by a link in the same tab and are never drawn inside a post-it.
- Diffs are viewed in Overlord; ac does not run `git diff` for a reader.
- File reading in ac is for the commander only, read-only and inside registered checkouts.
  Paths are opened component by component without following links, and shown as text, sanitized Markdown or a raster image.
- Conditions are small squares only: filled when met, empty when not, red when the commander must act; no diamonds and no n/m counts.
- No information is drawn twice on one screen; remove a summary that repeats the lines beside it.
- No number without its source record; what has no record says so instead of an estimate.
- When a boundary cannot be made safe at reasonable cost, drop the feature and link to where it already exists.

## Workers and costs

- Worker CLIs start in their no-ask mode.
- Folder trust for slot folders applies only where that machine has recorded consent, which `ac slot trust status` shows.
- Choose available workers under the [automatic rotation contract](<../crates/ac-cli/src/workspace/worker/Worker Contract.md#automatic-rotation>).
- A paid model experiment needs the commander's approval with a stated budget before it starts.
  The budget is one total in tokens and dollars and covers fallback, retries, judging and discarded attempts.
  Record the provider's price, the worker, the judge, both models and the route, and who stops the run and how.
  With an unknown price or no working way to stop it, the run does not start.
  Turn off automatic fallback unless the budget names its model and route.
  The run stops when the budget is reached or the model or route changes.
