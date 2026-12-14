The [returned thread test](../../../crates/ac-cli/src/workspace/command_test/delivery_noise.rs) failed in [verification](https://github.com/spilist/agent-company/actions/runs/49243384694) with one commander request pending for main.
The [delivery contract](<../../../crates/ac-cli/src/workspace/delivery/Delivery Contract.md#main-handoff>) starts a new route on return.
Main should receive the original request while worker progress stays in the conversation.

## Reproduction

At revision `52e5df5a`, line 190 expected empty pending input after two session observations.
The [fixture](../../../crates/ac-cli/src/workspace/command_test/delivery.rs) increments its counter at line 106 while serving a sessions read, before any resulting send.
Delaying the main pane until after those two reads reproduced the same failure with `cargo xtask rust-test --test workspace-command a_returned_thread` in the isolated runner.
The pending row named only the original request.
The CI log does not identify the order of the reads.

## Detection and repair

The old check for absent progress could succeed before any post to main.
Even an empty queue can reflect a reserved attempt before transmission.
The test now checks the sole pending request with main unavailable, then exposes a distinct pane and waits for the second successful post.
It checks the pane, provider session and request text, excludes progress from every successful post and checks both the empty queue and retained conversation.
This establishes delivery to the fixture, leaving observation by the recipient to the separate receipt tests.

The neighboring successor, report and answer tests already wait for the expected post before checking for extra input.
Their observation windows and the shared fixture stay unchanged.
Independent review focused on the new route and the difference between selection and transmission.
