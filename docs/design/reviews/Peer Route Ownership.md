A fixed Linux [peer](<../../../crates/ac-cli/src/workspace/worker/Worker Contract.md>) kept returning `network_hold` while another service managed its default interface.
An isolated peer tick reproduced the refusal with NetworkManager state 20 and cost 0 even though both existing network process tests passed.

## Why the checks missed it

The old adapter read only daemon properties.
It marked a disconnected daemon as an observed down path without identifying the device.
The generated admission rule then correctly refused that input before discovery.
The old fixture gave the same state and cost for every interface, so the checker could never distinguish these two machines.

## Observation boundary

The [adapter](../../../crates/ac-cli/src/workspace/worker/machines/network.rs#network_manager) must attribute a restriction to a managed route before [peer launch](../../../crates/ac-cli/src/workspace/worker/machines/peer.rs#launch) relies on it.
Changing only the management flag in the adapter test separates a managed outage from an unreadable path.
An isolated process fixture with simulated kernel and bus replies changed the fixed peer outcome from refusal to one start followed by one follow.
A managed outage and a mixed metered and unmanaged pair each opened zero windows.
A charging portable peer held on unknown and metered paths and opened one window on explicit clearance.

The same adapter serves discovery, reservation replay and launch.
A second default with nested next hops previously erased the first route’s metering when its top-level device was absent.
The mixed-route test now checks both the nested device and incomplete input from the other family.
A matching interface name alone cannot authorize a changed connection.
The macOS path uses a native snapshot and has no daemon join.
The admission proof assumes truthful inputs and cannot establish physical link cost or prevent changes after sampling.
