---
profile: design
---

ac has only things that finish, goals and their conditions, so talk about quality drifted to proxies such as line counts.
On 2026-12-09 the commander asked for the other kind in workspace comment `2fe22124-73ff-4a1d-b4d5-cb637258f366`: "제품별로는 그 제품에서 개발자가 애정을 가지고 신경써야 하는 영역들 (제품의 품질이 좋다고 하려면 얘기해야 하는 유저향, 개발자향 무언가) 이 반드시 있어야 한다고 생각하는데".
In `fb12748a-e941-4059-9ee3-2649983791fd` he accepted main's five to begin with and set two conditions: "제안해준 5개 영역으로 시작하는 거 좋음. 시작해봐야 알 것 같음. 각 영역들이 되도록이면 MECE하길 바람. 이거 레거시 조율 + ceal 에서는 깃헙 마일스톤으로 관리했었으니 참고. 그쪽에서도 고민 많이 했었으니까."
The readers are the commander, who names the areas and says what good means, and main, which must place every goal in one of them.
This note records what the legacy learned, where the list lives and how the five were made disjoint; [the list](../Areas.yaml) owns the names, boundaries, sentences and evidence, and nothing here is built into the page.

## Existing practice

The legacy runtime is `~/.cache/ceal-orchestration`, read at its head on 2026-12-10 without running anything; the product's repository was read through `gh` only.

