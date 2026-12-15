A peer that lost a nomination saw the same owner and task twice, first as reserved and then as held.
A [discovery reply](<../../../crates/ac-cli/src/workspace/worker/Worker Contract.md#peer-starts>) should describe each start once while preserving independent reasons for a pause.

## Diagnosis

The [holdings reader](../../../crates/ac-cli/src/workspace/worker/holdings.rs) supplies both the starter and the board.
The [idle offer](../../../crates/ac-cli/src/workspace/idle_offer.rs) includes ready starts from the board alongside waiting reports and conversation holds.
The [controller](../../../crates/ac-cli/src/workspace/worker/machines/host/offers.rs) appended that second projection to its phased rows and inferred a hold from an empty report ID.
The [two-host process test](../../../crates/ac-cli/src/workspace/command_test/peer_start.rs) checked only the first phase.
Checking the whole array exposed two rows for a single reservation.

## Verification

The controller now takes local slots and peer reservations from the starter and preserves the supplied kind for other holds.
The board still needs its own projection for readers without the starter ledger.
The two-host check requires one row through reservation, registration and take.
The [local slot check](../../../crates/ac-cli/src/workspace/command_test/peer_offers.rs) also checks the complete response with another task reserved.
Independent review covers both the wire result and recovery ordering because a correct first row alone hid this failure.
These checks exercise isolated controllers and peers.
