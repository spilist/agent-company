A session anywhere inside a linked Git worktree should see the same recent prompts as a session at its root.
The parent checkout should see none of those prompts through its own checkout lookup.

## Evidence

At `09c071e3`, running `cargo xtask rust-test --test conversations-command` with the new linked worktree fixture reproduced two failures.
The [wrapper test](../../../crates/ac-cli/src/conversations/command_test.rs) launched the configured command below the worktree root.
The root reader saw all four prompts, which ruled out lost capture, but the nested reader returned zero.
The [direct hook test](../../../crates/ac-cli/src/conversations/command_test/recent.rs) submitted from the nested directory and read at the root.
It received `Null` instead of the expected excerpt.
These were executable fixtures with a temporary repository, a linked worktree inside it and disposable prompts.
The isolated launcher set HOME to `/tmp/home` and PATH to `/guard:/usr/bin:/bin`.
Hook and read commands shared a temporary HOME and state directory, with PATH restricted to the fixture directory for the wrapper.

## Cause and prevention

The [launcher](../../../crates/ac-cli/src/conversations/launcher.rs) at line 143 already found the nearest Git root.
The [direct hook](../../../crates/ac-cli/src/conversations/context_hook.rs) at line 50 and [reader](../../../crates/ac-cli/src/conversations/context_hook/recent.rs) at line 56 used the literal working directory.
An exact database match therefore split one checkout into several scopes.
The previous wrapper test ended at goal lookup, which ignores the checkout, while the direct test used two ordinary directories.
The missing check was equality of the root and nested checkout results while keeping the parent separate.

Both callers now reuse the launcher's search.
The same tests see all four wrapper submissions in both places and none at the parent, and the direct hook's excerpt at both paths.
Startup recovery and gap recording share the capture path.
Goal lookup intentionally spans checkouts with the same label, and session lookup uses the provider ID.
Existing records keep their stored paths because a former directory may now be a different checkout.
Use `ac conversations inputs SESSION` to inspect older direct submissions with a subdirectory path.
These checks cover the CLI and wrapper, with no live provider activation.
The parent should review the checkout boundary during integration because broadening an exact directory match can reveal unrelated prompts if it crosses a worktree.