- Milestones were not areas. The product repository has nine, all created on 2026-05-21 and titled "[Ceal 마일스톤] …" with an outcome each, such as a sellable product, a new messenger or higher mutation coverage; 48 issues carry one, none is open, no milestone was ever closed, and the last update of any is from 2026-09-02.
- The first area list, 2026-10-23 (`design/areas-draft-20261023.md` and its `v2` and `v3-delta`, at commit `0cc88793c1`), made an area a ledger row: twelve and then sixteen rows in three bundles (product quality, product features, way of making), each with a job to be done, an outcome measure with a target, leading measures as trends only, and what could be measured that day; the milestone was one separate line on top, a release.
- On 2026-10-27 the operator proposed a GitHub milestone or project per area so that state lives in the repository and code shrinks (ask `a950` in `state/operator-asks.json`); the areas tab then showed a GitHub Project's status column that no person or tool moved, so an issue with five merged pull requests still read "to do" (`a1091`, 10-28), and status became derived from closed issues and open pull requests.
- From 2026-11-04 an area was an `area:` label with derived progress: last completion, done in 24 hours and a stalled mark for no completion in 72 hours with open work (commit `5f771f1596`, `bin/fresh_eye_facts.py:840-852`); that day 39 open items had no area and the operator asked whether so many "기타" was normal (`a1467`, commit `43a9d366ba`).
- The next day a seat read "stalled area" as a filter and three seats idled beside unclaimed work, so stalled areas became optional reading and never the candidate set (commit `84b749c727`); the per-area shortlist was dropped on 11-07 (`297fc92770`), and the drafts were deleted on 11-06 (`3be0f21cab`).
- On 2026-11-11 the operator doubted the placement, onboarding items filed under connections, and asked that a stalled area be raised to him (`a1962`); the retrospective then names each stalled area with one proposed next step (`61cf14a469`, `bin/retro/metrics.md:19-20`).
- On 2026-11-25 he asked for areas whose borders are not vague, "경계가 애매하지 않게 영역을 재정의해야 할 것 같다" (`a2498`), and the list became nine labels: seven product areas and two for the way of making, each description holding its group, an order number and one sentence of what good is, with the tie written into it, such as "3과 겹치면 2" (commit `b31e17c8f4`; the labels' descriptions own the order, `d5ce3093a9`).
- A pass on every tick gives each open issue without an area exactly one, by a model call that reads the nine sentences, with "when two fit, the goal that says so decides, else the smaller leading number", then writes one label and reads it back (`bin/area_labels.py:36-41`, `e40a087cfd`); today all 74 open issues carry exactly one area label and none carries two.
- Where it failed was everything that is not an issue: on 2026-11-29 only 4 of 319 promises had an area on record, 214 could not derive one, and 10,461 of about 12,000 events of a week had none; closed issues still carried fourteen names (`design/orch-timeline.md:535-538`).
- The answer was to add no classifier: work in the orchestration repository is the team-tools area by rule, linked work takes its issue's label, the rest is one folded "no area" lane with its count, nobody fills areas by hand, and old names map by one fixed table with no backfill (`design/orch-timeline.md:190-194,541-542,559-561`).
- A goal was a different record: `state/focus.json` with an end state and conditions that are met by a typed judgement ([goal conditions](<Goal Conditions.md>)), and a goal named its area in one line (`design/goal-reopen-20261129.md:231`).

Taken: an area never closes and is defined by one sentence of what good is; each item has exactly one, given by a rule and an order written in the definition itself; its state is derived and never typed; areas inform and never restrict what is picked; "no area" is a visible count; old placements are not repaired.
Not taken: GitHub labels or milestones as the store, since this company's work is missions and tasks in the workspace; a model pass per tick, since a goal can name its area once; targets on measures before a baseline exists, which the second draft already withdrew.

## Comparison

| Option | Capability and tradeoffs | Evidence |
|---|---|---|
| One YAML file beside the vocabulary, a record per area | The page and `ac` can read it as they read the [vocabulary](<../Company Vocabulary.yaml>); it differs per product and so lives in the product's repository; costs a second catalogue file. | `ac company describe` already turns one YAML under `docs` into a page. |
| A section of the vocabulary | No new file, but the vocabulary defines concepts every product shares, while the five are this product's. | Its `concepts` are record kinds and roles, none is a value. |
| A Markdown page with a table | Readable today and checked by the document rules, but the page would parse prose to draw it. | No reader of Markdown tables exists in `ac`. |
| Labels or milestones on GitHub | What the legacy did; state is visible to outsiders; needs issues for all work and a writer that keeps them. | The Project status column nobody moved; 214 of 319 promises without an area. |

## Smaller alternative

Considered: five headings in the [roadmap](../Roadmap.md) with no boundary sentences.
Dropped because he asked for disjoint areas, and the legacy's first lists without borders were redefined after a month.

## Rule placement

| Rule | Lives in | Why a model cannot hold it | Remaining test |
|---|---|---|---|
| A goal names exactly one area that the list holds, and work takes its goal's area | Lean | | |
| Which area an item belongs to: the first question, in the list's order, that is answered yes | Handwritten | The answer is a judgement about meaning by main or the commander, not a function of records. | None; a wrong placement is corrected by naming its current request key. |

[Goal placement](../../crates/ac-cli/src/workspace/repositories/placement.rs) records the choice and its reason in the existing workspace request history. The goal and task revisions stay intact.
The [repository rules](../../crates/ac-cli/src/journal/spec/Repository.lean) check a unique area ID and require the commander or current main and the latest placement key. [Whiteboards](Whiteboards.md) passes the repository-qualified keys to Lean's `areaOf`.
The [process test](../../crates/ac-cli/src/workspace/command_test/idle.rs) exercises two repositories with the same area ID, a stale correction after the original area returns, replay, restart and a missing or ambiguous entry.

## Recommendation

Keep the five and make them disjoint by an ordered test, as the legacy's labels did with their numbers.
The draft overlapped in three places, and each was settled by moving a border, not an example.

- Correctness against all others: every defect is also a defect of some screen or flow. Correctness now means a stated rule of behaviour was broken, or the means of knowing that rules hold; a shortfall where every rule held belongs to the area whose reader or writer met it. It is asked first.
- Conversation against the board: the composer is on the page. Conversation owns writing, sending, arriving, answering and what became of a statement on any surface; the board owns what is read and navigated.
- The company's work against developer experience: both wait on CI and both hand work over. Developer experience is one developer making one change up to merged and installed; the company's work is everything across sessions and machines.

| Recent item | First yes | Area |
|---|---|---|
| A page comment for main was not typed for 18 minutes because main read as working ([design](<Reaching A Busy Receiver.md>)) | No rule broke, since typing only into an idle receiver was the rule; his words were on their way | Conversation |
| He could not find where a comment goes on desktop (`4d2ded4c-f79b-48ed-8d74-0d7d3ab0c512`) | Writing a statement | Conversation |
| Mutants that survive the tests, 13 carried in one review | How we know rules hold | Correctness |
| Agents wrote under the commander's name ([authority](<Workspace Authority.md>)) | A rule about who may act was broken or missing | Correctness |
| Hosted CI takes 6m34s to 9m0s ([measurement](<Verification Efficiency.md>)) | One change on its way to merged | Developer experience |
| A file above 500 lines, or how many tests are enough ([growth gate](<Growth Gate.md>)) | A rule about the shape of source, not behaviour | Developer experience |
| The first worker session ended after two minutes with "cannot take it", because main had not assigned its conversation | How work is given and started | The company's work |
| An observation nobody owns wakes main | An automatic device and whom it reaches | The company's work |
| Overlord opened by a link with a way back and the same look ([end picture](<End Picture.md>)) | What a reader sees and where he can go | The board |
| A finished conversation becomes one wiki page | What became of a statement; the page that lists such pages is the board's | Conversation |

Five holds with one stretch that should be named: authority and what cannot be undone have no area of their own and sit in correctness, where the legacy had security and audit as its first area.
That fits a product with one user whose authority rules are proofs; propose a sixth area when a second person or a deployed product with users appears.
Overlord's own screens are outside all five, because the product is this repository.
In comment `55e02f5c-aa04-49e9-9a04-3ea5ccce4e6b` he kept the names for now and put onboarding in the fifth: "5번은 온보딩 (새 개발자가, 새 리포에서 ac를 사용해서 어떻게 소프트웨어 팩토리를 운영하는 상태까지 갈 수 있는가. 어떤 전제조건은 그 사람에게 요구해야 하고 등. ac init 같은 명령어가 필요할지도? 아니면 install.md 라거나?)"; a new developer's path is inside developer experience, which session gets which work stays in the company's work, and no such path exists yet.

The snapshot supplies area names, goal membership and the standing checks for the company's work. Level 0 would still need each area's sentences of what good is.
It would then draw one line per area beside the goals, with the levels and numbers that exist, the count of open goals, and the count of goals with no area.

These need the commander: the five names, and each area's sentences of what good means, which are main's words until he changes them.
The assumption most likely to change this is that a goal has one area; reconsider when a quarter of new goals fit two after the ordered test.

## Acceptance

Main places each open goal with the ordered test and reports any that fits none or resists the order.
The commander has edited or accepted the names and sentences in the list.
Each "none yet" in the list either names the record that will give it or stays stated as none.
