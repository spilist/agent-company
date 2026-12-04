---
schema: ac.document/v1
id: adr-0005
kind: decision
title: Shared views and dashboard
revision: 2
sources:
  - ../../design/2026-12-04-proposal.md#설계-대화의-합의-기록
decision:
  status: accepted
  decided_on: "2026-12-05"
  discussion_decisions: [9]
  supersedes: []
---

# Shared views and dashboard

## Context

The operator and agents need the same evidence for judgment without having to consume the same visual layout.
The dashboard must make goals, pending decisions, and their supporting conversations understandable on desktop and mobile.

## Decision

Start with current goals and shared commitments above ordered boards grouped by stable parent.
Show information progressively as overview, judgment, and evidence while preserving the reader's place.
New messages must not unexpectedly reorder the working surface.
The conversation inbox, a parent's board, and thread/wiki modes are views of shared records.
Web and agent views identify the same objects, revisions, evidence, and observation times; partial results expose omissions and continuation.

Prioritize who must decide, why their answer matters, and what work it unblocks.
Keep read, answered, summarized, adopted, executed, and accepted states distinct.
Resource and account views distinguish observed usage, quota, stale observations, and unavailable information.

Web uses SvelteKit and a tailnet-only URL with a repository slug.
Assets, API, callbacks, WebSockets, and service-worker scope must respect the same base path.
The daemon owns execution and log continuity; a mobile worker is not assumed to run permanently.
Terminal rendering and the mobile coding keyboard are later integrations using available external implementation.

Expose a machine file browser inside ac, with machine and root selection, a directory tree, and direct file viewing backed by that machine's filesystem.
Load directory contents as needed and preserve navigation position across refreshes.
Use the browser's native display and playback capabilities for supported files, including images, PDFs, audio, video, and text where available.
Add format-specific rendering only where useful, such as rendered and source views for Markdown, using established libraries.
File views retain the original file's host, path, and observed version, and relative links and assets resolve within the selected machine's exposed roots and existing access authority.
Offer opening or downloading the original file when the browser cannot display its format.
Keep active file content isolated from ac's application execution context.
The first scope is browsing and viewing, and can arrive independently of the richer terminal integration.

## Alternatives considered

| Alternative | Why it was not selected initially |
|---|---|
| Free-placement canvas | Adds spatial arrangement and mobile interaction obligations before validating the information flow. |
| Terminal wall as the primary operating view | Shows activity but does not directly organize goals, decisions, and consumer evidence. |

## Consequences and verification

Use a real goal and conversation to check that a reader can identify the needed decision and reach its evidence without losing position.
Verify base-path behavior and return from a disconnected or suspended mobile page.
Verify browsing on different hosts, large directories, browser-native file viewing and playback, format-specific rendering, relative links, and changes or disconnection while a file is open.
Exact visual design, routes, file-browser and renderer libraries, terminal library, and notification mechanism remain implementation choices.
Add a free canvas only if actual work demonstrates value beyond the ordered views.
