---
profile: design
---

On 2026-12-09 the commander judged the page "generally bad": it has no semantic zoom, "Conversations" reads as a Trello, and he wanted a whiteboard to be a big rectangle with its threads inside it, in the words he wrote in workspace comment `adfea0b9-6538-4a6d-9d82-3d205176b0a7` of the page-style task; main then added the overlord-shaped sidebar, a links page, a stable layout and a docked post-it on the same task.
Level 0 drew every board at full size in one wrapped row with a three-depth switch, a goal unfolded in place, completion was a count in words, and a standing-check line sat above the boards.
The consumer is the commander on a phone and a desk, and the agents that read the same facts; the end picture is in [End Picture](<End Picture.md>) and the vocabulary of the areas in [Areas](Areas.md).

## Existing practice

The legacy status board drew one square for each completion condition and put each check next to what it belonged to, so a person read state by shape and not by sentences; its areas had no store and a "no area" lane that was only counted, and it taught that a classifier for placing work fails where records name nothing (`design/orch-timeline.md` of the legacy runtime, summarised in [Areas](Areas.md)).
Overlord's page is a left sidebar of fixed width with an icon toolbar at the bottom and a rail on a phone (`web/src/app.css`, branch `ac-live-2`); the page takes its structure and sizes.
What was taken: squares for conditions, the "no area" count, a placement that reads records only, and the sidebar and rail. What was not: a separate page for each depth, and a typed list of areas for goals.

## Comparison

| Option | Capability and tradeoffs | Evidence |
|---|---|---|
| The server places each conversation and the page draws a whiteboard for each goal, each area and one for the rest, with level 1 at the board's own address | One rule decides membership for the page, the text form and the agents; costs a snapshot field, `boards`, and a snapshot that grows by the board list. | 36 conversations on 32 goals read at once on 1280 pixels: four columns at level 0, one on a phone. |
| The page groups threads by target as before and only changes the drawing | No server change; each task is its own board, so a goal's conversations are scattered over many rectangles and the area boards cannot exist. | Before this change a goal had one rectangle per task. |
| One board per target kind (main, task, session, document) | Cheap to place; says nothing about a goal or an area, so the commander's "which thread belongs to which board" is not answered. | The commander named goals and areas as the boards. |

## Smaller alternative

Keep the three-depth switch and add the boards beside it. Dropped because the commander named the switch and the title among what is wrong, and a switch that hides detail asks the reader to remember the depth.
Also considered: letting a goal carry its area now. Dropped here because a new field on a mission revision changes what a record means and is the commander's to decide; until a goal names its area, no conversation has one and the page says how many.

## Rule placement

| Rule | Lives in | Why a model cannot hold it | Remaining test |
|---|---|---|---|
| A conversation is on its goal's whiteboard, or else on the one for everything else (`boardOf` with `goalOf`) | Lean | | The process test lists the boards of a company with one goal and checks each conversation is on exactly one. |
| The area of a conversation is the area its goal names; none outside a goal (`areaOf`) | Lean | | The same test counts goals and conversations with no area. |
| How a completion condition is drawn, from its task's phase and whether a question leaves it open (`conditionSquare`) | Lean | | A process test of the goals' JSON. |
| Which lines of a task's requirements are its conditions (`conditions_of`) | Handwritten | A line is a condition when it starts with a number and a full stop, which is string handling at the edge of free text, not a decision about records. | A unit test of numbered, continued and unnumbered requirements. |
| The standing checks belong to the area of the company's work (`READINGS_AREA`) | Handwritten | The company's-work area lists these checks as its evidence in [Areas.yaml](<../Areas.yaml>), a statement in prose and not a record; a model would only repeat the constant. | The process test reads the area's `readings` before and after a report. |
| The order of the boards: open goals, areas, everything else, finished goals | Handwritten | A presentation order, with no rule that can be wrong about records. | The process test names the order. |

## Recommendation

Place every conversation on one whiteboard by the server, draw whiteboards as rectangles with their post-its inside, zoom by address, and cut colour to attention and a person's look.
The assumption most likely to change this is that a goal has one area: when the commander lets a goal name it, `areaOf` already takes the pairs and the area boards fill without a page change.
Original request: the workspace comments `adfea0b9-6538-4a6d-9d82-3d205176b0a7` and `3c5c0b99-0015-452e-a456-65c325e8db3c`.

## Acceptance

The commander opens `/agent-company/` on a phone and a desk, finds each conversation inside one rectangle, opens a goal at its own address, reads its conditions by squares, and opens a post-it beside the sidebar without losing the list.
