The [installer](../../../tools/prepare.rs) can prepare the archived web application while Cargo works in the checkout.
Only a successful pair may advance the upgrade.

## Order and failure

On a Linux upgrade the release build took 33.44 seconds.
The web build started afterward, even though Vite takes its source from the private archive and reads the revision from Git.
The same sequence held the Lean build behind the staged package install.

After tool setup the [existing join](../../../tools/xtask/main.rs) runs package installation with the formal build.
Both must finish successfully before rebuilding the context hook.
The hook selects a local generation and may run Cargo cleanup, so it stays between the pairs.
The locked release build then runs alongside Vite.
The [exclusive checkout](../../Landing.md#installation-and-recovery) still matters.
A final clean check catches a changed revision or local edit, but cannot distinguish a checkout that moved away and back.

An isolated runner required both sides of each pair to arrive before either could finish.
The original runner stopped at the first rendezvous.
The paired runner finished, then refused each of four injected failures.
With one process failed, its peer still saw the stage before exiting, even after a delay.
No switch occurred, cleanup ran after the join, and the pending marker remained.
A changed revision and an uncommitted edit also stopped before the switch.
A clean retry succeeded.

## Detection gap

Removing the release command passed all three [upgrade build checks](../../../crates/ac-cli/src/workspace/command_test/upgrade_build.rs).
The fixture had linked an executable in advance.
Ignoring a failed package install also passed because a missing dependency caused the next command to fail.
A [release marker](../../../tools/landing-fixture.rs) now belongs to the fresh stage.
The recovery check leaves usable output on each simulated build failure.
It rejects omission of the release and each of four individually ignored failures.
The rendezvous was a temporary experiment. The retained checks do not assert an elapsed time or scheduling order.

## Preparation time

A Linux checkout used twelve logical CPUs, warm offline dependencies and the same pinned tools.
Two copies at the same revision separated the real Cargo builds from a local stand-in for the service switch.
Tool bootstrap and the service switch were stand-ins. Both variants ran the formal, hook, release and staged web commands.
After warming the prepared checkout, the first four timed runs alternated serial, paired, paired, serial.
Then the checkout moved between two revisions in the same order of runners.

| Source transition | Serial (s) | Paired (s) |
| --- | ---: | ---: |
| Unchanged | 13.73, 13.95 | 11.75, 12.08 |
| 35258fe6 to d5ca161a | 76.25 | 64.41 |
| d5ca161a to 35258fe6 | 73.70 | 64.14 |

For each destination the executable hash and every web asset hash matched across runners.
The web version also matched the requested revision.
The price was higher concurrent memory use on changes.
Sampling the sum of the session’s resident sizes every 200 ms gave peaks of 2.08–2.13 GiB serial and 2.36–2.37 GiB paired.
This measure can count shared pages more than once and miss short spikes.
These runs measure local preparation. They do not bound completion time or memory on other machines.
