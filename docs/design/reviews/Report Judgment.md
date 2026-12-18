A successor needs a worker's report when the consumer judged it outside main duty.
The [delivery contract](<../../../crates/ac-cli/src/workspace/delivery/Delivery Contract.md#main-handoff>) defines which judgments carry across a handoff.

## Diagnosis

At `ec34a62b`, a consumer with a separate assessment grant could reject a report after the main commission ended.
The successor's typed batch included the replacement report but omitted the report judged during the vacancy.

1. The journal retained the consumer and assessment ID. The successful workspace request supplied its position relative to the revocation.
2. The report lookup in `delivery/store/selection.rs` tested commission membership without that position. A revoked commission still named the former holder.
3. The existing test changed the judge from commander to main. It never held the judge fixed across a change of duty.

## Check

The paired process test in `command_test/delivery_retired.rs` moves the same assessment across revocation and inspects the successor's typed text.
The report must arrive only in the vacancy case, which the test now places in the request history because no session can judge in a vacancy any more. In both cases the replacement, wait and fresh input must arrive.
The in-office case also checks that skipping the notice records no read and that an amendment restores eligibility.

Posts and questions already use request order to establish historical authorship.
The report lookup reuses that history and checks the end of the last preceding bind to cover vacancies.
The current recipient still comes from the active commission.
Since the [judging seat](<../../../crates/ac-cli/src/workspace/Workspace Contract.md#the-judging-seat>) follows the main role, a former main can no longer judge during a vacancy; the lookup keeps reading the judgments recorded before that rule.
These checks establish delivery behavior in a disposable workspace. They do not measure production wakeups.
