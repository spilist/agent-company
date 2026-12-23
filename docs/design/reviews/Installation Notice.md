The [serial queue](../../Landing.md#automatic-queue-handoff) can finish review and still need main to decide whether to install an integration.
The [installation choice](../../Landing.md#who-decides) remains a separate act.

## Diagnosis

The failure to challenge was a queue parked after review without a further request for main.
A second report notice after a verified review pass would disprove the missing transition.
In the [controller fixture](../../../crates/ac-cli/src/workspace/command_test/serial_queue.rs), the previous implementation recorded the parked check but failed the added assertion with “missing installation notice”.
The fixture used local Git, simulated GitHub, an isolated database and the [test launcher](../../../tools/isolated.rs) with private HOME and guarded PATH.
This establishes a missed transition in the fixture.
It cannot attribute the length of an operating delay or establish that any particular remote integration was current.

The [manual gate](../../../crates/ac-cli/src/workspace/landing/manual.rs) requested review only while the interpretation was missing.
After a pass it saved a decision check and yielded the lane.
The [selector](../../../crates/ac-cli/src/workspace/landing/checks.rs) skipped that check while waiting for an answer.
The existing test proved that no merge was sent, leaving delivery unobserved.
A log entry could therefore pass the test even when the only actor able to proceed received nothing.

## Delivery boundary

The [owner rule](../../../crates/ac-cli/src/journal/spec/Landing.lean) uses the same questions, choices and reservations as the merge gate.
The [notice](../../../crates/ac-cli/src/workspace/landing/notice.rs) identifies the task, report, integration and base.
An old check without a review receipt needs fresh validation before it can produce a notice.
The last fetched main ref bounds local knowledge of the base.
A new remote change that the controller has not observed is outside that bound.
The queue repeats its normal verification before merging.

Like an ended duty post, an obsolete request must drop out of [automatic delivery](<../../../crates/ac-cli/src/workspace/delivery/Delivery Contract.md#main-handoff>) before a delayed claim.
The invariant is one main receipt while the same choice remains actionable, subject to ordinary delivery availability and uncertain sends.
A refusal restores eligibility.
A successful claim alone cannot prove receipt.
The [receiver fixture](../../../crates/ac-cli/src/workspace/command_test/serial_queue/helpers.rs) observes guarded requests at a simulated Overlord and checks for a single successful installation request across a refusal and restart.
The separate commander hold must suppress the second choice while delivery waits.

Report arrival and missing review already have their own notices.
CI and screen preparation still belong to the provider.
The installation fence still owns recovery after merge.
The change adds no wake loop or decision authority.
Independent critique required the receiver observation in addition to the producer check.

## Between the question and the answer

A second publication began within the grace period despite an answer 17 seconds after the notice.
The scan instant was not recorded. The isolated queue reproduced one ordering that permits this.
Opening the question makes the missing-choice check false. Until the answer commits, an approved choice is also absent.
The old scan dropped the notice age at exactly that point and claimed the next report.

The receiver fixture now observes a committed scan inside that interval before expiring the original notice.
On the old path the publishing claim was already present. The new path leaves the lane free.
[MainChoice](../../../crates/ac-cli/src/journal/spec/Landing/Review.lean) distinguishes an open offer and proves the answered case keeps its prior eligibility.
Only an existing notice for the reviewed head and current base supplies time. An open offer cannot create a notice or authorize installation.
