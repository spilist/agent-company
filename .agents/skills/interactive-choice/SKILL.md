---
name: interactive-choice
description: Choose for one step between an interactive session and a single non-interactive run (codex exec, claude -p).
---
Use when a step can run either way, and pick before starting.
Interactive when human judgment or long context is needed.
Single non-interactive run when the step is short and closed and a fresh short context does the work cheaper.
One report evidence line records which side was chosen for this task.
