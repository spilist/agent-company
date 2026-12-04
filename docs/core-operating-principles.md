---
schema: ac.document/v1
id: core-operating-principles
kind: principle
title: Core operating principles
revision: 1
sources:
  - adr/README.md
---

# Core operating principles

## Purpose

- Share purpose, desired outcome, and constraints; give members the context and authority to choose their method.
- Judge contribution by progress toward the goal, including uncertainty resolved through investigation, verification, or a justified decision.
- Continue useful work to its intended outcome; when no valuable action is available, record the reason and observable resumption condition and wait.

## Evidence

- Judge by what the consumer received and verified; a merge, exit code, state field, or green suite alone is insufficient.
- Keep unknown states unknown; identify the missing observation and obtain it when within reach.
- A failure makes claims about both the product and its checker; identify which is wrong and repair the structure that permits the defect.
- Distinguish intent, a stated property, its proof, generated behavior, and real-world evidence; connect their boundaries without overstating any guarantee.

## Structure

- Make ownership visible in folders and public entry points; colocate specifications and direct verification with their owner.
- Select checks through ownership and declared dependencies; repair ambiguous structure before adding selector exceptions.
- Compose existing primitives, official SDKs, standard libraries, and operating-system facilities before owning new machinery.
- Keep each meaning and rule at one source; derive other representations where possible and link to the source otherwise.
- Start with the simplest useful probe or manual step; build a lasting mechanism when repeated need justifies it.

## Shared judgment

- Humans and agents judge from the same identities, revisions, and evidence through views suited to each reader.
- Act within existing delegated authority; escalate unresolved conflicts and decisions outside that authority to the appropriate decision maker.
- Reopen decisions when relevant evidence, goals, or constraints change; otherwise carry them forward within their stated scope.
- Gardening has one rule: 네가 정보 탐색하면서 힘들었다면 다음의 너를 위해 개선.
- Optimize product quality and user waiting time while accounting for operator attention, rework, tokens, CPU, memory, and disk.

## Less but better

Not doing it, or deleting it, is often an excellent design.
Remove anything whose absence loses no required behavior or evidence.
