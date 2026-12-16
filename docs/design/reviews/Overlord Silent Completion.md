A bell-free task starting at second 1 and finishing at second 31 can disappear
between idle samples at seconds 0 and 48. The watcher derives completion from a
working-to-idle transition, so the second idle snapshot alone cannot produce it.
The former interval-only test checked backoff values but did not exercise that
consumer. A deterministic test using the watcher's delay selection and actual
transition function produced no event with the old 48-second delay; with the
fixed 12-second idle and 4-second active intervals it observes completion at 32.

The watcher supplies local and peer snapshots alongside the [native observers](<Native Worker Observations.md>).
The invariant is that this 30-second task is sampled while working and its later
idle snapshot reaches the transition function. This proves transition detection,
not network delivery, subscriber availability, or detection of arbitrary shorter
jobs. Peer observations share the watcher and transition consumer; unreachable
peers retain prior snapshots, a separate intentional boundary. Bell and urgent
transitions use the same consumer but are not evidence for silent completion.
The regression test closes the interval-only detection gap. Independent design
and shipment critique is warranted because polling changes notification liveness.
