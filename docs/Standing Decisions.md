---
profile: guide
---

Decisions the commander or main has already made, so that a worker does not stop to ask them again.
Each line says what is decided and where it came from; a task's requirements or a later message on its thread override a line here.
Main adds a line whenever it answers the same question for a second worker.

## Asking and stopping

- Report only when the conditions are met or a real block stands; a large task is not a block, and an unclear detail that a line here or the commander's words settle is not one either.
- Do the task alone; do not wait for a free ac slot to start helpers, since slots belong to other tasks.
- A real phone is never required; the commander judges on his phone after installation, and a worker shows emulated phone widths.
- Before building a mechanism, look up how the legacy (`~/.cache/ceal-orchestration`, read only, nothing run) and ceal (`~/codes/ceal`, including its CI) already solved the same problem, cite the file and line, and adopt it or say why not (commander, 2026-12-11 terminal: "이거 조율 리포, 씰에러 다 보고 해결해줬던거같은데", "왜 계속 활용을 못하냐").
- A worker that changes CI pushes its branch and opens a pull request without merging, and reports only after that run is green.
- A terminal statement that `show` does not hold yet is read from the requirements' verbatim quote or main's transcription on the thread, and the report names that source.
- Duplication findings are advisory: `nose` never fails verification, and sharing judgment belongs to review, which now runs an external reviewer on ac (commander, 2026-12-11 terminal: "아 그래 목록을 어떻게든 아예 없앴었군. 주석은 어노테이션만 하고.", "즉 nose는 차단 사유가 아니게 하고 리뷰 잘 한다.", "리뷰 단계는 이제 외부 리뷰어를 ac에 대해 돌리기 시작했음."). The words are read from the requirements' verbatim quote because `show` does not hold the terminal statements.

## Publishing and outside effects

- General Overlord improvements and security fixes go upstream to corca-ai/overlord as pull requests (commander, 2026-12-10 terminal: "오버로드 관련 개선점은 다 이슈든 PR이든 올려도 됨", "보안 문제 같은 건 다 올리라니까?").
- A security fix's description says what changed and never how to exploit it; no names, emails, machine names, tailnet addresses or internal paths go into anything public.
- What cannot be undone (rewriting pushed history, deleting the installed store, outside publication beyond the line above) still goes to the commander first.
- The installed store, the operating overlord and real agent panes are read-only for a worker; main installs.

## Product choices

- Overlord's terminal opens inside the board as Overlord's own embedded screen in a frame of its origin, which only the configured board may frame; its other screens are reached by a same-tab link and are never drawn inside a post-it; diffs are viewed in Overlord, and ac does not run `git diff` (commander, 2026-12-15 workspace message `3069c85c`: "터미널스 눌러서 갔더니 여전히 별도 웹으로 뜨고 제대로 통제가 안됨. 왜 통합이 아직도 안됐지?").
- File reading in ac is commander only, read-only, inside registered checkouts, opened component by component without following links, and rendered as text or sanitized Markdown.
- Conditions are small squares only: filled when met, empty when not, red when the commander must act; no diamonds and no n/m counts.
- No information is drawn twice on one screen; a summary that repeats the lines beside it is removed.
- No number without its source record; what has no record says so instead of an estimate.
- Less but better: when a boundary cannot be made safe at reasonable cost, drop the feature and link to where it already exists.

## Workers and costs

- Worker CLIs start in their no-ask mode; the slot folders are trusted by recorded consent on narnia and oc.
- Choose available workers under the [automatic rotation contract](<../crates/ac-cli/src/workspace/worker/Worker Contract.md#automatic-rotation>).
- A paid model experiment needs the commander's approval with a stated budget; the originals task holds $0.05 for Claude calls.
